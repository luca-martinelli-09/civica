//! Organi e cariche (analisi M13, schema §5.11). I tipi di organo sono un catalogo dell'ente creato
//! alla prima occorrenza (assemblea dei soci, consiglio direttivo, organo di controllo, revisore);
//! le cariche vengono dall'elenco `office_roles` e restano nello storico quando finiscono. Le
//! adunanze e le delibere stanno su un libro a parte: la carica ne ricorda solo il riferimento
//! («Assemblea dei soci del 12/04/2025»). Permesso `governance.manage`.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{GOVERNANCE_MANAGE, PERSON_READ};

fn invalid(why: impl Into<String>) -> AppError {
    AppError::GovernanceInvalid(why.into())
}

/// Tipi di organo predefiniti: codice, nome, membri (`members` = soci, `offices` = cariche).
const TYPES: [(&str, &str, &str); 4] = [
    ("assembly", "Assemblea dei soci", "members"),
    ("board", "Consiglio direttivo", "offices"),
    ("control", "Organo di controllo", "offices"),
    ("auditor", "Revisore legale", "offices"),
];

const ROLES: [(&str, &str); 6] = [
    ("president", "Presidente"),
    ("vice_president", "Vicepresidente"),
    ("secretary", "Segretario"),
    ("treasurer", "Tesoriere"),
    ("councillor", "Consigliere"),
    ("member", "Componente"),
];

async fn ensure_defaults(conn: &mut PgConnection, locale: &str) -> Result<(), AppError> {
    for (code, name, from) in TYPES {
        sqlx::query(
            "insert into body_type (code, name_i18n, members_from)
             values ($1, jsonb_build_object($2::text, $3::text), $4) on conflict (tenant_id, code) do nothing",
        )
        .bind(code)
        .bind(locale)
        .bind(name)
        .bind(from)
        .execute(&mut *conn)
        .await?;
    }
    let list: Option<Uuid> = sqlx::query_scalar(
        "insert into option_list (code, name_i18n) values ('office_roles', jsonb_build_object($1::text, 'Cariche'))
         on conflict (tenant_id, code) do nothing returning id",
    )
    .bind(locale)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(list) = list {
        for (sort, (code, label)) in ROLES.iter().enumerate() {
            sqlx::query(
                "insert into option_item (option_list_id, code, label_i18n, sort) values ($1, $2, jsonb_build_object($3::text, $4::text), $5)",
            )
            .bind(list)
            .bind(code)
            .bind(locale)
            .bind(label)
            .bind(sort as i32)
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct BodyType {
    pub code: String,
    pub name: String,
    pub members_from: String,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OfficeRole {
    pub code: String,
    pub label: String,
    /// Ruoli del gestionale che la carica concede, fino a fine mandato.
    pub grants_roles: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct GovernanceCatalog {
    pub body_types: Vec<BodyType>,
    pub roles: Vec<OfficeRole>,
}

/// Tipi di organo e cariche dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/governance/catalog", tag = "governance", security(("session" = [])),
    responses((status = 200, body = GovernanceCatalog)))]
pub async fn catalog(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<GovernanceCatalog>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let locale = &current.tenant.default_locale;
    ensure_defaults(&mut tx, locale).await?;
    let body_types = sqlx::query_as(
        "select code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, members_from
         from body_type order by code",
    )
    .bind(locale)
    .fetch_all(&mut *tx)
    .await?;
    let roles = sqlx::query_as(
        "select i.code, coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') as label,
                array(select jsonb_array_elements_text(coalesce(i.attrs -> 'grants_roles', '[]'))) as grants_roles
         from option_item i join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
         where l.code = 'office_roles' and i.active order by i.sort, i.code",
    )
    .bind(locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(GovernanceCatalog { body_types, roles }))
}

#[derive(Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Office {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub role: String,
    pub role_label: String,
    pub starts_on: NaiveDate,
    pub term_ends_on: Option<NaiveDate>,
    pub ended_on: Option<NaiveDate>,
    pub end_reason: Option<String>,
    /// Chi l'ha eletto o nominato, come nel libro delle adunanze.
    pub appointed_by: Option<String>,
    /// Compenso annuo; 0 = a titolo gratuito, assente = non indicato.
    pub compensation_cents: Option<i64>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Body {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub body_type: String,
    pub legal_entity_id: Uuid,
    /// Nella pagina trasparenza pubblica.
    pub published: bool,
    /// Cariche in corso.
    #[sqlx(json)]
    pub offices: Vec<Office>,
    /// Cariche finite, dalla più recente: lo storico dell'organo.
    #[sqlx(json)]
    pub past_offices: Vec<Office>,
}

const OFFICES: &str =
    "select o.id, o.person_id, p.first_name || ' ' || p.last_name as person_name, o.role,
        coalesce((select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') from option_item i
                  join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
                  where l.code = 'office_roles' and i.code = o.role), o.role) as role_label,
        o.starts_on, o.term_ends_on, o.ended_on, o.end_reason, o.appointed_by, o.compensation_cents
     from office o join person p on p.tenant_id = o.tenant_id and p.id = o.person_id";

/// Gli organi con le cariche in corso. Permesso `person.read`.
#[utoipa::path(get, path = "/bodies", tag = "governance", security(("session" = [])),
    responses((status = 200, body = Vec<Body>)))]
pub async fn bodies(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Body>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "select b.id, b.code, coalesce(b.name_i18n ->> $1, b.name_i18n ->> 'it') as name, t.code as body_type,
                b.legal_entity_id, b.published,
                coalesce((select jsonb_agg(to_jsonb(x) order by x.starts_on) from ({OFFICES}
                          where o.body_id = b.id and (o.ended_on is null or o.ended_on > current_date)) x), '[]') as offices,
                coalesce((select jsonb_agg(to_jsonb(x) order by x.ended_on desc, x.starts_on desc) from ({OFFICES}
                          where o.body_id = b.id and o.ended_on <= current_date) x), '[]') as past_offices
         from body b join body_type t on t.tenant_id = b.tenant_id and t.id = b.body_type_id
         order by t.code, name"
    ))
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct BodyInput {
    pub code: String,
    pub name: String,
    pub body_type: String,
    pub legal_entity_id: Uuid,
}

