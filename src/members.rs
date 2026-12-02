//! Soci (analisi M3): tipi di tessera, regole di stato con anteprima, libro soci, quote e stati
//! manuali. Il calcolo sta in `membership`.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{Datelike, NaiveDate, Utc};
use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::membership::{self, Duration, StatusChange};
use crate::models::{Membership, MembershipPeriod, MembershipPolicy, MembershipStatusChange};
use crate::permissions::{PAYMENT_RECORD, STRUCTURE_MANAGE};
use crate::support::time::{from_naive, to_naive, to_utc};

const ANCHORS: [&str; 4] = ["application", "admission", "period_start", "period_end"];

fn slug_ok(code: &str) -> bool {
    !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn conflict(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_check_violation() || db.is_foreign_key_violation() => {
            AppError::MembershipInvalid
        }
        _ => e.into(),
    }
}

// ───────────────────────── Tipi di tessera ─────────────────────────

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct MembershipType {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub code: String,
    pub name: String,
    /// `fixed` o `rolling`.
    pub period_kind: String,
    pub duration_months: i32,
    /// Mese-giorno, es. `01-01`.
    pub fixed_start: Option<String>,
    /// Mese-giorno da cui la quota copre anche il periodo dopo, es. `10-01`.
    pub rollover_day: Option<String>,
    /// Categorie dei soci, nell'ordine; la prima è la proposta.
    #[schema(value_type = Vec<Category>)]
    pub categories: Value,
    /// Codici delle categorie dei soci minorenni: al compimento dei 18 anni si propone `adult_category`.
    pub minor_categories: Vec<String>,
    pub adult_category: Option<String>,
    /// `board_resolution`, `on_payment_with_ratification`, `delegated`.
    pub admission_mode: String,
    pub active: bool,
    /// Quota annuale proposta quando si registra il pagamento; assente = da scrivere ogni volta.
    pub fee_cents: Option<i64>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct MembershipTypeInput {
    pub legal_entity_id: Uuid,
    pub code: String,
    pub name: String,
    pub period_kind: String,
    pub duration_months: i32,
    pub fixed_start: Option<String>,
    pub rollover_day: Option<String>,
    #[serde(default)]
    pub categories: Vec<Category>,
    #[serde(default)]
    pub minor_categories: Vec<String>,
    pub adult_category: Option<String>,
    pub admission_mode: String,
    #[serde(default = "yes")]
    pub active: bool,
    #[serde(default)]
    pub fee_cents: Option<i64>,
}

/// Categoria di un tipo di tessera: il codice resta sui soci, il nome si mostra.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct Category {
    pub code: String,
    pub name: String,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

const TYPE_COLUMNS: &str = "id, legal_entity_id, code,
    coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1)) as name,
    period_kind, (extract(year from duration) * 12 + extract(month from duration))::int as duration_months,
    fixed_start, rollover_day,
    (select coalesce(jsonb_agg(jsonb_build_object('code', c, 'name', coalesce(category_names ->> c, c)) order by o), '[]')
       from unnest(categories) with ordinality u(c, o)) as categories, minor_categories, adult_category, admission_mode, active, fee_cents";

/// Tipi di tessera di tutte le entità. Permesso `person.read`.
#[utoipa::path(get, path = "/membership-types", tag = "members", security(("session" = [])),
    responses((status = 200, body = Vec<MembershipType>)))]
pub async fn types(current: CurrentAccount) -> Result<Json<Vec<MembershipType>>, AppError> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    // SQL: durata da un `interval`, categorie da un `text[]` con `unnest … with ordinality`
    let rows = crate::sql::query_built(&format!(
        "select {TYPE_COLUMNS} from membership_type order by not active, name"
    ))
    .bind(&current.tenant.default_locale)
    .all()
    .await?;
    Ok(Json(rows))
}

/// Codice del tipo, codici delle categorie e mappa codice → nome.
fn check_type(t: &MembershipTypeInput) -> Result<(String, Vec<String>, Value), AppError> {
    let code = t.code.trim().to_lowercase();
    if !slug_ok(&code) {
        return Err(AppError::CodeInvalid);
    }
    if t.name.trim().is_empty() {
        return Err(AppError::NameRequired);
    }
    if !(1..=120).contains(&t.duration_months) {
        return Err(AppError::MembershipInvalid);
    }
    let mut codes: Vec<String> = Vec::new();
    let mut names = serde_json::Map::new();
    for c in &t.categories {
        let (c_code, c_name) = (c.code.trim(), c.name.trim());
        if c_code.is_empty() || codes.iter().any(|x| x == c_code) {
            return Err(AppError::MembershipInvalid);
        }
        names.insert(
            c_code.to_owned(),
            Value::from(if c_name.is_empty() { c_code } else { c_name }),
        );
        codes.push(c_code.to_owned());
    }
    // minorenni e categoria a 18 anni vanno scelti fra le categorie del tipo
    let known = |c: &String| codes.is_empty() || codes.contains(c);
    let adult = t.adult_category.as_ref().filter(|c| !c.is_empty());
    if !t.minor_categories.iter().all(known) || !adult.is_none_or(known) {
        return Err(AppError::MembershipInvalid);
    }
    Ok((code, codes, Value::Object(names)))
}

