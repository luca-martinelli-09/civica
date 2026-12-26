//! Chi fa parte di un gruppo stabile, con la posizione e il periodo: un passaggio di gruppo o di
//! posizione chiude il periodo e ne apre uno nuovo, e lo storico resta.

use crate::http::Query;
use crate::http::Valid;
use crate::permissions::covers_group;
use chrono::NaiveDate;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::data::standing_group_members::GroupMember;
use crate::actions::removals;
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
pub(crate) async fn check_position(group: Uuid, position: Option<&str>) -> Result<(), AppError> {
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
    covers_group(current.id, group).await?;
    check_position(group, position).await?;
    let from = match j.valid_from {
        Some(from) => to_naive(from),
        None => crate::tenancy::today().await?,
    };
    let id = insert(group, j.person_id, position, from).await?;
    Ok(Created(Saved { id }))
}

pub(crate) async fn insert(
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

/// Elimina un periodo nel gruppo inserito per errore; per un'uscita c'è la chiusura. Permesso `person.write`.
#[utoipa::path(delete, path = "/standing-group-members/{standing_group_member}", tag = "structure", params(("standing_group_member" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current
        .authorize(StandingGroupMembershipPolicy::update, ())
        .await?;
    let membership = Membership::find_or_fail(id).await?;
    covers_group(current.id, membership.standing_group_id).await?;
    removals::remove("standing_group_membership", id, "in_use").await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct MemberInput {
    pub position: Option<String>,
    #[schema(value_type = NaiveDate)]
    pub valid_from: laravel::time::civil::Date,
    /// Ultimo giorno nel gruppo; assente = ne fa ancora parte.
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_to: Option<laravel::time::civil::Date>,
}

/// Corregge posizione e date di un periodo nel gruppo; un passaggio vero si registra a parte e
/// lascia lo storico. Permesso `person.write`.
#[utoipa::path(put, path = "/standing-group-members/{standing_group_member}", tag = "structure", params(("standing_group_member" = Uuid, Path)),
    request_body = MemberInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`group.position_invalid`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`group.already_member`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<MemberInput>,
) -> laravel::Result<NoContent> {
    let position = input.position.as_deref().filter(|p| !p.is_empty());
    current
        .authorize(StandingGroupMembershipPolicy::update, ())
        .await?;
    if input.valid_to.is_some_and(|to| to < input.valid_from) {
        return Err(AppError::DatesInvalid.into());
    }
    let mut membership = Membership::find_or_fail(id).await?;
    covers_group(current.id, membership.standing_group_id).await?;
    // una posizione tolta dall'elenco resta a chi l'aveva
    if position != membership.position.as_deref() {
        check_position(membership.standing_group_id, position).await?;
    }
    save!(membership {
        position,
        valid_from: input.valid_from,
        valid_to: input.valid_to,
    })
    .await
    .map_err(|e| match laravel::db::is_unique_violation(&e) {
        true => AppError::AlreadyInGroup,
        false => e.into(),
    })?;
    Ok(NoContent)
}
