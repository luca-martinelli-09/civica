//! Offerte (analisi B4): corso, squadra, turno, gita, tesseramento, evento. Ognuna ha un tipo,
//! opzioni con le loro scelte (anche con posti propri e dipendenti da un'altra scelta, come il
//! laboratorio di ogni settimana del grest), requisiti con la grammatica delle condizioni e
//! finestre d'iscrizione. Le iscrizioni stanno in `enrollments`.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::actions::conditions;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, OfferOptionChoice, OfferPolicy, RequirementRule};
use crate::support::time::from_naive;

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

fn db_error(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_check_violation() || db.is_foreign_key_violation() => {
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
pub async fn list(current: CurrentAccount) -> Result<Json<Vec<Offer>>, AppError> {
    current.authorize(OfferPolicy::view_any, ()).await?;
    // SQL: posti occupati e lista d'attesa da sottoquery, nomi nella lingua dalla join col tipo
    let rows = crate::sql::query_built(&format!(
        "{} where o.deleted_at is null order by o.status = 'archived', o.starts_on desc nulls last, name",
        offer_select()
    ))
    .bind(&current.tenant.default_locale).all()
    .await?;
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
async fn check_condition(current: &CurrentAccount, cond: &Value) -> Result<(), AppError> {
    let catalog = conditions::catalog(&current.tenant.default_locale).await?;
    conditions::validate(cond, &catalog)
        .map_err(|e| AppError::OfferInvalid(format!("condizione: {} {}", e.path, e.code)))
}

async fn check_offer(current: &CurrentAccount, o: &OfferInput) -> Result<String, AppError> {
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
            check_condition(current, cond).await?;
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
    current: CurrentAccount,
    Json(o): Json<OfferInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    current.authorize(OfferPolicy::manage, ()).await?;
    let code = check_offer(&current, &o).await?;
    let name_i18n = serde_json::json!({ current.tenant.default_locale.as_str(): o.name.trim() });
    let offer = create!(models::Offer {
        code,
        name_i18n,
        offer_type_id: o.offer_type_id,
        section_id: o.section_id,
        season_id: o.season_id,
        capacity: o.capacity,
        waitlist_enabled: o.waitlist_enabled,
        requires_approval: o.requires_approval,
        enrollment_windows: &o.enrollment_windows,
        starts_on: o.starts_on.map(from_naive),
        ends_on: o.ends_on.map(from_naive),
        status: &o.status,
        guardian_signature_rule: o
            .guardian_signature_rule
            .as_deref()
            .filter(|r| !r.is_empty()),
        waitlist_offer_hours: o.waitlist_offer_hours,
    })
    .await
    .map_err(db_error)?;
    Ok((StatusCode::CREATED, Json(Saved { id: offer.id })))
}

/// Modifica un'offerta. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}", tag = "offers", params(("offer" = Uuid, Path)), request_body = OfferInput,
    security(("session" = [])),
    responses((status = 204, description = "Salvata"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(o): Json<OfferInput>,
) -> Result<StatusCode, AppError> {
    current.authorize(OfferPolicy::manage, ()).await?;
    let code = check_offer(&current, &o).await?;
    let (locale, name) = (&current.tenant.default_locale, o.name.trim());
    // il nome nella lingua si fonde con le altre lingue nella stessa istruzione
    let done = models::Offer::query()
        .filter(models::Offer::id.eq(id) & models::Offer::is_kept())
        .update_values(values! {
            code: code,
            name_i18n: db::raw!("name_i18n || jsonb_build_object({locale}::text, {name}::text)"),
            offer_type_id: o.offer_type_id,
            section_id: o.section_id,
            season_id: o.season_id,
            capacity: o.capacity,
            waitlist_enabled: o.waitlist_enabled,
            requires_approval: o.requires_approval,
            enrollment_windows: &o.enrollment_windows,
            starts_on: o.starts_on.map(from_naive),
            ends_on: o.ends_on.map(from_naive),
            status: &o.status,
            guardian_signature_rule: o.guardian_signature_rule.as_deref().filter(|r| !r.is_empty()),
            waitlist_offer_hours: o.waitlist_offer_hours,
        })
        .await
        .map_err(db_error)?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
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

pub(crate) async fn options_of(locale: &str, offer: Uuid) -> Result<Vec<OfferOption>, AppError> {
    // SQL: codice dell'opzione madre da una join della tabella con sé stessa, nome nella lingua
    let options: Vec<OptionRow> = crate::sql::query_built(&format!(
        "select o.id, o.code, {} as label, o.min_choices, o.max_choices, p.code, o.no_repeat
         from offer_option o left join offer_option p on p.tenant_id = o.tenant_id and p.id = o.per_choice_of_option_id
         where o.offer_id = $2 order by o.sort, o.code",
        name("o.label_i18n")
    ))
    .bind(locale)
    .bind(offer).all()
    .await?;
    let mut out = Vec::with_capacity(options.len());
    for (id, code, label, min_choices, max_choices, per_choice_of, no_repeat) in options {
        // SQL: come sopra, e posti occupati da una sottoquery con le iscrizioni vive
        let choices: Vec<Choice> = crate::sql::query_built(&format!(
            "select c.id, c.code, {} as label, c.price_cents, c.capacity, p.code as parent, c.min_consecutive, c.in_group_lessons,
                    (select count(*) from enrollment_option x join enrollment e on e.tenant_id = x.tenant_id and e.id = x.enrollment_id
                     where x.offer_option_choice_id = c.id and x.removed_at is null and e.status in {ALIVE}) as taken
             from offer_option_choice c
             left join offer_option_choice p on p.tenant_id = c.tenant_id and p.id = c.parent_choice_id
             where c.offer_option_id = $2 order by c.sort, c.code",
            name("c.label_i18n")
        ))
        .bind(locale)
        .bind(id).all()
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
    locale: &str,
    offer: Uuid,
) -> Result<Vec<Requirement>, AppError> {
    // SQL: `distinct on` per il requisito dell'offerta al posto di quello del tipo
    let mut out: Vec<Requirement> = crate::sql::query_built(&format!(
        "select distinct on (r.code) r.code, {} as name, r.category, r.condition, r.script, r.severity, r.sort,
                r.offer_id is null as from_type
         from requirement_rule r join offer o on o.tenant_id = r.tenant_id and o.id = $2
         where r.offer_id = o.id or r.offer_type_id = o.offer_type_id
         order by r.code, r.offer_id is null",
        name("r.name_i18n")
    ))
    .bind(locale)
    .bind(offer).all()
    .await?;
    out.sort_by_key(|r| r.sort);
    Ok(out)
}

/// Un'offerta con opzioni, scelte (e posti occupati) e requisiti. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}", tag = "offers", params(("offer" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = OfferDetail), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn detail(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<OfferDetail>, AppError> {
    let locale = &current.tenant.default_locale;
    current.authorize(OfferPolicy::view_any, ()).await?;
    // SQL: come nell'elenco
    let offer = crate::sql::query_built(&format!(
        "{} where o.id = $2 and o.deleted_at is null",
        offer_select()
    ))
    .bind(locale)
    .bind(id)
    .optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let options = options_of(locale, id).await?;
    let requirements = requirements_of(locale, id).await?;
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
#[utoipa::path(put, path = "/offers/{offer}/options", tag = "offers", params(("offer" = Uuid, Path)),
    request_body = OptionsInput, security(("session" = [])),
    responses((status = 204, description = "Salvate"),
              (status = 400, body = ErrorBody, description = "`offer.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`offer.choice_in_use`")))]
pub async fn set_options(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(input): Json<OptionsInput>,
) -> Result<StatusCode, AppError> {
    current.authorize(OfferPolicy::manage, ()).await?;
    save_options(&current.tenant.default_locale, offer, &input.options).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Scrive opzioni e scelte di un'offerta per codice (API e import della configurazione).
pub(crate) async fn save_options(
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
        // SQL: upsert che fonde l'etichetta nel jsonb delle lingue e restituisce l'id
        let id: Uuid = crate::sql::query(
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
        .bind(o.no_repeat).scalar_one()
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
        update!(models::OfferOption::query().filter(models::OfferOption::id.eq(id)) {
            per_choice_of_option_id: parent_option,
        })
        .await?;
        for (sort, c) in o.choices.iter().enumerate() {
            // SQL: come sopra
            let cid: Uuid = crate::sql::query(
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
            .bind(c.in_group_lessons).scalar_one()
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
            let choice = choice_ids[&(o.code.clone(), c.code.clone())];
            update!(OfferOptionChoice::query().filter(OfferOptionChoice::id.eq(choice)) {
                parent_choice_id: *parent_id,
            })
            .await?;
        }
    }
    // tolte dal modulo: via, se nessuna iscrizione le usa
    let kept: Vec<Uuid> = choice_ids.values().copied().collect();
    let options_of_offer = || {
        models::OfferOption::query()
            .filter(models::OfferOption::offer_id.eq(offer))
            .select_column(models::OfferOption::id)
    };
    let dropped = OfferOptionChoice::query()
        .filter(OfferOptionChoice::offer_option_id.is_in(options_of_offer()))
        .filter(OfferOptionChoice::id.is_not_in(&kept));
    let used = db::table("enrollment_option")
        .filter(
            col("offer_option_choice_id")
                .is_in(dropped.clone().select_column(OfferOptionChoice::id)),
        )
        .exists()
        .await?;
    if used {
        return Err(AppError::ChoiceInUse);
    }
    dropped.delete().await?;
    let kept_options: Vec<Uuid> = ids.values().copied().collect();
    let options = models::OfferOption::query().filter(models::OfferOption::offer_id.eq(offer));
    update!(options.clone().filter(models::OfferOption::per_choice_of_option_id.is_not_in(&kept_options)) {
        per_choice_of_option_id: None::<Uuid>,
    })
    .await?;
    options
        .filter(models::OfferOption::id.is_not_in(&kept_options))
        .delete()
        .await?;
    Ok(())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RequirementsInput {
    pub requirements: Vec<Requirement>,
}

pub(crate) async fn save_requirements(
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
            current.require(crate::permissions::RULE_SCRIPT).await?;
            let catalog =
                crate::actions::conditions::catalog(&current.tenant.default_locale).await?;
            crate::enrollment_rules::check(script, &catalog)
                .map_err(|e| AppError::OfferInvalid(format!("{}: {e}", r.name)))?;
        } else {
            check_condition(current, &r.condition).await?;
        }
    }
    let (column, id) = owner;
    let of_offer = column == "offer_id";
    let owned = if of_offer {
        RequirementRule::offer_id.eq(id)
    } else {
        RequirementRule::offer_type_id.eq(id)
    };
    RequirementRule::query().filter(owned).delete().await?;
    for r in rules {
        let rule = RequirementRule::create()
            .code(&r.code)
            .name_i18n(serde_json::json!({ current.tenant.default_locale.as_str(): r.name.trim() }))
            .category(r.category.as_deref().filter(|c| !c.is_empty()))
            .condition(&r.condition)
            .severity(&r.severity)
            .sort(r.sort)
            .script(r.script.as_deref().map(str::trim).filter(|s| !s.is_empty()));
        let rule = if of_offer {
            rule.offer_id(id)
        } else {
            rule.offer_type_id(id)
        };
        rule.await.map_err(db_error)?;
    }
    Ok(())
}

/// Requisiti propri dell'offerta (sostituiscono quelli del tipo con lo stesso codice).
/// Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}/requirements", tag = "offers", params(("offer" = Uuid, Path)),
    request_body = RequirementsInput, security(("session" = [])),
    responses((status = 204, description = "Salvati"), (status = 400, body = ErrorBody, description = "`offer.invalid`")))]
pub async fn set_requirements(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<RequirementsInput>,
) -> Result<StatusCode, AppError> {
    current.authorize(OfferPolicy::manage, ()).await?;
    save_requirements(&current, ("offer_id", id), &input.requirements).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Requisiti di un tipo di offerta, validi per tutte le sue offerte. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offer-types/{offer_type}/requirements", tag = "offers", params(("offer_type" = Uuid, Path)),
    request_body = RequirementsInput, security(("session" = [])),
    responses((status = 204, description = "Salvati"), (status = 400, body = ErrorBody, description = "`offer.invalid`")))]
pub async fn set_type_requirements(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<RequirementsInput>,
) -> Result<StatusCode, AppError> {
    current.authorize(OfferPolicy::manage, ()).await?;
    save_requirements(&current, ("offer_type_id", id), &input.requirements).await?;
    Ok(StatusCode::NO_CONTENT)
}
