//! Opzioni, scelte e requisiti delle offerte (usati da iscrizioni, portale, regole e import della
//! configurazione), e gli stati di un'iscrizione che occupano un posto.

use crate::sql::Fetch as _;
use laravel::db::{self, col};
use laravel::model::update;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::conditions;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::{self, OfferOptionChoice, RequirementRule};

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct Teacher {
    pub person_id: Uuid,
    pub name: String,
}

const NAME: &str =
    "coalesce({c} ->> $1, {c} ->> 'it', (select value from jsonb_each_text({c}) limit 1))";

const SEVERITIES: [&str; 5] = ["info", "warn", "approval", "waitlist", "block"];
/// Stati di un'iscrizione che occupano un posto.
pub(crate) const ALIVE: &str = "('active', 'pending_payment', 'pending_approval', 'pending_signature', 'place_offered', 'trial', 'suspended')";

pub(crate) fn name(column: &str) -> String {
    NAME.replace("{c}", column)
}

pub(crate) fn slug_ok(code: &str) -> bool {
    !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

pub(crate) fn db_error(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_check_violation() || db.is_foreign_key_violation() => {
            AppError::OfferInvalid(db.message().to_owned())
        }
        _ => e.into(),
    }
}

/// Una condizione si salva solo se è valida sul catalogo della persona.
pub(crate) async fn check_condition(
    current: &CurrentAccount,
    cond: &Value,
) -> Result<(), AppError> {
    let catalog = conditions::catalog(&current.tenant.default_locale).await?;
    conditions::validate(cond, &catalog)
        .map_err(|e| AppError::OfferInvalid(format!("condizione: {} {}", e.path, e.code)))
}

// ───────────────────────── Opzioni e scelte ─────────────────────────

#[laravel::input]
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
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
    #[serde(default = "crate::support::yes")]
    pub in_group_lessons: bool,
    /// Iscrizioni che occupano un posto con questa scelta (solo in uscita).
    #[serde(default)]
    pub taken: i64,
}

#[laravel::input]
#[derive(Serialize, utoipa::ToSchema)]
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

#[laravel::input]
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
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

/// offerta, id, codice, etichetta, minimo, massimo, opzione madre, una volta sola.
type OptionRow = (Uuid, Uuid, String, String, i16, i16, Option<String>, bool);

/// Una scelta con l'opzione a cui appartiene, per raggrupparle.
#[derive(sqlx::FromRow)]
struct ChoiceRow {
    offer_option_id: Uuid,
    #[sqlx(flatten)]
    choice: Choice,
}

pub(crate) async fn options_of(locale: &str, offer: Uuid) -> Result<Vec<OfferOption>, AppError> {
    Ok(options_of_many(locale, &[offer])
        .await?
        .remove(&offer)
        .unwrap_or_default())
}

/// Opzioni e scelte di più offerte in due query, raggruppate per offerta.
pub(crate) async fn options_of_many(
    locale: &str,
    offers: &[Uuid],
) -> Result<std::collections::HashMap<Uuid, Vec<OfferOption>>, AppError> {
    // SQL: codice dell'opzione madre da una join della tabella con sé stessa, nome nella lingua
    let options: Vec<OptionRow> = crate::sql::query_built(&format!(
        "select o.offer_id, o.id, o.code, {} as label, o.min_choices, o.max_choices, p.code, o.no_repeat
         from offer_option o left join offer_option p on p.tenant_id = o.tenant_id and p.id = o.per_choice_of_option_id
         where o.offer_id = any($2) order by o.sort, o.code",
        name("o.label_i18n")
    ))
    .bind(locale)
    .bind(offers)
    .all()
    .await?;
    let ids: Vec<Uuid> = options.iter().map(|o| o.1).collect();
    // SQL: come sopra, e posti occupati contati una volta per tutte le scelte con le iscrizioni vive
    let mut choices: Vec<ChoiceRow> = crate::sql::query_built(&format!(
        "select c.offer_option_id, c.id, c.code, {} as label, c.price_cents, c.capacity, p.code as parent,
                c.min_consecutive, c.in_group_lessons, coalesce(t.taken, 0) as taken
         from offer_option_choice c
         left join offer_option_choice p on p.tenant_id = c.tenant_id and p.id = c.parent_choice_id
         left join (select x.offer_option_choice_id, count(*) as taken
                    from enrollment_option x
                    join offer_option_choice y on y.tenant_id = x.tenant_id and y.id = x.offer_option_choice_id
                    join enrollment e on e.tenant_id = x.tenant_id and e.id = x.enrollment_id
                    where y.offer_option_id = any($2) and x.removed_at is null and e.status in {ALIVE}
                    group by 1) t on t.offer_option_choice_id = c.id
         where c.offer_option_id = any($2) order by c.sort, c.code",
        name("c.label_i18n")
    ))
    .bind(locale)
    .bind(&ids)
    .all()
    .await?;
    let mut out: std::collections::HashMap<Uuid, Vec<OfferOption>> = Default::default();
    for (offer, id, code, label, min_choices, max_choices, per_choice_of, no_repeat) in options {
        let (mine, rest) = choices.into_iter().partition(|c| c.offer_option_id == id);
        choices = rest;
        out.entry(offer).or_default().push(OfferOption {
            id: Some(id),
            code,
            label,
            min_choices,
            max_choices,
            per_choice_of,
            no_repeat,
            choices: mine.into_iter().map(|c: ChoiceRow| c.choice).collect(),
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

/// Scrive opzioni e scelte di un'offerta per codice (API e import della configurazione).
pub(crate) async fn save_options(
    locale: &str,
    offer: Uuid,
    options: &[OfferOption],
) -> Result<(), AppError> {
    // il minimo da pagare (`portal::least_of`) scende un livello per ogni opzione in catena
    if options.len() > 100 || options.iter().any(|o| o.choices.len() > 500) {
        return Err(AppError::OfferInvalid(
            "al massimo 100 opzioni di 500 scelte".into(),
        ));
    }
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
            crate::actions::enrollment_rules::check(script, &catalog)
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
