//! Iscrizioni (analisi M4): la stessa logica per lo sportello e per il portale. L'offerta si
//! blocca per tutta l'iscrizione, così gli ultimi posti non si vendono due volte; chi non trova
//! posto (nell'offerta o in una sua scelta) va in lista d'attesa e ne esce da solo quando un posto
//! si libera.

use crate::sql::Fetch as _;
use std::collections::{HashMap, HashSet};

use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};

use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::conditions::{self, Facts};
use crate::actions::offers::{ALIVE, Choice, OfferOption, options_of, requirements_of};
use crate::actions::signatures;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{self, EnrollmentPolicy, GuardianSignature, Offer, Person};
use crate::support::time::from_naive;
use crate::waitlist;

#[derive(Deserialize, utoipa::ToSchema)]
pub struct EnrollInput {
    pub person_id: Uuid,
    /// Scelte delle opzioni dell'offerta.
    #[serde(default)]
    pub choices: Vec<Uuid>,
    pub participant_category: Option<String>,
    /// `desk` (predefinito) o `online`: online valgono anche le finestre d'iscrizione.
    #[serde(default = "desk")]
    pub channel: String,
    /// Firme dei tutori presenti allo sportello (per i minori, se l'offerta le chiede).
    #[serde(default)]
    pub signatures: Vec<SignatureInput>,
    /// Iscrizione principale, se l'offerta è un add-on.
    #[serde(default)]
    pub parent_enrollment_id: Option<Uuid>,
    /// Iscrizione da cui si arriva con un trasferimento: gli addebiti passano da lei.
    #[serde(skip)]
    pub transferred_from: Option<Uuid>,
    /// Codice promo: lo leggono le regole di prezzo (`enrollment.promo_code`).
    #[serde(default)]
    pub promo_code: Option<String>,
}

/// Firma di un tutore raccolta insieme all'iscrizione o dopo.
#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct SignatureInput {
    pub guardian_id: Uuid,
    /// Il tutore che firma dichiara che l'altro è d'accordo.
    #[serde(default)]
    pub declaration: bool,
}

fn desk() -> String {
    "desk".into()
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct EnrollOutcome {
    pub id: Uuid,
    /// `active`, `pending_approval` o `waitlisted`.
    pub status: String,
    /// Requisiti non soddisfatti che non bloccano (avvisi).
    pub warnings: Vec<String>,
    /// Totale dovuto: voci obbligatorie dell'offerta più i supplementi delle scelte.
    pub amount_cents: i64,
}

struct OfferRow {
    capacity: Option<i32>,
    waitlist_enabled: bool,
    status: String,
    windows: Value,
}

/// La regola scritta è rispettata; una che non si calcola non lo è, e resta nel log.
fn script_holds(
    r: &crate::actions::offers::Requirement,
    facts: &Facts,
    picked: &[crate::enrollment_rules::Picked],
) -> bool {
    let script = r.script.as_deref().unwrap_or_default();
    crate::enrollment_rules::passes(script, facts, picked).unwrap_or_else(|e| {
        tracing::warn!(rule = %r.code, error = %e, "regola d'iscrizione non calcolabile");
        false
    })
}

/// Le scelte rispettano opzioni e dipendenze: quante per opzione, una per ogni scelta dell'opzione
/// da cui dipendono (un laboratorio per settimana), niente doppioni.
pub(crate) fn check_choices(options: &[OfferOption], chosen: &[Uuid]) -> Result<(), String> {
    let unique: HashSet<&Uuid> = chosen.iter().collect();
    if unique.len() != chosen.len() {
        return Err("scelta ripetuta".into());
    }
    let known: HashSet<Uuid> = options
        .iter()
        .flat_map(|o| o.choices.iter().filter_map(|c| c.id))
        .collect();
    if let Some(bad) = chosen.iter().find(|c| !known.contains(c)) {
        return Err(format!("scelta {bad} non di questa offerta"));
    }
    fn picked<'a>(o: &'a OfferOption, unique: &HashSet<&Uuid>) -> Vec<&'a Choice> {
        o.choices
            .iter()
            .filter(|c| c.id.is_some_and(|id| unique.contains(&id)))
            .collect()
    }
    for o in options {
        let mine = picked(o, &unique);
        let range = i64::from(o.min_choices)..=i64::from(o.max_choices);
        match &o.per_choice_of {
            None => {
                if !range.contains(&(mine.len() as i64)) {
                    return Err(format!(
                        "{}: da {} a {} scelte",
                        o.label, o.min_choices, o.max_choices
                    ));
                }
            }
            Some(parent) => {
                let parent_option = options
                    .iter()
                    .find(|p| &p.code == parent)
                    .ok_or("opzione madre")?;
                let parents: Vec<&str> = picked(parent_option, &unique)
                    .iter()
                    .map(|c| c.code.as_str())
                    .collect();
                if let Some(orphan) = mine
                    .iter()
                    .find(|c| !c.parent.as_deref().is_some_and(|p| parents.contains(&p)))
                {
                    return Err(format!(
                        "{}: {} senza la scelta da cui dipende",
                        o.label, orphan.label
                    ));
                }
                for p in &parents {
                    let n = mine
                        .iter()
                        .filter(|c| c.parent.as_deref() == Some(p))
                        .count() as i64;
                    if !range.contains(&n) {
                        return Err(format!(
                            "{}: da {} a {} scelte per {p}",
                            o.label, o.min_choices, o.max_choices
                        ));
                    }
                }
                repeats(o, parent_option, &mine)?;
            }
        }
    }
    Ok(())
}