/// Crea o aggiorna un organo per codice. Permesso `governance.manage`.
#[utoipa::path(put, path = "/bodies", tag = "governance", request_body = BodyInput, security(("session" = [])),
    responses((status = 200, body = crate::structure::Saved), (status = 400, body = ErrorBody, description = "`governance.invalid`")))]
pub async fn save_body(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(b): Json<BodyInput>,
) -> Result<Json<crate::structure::Saved>, AppError> {
    if b.name.trim().is_empty() {
        return Err(invalid("nome dell'organo"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, GOVERNANCE_MANAGE).await?;
    let locale = &current.tenant.default_locale;
    ensure_defaults(&mut tx, locale).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into body (code, legal_entity_id, body_type_id, name_i18n)
         select $1, $2, t.id, jsonb_build_object($3::text, $4::text) from body_type t where t.code = $5
         on conflict (tenant_id, code) do update
         set legal_entity_id = excluded.legal_entity_id, body_type_id = excluded.body_type_id,
             name_i18n = body.name_i18n || excluded.name_i18n
         returning id",
    )
    .bind(&b.code)
    .bind(b.legal_entity_id)
    .bind(locale)
    .bind(b.name.trim())
    .bind(&b.body_type)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_check_violation() => invalid("codice dell'organo"),
        _ => e.into(),
    })?
    .ok_or_else(|| invalid(format!("tipo di organo {} sconosciuto", b.body_type)))?;
    tx.commit().await?;
    Ok(Json(crate::structure::Saved { id }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct BodyPublished {
    pub published: bool,
}

/// Mostra o toglie l'organo, con le sue cariche e i compensi, nella pagina trasparenza.
/// Permesso `governance.manage`.
#[utoipa::path(put, path = "/bodies/{id}/published", tag = "governance", params(("id" = Uuid, Path)),
    request_body = BodyPublished, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn set_published(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(p): Json<BodyPublished>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, GOVERNANCE_MANAGE).await?;
    let done = sqlx::query("update body set published = $2 where id = $1")
        .bind(id)
        .bind(p.published)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct OfficeInput {
    pub body_id: Uuid,
    pub person_id: Uuid,
    pub role: String,
    pub starts_on: Option<NaiveDate>,
    pub term_ends_on: Option<NaiveDate>,
    /// Chi l'ha eletto o nominato, es. «Assemblea dei soci del 12/04/2025».
    #[serde(default)]
    pub appointed_by: Option<String>,
    /// Compenso annuo in centesimi; 0 = a titolo gratuito.
    #[serde(default)]
    pub compensation_cents: Option<i64>,
}

/// Nomina in una carica. Permesso `governance.manage`.
#[utoipa::path(post, path = "/offices", tag = "governance", request_body = OfficeInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn appoint(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(o): Json<OfficeInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let starts = o.starts_on.unwrap_or_else(crate::tenancy::today_offline);
    if o.term_ends_on.is_some_and(|t| t < starts) {
        return Err(invalid("fine del mandato prima dell'inizio"));
    }
    if o.compensation_cents.is_some_and(|c| c < 0) {
        return Err(invalid("compenso"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, GOVERNANCE_MANAGE).await?;
    ensure_defaults(&mut tx, &current.tenant.default_locale).await?;
    if !crate::inventory::in_list(&mut tx, "office_roles", &o.role).await? {
        return Err(invalid("carica fuori dall'elenco"));
    }
    let id: Uuid = sqlx::query_scalar(
        "insert into office (body_id, person_id, role, starts_on, term_ends_on, appointed_by, compensation_cents)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(o.body_id)
    .bind(o.person_id)
    .bind(&o.role)
    .bind(starts)
    .bind(o.term_ends_on)
    .bind(o.appointed_by.as_deref().map(str::trim).filter(|s| !s.is_empty()))
    .bind(o.compensation_cents)
    .fetch_one(&mut *tx)
    .await?;
    grant_roles(&mut tx, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

/// I ruoli che la carica concede all'account della persona, fino a fine mandato. Senza account,
/// un incarico ricorda di invitarla.
async fn grant_roles(conn: &mut PgConnection, office: Uuid) -> Result<(), AppError> {
    let granted = sqlx::query(
        "insert into role_assignment (account_id, role_id, valid_from, valid_to, office_id, note)
         select a.id, r.id, o.starts_on, coalesce(o.ended_on, o.term_ends_on), o.id, 'Carica'
         from office o
         join option_list l on l.tenant_id = o.tenant_id and l.code = 'office_roles'
         join option_item i on i.tenant_id = l.tenant_id and i.option_list_id = l.id and i.code = o.role
         cross join lateral jsonb_array_elements_text(coalesce(i.attrs -> 'grants_roles', '[]')) g(key)
         join role r on r.tenant_id = o.tenant_id and r.key = g.key
         join account a on a.tenant_id = o.tenant_id and a.person_id = o.person_id and a.status <> 'disabled'
         where o.id = $1",
    )
    .bind(office)
    .execute(&mut *conn)
    .await?;
    if granted.rows_affected() == 0 {
        sqlx::query(
            "insert into task (title, assignee_person_id, office_id, item_code)
             select 'Invitare ' || p.first_name || ' ' || p.last_name || ' nel gestionale per i ruoli della carica', null, o.id, 'invite'
             from office o join person p on p.tenant_id = o.tenant_id and p.id = o.person_id
             join option_list l on l.tenant_id = o.tenant_id and l.code = 'office_roles'
             join option_item i on i.tenant_id = l.tenant_id and i.option_list_id = l.id and i.code = o.role
             where o.id = $1 and jsonb_array_length(coalesce(i.attrs -> 'grants_roles', '[]')) > 0
             on conflict (tenant_id, office_id, item_code) do nothing",
        )
        .bind(office)
        .execute(conn)
        .await?;
    }
    Ok(())
}

/// Le voci del passaggio di consegne quando una carica finisce.
const HANDOVER: [(&str, &str); 6] = [
    ("roles", "Ruoli e accessi del gestionale"),
    ("signature", "Firma nei documenti"),
    (
        "payment_provider_kyc",
        "Referente del provider di pagamento e verifica dell'identità",
    ),
    ("service_email", "Email di servizio"),
    ("domains", "Domini"),
    ("integration_credentials", "Credenziali delle integrazioni"),
];

#[derive(Deserialize, utoipa::ToSchema)]
pub struct OfficeEnd {
    pub ended_on: NaiveDate,
    pub end_reason: Option<String>,
}

/// Chiude una carica (dimissioni, fine mandato). Permesso `governance.manage`.
#[utoipa::path(post, path = "/offices/{id}/end", tag = "governance", params(("id" = Uuid, Path)),
    request_body = OfficeEnd, security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn end_office(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(e): Json<OfficeEnd>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, GOVERNANCE_MANAGE).await?;
    let done = sqlx::query(
        "update office set ended_on = $2, end_reason = $3 where id = $1 and ended_on is null and starts_on <= $2",
    )
    .bind(id)
    .bind(e.ended_on)
    .bind(e.end_reason.as_deref().map(str::trim).filter(|r| !r.is_empty()))
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    // i ruoli concessi dalla carica finiscono con lei
    sqlx::query(
        "update role_assignment set valid_to = greatest(valid_from, least(coalesce(valid_to, $2), $2)) where office_id = $1",
    )
    .bind(id)
    .bind(e.ended_on)
    .execute(&mut *tx)
    .await?;
    for (code, title) in HANDOVER {
        sqlx::query(
            "insert into task (title, office_id, item_code) values ($1, $2, $3)
             on conflict (tenant_id, office_id, item_code) do nothing",
        )
        .bind(title)
        .bind(id)
        .bind(code)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Task {
    pub id: Uuid,
    pub title: String,
    pub item_code: Option<String>,
    pub status: String,
    pub done_at: Option<DateTime<Utc>>,
    pub note: Option<String>,
}

/// La lista delle consegne (e gli incarichi) di una carica. Permesso `person.read`.
#[utoipa::path(get, path = "/offices/{id}/tasks", tag = "governance", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Task>)))]
pub async fn office_tasks(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(office): Path<Uuid>,
) -> Result<Json<Vec<Task>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select id, title, item_code, status, done_at, note from task where office_id = $1
         order by status = 'done', created_at, item_code",
    )
    .bind(office)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TaskDone {
    pub note: Option<String>,
}

/// Segna fatta una voce. Permesso `governance.manage`.
#[utoipa::path(post, path = "/tasks/{id}/done", tag = "governance", params(("id" = Uuid, Path)),
    request_body = TaskDone, security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn task_done(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(t): Json<TaskDone>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, GOVERNANCE_MANAGE).await?;
    let done = sqlx::query(
        "update task set status = 'done', done_at = now(), done_by_person_id = $2, note = coalesce($3, note)
         where id = $1 and status = 'open'",
    )
    .bind(id)
    .bind(current.person_id)
    .bind(t.note.as_deref().map(str::trim).filter(|n| !n.is_empty()))
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct OfficeGrants {
    /// Chiavi dei ruoli del gestionale.
    pub roles: Vec<String>,
}

/// I ruoli che una carica concede (es. il presidente amministra il gestionale). Valgono per le
/// nomine successive. Permesso `governance.manage` e `role.manage`.
#[utoipa::path(put, path = "/governance/office-roles/{code}/grants", tag = "governance", params(("code" = String, Path)),
    request_body = OfficeGrants, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn set_grants(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(code): Path<String>,
    Json(g): Json<OfficeGrants>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, GOVERNANCE_MANAGE).await?;
    current
        .require(&mut tx, crate::permissions::ROLE_MANAGE)
        .await?;
    ensure_defaults(&mut tx, &current.tenant.default_locale).await?;
    let known: i64 = sqlx::query_scalar("select count(*) from role where key = any($1)")
        .bind(&g.roles)
        .fetch_one(&mut *tx)
        .await?;
    if known as usize != g.roles.len() {
        return Err(invalid("ruoli sconosciuti"));
    }
    let done = sqlx::query(
        "update option_item i set attrs = i.attrs || jsonb_build_object('grants_roles', to_jsonb($2::text[]))
         from option_list l where l.tenant_id = i.tenant_id and l.id = i.option_list_id and l.code = 'office_roles' and i.code = $1",
    )
    .bind(&code)
    .bind(&g.roles)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct GovernanceWarnings {
    /// Account che amministrano tutto l'ente.
    pub admins: i64,
    /// Un solo amministratore: se se ne va, nessuno può più assegnare i ruoli.
    pub single_admin: bool,
    /// Cariche col mandato che scade entro 60 giorni.
    pub terms_ending: Vec<Office>,
    /// Voci di consegna ancora aperte.
    pub open_handovers: i64,
    /// Le cariche con voci da fare (consegne o inviti), con le loro liste.
    pub handovers: Vec<Handover>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Handover {
    pub office: Office,
    pub tasks: Vec<Task>,
}

/// Gli avvisi della governance. Permesso `person.read`.
#[utoipa::path(get, path = "/governance/warnings", tag = "governance", security(("session" = [])),
    responses((status = 200, body = GovernanceWarnings)))]
pub async fn warnings(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<GovernanceWarnings>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let admins: i64 = sqlx::query_scalar(
        "select count(distinct a.id) from role_assignment ra
         join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id and r.is_system and r.key = 'admin'
         join account a on a.tenant_id = ra.tenant_id and a.id = ra.account_id and a.status = 'active'
         where num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0
           and current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to)",
    )
    .fetch_one(&mut *tx)
    .await?;
    let terms_ending = sqlx::query_as(&format!(
        "{OFFICES} where o.ended_on is null and o.term_ends_on between current_date and current_date + 60 order by o.term_ends_on"
    ))
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    let open_handovers: i64 = sqlx::query_scalar(
        "select count(*) from task where office_id is not null and status = 'open'",
    )
    .fetch_one(&mut *tx)
    .await?;
    let offices: Vec<Office> = sqlx::query_as(&format!(
        "{OFFICES} where exists (select 1 from task t where t.office_id = o.id and t.status = 'open')
         order by o.ended_on desc nulls first, o.starts_on desc"
    ))
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    let mut handovers = vec![];
    for office in offices {
        let tasks = sqlx::query_as(
            "select id, title, item_code, status, done_at, note from task where office_id = $1
             order by status = 'done', created_at, item_code",
        )
        .bind(office.id)
        .fetch_all(&mut *tx)
        .await?;
        handovers.push(Handover { office, tasks });
    }
    tx.commit().await?;
    Ok(Json(GovernanceWarnings {
        admins,
        single_admin: admins == 1,
        terms_ending,
        open_handovers,
        handovers,
    }))
}