async fn save_type(
    current: &CurrentAccount,
    id: Option<Uuid>,
    t: &MembershipTypeInput,
) -> Result<Uuid, AppError> {
    let (code, codes, names) = check_type(t)?;
    let sql = match id {
        None => {
            "insert into membership_type (legal_entity_id, code, name_i18n, period_kind, duration, fixed_start,
                    rollover_day, categories, admission_mode, active, minor_categories, adult_category, fee_cents,
                    category_names)
             values ($2, $3, jsonb_build_object($4::text, $5::text), $6, make_interval(months => $7), $8, $9, $10, $11, $12,
                     $13, $14, $15, $16)
             returning id"
        }
        Some(_) => {
            "update membership_type set legal_entity_id = $2, code = $3,
                    name_i18n = name_i18n || jsonb_build_object($4::text, $5::text), period_kind = $6,
                    duration = make_interval(months => $7), fixed_start = $8, rollover_day = $9,
                    categories = $10, admission_mode = $11, active = $12, minor_categories = $13, adult_category = $14,
                    fee_cents = $15, category_names = $16
             where id = $1 returning id"
        }
    };
    // SQL: `make_interval`, colonne `text[]` e nome che si fonde nel jsonb della lingua
    crate::sql::query_built(sql)
        .bind(id)
        .bind(t.legal_entity_id)
        .bind(code)
        .bind(&current.tenant.default_locale)
        .bind(t.name.trim())
        .bind(&t.period_kind)
        .bind(t.duration_months)
        .bind(t.fixed_start.as_deref().filter(|s| !s.is_empty()))
        .bind(t.rollover_day.as_deref().filter(|s| !s.is_empty()))
        .bind(&codes)
        .bind(&t.admission_mode)
        .bind(t.active)
        .bind(&t.minor_categories)
        .bind(t.adult_category.as_deref().filter(|c| !c.is_empty()))
        .bind(t.fee_cents)
        .bind(names)
        .scalar_optional()
        .await
        .map_err(conflict)?
        .ok_or(AppError::NotFound)
}

/// Nuovo tipo di tessera. Permesso `structure.manage`.
#[utoipa::path(post, path = "/membership-types", tag = "members", request_body = MembershipTypeInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`membership.invalid`, `structure.code_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create_type(
    current: CurrentAccount,
    Json(t): Json<MembershipTypeInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    current.authorize(MembershipPolicy::manage, ()).await?;
    let id = save_type(&current, None, &t).await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

/// Modifica un tipo di tessera. Permesso `structure.manage`.
#[utoipa::path(put, path = "/membership-types/{id}", tag = "members", params(("id" = Uuid, Path)),
    request_body = MembershipTypeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update_type(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(t): Json<MembershipTypeInput>,
) -> Result<StatusCode, AppError> {
    current.authorize(MembershipPolicy::manage, ()).await?;
    save_type(&current, Some(id), &t).await?;
    let today = crate::tenancy::today().await?;
    membership::recompute(None, today, "modifica del tipo di tessera").await?;
    Ok(StatusCode::NO_CONTENT)
}

// ───────────────────────── Regole di stato ─────────────────────────

/// Scarto dall'ancora, in mesi e giorni (es. 5 mesi di tolleranza dopo la fine del periodo).
#[derive(Serialize, Deserialize, Clone, Copy, Default, utoipa::ToSchema)]
pub struct Offset {
    pub months: i32,
    pub days: i32,
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct StatusRule {
    /// Tipo di tessera; assente = vale per tutti i tipi dell'entità.
    pub membership_type_id: Option<Uuid>,
    pub code: String,
    pub label: String,
    /// `application`, `admission`, `period_start`, `period_end`; assente nelle regole manuali.
    pub start_anchor: Option<String>,
    #[serde(default)]
    pub start_offset: Offset,
    /// Assente = senza fine.
    pub end_anchor: Option<String>,
    #[serde(default)]
    pub end_offset: Offset,
    #[serde(default)]
    pub is_manual: bool,
    #[serde(default)]
    pub ends_membership: bool,
    pub end_reason_code: Option<String>,
    #[serde(default)]
    pub counts_as_member: bool,
    #[serde(default)]
    pub can_vote: bool,
    #[serde(default)]
    pub portal_access: bool,
    #[serde(default)]
    pub card_valid: bool,
    #[serde(default = "yes")]
    pub renewal_reminders: bool,
    #[serde(default)]
    pub sort: i32,
}

#[derive(sqlx::FromRow)]
struct RuleRow {
    membership_type_id: Option<Uuid>,
    code: String,
    label: String,
    start_anchor: Option<String>,
    start_months: i32,
    start_days: i32,
    end_anchor: Option<String>,
    end_months: i32,
    end_days: i32,
    is_manual: bool,
    ends_membership: bool,
    end_reason_code: Option<String>,
    counts_as_member: bool,
    can_vote: bool,
    portal_access: bool,
    card_valid: bool,
    renewal_reminders: bool,
    sort: i32,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct EntityQuery {
    pub legal_entity_id: Uuid,
}

/// Regole di stato di un'entità, nell'ordine di valutazione. Permesso `person.read`.
#[utoipa::path(get, path = "/membership-status-rules", tag = "members", params(EntityQuery),
    security(("session" = [])), responses((status = 200, body = Vec<StatusRule>)))]