/// Regole comuni fra le scelte madri, con la scelta riconosciuta dall'etichetta: una volta sola
/// (`no_repeat`) e almeno `min_consecutive` scelte madri di fila, nell'ordine dell'opzione madre.
/// Una scelta di più settimane «una volta sola» è un solo tratto di settimane di fila.
fn repeats(o: &OfferOption, parent: &OfferOption, mine: &[&Choice]) -> Result<(), String> {
    let key = |c: &Choice| c.label.trim().to_lowercase();
    let position = |code: &str| parent.choices.iter().position(|p| p.code == code);
    let mut seen = HashSet::new();
    for c in mine.iter().filter(|c| c.min_consecutive.is_none()) {
        if o.no_repeat && !seen.insert(key(c)) {
            return Err(format!("{}: {} una volta sola", o.label, c.label));
        }
    }
    for c in mine {
        let Some(min) = c.min_consecutive.filter(|n| *n >= 2) else {
            continue;
        };
        let mut at: Vec<usize> = mine
            .iter()
            .filter(|x| key(x) == key(c))
            .filter_map(|x| x.parent.as_deref().and_then(position))
            .collect();
        at.sort_unstable();
        at.dedup();
        // ogni tratto di scelte madri di fila deve essere lungo almeno `min`
        let mut run = 1;
        let mut runs = 0;
        for (i, p) in at.iter().enumerate() {
            let continues = at.get(i + 1).is_some_and(|next| *next == p + 1);
            if continues {
                run += 1;
            } else {
                runs += 1;
                if o.no_repeat && runs > 1 {
                    return Err(format!("{}: {} una volta sola", o.label, c.label));
                }
                if run < usize::from(min.unsigned_abs()) {
                    return Err(format!(
                        "{}: almeno {min} di fila ({})",
                        c.label, parent.label
                    ));
                }
                run = 1;
            }
        }
    }
    Ok(())
}

/// C'è posto nell'offerta e in ognuna di queste scelte?
pub(crate) async fn fits(
    offer: Uuid,
    capacity: Option<i32>,
    choices: &[Uuid],
) -> Result<bool, AppError> {
    if let Some(cap) = capacity {
        let taken = models::Enrollment::query()
            .filter(models::Enrollment::offer_id.eq(offer) & models::Enrollment::takes_place())
            .count()
            .await?;
        if taken >= u64::try_from(cap).unwrap_or(0) {
            return Ok(false);
        }
    }
    // SQL: i posti di ogni scelta confrontati con un conteggio correlato delle iscrizioni vive
    let full: bool = crate::sql::query_built(&format!(
        "select exists (select 1 from offer_option_choice c where c.id = any($1) and c.capacity is not null
                          and c.capacity <= (select count(*) from enrollment_option x
                                             join enrollment e on e.tenant_id = x.tenant_id and e.id = x.enrollment_id
                                             where x.offer_option_choice_id = c.id and x.removed_at is null
                                               and e.status in {ALIVE}))"
    ))
    .bind(choices).scalar_one()
    .await?;
    Ok(!full)
}

