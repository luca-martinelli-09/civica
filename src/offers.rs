//! Offerte (analisi B4): corso, squadra, turno, gita, tesseramento, evento. Ognuna ha un tipo,
//! opzioni con le loro scelte (anche con posti propri e dipendenti da un'altra scelta, come il
//! laboratorio di ogni settimana del grest), requisiti con la grammatica delle condizioni e
//! finestre d'iscrizione. Le iscrizioni stanno in `enrollments`.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::conditions;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{OFFER_MANAGE, PERSON_READ};

const NAME: &str =
    "coalesce({c} ->> $1, {c} ->> 'it', (select value from jsonb_each_text({c}) limit 1))";
const STATUSES: [&str; 4] = ["draft", "published", "closed", "archived"];
const SEVERITIES: [&str; 5] = ["info", "warn", "approval", "waitlist", "block"];
/// Stati di un'iscrizione che occupano un posto.
pub(crate) const ALIVE: &str = "('active', 'pending_payment', 'pending_approval', 'pending_signature', 'place_offered', 'trial', 'suspended')";

fn name(column: &str) -> String {
    NAME.replace("{c}", column)
}

fn slug_ok(code: &str) -> bool {
    !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

fn db_error(e: sqlx::Error) -> AppError {
    match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => AppError::CodeTaken,
        sqlx::Error::Database(db) if db.is_check_violation() || db.is_foreign_key_violation() => {
            AppError::OfferInvalid(db.message().to_owned())
        }
        _ => e.into(),
    }
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Offer {
    pub id: Uuid,
    pub code: Option<String>,
    pub name: String,
    pub offer_type_id: Option<Uuid>,
    pub type_name: Option<String>,
    pub section_id: Uuid,
    pub season_id: Option<Uuid>,
    /// Posti; assente = illimitati.
    pub capacity: Option<i32>,
    pub waitlist_enabled: bool,
    /// Lista d'attesa a tempo: ore per confermare il posto liberato; assente = il posto passa subito.
    pub waitlist_offer_hours: Option<i32>,
    pub requires_approval: bool,
    /// Firme dei tutori per un minore: `one`, `one_with_declaration`, `both`; assente = dal tipo.
    pub guardian_signature_rule: Option<String>,
    /// Finestre `[ { from, to, condition } ]`, istanti ISO 8601.
    #[schema(value_type = Vec<Object>)]
    pub enrollment_windows: Value,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
    /// `draft`, `published`, `closed`, `archived`.
    pub status: String,
    /// Iscrizioni che occupano un posto.
    pub taken: i64,
    pub waitlisted: i64,
}

fn offer_select() -> String {
    format!(
        "select o.id, o.code, {} as name, o.offer_type_id, {} as type_name, o.section_id, o.season_id,
                o.capacity, o.waitlist_enabled, o.waitlist_offer_hours, o.requires_approval, o.guardian_signature_rule, o.enrollment_windows, o.starts_on, o.ends_on,
                o.status,
                (select count(*) from enrollment e where e.tenant_id = o.tenant_id and e.offer_id = o.id
                   and e.status in {ALIVE}) as taken,
                (select count(*) from enrollment e where e.tenant_id = o.tenant_id and e.offer_id = o.id
                   and e.status = 'waitlisted') as waitlisted
         from offer o left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id",
        name("o.name_i18n"),
        name("t.name_i18n")
    )
}

/// Offerte dell'ente, non nel cestino. Permesso `person.read`.
#[utoipa::path(get, path = "/offers", tag = "offers", security(("session" = [])),
    responses((status = 200, body = Vec<Offer>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Offer>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{} where o.deleted_at is null order by o.status = 'archived', o.starts_on desc nulls last, name",
        offer_select()
    ))
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct OfferInput {
    pub code: String,
    pub name: String,
    pub offer_type_id: Uuid,
    pub section_id: Uuid,
    pub season_id: Option<Uuid>,
    pub capacity: Option<i32>,
    #[serde(default = "yes")]
    pub waitlist_enabled: bool,
    #[serde(default)]
    pub waitlist_offer_hours: Option<i32>,
    #[serde(default)]
    pub requires_approval: bool,
    pub guardian_signature_rule: Option<String>,
    #[serde(default = "empty")]
    #[schema(value_type = Vec<Object>)]
    pub enrollment_windows: Value,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
    pub status: String,
}

fn yes() -> bool {
    true
}
fn empty() -> Value {
    Value::Array(vec![])
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

/// Una condizione si salva solo se è valida sul catalogo della persona.
async fn check_condition(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    cond: &Value,
) -> Result<(), AppError> {
    let catalog = conditions::catalog(conn, &current.tenant.default_locale).await?;
    conditions::validate(cond, &catalog)
        .map_err(|e| AppError::OfferInvalid(format!("condizione: {} {}", e.path, e.code)))
}

async fn check_offer(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    o: &OfferInput,
) -> Result<String, AppError> {
    let code = o.code.trim().to_lowercase();
    if !slug_ok(&code) {
        return Err(AppError::CodeInvalid);
    }
    if o.name.trim().is_empty() {
        return Err(AppError::NameRequired);
    }
    if !STATUSES.contains(&o.status.as_str()) {
        return Err(AppError::OfferInvalid("stato".into()));
    }
    let windows = o
        .enrollment_windows
        .as_array()
        .ok_or_else(|| AppError::OfferInvalid("finestre".into()))?;
    for w in windows {
        let instant = |k: &str| {
            w.get(k)
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<chrono::DateTime<chrono::Utc>>().ok())
        };
        let (Some(from), Some(to)) = (instant("from"), instant("to")) else {
            return Err(AppError::OfferInvalid("finestra: servono from e to".into()));
        };
        if to <= from {
            return Err(AppError::OfferInvalid("finestra: to prima di from".into()));
        }
        if let Some(cond) = w.get("condition").filter(|c| !c.is_null()) {
            check_condition(conn, current, cond).await?;
        }
    }
    Ok(code)
}

/// Nuova offerta. Permesso `offer.manage`.
#[utoipa::path(post, path = "/offers", tag = "offers", request_body = OfferInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`offer.invalid` (con `detail`), `structure.code_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(o): Json<OfferInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    let code = check_offer(&mut tx, &current, &o).await?;
    let id = sqlx::query_scalar(
        "insert into offer (code, name_i18n, offer_type_id, section_id, season_id, capacity, waitlist_enabled,
                            requires_approval, enrollment_windows, starts_on, ends_on, status, guardian_signature_rule,
                            waitlist_offer_hours)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15) returning id",
    )
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(o.name.trim())
    .bind(o.offer_type_id)
    .bind(o.section_id)
    .bind(o.season_id)
    .bind(o.capacity)
    .bind(o.waitlist_enabled)
    .bind(o.requires_approval)
    .bind(&o.enrollment_windows)
    .bind(o.starts_on)
    .bind(o.ends_on)
    .bind(&o.status)
    .bind(o.guardian_signature_rule.as_deref().filter(|r| !r.is_empty()))
    .bind(o.waitlist_offer_hours)
    .fetch_one(&mut *tx)
    .await
    .map_err(db_error)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