pub async fn rules(
    current: CurrentAccount,
    Query(q): Query<EntityQuery>,
) -> Result<Json<Vec<StatusRule>>, AppError> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    // SQL: scarti da `interval` a mesi e giorni
    let rows: Vec<RuleRow> = crate::sql::query(
        "select membership_type_id, code,
                coalesce(label_i18n ->> $2, label_i18n ->> 'it', (select value from jsonb_each_text(label_i18n) limit 1)) as label,
                start_anchor, (extract(year from start_offset) * 12 + extract(month from start_offset))::int as start_months,
                extract(day from start_offset)::int as start_days, end_anchor,
                (extract(year from end_offset) * 12 + extract(month from end_offset))::int as end_months,
                extract(day from end_offset)::int as end_days, is_manual, ends_membership, end_reason_code,
                counts_as_member, can_vote, portal_access, card_valid, renewal_reminders, sort
         from membership_status_rule where legal_entity_id = $1
         order by is_manual, membership_type_id is null, sort, code",
    )
    .bind(q.legal_entity_id)
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| StatusRule {
                membership_type_id: r.membership_type_id,
                code: r.code,
                label: r.label,
                start_anchor: r.start_anchor,
                start_offset: Offset {
                    months: r.start_months,
                    days: r.start_days,
                },
                end_anchor: r.end_anchor,
                end_offset: Offset {
                    months: r.end_months,
                    days: r.end_days,
                },
                is_manual: r.is_manual,
                ends_membership: r.ends_membership,
                end_reason_code: r.end_reason_code,
                counts_as_member: r.counts_as_member,
                can_vote: r.can_vote,
                portal_access: r.portal_access,
                card_valid: r.card_valid,
                renewal_reminders: r.renewal_reminders,
                sort: r.sort,
            })
            .collect(),
    ))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RulesInput {
    /// L'insieme completo delle regole dell'entità: sostituisce quello di prima.
    pub rules: Vec<StatusRule>,
    /// `true` = solo anteprima di chi cambia stato, niente salvato.
    pub preview: bool,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ChangedMember {
    pub membership_id: Uuid,
    pub member_number: i32,
    pub first_name: String,
    pub last_name: String,
    pub from_code: Option<String>,
    pub to_code: Option<String>,
}

async fn describe(changes: &[StatusChange]) -> Result<Vec<ChangedMember>, AppError> {
    let mut out = Vec::with_capacity(changes.len());
    for c in changes {
        let (member_number, first_name, last_name): (i32, String, String) =
            db::table("membership as m")
                .join(
                    "person as p",
                    col("p.tenant_id").eq(col("m.tenant_id")) & col("p.id").eq(col("m.person_id")),
                )
                .select(["m.member_number", "p.first_name", "p.last_name"])
                .filter(col("m.id").eq(c.membership_id))
                .sole()
                .await?;
        out.push(ChangedMember {
            membership_id: c.membership_id,
            member_number,
            first_name,
            last_name,
            from_code: c.from_code.clone(),
            to_code: c.to_code.clone(),
        });
    }
    Ok(out)
}

/// Sostituisce le regole di stato di un'entità. Con `preview` mostra chi cambierebbe stato e non
/// salva nulla (l'anteprima è obbligatoria prima di salvare: è la stessa chiamata). I cambi si
/// registrano con motivo "modifica della regola". Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{id}/membership-status-rules", tag = "members",
    params(("id" = Uuid, Path)), request_body = RulesInput, security(("session" = [])),
    responses((status = 200, body = Vec<ChangedMember>),
              (status = 400, body = ErrorBody, description = "`membership.invalid`")))]