/// Iscrive una persona: la logica unica di sportello e portale. Chi chiama tiene la transazione.
pub async fn enroll(
    current: &CurrentAccount,
    offer: Uuid,
    input: &EnrollInput,
) -> Result<EnrollOutcome, AppError> {
    let locale = &current.tenant.default_locale;
    // il lucchetto sull'offerta mette in fila le iscrizioni: gli ultimi posti vanno a uno solo
    let o = Offer::query()
        .filter(Offer::id.eq(offer) & Offer::is_kept())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    // un'offerta di una stagione chiusa vale come chiusa: lo storico resta, iscrizioni nuove no
    let season_closed = match o.season_id {
        Some(season) => {
            db::table("season")
                .filter(col("id").eq(season) & col("status").eq("closed"))
                .exists()
                .await?
        }
        None => false,
    };
    let o = OfferRow {
        capacity: o.capacity,
        waitlist_enabled: o.waitlist_enabled,
        status: if season_closed {
            "closed".into()
        } else {
            o.status
        },
        windows: o.enrollment_windows,
    };
    let online = input.channel == "online";
    if !matches!(input.channel.as_str(), "desk" | "online") {
        return Err(AppError::OfferInvalid("canale".into()));
    }
    if o.status == "closed" || o.status == "archived" || (online && o.status != "published") {
        return Err(AppError::OfferClosed);
    }
    let today = crate::tenancy::today().await?;
    let facts: Facts = conditions::person_facts(input.person_id, today).await?;
    if online {
        let now = Utc::now();
        let open = o.windows.as_array().is_some_and(|ws| {
            ws.is_empty()
                || ws.iter().any(|w| {
                    let at = |k: &str| {
                        w.get(k)
                            .and_then(Value::as_str)
                            .and_then(|s| s.parse::<DateTime<Utc>>().ok())
                    };
                    at("from").is_some_and(|f| f <= now)
                        && at("to").is_some_and(|t| now <= t)
                        && w.get("condition")
                            .is_none_or(|c| c.is_null() || conditions::evaluate(c, &facts))
                })
        });
        if !open {
            return Err(AppError::EnrollmentWindowClosed);
        }
    }

    // requisiti: un blocco ferma; lista d'attesa e approvazione decidono lo stato; il resto avvisa
    let category = input
        .participant_category
        .as_deref()
        .filter(|c| !c.is_empty());
    let mut warnings = vec![];
    let mut to_waitlist = false;
    let requirements = requirements_of(locale, offer).await?;
    // le regole scritte vedono anche le scelte: si valutano dopo averle controllate
    let (scripted, plain): (Vec<_>, Vec<_>) = requirements
        .into_iter()
        .filter(|r| r.category.as_deref().is_none_or(|c| Some(c) == category))
        .partition(|r| r.script.is_some());
    for r in plain {
        if conditions::evaluate(&r.condition, &facts) {
            continue;
        }
        match r.severity.as_str() {
            "block" => return Err(AppError::RequirementFailed(r.name)),
            "waitlist" => to_waitlist = true,
            // l'approvazione la decide `settle`, anche al ripescaggio e dopo le firme
            "approval" => {}
            _ => warnings.push(r.name),
        }
    }

    crate::addons::check_parent(offer, input.person_id, input.parent_enrollment_id).await?;
    let promo = input
        .promo_code
        .as_deref()
        .map(|c| c.trim().to_uppercase())
        .filter(|c| !c.is_empty());
    if promo.as_deref().is_some_and(|c| {
        c.len() > 40
            || !c
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    }) {
        return Err(AppError::ChoicesInvalid("codice promo".into()));
    }
    let options = options_of(locale, offer).await?;
    check_choices(&options, &input.choices).map_err(AppError::ChoicesInvalid)?;
    let picked = crate::enrollment_rules::picked(&options, &input.choices);
    for r in scripted {
        if script_holds(&r, &facts, &picked) {
            continue;
        }
        match r.severity.as_str() {
            "block" => return Err(AppError::RequirementFailed(r.name)),
            "waitlist" => to_waitlist = true,
            "approval" => {}
            _ => warnings.push(r.name),
        }
    }
    if !to_waitlist && !fits(offer, o.capacity, &input.choices).await? {
        if !o.waitlist_enabled {
            return Err(AppError::OfferFull);
        }
        to_waitlist = true;
    }
    // chi ha il posto passa da `settle`: firme dei tutori, poi approvazione
    let status = if to_waitlist {
        "waitlisted"
    } else {
        "pending_approval"
    };
    let id = create!(models::Enrollment {
        offer_id: offer,
        person_id: input.person_id,
        status,
        channel: &input.channel,
        enrolled_by_account_id: current.id,
        participant_category: category,
        waitlisted_at: to_waitlist.then(|| laravel::now().timestamp()),
        parent_enrollment_id: input.parent_enrollment_id,
        transferred_from_enrollment_id: input.transferred_from,
        promo_code: promo.as_deref(),
    })
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::AlreadyEnrolled,
        _ => e.into(),
    })?
    .id;
    for choice in &input.choices {
        db::table("enrollment_option")
            .insert(values! {
                enrollment_id: id,
                offer_option_choice_id: *choice,
            })
            .await?;
    }
    for sig in &input.signatures {
        signatures::record("enrollment", id, input.person_id, sig, &input.channel).await?;
    }
    let status = if to_waitlist {
        status.to_owned()
    } else {
        settle(current, id).await?
    };
    let prices: HashMap<Uuid, i64> = options
        .iter()
        .flat_map(|o| {
            o.choices
                .iter()
                .filter_map(|c| c.id.map(|id| (id, c.price_cents)))
        })
        .collect();
    let base = crate::transfers::list_total(offer, category).await?;
    // con gli addebiti già nati vale il loro totale, sconti e maggiorazioni compresi
    // SQL: somma degli addebiti con le loro rettifiche da una sottoquery correlata
    let charged: Option<i64> = crate::sql::query(
        "select sum(c.list_amount_cents + coalesce((select sum(a.amount_cents) from charge_adjustment a
                                                     where a.charge_id = c.id), 0))::bigint
         from charge c where c.enrollment_id = $1",
    )
    .bind(id).scalar_one()
    .await?;
    let listed = base
        + input
            .choices
            .iter()
            .map(|c| prices.get(c).copied().unwrap_or(0))
            .sum::<i64>();
    let amount_cents = charged.unwrap_or(listed);
    Ok(EnrollOutcome {
        id,
        status,
        warnings,
        amount_cents,
    })
}

