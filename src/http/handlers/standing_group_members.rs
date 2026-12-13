//! Chi fa parte di un gruppo stabile, con la posizione e il periodo: un passaggio di gruppo o di
//! posizione chiude il periodo e ne apre uno nuovo, e lo storico resta.

use crate::http::Query;
use crate::http::Valid;
use chrono::{Days, NaiveDate};
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::data::standing_group_members::GroupMember;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::standing_groups::{Saved, db_error};
use crate::models::{StandingGroupMembership as Membership, StandingGroupMembershipPolicy};
use crate::support::time::{from_naive, to_naive};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MembersQuery {
    /// Anche i periodi chiusi (lo storico).
    #[serde(default)]
    pub history: bool,
}

/// Chi fa parte del gruppo (o tutto lo storico), per posizione e cognome. Permesso `person.read`.
#[utoipa::path(get, path = "/standing-groups/{standing_group}/members", tag = "structure", params(("standing_group" = Uuid, Path), MembersQuery),
    security(("session" = [])), responses((status = 200, body = Vec<GroupMember>)))]
pub async fn index(
    current: CurrentAccount,
    id: crate::models::StandingGroup,
    Query(q): Query<MembersQuery>,
) -> laravel::Result<Json<Vec<GroupMember>>> {
    let id = id.id;
    current
        .authorize(StandingGroupMembershipPolicy::view_any, ())
        .await?;
    let rows = crate::actions::data::standing_group_members::list(
        &current.tenant.default_locale,
        id,
        q.history,
    )
    .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct JoinInput {
    pub person_id: Uuid,
    pub position: Option<String>,
    /// Assente = oggi.
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_from: Option<laravel::time::civil::Date>,
}

/// La posizione, se c'è, deve stare nell'elenco del gruppo.
async fn check_position(group: Uuid, position: Option<&str>) -> Result<(), AppError> {
    let ok = match position {
        None => true,
        Some(position) => {
            crate::actions::data::standing_group_members::position_exists(group, position).await?
        }
    };
    if ok {
        Ok(())
    } else {
        Err(AppError::PositionInvalid)
    }
}

/// Aggiunge una persona al gruppo. Permesso `person.write`.
#[utoipa::path(post, path = "/standing-groups/{standing_group}/members", tag = "structure", params(("standing_group" = Uuid, Path)),
    request_body = JoinInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`group.position_invalid`"),
              (status = 409, body = ErrorBody, description = "`group.already_member`")))]
pub async fn store(
    current: CurrentAccount,
    Params(group): Params<Uuid>,
    Valid(j): Valid<JoinInput>,
) -> laravel::Result<Created<Saved>> {
    let position = j.position.as_deref().filter(|p| !p.is_empty());
    current
        .authorize(StandingGroupMembershipPolicy::create, ())
        .await?;
    check_position(group, position).await?;
    let from = match j.valid_from {
        Some(from) => to_naive(from),
        None => crate::tenancy::today().await?,
    };
    let id = insert(group, j.person_id, position, from).await?;
    Ok(Created(Saved { id }))
}

async fn insert(
    group: Uuid,
    person: Uuid,
    position: Option<&str>,
    from: NaiveDate,
) -> Result<Uuid, AppError> {
    Ok(create!(Membership {
        standing_group_id: group,
        person_id: person,
        position,
        valid_from: from_naive(from),
    })
    .await
    .map_err(|e| match laravel::db::is_unique_violation(&e) {
        true => AppError::AlreadyInGroup,
        false => db_error(e),
    })?
    .id)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ChangeInput {
    /// Gruppo di destinazione (lo stesso per un cambio di sola posizione).
    pub standing_group_id: Uuid,
    pub position: Option<String>,
    /// Giorno del passaggio: il periodo vecchio finisce il giorno prima.
    #[schema(value_type = NaiveDate)]
    pub on: laravel::time::civil::Date,
}

/// Passaggio di gruppo o di posizione: chiude il periodo in corso e ne apre uno nuovo, così lo
/// storico resta. Permesso `person.write`.
#[utoipa::path(post, path = "/standing-group-members/{standing_group_member}/change", tag = "structure", params(("standing_group_member" = Uuid, Path)),
    request_body = ChangeInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`group.position_invalid`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: periodo inesistente o già chiuso")))]
// il periodo si legge bloccato e solo se in corso: niente binding del modello
pub async fn change(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(c): Valid<ChangeInput>,
) -> laravel::Result<Created<Saved>> {
    let on = to_naive(c.on);
    let position = c.position.as_deref().filter(|p| !p.is_empty());
    current
        .authorize(StandingGroupMembershipPolicy::update, ())
        .await?;
    let mut membership = Membership::query()
        .filter(Membership::id.eq(id) & Membership::valid_to.is_null())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    if c.on <= membership.valid_from {
        return Err(AppError::DatesInvalid.into());
    }
    check_position(c.standing_group_id, position).await?;
    let valid_to = on
        .checked_sub_days(Days::new(1))
        .ok_or(AppError::DatesInvalid)?;
    save!(membership {
        valid_to: from_naive(valid_to),
    })
    .await?;
    let new = insert(c.standing_group_id, membership.person_id, position, on).await?;
    Ok(Created(Saved { id: new }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct LeaveInput {
    /// Ultimo giorno nel gruppo.
    #[schema(value_type = NaiveDate)]
    pub valid_to: laravel::time::civil::Date,
}

/// Esce dal gruppo: il periodo si chiude e resta nello storico. Permesso `person.write`.
#[utoipa::path(post, path = "/standing-group-members/{standing_group_member}/end", tag = "structure", params(("standing_group_member" = Uuid, Path)),
    request_body = LeaveInput, security(("session" = [])),
    responses((status = 204, description = "Chiuso"),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn end(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(l): Valid<LeaveInput>,
) -> laravel::Result<NoContent> {
    current
        .authorize(StandingGroupMembershipPolicy::update, ())
        .await?;
    let valid_to = l.valid_to;
    let mut membership = Membership::query()
        .filter(Membership::id.eq(id) & Membership::valid_to.is_null())
        .filter(Membership::valid_from.le(valid_to))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    save!(membership { valid_to }).await?;
    Ok(NoContent)
}