pub async fn set_rules(
    current: CurrentAccount,
    Path(entity): Path<Uuid>,
    Json(input): Json<RulesInput>,
) -> Result<Json<Vec<ChangedMember>>, AppError> {
    for r in &input.rules {
        let anchors_ok = [&r.start_anchor, &r.end_anchor]
            .iter()
            .all(|a| a.as_deref().is_none_or(|a| ANCHORS.contains(&a)));
        if !slug_ok(&r.code) || r.label.trim().is_empty() || !anchors_ok {
            return Err(AppError::MembershipInvalid);
        }
    }
    current.authorize(MembershipPolicy::manage, ()).await?;
    // l'anteprima scrive e ricalcola come il salvataggio, poi il suo savepoint si annulla
    let mut previewed = None;
    let saved = crate::sql::savepoint(async || {
        db::table("membership_status_rule")
            .filter(col("legal_entity_id").eq(entity))
            .delete()
            .await?;
        for r in &input.rules {
            // SQL: scarti come `interval` (`make_interval`) e nome nel jsonb della lingua
            crate::sql::query(
                "insert into membership_status_rule (legal_entity_id, membership_type_id, code, label_i18n,
                        start_anchor, start_offset, end_anchor, end_offset, is_manual, ends_membership, end_reason_code,
                        counts_as_member, can_vote, portal_access, card_valid, renewal_reminders, sort)
                 values ($1, $2, $3, jsonb_build_object($4::text, $5::text), $6, make_interval(months => $7, days => $8),
                         $9, make_interval(months => $10, days => $11), $12, $13, $14, $15, $16, $17, $18, $19, $20)",
            )
            .bind(entity)
            .bind(r.membership_type_id)
            .bind(&r.code)
            .bind(&current.tenant.default_locale)
            .bind(r.label.trim())
            .bind(&r.start_anchor)
            .bind(r.start_offset.months)
            .bind(r.start_offset.days)
            .bind(&r.end_anchor)
            .bind(r.end_offset.months)
            .bind(r.end_offset.days)
            .bind(r.is_manual)
            .bind(r.ends_membership)
            .bind(&r.end_reason_code)
            .bind(r.counts_as_member)
            .bind(r.can_vote)
            .bind(r.portal_access)
            .bind(r.card_valid)
            .bind(r.renewal_reminders)
            .bind(r.sort).exec()
            .await
            .map_err(conflict)?;
        }
        let today = crate::tenancy::today().await?;
        let changes = membership::recompute(None, today, "modifica della regola").await?;
        let described = describe(&changes).await?;
        if input.preview {
            previewed = Some(described);
            return Err(AppError::Internal("anteprima".into()));
        }
        Ok(described)
    })
    .await;
    let described = match (saved, previewed) {
        (Err(_), Some(described)) => described,
        (saved, _) => saved?,
    };
    Ok(Json(described))
}

// ───────────────────────── Libro soci ─────────────────────────

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Member {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub member_number: i32,
    pub category: String,
    pub membership_type_id: Option<Uuid>,
    pub type_name: Option<String>,
    pub status_code: Option<String>,
    pub status_label: Option<String>,
    pub status_is_manual: bool,
    /// Effetti dello stato.
    pub counts_as_member: bool,
    pub can_vote: bool,
    pub admitted_on: Option<NaiveDate>,
    pub admitted_year: Option<i16>,
    pub admission_ref: Option<String>,
    pub ended_on: Option<NaiveDate>,
    pub end_reason: Option<String>,
    /// Fine dell'ultimo periodo coperto dalla quota.
    pub covered_until: Option<NaiveDate>,
}

pub(crate) const MEMBER_SELECT: &str = "select m.id, m.legal_entity_id, m.person_id, p.first_name, p.last_name, m.member_number,
        m.category, m.membership_type_id,
        coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name, m.status_code,
        coalesce(r.label_i18n ->> $1, r.label_i18n ->> 'it') as status_label, m.status_is_manual,
        coalesce(r.counts_as_member, false) as counts_as_member, coalesce(r.can_vote, false) as can_vote,
        m.admitted_on, m.admitted_year, m.admission_ref, m.ended_on, m.end_reason,
        (select max(ends_on) from membership_period x where x.tenant_id = m.tenant_id and x.membership_id = m.id) as covered_until
     from membership m
     join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
     left join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
     left join lateral (select * from membership_status_rule r
                        where r.tenant_id = m.tenant_id and r.legal_entity_id = m.legal_entity_id and r.code = m.status_code
                          and (r.membership_type_id is null or r.membership_type_id = m.membership_type_id)
                        order by r.membership_type_id is null limit 1) r on true";

#[derive(Deserialize, utoipa::IntoParams)]
pub struct MembersQuery {
    pub legal_entity_id: Option<Uuid>,
    /// Anche i rapporti cessati.
    #[serde(default)]
    pub include_ended: bool,
}