/// Tutori che possono firmare per un minore oggi: tutela in corso con `can_sign`.
/// Stato di un'iscrizione che ha il posto: per un minore, se l'offerta chiede firme e non sono
/// complete, "manca una firma" (e i tutori che non hanno firmato ricevono un promemoria); poi
/// l'approvazione, se l'offerta o un requisito la chiedono; altrimenti iscritto.
pub(crate) async fn settle(current: &CurrentAccount, id: Uuid) -> Result<String, AppError> {
    let locale = &current.tenant.default_locale;
    // SQL: regola delle firme dell'offerta o del suo tipo (join e `coalesce`), nome nella lingua
    let (person, offer, category, rule, requires_approval, offer_name): (Uuid, Uuid, Option<String>, Option<String>, bool, String) =
        crate::sql::query(
            "select e.person_id, e.offer_id, e.participant_category,
                    coalesce(o.guardian_signature_rule, t.guardian_signature_rule), o.requires_approval,
                    coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it')
             from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
             left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
             where e.id = $1",
        )
        .bind(id)
        .bind(locale).one()
        .await?;
    let today = crate::tenancy::today().await?;
    let facts = conditions::person_facts(person, today).await?;
    let minor = facts
        .get("person.is_minor")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut missing = vec![];
    if let (true, Some(rule)) = (minor, rule.as_deref()) {
        let guardians = signatures::signing_guardians(person).await?;
        let signed: Vec<(Uuid, bool)> = GuardianSignature::query()
            .filter(GuardianSignature::subject_table.eq("enrollment"))
            .filter(GuardianSignature::subject_id.eq(id))
            .get()
            .await?
            .into_iter()
            .map(|s| (s.guardian_id, s.declaration))
            .collect();
        let signed_by = |g: &Uuid| signed.iter().any(|(s, _)| s == g);
        let complete = signatures::complete(rule, &guardians, &signed);
        if !complete {
            missing = guardians.into_iter().filter(|g| !signed_by(g)).collect();
            if missing.is_empty() {
                // nessun tutore che possa firmare: resta in attesa finché la segreteria non ne indica uno
                missing.push(Uuid::nil());
            }
        }
    }
    let needs_approval = requires_approval || {
        let mut approval = false;
        for r in requirements_of(locale, offer).await? {
            let applies = r
                .category
                .as_deref()
                .is_none_or(|c| Some(c) == category.as_deref());
            if !(applies && r.severity == "approval") {
                continue;
            }
            let holds = match &r.script {
                None => conditions::evaluate(&r.condition, &facts),
                Some(_) => {
                    let chosen = chosen_choices(id).await?;
                    let options = options_of(locale, offer).await?;
                    script_holds(
                        &r,
                        &facts,
                        &crate::enrollment_rules::picked(&options, &chosen),
                    )
                }
            };
            if !holds {
                approval = true;
            }
        }
        approval
    };
    let status = if !missing.is_empty() {
        "pending_signature"
    } else if needs_approval {
        "pending_approval"
    } else {
        "active"
    };
    // attivata: la prima attivazione resta
    let activated_at = if status == "active" {
        db::raw!("coalesce(activated_at, now())")
    } else {
        db::raw!("null")
    };
    models::Enrollment::query()
        .filter(models::Enrollment::id.eq(id))
        .update_values(values! { status: status, activated_at: activated_at })
        .await?;
    if status == "pending_signature" {
        let ward = Person::find_or_fail(person).await?;
        let ward = format!("{} {}", ward.first_name, ward.last_name);
        let recipients = Person::query()
            .filter(Person::id.is_in(&missing))
            .filter(Person::email.is_not_null() & Person::deleted_at.is_null())
            .get()
            .await?;
        for guardian in recipients {
            let (guardian, email, first_name) = (
                guardian.id,
                guardian.email.unwrap_or_default(),
                guardian.first_name,
            );
            enqueue_email(
                NewEmail {
                    person_id: Some(guardian),
                    recipient: &email,
                    template: "signature-needed",
                    locale,
                    payload: json!({"name": first_name, "ward": ward, "offer": offer_name, "tenant": current.tenant.name}),
                },
            )
            .await?;
        }
    }
    // chi passa da qui ha il posto: nascono gli addebiti (una volta sola), col riepilogo a chi paga
    let charged = db::table("charge")
        .filter(col("enrollment_id").eq(id))
        .exists()
        .await?;
    crate::charges::ensure_for_enrollment(current, id).await?;
    if !charged {
        crate::enrollment_summary::send(current, id).await?;
    }
    crate::passes::issue(id).await?;
    Ok(status.to_owned())
}

