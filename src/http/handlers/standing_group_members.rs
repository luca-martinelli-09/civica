//! Chi fa parte di un gruppo stabile, con la posizione e il periodo: un passaggio di gruppo o di
//! posizione chiude il periodo e ne apre uno nuovo, e lo storico resta.

use crate::http::Query;
use crate::http::Valid;
use chrono::{Days, NaiveDate};
use laravel::db::{self, col};
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::standing_groups::{Saved, db_error};
use crate::models::{StandingGroupMembership as Membership, StandingGroupMembershipPolicy};
use crate::sql::Fetch as _;
use crate::support::time::{from_naive, to_naive};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct GroupMember {
    pub id: Uuid,
    pub standing_group_id: Uuid,
    pub group_name: String,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    /// Codice della posizione nell'elenco del gruppo.
    pub position: Option<String>,
    /// Etichetta della posizione.
    pub position_label: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
}

pub(crate) const MEMBER_SELECT: &str = "select m.id, m.standing_group_id,
        coalesce(g.name_i18n ->> $1, g.name_i18n ->> 'it') as group_name, m.person_id, p.first_name, p.last_name,
        m.position,
        (select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') from option_item i
         where i.tenant_id = g.tenant_id and i.option_list_id = g.position_list_id and i.code = m.position) as position_label,
        m.valid_from, m.valid_to
     from standing_group_membership m
     join standing_group g on g.tenant_id = m.tenant_id and g.id = m.standing_group_id
     join person p on p.tenant_id = m.tenant_id and p.id = m.person_id";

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
    // SQL: join con gruppo e persona, nomi ed etichetta della posizione dai jsonb i18n
    let rows = crate::sql::query_built(&format!(
        "{MEMBER_SELECT} where m.standing_group_id = $2 and ($3 or m.valid_to is null)
         order by m.valid_to is not null, m.position nulls last, p.last_name, p.first_name, m.valid_from desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(id)
    .bind(q.history).all()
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
            db::table("standing_group as g")
                .join(
                    "option_item as i",
                    col("i.tenant_id").eq(col("g.tenant_id"))
                        & col("i.option_list_id").eq(col("g.position_list_id")),
                )
                .filter(col("g.id").eq(group) & col("i.code").eq(position))
                .filter(col("i.active").eq(true))
                .exists()
                .await?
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