/// Libro soci, per numero. Permesso `person.read`.
#[utoipa::path(get, path = "/memberships", tag = "members", params(MembersQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Member>)))]
pub async fn list(
    current: CurrentAccount,
    Query(q): Query<MembersQuery>,
) -> Result<Json<Vec<Member>>, AppError> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    // SQL: stato dalla regola con una `lateral` (prima quella del tipo) e copertura con una sottoquery
    let rows = crate::sql::query_built(&format!(
        "{MEMBER_SELECT} where ($2::uuid is null or m.legal_entity_id = $2) and ($3 or m.ended_on is null)
         order by m.legal_entity_id, m.member_number"
    ))
    .bind(&current.tenant.default_locale)
    .bind(q.legal_entity_id)
    .bind(q.include_ended).all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AdmitInput {
    pub legal_entity_id: Uuid,
    pub person_id: Uuid,
    pub membership_type_id: Uuid,
    pub category: String,
    pub admitted_on: NaiveDate,
    /// Delibera del consiglio.
    pub admission_ref: Option<String>,
}

/// Ammette un socio con il primo numero libero dell'entità. Permesso `membership.admit`.
#[utoipa::path(post, path = "/memberships", tag = "members", request_body = AdmitInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`membership.invalid`"),
              (status = 409, body = ErrorBody, description = "`membership.already_member`")))]
pub async fn admit(
    current: CurrentAccount,
    Json(a): Json<AdmitInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let admission_ref = a
        .admission_ref
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mode: String = db::table("membership_type")
        .filter(col("id").eq(a.membership_type_id))
        .value("admission_mode")
        .await?
        .ok_or(AppError::MembershipInvalid)?;
    // con la delibera del consiglio l'ammissione si registra solo con il suo riferimento
    if mode == "board_resolution" && admission_ref.is_none() {
        return Err(AppError::ResolutionRequired);
    }
    let id = insert_membership(&NewMembership {
        legal_entity_id: a.legal_entity_id,
        person_id: a.person_id,
        membership_type_id: a.membership_type_id,
        category: &a.category,
        admitted_on: a.admitted_on,
        admission_ref,
        ratified_on: Some(a.admitted_on),
        application_id: None,
    })
    .await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

pub(crate) struct NewMembership<'a> {
    pub legal_entity_id: Uuid,
    pub person_id: Uuid,
    pub membership_type_id: Uuid,
    pub category: &'a str,
    pub admitted_on: NaiveDate,
    pub admission_ref: Option<&'a str>,
    /// Vuoto = ammesso al pagamento, da ratificare.
    pub ratified_on: Option<NaiveDate>,
    pub application_id: Option<Uuid>,
}

/// Scrive un socio nel libro con il primo numero libero dell'entità e ne calcola lo stato.
pub(crate) async fn insert_membership(m: &NewMembership<'_>) -> Result<Uuid, AppError> {
    if m.category.trim().is_empty() {
        return Err(AppError::MembershipInvalid);
    }
    // numeri senza buchi né doppioni anche con due ammissioni contemporanee
    // SQL: lucchetto consultivo del database
    crate::sql::query("select pg_advisory_xact_lock(hashtext($1::text))")
        .bind(m.legal_entity_id)
        .exec()
        .await?;
    // SQL: `insert … select` col numero successivo in una sola istruzione
    let id: Uuid = crate::sql::query(
        "insert into membership (legal_entity_id, person_id, membership_type_id, category, admitted_on, admission_ref,
                                 ratified_on, application_id, member_number)
         select $1, $2, $3, $4, $5, $6, $7, $8, coalesce(max(member_number), 0) + 1 from membership where legal_entity_id = $1
         returning id",
    )
    .bind(m.legal_entity_id)
    .bind(m.person_id)
    .bind(m.membership_type_id)
    .bind(m.category.trim())
    .bind(m.admitted_on)
    .bind(m.admission_ref)
    .bind(m.ratified_on)
    .bind(m.application_id).scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::AlreadyMember,
        _ => conflict(e),
    })?;
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(id), today, "ammissione").await?;
    Ok(id)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Period {
    pub id: Uuid,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    /// `payment`, `manual`, `import`.
    pub source: String,
}