/// Riempie i posti liberi con la lista d'attesa, nell'ordine d'arrivo: passa chi ci sta con le
/// sue scelte. Restituisce chi è passato.
pub(crate) async fn promote(current: &CurrentAccount, offer: Uuid) -> Result<Vec<Uuid>, AppError> {
    let locked = Offer::query()
        .filter(Offer::id.eq(offer))
        .lock_for_update()
        .first_or_fail()
        .await?;
    let (capacity, hours) = (locked.capacity, locked.waitlist_offer_hours);
    let waiting = waitlisted(offer).await?;
    let mut promoted = vec![];
    for id in waiting {
        if fits_enrollment(offer, capacity, id).await? {
            match hours {
                // lista d'attesa a tempo: il posto è offerto, e resta suo fino alla scadenza
                Some(h) => {
                    let tenant = &current.tenant;
                    waitlist::offer_place(id, h, &tenant.default_locale, &tenant.name).await?;
                }
                None => {
                    settle(current, id).await?;
                }
            }
            promoted.push(id);
        }
    }
    Ok(promoted)
}

/// C'è posto per un'iscrizione già registrata, con le sue scelte?
pub(crate) async fn fits_enrollment(
    offer: Uuid,
    capacity: Option<i32>,
    id: Uuid,
) -> Result<bool, AppError> {
    let choices = chosen_choices(id).await?;
    fits(offer, capacity, &choices).await
}