/// Modifica un'offerta. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{id}", tag = "offers", params(("id" = Uuid, Path)), request_body = OfferInput,
    security(("session" = [])),
    responses((status = 204, description = "Salvata"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(o): Json<OfferInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    let code = check_offer(&mut tx, &current, &o).await?;
    let done = sqlx::query(
        "update offer set code = $2, name_i18n = name_i18n || jsonb_build_object($3::text, $4::text),
                offer_type_id = $5, section_id = $6, season_id = $7, capacity = $8, waitlist_enabled = $9,
                requires_approval = $10, enrollment_windows = $11, starts_on = $12, ends_on = $13, status = $14,
                guardian_signature_rule = $15, waitlist_offer_hours = $16
         where id = $1 and deleted_at is null",
    )
    .bind(id)
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(o.name.trim())
    .bind(o.offer_type_id)
    .bind(o.section_id)
    .bind(o.season_id)
    .bind(o.capacity)
    .bind(o.waitlist_enabled)
    .bind(o.requires_approval)
    .bind(&o.enrollment_windows)
    .bind(o.starts_on)
    .bind(o.ends_on)
    .bind(&o.status)
    .bind(o.guardian_signature_rule.as_deref().filter(|r| !r.is_empty()))
    .bind(o.waitlist_offer_hours)
    .execute(&mut *tx)
    .await
    .map_err(db_error)?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ───────────────────────── Opzioni e scelte ─────────────────────────

#[derive(Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Choice {
    /// Assente in ingresso.
    pub id: Option<Uuid>,
    pub code: String,
    pub label: String,
    #[serde(default)]
    pub price_cents: i64,
    pub capacity: Option<i32>,
    /// Codice della scelta da cui dipende, nell'opzione indicata da `per_choice_of`.
    pub parent: Option<String>,
    /// Chi la sceglie la sceglie in almeno tante scelte madri consecutive (settimane di fila),
    /// riconosciuta dall'etichetta.
    #[serde(default)]
    pub min_consecutive: Option<i16>,
    /// Chi la sceglie è nelle lezioni collettive del corso (falso per «Solo individuale»).
    #[serde(default = "yes")]
    pub in_group_lessons: bool,
    /// Iscrizioni che occupano un posto con questa scelta (solo in uscita).
    #[serde(default)]
    pub taken: i64,
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct OfferOption {
    pub id: Option<Uuid>,
    pub code: String,
    pub label: String,
    pub min_choices: i16,
    pub max_choices: i16,
    /// Codice dell'opzione per ogni scelta della quale questa si ripete.
    pub per_choice_of: Option<String>,
    /// La stessa scelta (per etichetta) una volta sola fra le scelte madri.
    #[serde(default)]
    pub no_repeat: bool,
    pub choices: Vec<Choice>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Requirement {
    pub code: String,
    pub name: String,
    pub category: Option<String>,
    /// Condizione sulla persona; con `script` resta `{"all": []}`.
    #[serde(default = "always")]
    #[schema(value_type = Object)]
    pub condition: Value,
    /// Regola scritta (permesso `rule.script`): vera quando è rispettata; vede anche le scelte.
    #[serde(default)]
    pub script: Option<String>,
    /// `info`, `warn`, `approval`, `waitlist`, `block`.
    #[serde(default = "warn")]
    pub severity: String,
    #[serde(default)]
    pub sort: i32,
    /// Viene dal tipo di offerta (solo in uscita).
    #[serde(default)]
    pub from_type: bool,
}

fn warn() -> String {
    "warn".into()
}

fn always() -> Value {
    serde_json::json!({"all": []})
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OfferDetail {
    pub offer: Offer,
    pub options: Vec<OfferOption>,
    /// Requisiti validi: quelli del tipo, sostituiti da quelli dell'offerta con lo stesso codice.
    pub requirements: Vec<Requirement>,
}

/// id, codice, etichetta, minimo, massimo, opzione madre, una volta sola.
type OptionRow = (Uuid, String, String, i16, i16, Option<String>, bool);

pub(crate) async fn options_of(
    conn: &mut PgConnection,
    locale: &str,
    offer: Uuid,
) -> Result<Vec<OfferOption>, AppError> {
    let options: Vec<OptionRow> = sqlx::query_as(&format!(
        "select o.id, o.code, {} as label, o.min_choices, o.max_choices, p.code, o.no_repeat
         from offer_option o left join offer_option p on p.tenant_id = o.tenant_id and p.id = o.per_choice_of_option_id
         where o.offer_id = $2 order by o.sort, o.code",
        name("o.label_i18n")
    ))
    .bind(locale)
    .bind(offer)
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(options.len());
    for (id, code, label, min_choices, max_choices, per_choice_of, no_repeat) in options {
        let choices: Vec<Choice> = sqlx::query_as(&format!(
            "select c.id, c.code, {} as label, c.price_cents, c.capacity, p.code as parent, c.min_consecutive, c.in_group_lessons,
                    (select count(*) from enrollment_option x join enrollment e on e.tenant_id = x.tenant_id and e.id = x.enrollment_id
                     where x.offer_option_choice_id = c.id and x.removed_at is null and e.status in {ALIVE}) as taken
             from offer_option_choice c
             left join offer_option_choice p on p.tenant_id = c.tenant_id and p.id = c.parent_choice_id
             where c.offer_option_id = $2 order by c.sort, c.code",
            name("c.label_i18n")
        ))
        .bind(locale)
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
        out.push(OfferOption {
            id: Some(id),
            code,
            label,
            min_choices,
            max_choices,
            per_choice_of,
            no_repeat,
            choices,
        });
    }
    Ok(out)
}

/// Requisiti validi per un'offerta: quelli del suo tipo e i suoi, che sostituiscono quelli del tipo
/// con lo stesso codice (§1.2).
pub(crate) async fn requirements_of(
    conn: &mut PgConnection,
    locale: &str,
    offer: Uuid,
) -> Result<Vec<Requirement>, AppError> {
    let mut out: Vec<Requirement> = sqlx::query_as(&format!(
        "select distinct on (r.code) r.code, {} as name, r.category, r.condition, r.script, r.severity, r.sort,
                r.offer_id is null as from_type
         from requirement_rule r join offer o on o.tenant_id = r.tenant_id and o.id = $2
         where r.offer_id = o.id or r.offer_type_id = o.offer_type_id
         order by r.code, r.offer_id is null",
        name("r.name_i18n")
    ))
    .bind(locale)
    .bind(offer)
    .fetch_all(&mut *conn)
    .await?;
    out.sort_by_key(|r| r.sort);
    Ok(out)
}

/// Un'offerta con opzioni, scelte (e posti occupati) e requisiti. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{id}", tag = "offers", params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = OfferDetail), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn detail(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<OfferDetail>, AppError> {
    let locale = &current.tenant.default_locale;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let offer = sqlx::query_as(&format!(
        "{} where o.id = $2 and o.deleted_at is null",
        offer_select()
    ))
    .bind(locale)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let options = options_of(&mut tx, locale, id).await?;
    let requirements = requirements_of(&mut tx, locale, id).await?;
    tx.commit().await?;
    Ok(Json(OfferDetail {
        offer,
        options,
        requirements,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct OptionsInput {
    pub options: Vec<OfferOption>,
}

/// Opzioni e scelte dell'offerta, per codice: si aggiungono, si modificano, e quelle che non ci sono
/// più si tolgono se nessuna iscrizione le usa. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{id}/options", tag = "offers", params(("id" = Uuid, Path)),
    request_body = OptionsInput, security(("session" = [])),
    responses((status = 204, description = "Salvate"),
              (status = 400, body = ErrorBody, description = "`offer.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`offer.choice_in_use`")))]
pub async fn set_options(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(input): Json<OptionsInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    save_options(
        &mut tx,
        &current.tenant.default_locale,
        offer,
        &input.options,
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Scrive opzioni e scelte di un'offerta per codice (API e import della configurazione).
pub(crate) async fn save_options(
    conn: &mut PgConnection,
    locale: &str,
    offer: Uuid,
    options: &[OfferOption],
) -> Result<(), AppError> {
    for o in options {
        if !slug_ok(&o.code)
            || o.label.trim().is_empty()
            || o.choices
                .iter()
                .any(|c| !slug_ok(&c.code) || c.label.trim().is_empty())
        {
            return Err(AppError::OfferInvalid(format!(
                "opzione {}: codici ed etichette",
                o.code
            )));
        }
    }
    // opzioni prima, poi i rimandi fra opzioni, poi le scelte con i loro genitori
    let mut ids = std::collections::HashMap::new();
    for (sort, o) in options.iter().enumerate() {
        let id: Uuid = sqlx::query_scalar(
            "insert into offer_option (offer_id, code, label_i18n, min_choices, max_choices, sort, no_repeat)
             values ($1, $2, jsonb_build_object($3::text, $4::text), $5, $6, $7, $8)
             on conflict (tenant_id, offer_id, code) do update set label_i18n = offer_option.label_i18n || excluded.label_i18n,
                 min_choices = excluded.min_choices, max_choices = excluded.max_choices, sort = excluded.sort,
                 no_repeat = excluded.no_repeat,
                 per_choice_of_option_id = null
             returning id",
        )
        .bind(offer)
        .bind(&o.code)
        .bind(locale)
        .bind(o.label.trim())
        .bind(o.min_choices)
        .bind(o.max_choices)
        .bind(sort as i32)
        .bind(o.no_repeat)
        .fetch_one(&mut *conn)
        .await
        .map_err(db_error)?;
        ids.insert(o.code.clone(), id);
    }
    let mut choice_ids = std::collections::HashMap::new();
    for o in options {
        let id = ids[&o.code];
        let parent_option = match &o.per_choice_of {
            Some(p) => Some(*ids.get(p).ok_or_else(|| {
                AppError::OfferInvalid(format!("opzione {}: {p} sconosciuta", o.code))
            })?),
            None => None,
        };
        sqlx::query("update offer_option set per_choice_of_option_id = $2 where id = $1")
            .bind(id)
            .bind(parent_option)
            .execute(&mut *conn)
            .await?;
        for (sort, c) in o.choices.iter().enumerate() {
            let cid: Uuid = sqlx::query_scalar(
                "insert into offer_option_choice (offer_option_id, code, label_i18n, price_cents, capacity, sort, min_consecutive,
                                                  in_group_lessons)
                 values ($1, $2, jsonb_build_object($3::text, $4::text), $5, $6, $7, $8, $9)
                 on conflict (tenant_id, offer_option_id, code) do update set
                     label_i18n = offer_option_choice.label_i18n || excluded.label_i18n,
                     price_cents = excluded.price_cents, capacity = excluded.capacity, sort = excluded.sort,
                     min_consecutive = excluded.min_consecutive, in_group_lessons = excluded.in_group_lessons,
                     parent_choice_id = null
                 returning id",
            )
            .bind(id)
            .bind(&c.code)
            .bind(locale)
            .bind(c.label.trim())
            .bind(c.price_cents)
            .bind(c.capacity)
            .bind(sort as i32)
            .bind(c.min_consecutive.filter(|n| *n >= 2))
            .bind(c.in_group_lessons)
            .fetch_one(&mut *conn)
            .await
            .map_err(db_error)?;
            choice_ids.insert((o.code.clone(), c.code.clone()), cid);
        }
    }
    for o in options {
        for c in &o.choices {
            let Some(parent) = &c.parent else { continue };
            let parent_option = o.per_choice_of.as_ref().ok_or_else(|| {
                AppError::OfferInvalid(format!("scelta {}: serve per_choice_of", c.code))
            })?;
            let parent_id = choice_ids
                .get(&(parent_option.clone(), parent.clone()))
                .ok_or_else(|| {
                    AppError::OfferInvalid(format!("scelta {}: {parent} sconosciuta", c.code))
                })?;
            sqlx::query("update offer_option_choice set parent_choice_id = $2 where id = $1")
                .bind(choice_ids[&(o.code.clone(), c.code.clone())])
                .bind(parent_id)
                .execute(&mut *conn)
                .await?;
        }
    }
    // tolte dal modulo: via, se nessuna iscrizione le usa
    let kept: Vec<Uuid> = choice_ids.values().copied().collect();
    let used: bool = sqlx::query_scalar(
        "select exists (select 1 from enrollment_option x join offer_option_choice c on c.tenant_id = x.tenant_id
                          and c.id = x.offer_option_choice_id
                        join offer_option o on o.tenant_id = c.tenant_id and o.id = c.offer_option_id
                        where o.offer_id = $1 and c.id <> all($2))",
    )
    .bind(offer)
    .bind(&kept)
    .fetch_one(&mut *conn)
    .await?;
    if used {
        return Err(AppError::ChoiceInUse);
    }
    sqlx::query(
        "delete from offer_option_choice c using offer_option o
         where o.tenant_id = c.tenant_id and o.id = c.offer_option_id and o.offer_id = $1 and c.id <> all($2)",
    )
    .bind(offer)
    .bind(&kept)
    .execute(&mut *conn)
    .await?;
    let kept_options: Vec<Uuid> = ids.values().copied().collect();
    sqlx::query("update offer_option set per_choice_of_option_id = null where offer_id = $1 and per_choice_of_option_id <> all($2)")
        .bind(offer)
        .bind(&kept_options)
        .execute(&mut *conn)
        .await?;
    sqlx::query("delete from offer_option where offer_id = $1 and id <> all($2)")
        .bind(offer)
        .bind(&kept_options)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RequirementsInput {
    pub requirements: Vec<Requirement>,
}

pub(crate) async fn save_requirements(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    owner: (&str, Uuid),
    rules: &[Requirement],
) -> Result<(), AppError> {
    for r in rules {
        if !slug_ok(&r.code)
            || r.name.trim().is_empty()
            || !SEVERITIES.contains(&r.severity.as_str())
        {
            return Err(AppError::OfferInvalid(format!("requisito {}", r.code)));
        }
        if let Some(script) = r.script.as_deref().filter(|s| !s.trim().is_empty()) {
            current
                .require(conn, crate::permissions::RULE_SCRIPT)
                .await?;
            let catalog = crate::conditions::catalog(conn, &current.tenant.default_locale).await?;
            crate::enrollment_rules::check(script, &catalog)
                .map_err(|e| AppError::OfferInvalid(format!("{}: {e}", r.name)))?;
        } else {
            check_condition(conn, current, &r.condition).await?;
        }
    }
    let (column, id) = owner;
    sqlx::query(&format!("delete from requirement_rule where {column} = $1"))
        .bind(id)
        .execute(&mut *conn)
        .await?;
    for r in rules {
        sqlx::query(&format!(
            "insert into requirement_rule ({column}, code, name_i18n, category, condition, severity, sort, script)
             values ($1, $2, jsonb_build_object($3::text, $4::text), $5, $6, $7, $8, $9)"
        ))
        .bind(id)
        .bind(&r.code)
        .bind(&current.tenant.default_locale)
        .bind(r.name.trim())
        .bind(r.category.as_deref().filter(|c| !c.is_empty()))
        .bind(&r.condition)
        .bind(&r.severity)
        .bind(r.sort)
        .bind(r.script.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .execute(&mut *conn)
        .await
        .map_err(db_error)?;
    }
    Ok(())
}

/// Requisiti propri dell'offerta (sostituiscono quelli del tipo con lo stesso codice).
/// Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{id}/requirements", tag = "offers", params(("id" = Uuid, Path)),
    request_body = RequirementsInput, security(("session" = [])),
    responses((status = 204, description = "Salvati"), (status = 400, body = ErrorBody, description = "`offer.invalid`")))]
pub async fn set_requirements(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<RequirementsInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    save_requirements(&mut tx, &current, ("offer_id", id), &input.requirements).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Requisiti di un tipo di offerta, validi per tutte le sue offerte. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offer-types/{id}/requirements", tag = "offers", params(("id" = Uuid, Path)),
    request_body = RequirementsInput, security(("session" = [])),
    responses((status = 204, description = "Salvati"), (status = 400, body = ErrorBody, description = "`offer.invalid`")))]
pub async fn set_type_requirements(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<RequirementsInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    save_requirements(
        &mut tx,
        &current,
        ("offer_type_id", id),
        &input.requirements,
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
