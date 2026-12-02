//! Gruppi stabili (analisi §5.5): organico della banda, coro, gruppo volontari. Chi ne fa parte
//! ha una posizione presa da un elenco di opzioni (sezioni strumentali, voci, ruoli) e un periodo;
//! un passaggio di gruppo o di posizione chiude il periodo e ne apre uno nuovo, e lo storico resta.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{Days, NaiveDate};
use laravel::auth::Authorizable as _;
use laravel::db::{self, col};
use laravel::model::{create, update as save};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{
    self, StandingGroupMembership as Membership, StandingGroupMembershipPolicy, StandingGroupPolicy,
};
use crate::support::time::from_naive;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct StandingGroup {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub section_id: Uuid,
    /// Elenco di opzioni con le posizioni; assente = senza posizioni.
    pub position_list_id: Option<Uuid>,
    pub active: bool,
    /// Persone che ne fanno parte oggi.
    pub members: i64,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct GroupInput {
    pub code: String,
    pub name: String,
    pub section_id: Uuid,
    pub position_list_id: Option<Uuid>,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

fn check(g: &GroupInput) -> Result<String, AppError> {
    let code = g.code.trim().to_lowercase();
    let ok = !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok {
        return Err(AppError::CodeInvalid);
    }
    if g.name.trim().is_empty() {
        return Err(AppError::NameRequired);
    }
    Ok(code)
}

fn db_error(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    }
}

/// Gruppi stabili, con quanti ne fanno parte oggi. Permesso `person.read`.
#[utoipa::path(get, path = "/standing-groups", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<StandingGroup>)))]
pub async fn list(current: CurrentAccount) -> Result<Json<Vec<StandingGroup>>, AppError> {
    current.authorize(StandingGroupPolicy::view_any, ()).await?;
    let members = db::table("standing_group_membership as m")
        .select([col("*").count()])
        .filter(col("m.standing_group_id").eq(col("g.id")) & col("m.valid_to").is_null());
    let rows = db::table("standing_group as g")
        .select(["g.id", "g.code"])
        .add_select([models::name_in(&current.tenant.default_locale).alias("name")])
        .add_select(["g.section_id", "g.position_list_id", "g.active"])
        .add_select([members.alias("members")])
        .order_by(db::raw!("not g.active").asc())
        .order_by("name")
        .get()
        .await?;
    Ok(Json(rows))
}

/// Nuovo gruppo stabile. Permesso `structure.manage`.
#[utoipa::path(post, path = "/standing-groups", tag = "structure", request_body = GroupInput,
    security(("session" = [])),
    responses((status = 201, body = Saved), (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create(
    current: CurrentAccount,
    Json(g): Json<GroupInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let code = check(&g)?;
    current.authorize(StandingGroupPolicy::create, ()).await?;
    let id = create!(models::StandingGroup {
        code,
        name_i18n: json!({ current.tenant.default_locale.as_str(): g.name.trim() }),
        section_id: g.section_id,
        position_list_id: g.position_list_id,
        active: g.active,
    })
    .await
    .map_err(db_error)?
    .id;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

/// Modifica un gruppo stabile. Permesso `structure.manage`.
#[utoipa::path(put, path = "/standing-groups/{standing_group}", tag = "structure", params(("standing_group" = Uuid, Path)),
    request_body = GroupInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(g): Json<GroupInput>,
) -> Result<StatusCode, AppError> {
    let code = check(&g)?;
    let mut group = models::StandingGroup::find_or_fail(id).await?;
    current
        .authorize(StandingGroupPolicy::update, &group)
        .await?;
    let mut name_i18n = group.name_i18n.clone();
    if let Value::Object(names) = &mut name_i18n {
        names.insert(current.tenant.default_locale.clone(), g.name.trim().into());
    }
    save!(group {
        code,
        name_i18n,
        section_id: g.section_id,
        position_list_id: g.position_list_id,
        active: g.active,
    })
    .await
    .map_err(db_error)?;
    Ok(StatusCode::NO_CONTENT)
}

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

const MEMBER_SELECT: &str = "select m.id, m.standing_group_id,
        coalesce(g.name_i18n ->> $1, g.name_i18n ->> 'it') as group_name, m.person_id, p.first_name, p.last_name,
        m.position,
        (select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') from option_item i
         where i.tenant_id = g.tenant_id and i.option_list_id = g.position_list_id and i.code = m.position) as position_label,
        m.valid_from, m.valid_to
     from standing_group_membership m
     join standing_group g on g.tenant_id = m.tenant_id and g.id = m.standing_group_id
     join person p on p.tenant_id = m.tenant_id and p.id = m.person_id";

#[derive(Deserialize, utoipa::IntoParams)]
pub struct MembersQuery {
    /// Anche i periodi chiusi (lo storico).
    #[serde(default)]
    pub history: bool,
}

/// Chi fa parte del gruppo (o tutto lo storico), per posizione e cognome. Permesso `person.read`.
#[utoipa::path(get, path = "/standing-groups/{standing_group}/members", tag = "structure", params(("standing_group" = Uuid, Path), MembersQuery),
    security(("session" = [])), responses((status = 200, body = Vec<GroupMember>)))]
pub async fn members(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Query(q): Query<MembersQuery>,
) -> Result<Json<Vec<GroupMember>>, AppError> {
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

/// Gruppi di una persona, con lo storico. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/standing-groups", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<GroupMember>)))]
pub async fn of_person(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<GroupMember>>, AppError> {
    current
        .authorize(StandingGroupMembershipPolicy::view_any, ())
        .await?;
    // SQL: come sopra
    let rows = crate::sql::query_built(&format!(
        "{MEMBER_SELECT} where m.person_id = $2 order by m.valid_to is not null, m.valid_from desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(person)
    .all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct JoinInput {
    pub person_id: Uuid,
    pub position: Option<String>,
    /// Assente = oggi.
    pub valid_from: Option<NaiveDate>,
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
pub async fn join(
    current: CurrentAccount,
    Path(group): Path<Uuid>,
    Json(j): Json<JoinInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let position = j.position.as_deref().filter(|p| !p.is_empty());
    current
        .authorize(StandingGroupMembershipPolicy::create, ())
        .await?;
    check_position(group, position).await?;
    let from = j.valid_from.unwrap_or(crate::tenancy::today().await?);
    let id = insert(group, j.person_id, position, from).await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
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
    .map_err(|e| match crate::sql::is_unique_violation(&e) {
        true => AppError::AlreadyInGroup,
        false => db_error(e),
    })?
    .id)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ChangeInput {
    /// Gruppo di destinazione (lo stesso per un cambio di sola posizione).
    pub standing_group_id: Uuid,
    pub position: Option<String>,
    /// Giorno del passaggio: il periodo vecchio finisce il giorno prima.
    pub on: NaiveDate,
}

/// Passaggio di gruppo o di posizione: chiude il periodo in corso e ne apre uno nuovo, così lo
/// storico resta. Permesso `person.write`.
#[utoipa::path(post, path = "/standing-group-members/{standing_group_member}/change", tag = "structure", params(("standing_group_member" = Uuid, Path)),
    request_body = ChangeInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`group.position_invalid`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: periodo inesistente o già chiuso")))]
pub async fn change(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(c): Json<ChangeInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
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
    if from_naive(c.on) <= membership.valid_from {
        return Err(AppError::DatesInvalid);
    }
    check_position(c.standing_group_id, position).await?;
    let valid_to =
        c.on.checked_sub_days(Days::new(1))
            .ok_or(AppError::DatesInvalid)?;
    save!(membership {
        valid_to: from_naive(valid_to),
    })
    .await?;
    let new = insert(c.standing_group_id, membership.person_id, position, c.on).await?;
    Ok((StatusCode::CREATED, Json(Saved { id: new })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LeaveInput {
    /// Ultimo giorno nel gruppo.
    pub valid_to: NaiveDate,
}

/// Esce dal gruppo: il periodo si chiude e resta nello storico. Permesso `person.write`.
#[utoipa::path(post, path = "/standing-group-members/{standing_group_member}/end", tag = "structure", params(("standing_group_member" = Uuid, Path)),
    request_body = LeaveInput, security(("session" = [])),
    responses((status = 204, description = "Chiuso"),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn leave(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(l): Json<LeaveInput>,
) -> Result<StatusCode, AppError> {
    current
        .authorize(StandingGroupMembershipPolicy::update, ())
        .await?;
    let valid_to = from_naive(l.valid_to);
    let mut membership = Membership::query()
        .filter(Membership::id.eq(id) & Membership::valid_to.is_null())
        .filter(Membership::valid_from.le(valid_to))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    save!(membership { valid_to }).await?;
    Ok(StatusCode::NO_CONTENT)
}