/// Le iscrizioni in lista d'attesa di un'offerta, nell'ordine d'arrivo.
pub(crate) async fn waitlisted(offer: Uuid) -> laravel::Result<Vec<Uuid>> {
    models::Enrollment::query()
        .filter(models::Enrollment::offer_id.eq(offer))
        .filter(models::Enrollment::status.eq("waitlisted"))
        .order_by(models::Enrollment::waitlisted_at)
        .order_by(models::Enrollment::id)
        .pluck(models::Enrollment::id)
        .await
}

/// Le scelte in corso di un'iscrizione.
pub(crate) async fn chosen_choices(id: Uuid) -> laravel::Result<Vec<Uuid>> {
    db::table("enrollment_option")
        .filter(col("enrollment_id").eq(id) & col("removed_at").is_null())
        .pluck("offer_option_choice_id")
        .await
}

/// Iscrive una persona allo sportello. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/offers/{offer}/enrollments", tag = "offers", params(("offer" = Uuid, Path)),
    request_body = EnrollInput, security(("session" = [])),
    responses((status = 201, body = EnrollOutcome),
              (status = 400, body = ErrorBody, description = "`enrollment.choices_invalid` (con `detail`), `enrollment.requirement_failed` (con `detail`), `enrollment.window_closed`"),
              (status = 409, body = ErrorBody, description = "`enrollment.already_enrolled`, `offer.full`, `offer.closed`")))]
pub async fn create(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(input): Json<EnrollInput>,
) -> Result<(StatusCode, Json<EnrollOutcome>), AppError> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let outcome = enroll(&current, offer, &input).await?;
    Ok((StatusCode::CREATED, Json(outcome)))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Enrollment {
    pub id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub status: String,
    pub channel: String,
    pub participant_category: Option<String>,
    pub created_at: DateTime<Utc>,
    pub waitlisted_at: Option<DateTime<Utc>>,
    /// Scadenza del posto offerto dalla lista d'attesa.
    pub place_offered_until: Option<DateTime<Utc>>,
    /// Add-on vivi di questa iscrizione (nomi delle offerte).
    pub addons: Vec<String>,
    /// Etichette delle scelte.
    pub choices: Vec<String>,
    /// Le stesse scelte, per modificarle.
    pub choice_ids: Vec<Uuid>,
}