impl From<MembershipPeriod> for Period {
    fn from(p: MembershipPeriod) -> Self {
        Self {
            id: p.id,
            starts_on: to_naive(p.starts_on),
            ends_on: to_naive(p.ends_on),
            source: p.source,
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct HistoryItem {
    pub from_code: Option<String>,
    pub to_code: Option<String>,
    pub changed_at: chrono::DateTime<Utc>,
    /// Assente = calcolo automatico.
    pub by_account_id: Option<Uuid>,
    pub reason: String,
    /// Delibera, se c'è.
    #[serde(rename = "ref")]
    pub decision_ref: Option<String>,
}

impl From<MembershipStatusChange> for HistoryItem {
    fn from(c: MembershipStatusChange) -> Self {
        Self {
            from_code: c.from_code,
            to_code: c.to_code,
            changed_at: to_utc(c.changed_at),
            by_account_id: c.by_account_id,
            reason: c.reason,
            decision_ref: c.decision_ref,
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct MemberDetail {
    pub member: Member,
    pub periods: Vec<Period>,
    pub history: Vec<HistoryItem>,
    /// Può cambiare il numero socio (`structure.manage`).
    pub can_edit_number: bool,
}

/// Un socio con i periodi coperti e lo storico degli stati. Permesso `person.read`.
#[utoipa::path(get, path = "/memberships/{id}", tag = "members", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = MemberDetail), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn detail(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<MemberDetail>, AppError> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    // SQL: come nel libro soci
    let member = crate::sql::query_built(&format!("{MEMBER_SELECT} where m.id = $2"))
        .bind(&current.tenant.default_locale)
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)?;
    let periods = MembershipPeriod::query()
        .filter(MembershipPeriod::membership_id.eq(id))
        .order_by(MembershipPeriod::starts_on.desc())
        .get()
        .await?
        .into_iter()
        .map(Period::from)
        .collect();
    let history = MembershipStatusChange::query()
        .filter(MembershipStatusChange::membership_id.eq(id))
        .order_by(MembershipStatusChange::changed_at.desc())
        .get()
        .await?
        .into_iter()
        .map(HistoryItem::from)
        .collect();
    let can_edit_number = crate::permissions::has(current.id, STRUCTURE_MANAGE).await?;
    Ok(Json(MemberDetail {
        can_edit_number,
        member,
        periods,
        history,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct QuotaInput {
    /// Giorno del pagamento della quota: il periodo coperto si calcola dal tipo di tessera.
    pub paid_on: NaiveDate,
}

/// Registra il pagamento della quota (finché gli incassi non arrivano con F4): crea il periodo
/// coperto e ricalcola lo stato. Permesso `membership.admit`.
#[utoipa::path(post, path = "/memberships/{id}/periods", tag = "members", params(("id" = Uuid, Path)),
    request_body = QuotaInput, security(("session" = [])),
    responses((status = 201, body = Period), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn add_period(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(q): Json<QuotaInput>,
) -> Result<(StatusCode, Json<Period>), AppError> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    // SQL: durata del tipo di tessera da un `interval`
    let (type_id, kind, months, days, fixed_start, rollover): (Uuid, String, i32, i32, Option<String>, Option<String>) =
        crate::sql::query(
            "select t.id, t.period_kind, (extract(year from t.duration) * 12 + extract(month from t.duration))::int,
                    extract(day from t.duration)::int, t.fixed_start, t.rollover_day
             from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
             where m.id = $1 and m.ended_on is null",
        )
        .bind(id).optional()
        .await?
        .ok_or(AppError::NotFound)?;
    let (starts_on, ends_on) = membership::period_for(
        kind == "rolling",
        Duration { months, days },
        fixed_start.as_deref(),
        rollover.as_deref(),
        q.paid_on,
    )
    .ok_or(AppError::MembershipInvalid)?;
    let period = create!(MembershipPeriod {
        membership_id: id,
        membership_type_id: type_id,
        starts_on: from_naive(starts_on),
        ends_on: from_naive(ends_on),
        source: "manual",
    })
    .await?;
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(id), today, "pagamento della quota").await?;
    Ok((StatusCode::CREATED, Json(Period::from(period))))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NumberChange {
    pub member_number: i32,
}

/// Cambia il numero socio (es. per riprendere la numerazione delle tessere di prima). Il numero
/// resta unico nell'entità; vale anche per i soci cessati, che restano nel libro. Il cambio finisce
/// nella cronologia. Permesso `structure.manage`.
#[utoipa::path(put, path = "/memberships/{id}/number", tag = "members", params(("id" = Uuid, Path)),
    request_body = NumberChange, security(("session" = [])),
    responses((status = 204, description = "Cambiato"), (status = 400, body = ErrorBody, description = "`membership.invalid`"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`membership.number_taken`")))]
pub async fn change_number(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(n): Json<NumberChange>,
) -> Result<StatusCode, AppError> {
    if !(1..=9_999_999).contains(&n.member_number) {
        return Err(AppError::MembershipInvalid);
    }
    current.authorize(MembershipPolicy::manage, ()).await?;
    let done = update!(Membership::query().filter(Membership::id.eq(id)) {
        member_number: n.member_number,
    })
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::MemberNumberTaken,
        _ => e.into(),
    })?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct FeeInput {
    /// Giorno del pagamento: il periodo coperto si calcola dal tipo di tessera.
    pub paid_on: NaiveDate,
    /// Importo pagato; 0 = quota gratuita, solo il periodo.
    pub amount_cents: i64,
    /// `cash`, `bank_transfer`, `pos`, `check`, `other`.
    pub method: String,
    /// Chi paga, se non è il socio (il genitore).
    pub payer_person_id: Option<Uuid>,
    #[serde(default = "yes")]
    pub issue_receipt: bool,
    pub note: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FeeSaved {
    /// Il periodo aggiunto; assente se il giorno era già coperto.
    pub period: Option<Period>,
    pub payment_id: Option<Uuid>,
    pub receipt: Option<crate::receipts::Receipt>,
}

/// La quota associativa pagata: il periodo coperto (se non c'è già), l'addebito «Quota associativa»
/// e l'incasso con la ricevuta, che finisce in prima nota. Con importo 0 solo il periodo. Vale anche
/// per una tessera cessata, per i pagamenti fino alla cessazione (lo storico).
/// Permessi `membership.admit` e, con un importo, `payment.record`.
#[utoipa::path(post, path = "/memberships/{id}/fees", tag = "members", params(("id" = Uuid, Path)),
    request_body = FeeInput, security(("session" = [])),
    responses((status = 201, body = FeeSaved),
              (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`), `membership.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn add_fee(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: axum::http::HeaderMap,
    Path(id): Path<Uuid>,
    Json(f): Json<FeeInput>,
) -> Result<(StatusCode, Json<FeeSaved>), AppError> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    let paying = f.amount_cents > 0;
    if f.amount_cents < 0 {
        return Err(invalid("importo"));
    }
    // credito e voucher passano dalla loro funzione
    if paying
        && (!crate::payments::MANUAL_METHODS.contains(&f.method.as_str())
            || ["credit", "voucher"].contains(&f.method.as_str()))
    {
        return Err(invalid("metodo"));
    }
    current.authorize(MembershipPolicy::admit, ()).await?;
    if paying {
        current.require(PAYMENT_RECORD).await?;
    }
    type Found = (
        Uuid,
        Uuid,
        Uuid,
        String,
        i32,
        i32,
        Option<String>,
        Option<String>,
        Option<NaiveDate>,
    );
    // SQL: durata del tipo di tessera da un `interval`
    let (person, entity, type_id, kind, months, days, fixed_start, rollover, ended): Found = crate::sql::query(
        "select m.person_id, m.legal_entity_id, t.id, t.period_kind,
                (extract(year from t.duration) * 12 + extract(month from t.duration))::int,
                extract(day from t.duration)::int, t.fixed_start, t.rollover_day, m.ended_on
         from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
         where m.id = $1",
    )
    .bind(id).optional()
    .await?
    .ok_or(AppError::NotFound)?;
    if ended.is_some_and(|e| f.paid_on > e) {
        return Err(invalid("la tessera è cessata prima di questo pagamento"));
    }
    let (starts_on, ends_on) = membership::period_for(
        kind == "rolling",
        Duration { months, days },
        fixed_start.as_deref(),
        rollover.as_deref(),
        f.paid_on,
    )
    .ok_or(AppError::MembershipInvalid)?;
    // SQL: `insert … where not exists` in una sola istruzione (niente doppioni con due richieste)
    let period: Option<Period> = crate::sql::query(
        "insert into membership_period (membership_id, membership_type_id, starts_on, ends_on, source)
         select $1, $2, $3, $4, $5
         -- l'anno che la quota paga è già coperto (anche da un periodo più lungo): niente doppioni
         where not exists (select 1 from membership_period where membership_id = $1 and starts_on <= $4 and ends_on >= $4)
         returning id, starts_on, ends_on, source",
    )
    .bind(id)
    .bind(type_id)
    .bind(starts_on)
    .bind(ends_on)
    .bind(if paying { "payment" } else { "manual" }).optional()
    .await?;
    let mut saved = FeeSaved {
        period,
        payment_id: None,
        receipt: None,
    };
    if paying {
        let payer = f.payer_person_id.unwrap_or(person);
        // SQL: righe dell'economia (altra area, senza modelli), con l'id uuid del database
        let charge: Uuid = crate::sql::query(
            "insert into charge (legal_entity_id, person_id, source, description, fiscal_year, list_amount_cents,
                                 revenue_nature_code, created_by_account_id)
             values ($1, $2, 'manual', $3, $4, $5, 'membership_fee', $6) returning id",
        )
        .bind(entity)
        .bind(person)
        // dopo il giorno di passaggio la quota copre anche l'anno dopo: è la quota di quello
        .bind(format!("Quota associativa {}", ends_on.year()))
        .bind(f.paid_on.year() as i16)
        .bind(f.amount_cents)
        .bind(current.id)
        .scalar_one()
        .await?;
        // SQL: come sopra
        let installment: Uuid = crate::sql::query(
            "insert into installment (charge_id, seq, due_date, amount_cents) values ($1, 1, $2, $3) returning id",
        )
        .bind(charge)
        .bind(f.paid_on)
        .bind(f.amount_cents).scalar_one()
        .await?;
        // SQL: come sopra
        let payment: Uuid = crate::sql::query(
            "insert into payment (legal_entity_id, payer_person_id, method, amount_cents, status, received_on,
                                  recorded_by_account_id, note)
             values ($1, $2, $3, $4, 'succeeded', $5, $6, $7) returning id",
        )
        .bind(entity)
        .bind(payer)
        .bind(&f.method)
        .bind(f.amount_cents)
        .bind(f.paid_on)
        .bind(current.id)
        .bind(f.note.as_deref().map(str::trim).filter(|n| !n.is_empty())).scalar_one()
        .await
        .map_err(|_| invalid("chi paga"))?;
        db::table("payment_allocation")
            .insert(values! {
                payment_id: payment,
                installment_id: installment,
                amount_cents: f.amount_cents,
            })
            .await?;
        if f.issue_receipt {
            let origin = crate::recovery::origin(&headers, state.secure_cookies);
            saved.receipt = Some(crate::receipts::issue(&current.tenant, payment, &origin).await?);
        }
        saved.payment_id = Some(payment);
    }
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(id), today, "pagamento della quota").await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ManualStatus {
    /// Stato manuale (es. `honorary`, `lapsed`); assente = torna al calcolo automatico.
    pub code: Option<String>,
    pub reason: String,
    /// Delibera, se c'è.
    pub r#ref: Option<String>,
    /// Giorno della cessazione, per gli stati che chiudono il rapporto; assente = oggi.
    pub ended_on: Option<NaiveDate>,
}

/// Fissa a mano lo stato di un socio, o lo riporta al calcolo. Uno stato che chiude il rapporto
/// (recesso, esclusione, decadenza) scrive la cessazione con la sua causale.
/// Permesso `membership.status_set`.
#[utoipa::path(put, path = "/memberships/{id}/status", tag = "members", params(("id" = Uuid, Path)),
    request_body = ManualStatus, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`membership.invalid`: stato manuale sconosciuto o motivo mancante")))]
pub async fn set_status(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(s): Json<ManualStatus>,
) -> Result<StatusCode, AppError> {
    if s.reason.trim().is_empty() {
        return Err(AppError::MembershipInvalid);
    }
    current.authorize(MembershipPolicy::set_status, ()).await?;
    let mut member = Membership::find(id).await?.ok_or(AppError::NotFound)?;
    match &s.code {
        None => {
            update!(member {
                status_is_manual: false,
            })
            .await?;
            let today = crate::tenancy::today().await?;
            membership::recompute(Some(id), today, s.reason.trim()).await?;
        }
        Some(code) => {
            // la regola manuale del tipo di tessera, altrimenti quella generale dell'entità
            let (ends, reason): (bool, Option<String>) = db::table("membership_status_rule")
                .select(["ends_membership", "end_reason_code"])
                .filter(col("legal_entity_id").eq(member.legal_entity_id))
                .filter(col("code").eq(code) & col("is_manual").eq(true))
                .filter(
                    col("membership_type_id").is_null()
                        | col("membership_type_id").eq(member.membership_type_id),
                )
                .order_by(db::raw!("membership_type_id is null"))
                .first()
                .await?
                .ok_or(AppError::MembershipInvalid)?;
            // nessun socio esce dal libro (recesso, esclusione, decadenza) senza la delibera
            if ends && s.r#ref.as_deref().is_none_or(|r| r.trim().is_empty()) {
                return Err(AppError::ResolutionRequired);
            }
            let old = member.status_code.clone();
            let mut change = member
                .update()
                .status_code(code.clone())
                .status_is_manual(true);
            if ends {
                let ended_on = match s.ended_on {
                    Some(day) => day,
                    None => crate::tenancy::today().await?,
                };
                change = change
                    .ended_on(from_naive(ended_on))
                    .end_reason(reason)
                    .end_ref(s.r#ref.clone());
            }
            change.await.map_err(conflict)?;
            create!(MembershipStatusChange {
                membership_id: id,
                from_code: old,
                to_code: code,
                reason: s.reason.trim(),
                decision_ref: s.r#ref.clone(),
            })
            .await?;
        }
    }
    Ok(StatusCode::NO_CONTENT)
}