/// Iscrizioni di un'offerta: prima chi ha il posto, poi la lista d'attesa in ordine.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/enrollments", tag = "offers", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Enrollment>)))]
pub async fn list(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
) -> Result<Json<Vec<Enrollment>>, AppError> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    // SQL: add-on e scelte come array (`array`, `array_agg`) di sottoquery correlate
    let rows = crate::sql::query(
        "select e.id, e.person_id, p.first_name, p.last_name, e.status, e.channel, e.participant_category,
                e.created_at, e.waitlisted_at, e.place_offered_until,
                array(select coalesce(ao.name_i18n ->> $2, ao.name_i18n ->> 'it') from enrollment ae
                      join offer ao on ao.tenant_id = ae.tenant_id and ao.id = ae.offer_id
                      where ae.parent_enrollment_id = e.id
                        and ae.status not in ('withdrawn', 'rejected', 'transferred')) as addons,
                coalesce((select array_agg(coalesce(c.label_i18n ->> $2, c.label_i18n ->> 'it') order by o.sort, c.sort)
                          from enrollment_option x
                          join offer_option_choice c on c.tenant_id = x.tenant_id and c.id = x.offer_option_choice_id
                          join offer_option o on o.tenant_id = c.tenant_id and o.id = c.offer_option_id
                          where x.enrollment_id = e.id and x.removed_at is null), '{}') as choices,
                array(select x.offer_option_choice_id from enrollment_option x
                      where x.enrollment_id = e.id and x.removed_at is null) as choice_ids
         from enrollment e join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         where e.offer_id = $1
         order by e.status = 'waitlisted', e.status in ('withdrawn', 'rejected', 'transferred'),
                  e.waitlisted_at, p.last_name, p.first_name",
    )
    .bind(offer)
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Withdrawal {
    pub reason: String,
    /// Data di efficacia (predefinita oggi): le rate che scadono dopo si annullano.
    #[serde(default)]
    pub effective_on: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct WithdrawOutcome {
    /// Iscrizioni passate dalla lista d'attesa al posto liberato.
    pub promoted: Vec<Uuid>,
    /// Iscrizioni vive agli add-on dell'iscrizione ritirata: da proporre per il ritiro.
    pub addons: Vec<Uuid>,
    /// Già pagato per le rate annullate: torna libero sugli incassi, da rimborsare o mettere a credito.
    pub released_cents: i64,
}

/// Ritira un'iscrizione e ripesca dalla lista d'attesa. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{enrollment}/withdrawal", tag = "offers", params(("enrollment" = Uuid, Path)),
    request_body = Withdrawal, security(("session" = [])),
    responses((status = 200, body = WithdrawOutcome), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn withdraw(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(w): Json<Withdrawal>,
) -> Result<Json<WithdrawOutcome>, AppError> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let effective_on = w.effective_on.unwrap_or(crate::tenancy::today().await?);
    let withdrawn = update!(models::Enrollment::query().filter(models::Enrollment::id.eq(id) & models::Enrollment::is_open()) {
        status: "withdrawn",
        withdrawn_at: laravel::now(),
        withdrawal_reason: w.reason.trim(),
        ended_on: from_naive(effective_on),
    })
    .await?;
    if withdrawn == 0 {
        return Err(AppError::NotFound);
    }
    let offer = models::Enrollment::find_or_fail(id).await?.offer_id;
    let released = crate::credit::withdraw_charges(id, effective_on, w.reason.trim()).await?;
    let promoted = promote(&current, offer).await?;
    let addons = crate::addons::children(id).await?;
    Ok(Json(WithdrawOutcome {
        promoted,
        addons,
        released_cents: released,
    }))
}

/// Approva un'iscrizione in attesa di approvazione. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{enrollment}/approval", tag = "offers", params(("enrollment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Approvata"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn approve(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let pending = models::Enrollment::query()
        .filter(models::Enrollment::id.eq(id) & models::Enrollment::status.eq("pending_approval"));
    let done = update!(pending {
        status: "active",
        activated_at: laravel::now(),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SignOutcome {
    /// Stato dell'iscrizione dopo la firma.
    pub status: String,
}

/// Registra la firma di un tutore su un'iscrizione e ne ricalcola lo stato: con l'ultima firma
/// che serve, l'iscrizione esce da "manca una firma". Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{enrollment}/signatures", tag = "offers", params(("enrollment" = Uuid, Path)),
    request_body = SignatureInput, security(("session" = [])),
    responses((status = 200, body = SignOutcome),
              (status = 400, body = ErrorBody, description = "`enrollment.signature_not_allowed`: non è un tutore che può firmare"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn sign(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(sig): Json<SignatureInput>,
) -> Result<Json<SignOutcome>, AppError> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let enrollment = models::Enrollment::query()
        .filter(models::Enrollment::id.eq(id) & models::Enrollment::is_open())
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (ward, status) = (enrollment.person_id, enrollment.status);
    signatures::record("enrollment", id, ward, &sig, "desk").await?;
    let status = if status == "pending_signature" {
        settle(&current, id).await?
    } else {
        status
    };
    Ok(Json(SignOutcome { status }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(id: u128, code: &str, parent: Option<&str>) -> Choice {
        Choice {
            id: Some(Uuid::from_u128(id)),
            code: code.into(),
            // il laboratorio si riconosce dall'etichetta, uguale nelle varie settimane
            label: code.rsplit('-').next().unwrap_or(code).into(),
            price_cents: 0,
            capacity: None,
            parent: parent.map(Into::into),
            min_consecutive: None,
            in_group_lessons: true,
            taken: 0,
        }
    }

    fn grest() -> Vec<OfferOption> {
        vec![
            OfferOption {
                id: None,
                code: "settimana".into(),
                label: "Settimana".into(),
                min_choices: 1,
                max_choices: 4,
                per_choice_of: None,
                no_repeat: false,
                choices: vec![choice(1, "s1", None), choice(2, "s2", None)],
            },
            OfferOption {
                id: None,
                code: "laboratorio".into(),
                label: "Laboratorio".into(),
                min_choices: 1,
                max_choices: 1,
                per_choice_of: Some("settimana".into()),
                no_repeat: false,
                choices: vec![
                    choice(11, "s1-cucina", Some("s1")),
                    choice(12, "s1-teatro", Some("s1")),
                    choice(21, "s2-cucina", Some("s2")),
                ],
            },
        ]
    }

    #[test]
    fn un_laboratorio_per_settimana() {
        let id = Uuid::from_u128;
        assert!(check_choices(&grest(), &[id(1), id(11)]).is_ok());
        assert!(check_choices(&grest(), &[id(1), id(2), id(11), id(21)]).is_ok());
        assert!(
            check_choices(&grest(), &[id(1)]).is_err(),
            "manca il laboratorio della settimana"
        );
        assert!(
            check_choices(&grest(), &[id(1), id(11), id(12)]).is_err(),
            "due laboratori nella stessa settimana"
        );
        assert!(
            check_choices(&grest(), &[id(1), id(21)]).is_err(),
            "laboratorio di una settimana non scelta"
        );
        assert!(
            check_choices(&grest(), &[id(1), id(1), id(11)]).is_err(),
            "doppione"
        );
        assert!(
            check_choices(&grest(), &[]).is_err(),
            "almeno una settimana"
        );
    }

    /// Quattro settimane, cucina, danza e teatro in ognuna.
    fn summer() -> Vec<OfferOption> {
        let weeks = (1..=4).map(|w| choice(w, &format!("s{w}"), None)).collect();
        let labs = (1..=4)
            .flat_map(|w| {
                let week = format!("s{w}");
                [
                    choice(10 * w + 1, &format!("s{w}-cucina"), Some(&week)),
                    Choice {
                        min_consecutive: Some(2),
                        ..choice(10 * w + 2, &format!("s{w}-danza"), Some(&week))
                    },
                    choice(10 * w + 3, &format!("s{w}-teatro"), Some(&week)),
                ]
            })
            .collect();
        let mut options = grest();
        options[0].max_choices = 4;
        options[0].choices = weeks;
        options[1].no_repeat = true;
        options[1].choices = labs;
        options
    }

    #[test]
    fn stesso_laboratorio_una_volta_e_danza_di_fila() {
        let id = Uuid::from_u128;
        let o = summer();
        assert!(check_choices(&o, &[id(1), id(2), id(11), id(23)]).is_ok());
        assert!(
            check_choices(&o, &[id(1), id(2), id(12), id(22)]).is_ok(),
            "danza di due settimane è una volta sola"
        );
        assert_eq!(
            check_choices(
                &o,
                &[id(1), id(2), id(3), id(4), id(12), id(22), id(33), id(42)]
            )
            .unwrap_err(),
            "Laboratorio: danza una volta sola",
            "due tratti di danza"
        );
        let twice = check_choices(&o, &[id(1), id(2), id(11), id(21)]).unwrap_err();
        assert_eq!(twice, "Laboratorio: cucina una volta sola");
        // con lo stesso laboratorio ammesso più volte, danza vuole due settimane di fila
        let mut free = summer();
        free[1].no_repeat = false;
        assert!(check_choices(&free, &[id(1), id(2), id(12), id(22)]).is_ok());
        let single = check_choices(&free, &[id(1), id(2), id(12), id(21)]).unwrap_err();
        assert_eq!(single, "danza: almeno 2 di fila (Settimana)");
        let gap = check_choices(&free, &[id(1), id(3), id(12), id(32)]);
        assert!(gap.is_err(), "settimane non di fila");
        assert!(
            check_choices(
                &free,
                &[id(1), id(2), id(3), id(4), id(12), id(22), id(31), id(42)]
            )
            .is_err(),
            "il secondo tratto è di una settimana sola"
        );
    }
}
