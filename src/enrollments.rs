//! Iscrizioni (analisi M4): la stessa logica per lo sportello e per il portale. L'offerta si
//! blocca per tutta l'iscrizione, così gli ultimi posti non si vendono due volte; chi non trova
//! posto (nell'offerta o in una sua scelta) va in lista d'attesa e ne esce da solo quando un posto
//! si libera.

use std::collections::{HashMap, HashSet};

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::conditions::{self, Facts};
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::offers::{ALIVE, Choice, OfferOption, options_of, requirements_of};
use crate::permissions::{ENROLLMENT_WRITE, PERSON_READ};
use crate::signatures;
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
#[derive(Deserialize, utoipa::ToSchema)]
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
    r: &crate::offers::Requirement,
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
    conn: &mut PgConnection,
    offer: Uuid,
    capacity: Option<i32>,
    choices: &[Uuid],
) -> Result<bool, AppError> {
    if let Some(cap) = capacity {
        let taken: i64 = sqlx::query_scalar(&format!(
            "select count(*) from enrollment where offer_id = $1 and status in {ALIVE}"
        ))
        .bind(offer)
        .fetch_one(&mut *conn)
        .await?;
        if taken >= i64::from(cap) {
            return Ok(false);
        }
    }
    let full: bool = sqlx::query_scalar(&format!(
        "select exists (select 1 from offer_option_choice c where c.id = any($1) and c.capacity is not null
                          and c.capacity <= (select count(*) from enrollment_option x
                                             join enrollment e on e.tenant_id = x.tenant_id and e.id = x.enrollment_id
                                             where x.offer_option_choice_id = c.id and x.removed_at is null
                                               and e.status in {ALIVE}))"
    ))
    .bind(choices)
    .fetch_one(&mut *conn)
    .await?;
    Ok(!full)
}

/// Iscrive una persona: la logica unica di sportello e portale. Chi chiama tiene la transazione.
pub async fn enroll(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    offer: Uuid,
    input: &EnrollInput,
) -> Result<EnrollOutcome, AppError> {
    let locale = &current.tenant.default_locale;
    // il lucchetto sull'offerta mette in fila le iscrizioni: gli ultimi posti vanno a uno solo
    let o: (Option<i32>, bool, String, Value) = sqlx::query_as(
        // un'offerta di una stagione chiusa vale come chiusa: lo storico resta, iscrizioni nuove no
        "select capacity, waitlist_enabled,
                case when exists (select 1 from season s where s.id = offer.season_id and s.status = 'closed')
                     then 'closed' else status end,
                enrollment_windows
         from offer where id = $1 and deleted_at is null for update",
    )
    .bind(offer)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(AppError::NotFound)?;
    let o = OfferRow {
        capacity: o.0,
        waitlist_enabled: o.1,
        status: o.2,
        windows: o.3,
    };
    let online = input.channel == "online";
    if !matches!(input.channel.as_str(), "desk" | "online") {
        return Err(AppError::OfferInvalid("canale".into()));
    }
    if o.status == "closed" || o.status == "archived" || (online && o.status != "published") {
        return Err(AppError::OfferClosed);
    }
    let today = crate::tenancy::today(conn).await?;
    let facts: Facts = conditions::person_facts(conn, input.person_id, today).await?;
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
    let requirements = requirements_of(conn, locale, offer).await?;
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

    crate::addons::check_parent(conn, offer, input.person_id, input.parent_enrollment_id).await?;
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
    let options = options_of(conn, locale, offer).await?;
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
    if !to_waitlist && !fits(conn, offer, o.capacity, &input.choices).await? {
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
    let id: Uuid = sqlx::query_scalar(
        "insert into enrollment (offer_id, person_id, status, channel, enrolled_by_account_id, participant_category,
                                 waitlisted_at, activated_at, parent_enrollment_id, transferred_from_enrollment_id,
                                 promo_code)
         values ($1, $2, $3, $4, $5, $6, case when $3 = 'waitlisted' then now() end,
                 case when $3 = 'active' then now() end, $7, $8, $9)
         returning id",
    )
    .bind(offer)
    .bind(input.person_id)
    .bind(status)
    .bind(&input.channel)
    .bind(current.id)
    .bind(category)
    .bind(input.parent_enrollment_id)
    .bind(input.transferred_from)
    .bind(promo.as_deref())
    .fetch_one(&mut *conn)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => AppError::AlreadyEnrolled,
        _ => e.into(),
    })?;
    for choice in &input.choices {
        sqlx::query(
            "insert into enrollment_option (enrollment_id, offer_option_choice_id) values ($1, $2)",
        )
        .bind(id)
        .bind(choice)
        .execute(&mut *conn)
        .await?;
    }
    for sig in &input.signatures {
        signatures::record(conn, "enrollment", id, input.person_id, sig, &input.channel).await?;
    }
    let status = if to_waitlist {
        status.to_owned()
    } else {
        settle(conn, current, id).await?
    };
    let prices: HashMap<Uuid, i64> = options
        .iter()
        .flat_map(|o| {
            o.choices
                .iter()
                .filter_map(|c| c.id.map(|id| (id, c.price_cents)))
        })
        .collect();
    let base: i64 = sqlx::query_scalar(
        "select coalesce(sum(amount_cents), 0)::bigint from offer_price
         where offer_id = $1 and mandatory and (participant_category is null or participant_category = $2)",
    )
    .bind(offer)
    .bind(category)
    .fetch_one(&mut *conn)
    .await?;
    // con gli addebiti già nati vale il loro totale, sconti e maggiorazioni compresi
    let charged: Option<i64> = sqlx::query_scalar(
        "select sum(c.list_amount_cents + coalesce((select sum(a.amount_cents) from charge_adjustment a
                                                     where a.charge_id = c.id), 0))::bigint
         from charge c where c.enrollment_id = $1",
    )
    .bind(id)
    .fetch_one(&mut *conn)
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
pub(crate) async fn settle(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    id: Uuid,
) -> Result<String, AppError> {
    let locale = &current.tenant.default_locale;
    let (person, offer, category, rule, requires_approval, offer_name): (Uuid, Uuid, Option<String>, Option<String>, bool, String) =
        sqlx::query_as(
            "select e.person_id, e.offer_id, e.participant_category,
                    coalesce(o.guardian_signature_rule, t.guardian_signature_rule), o.requires_approval,
                    coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it')
             from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
             left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
             where e.id = $1",
        )
        .bind(id)
        .bind(locale)
        .fetch_one(&mut *conn)
        .await?;
    let today = crate::tenancy::today(conn).await?;
    let facts = conditions::person_facts(conn, person, today).await?;
    let minor = facts
        .get("person.is_minor")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut missing = vec![];
    if let (true, Some(rule)) = (minor, rule.as_deref()) {
        let guardians = signatures::signing_guardians(conn, person).await?;
        let signed: Vec<(Uuid, bool)> = sqlx::query_as(
            "select guardian_id, declaration from guardian_signature
             where subject_table = 'enrollment' and subject_id = $1",
        )
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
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
    let needs_approval = requires_approval
        || {
            let mut approval = false;
            for r in requirements_of(conn, locale, offer).await? {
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
                        let chosen: Vec<Uuid> = sqlx::query_scalar(
                        "select offer_option_choice_id from enrollment_option where enrollment_id = $1 and removed_at is null",
                    )
                    .bind(id)
                    .fetch_all(&mut *conn)
                    .await?;
                        let options = options_of(conn, locale, offer).await?;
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
    sqlx::query(
        "update enrollment set status = $2, activated_at = case when $2 = 'active' then coalesce(activated_at, now()) end
         where id = $1",
    )
    .bind(id)
    .bind(status)
    .execute(&mut *conn)
    .await?;
    if status == "pending_signature" {
        let ward: String =
            sqlx::query_scalar("select first_name || ' ' || last_name from person where id = $1")
                .bind(person)
                .fetch_one(&mut *conn)
                .await?;
        let recipients: Vec<(Uuid, String, String)> = sqlx::query_as(
            "select id, email, first_name from person where id = any($1) and email is not null and deleted_at is null",
        )
        .bind(&missing)
        .fetch_all(&mut *conn)
        .await?;
        for (guardian, email, first_name) in recipients {
            enqueue_email(
                conn,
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
    let charged: bool =
        sqlx::query_scalar("select exists (select 1 from charge where enrollment_id = $1)")
            .bind(id)
            .fetch_one(&mut *conn)
            .await?;
    crate::charges::ensure_for_enrollment(conn, current, id).await?;
    if !charged {
        crate::enrollment_summary::send(conn, current, id).await?;
    }
    crate::passes::issue(conn, id).await?;
    Ok(status.to_owned())
}

/// Riempie i posti liberi con la lista d'attesa, nell'ordine d'arrivo: passa chi ci sta con le
/// sue scelte. Restituisce chi è passato.
pub(crate) async fn promote(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    offer: Uuid,
) -> Result<Vec<Uuid>, AppError> {
    let (capacity, hours): (Option<i32>, Option<i32>) =
        sqlx::query_as("select capacity, waitlist_offer_hours from offer where id = $1 for update")
            .bind(offer)
            .fetch_one(&mut *conn)
            .await?;
    let waiting: Vec<Uuid> = sqlx::query_scalar(
        "select id from enrollment where offer_id = $1 and status = 'waitlisted' order by waitlisted_at, id",
    )
    .bind(offer)
    .fetch_all(&mut *conn)
    .await?;
    let mut promoted = vec![];
    for id in waiting {
        if fits_enrollment(conn, offer, capacity, id).await? {
            match hours {
                // lista d'attesa a tempo: il posto è offerto, e resta suo fino alla scadenza
                Some(h) => {
                    let tenant = &current.tenant;
                    waitlist::offer_place(conn, id, h, &tenant.default_locale, &tenant.name)
                        .await?;
                }
                None => {
                    settle(conn, current, id).await?;
                }
            }
            promoted.push(id);
        }
    }
    Ok(promoted)
}

/// C'è posto per un'iscrizione già registrata, con le sue scelte?
pub(crate) async fn fits_enrollment(
    conn: &mut PgConnection,
    offer: Uuid,
    capacity: Option<i32>,
    id: Uuid,
) -> Result<bool, AppError> {
    let choices: Vec<Uuid> = sqlx::query_scalar(
        "select offer_option_choice_id from enrollment_option where enrollment_id = $1 and removed_at is null",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    fits(conn, offer, capacity, &choices).await
}

/// Iscrive una persona allo sportello. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/offers/{id}/enrollments", tag = "offers", params(("id" = Uuid, Path)),
    request_body = EnrollInput, security(("session" = [])),
    responses((status = 201, body = EnrollOutcome),
              (status = 400, body = ErrorBody, description = "`enrollment.choices_invalid` (con `detail`), `enrollment.requirement_failed` (con `detail`), `enrollment.window_closed`"),
              (status = 409, body = ErrorBody, description = "`enrollment.already_enrolled`, `offer.full`, `offer.closed`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(input): Json<EnrollInput>,
) -> Result<(StatusCode, Json<EnrollOutcome>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ENROLLMENT_WRITE).await?;
    let outcome = enroll(&mut tx, &current, offer, &input).await?;
    tx.commit().await?;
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
#[utoipa::path(get, path = "/offers/{id}/enrollments", tag = "offers", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Enrollment>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
) -> Result<Json<Vec<Enrollment>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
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
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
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
#[utoipa::path(post, path = "/enrollments/{id}/withdrawal", tag = "offers", params(("id" = Uuid, Path)),
    request_body = Withdrawal, security(("session" = [])),
    responses((status = 200, body = WithdrawOutcome), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn withdraw(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(w): Json<Withdrawal>,
) -> Result<Json<WithdrawOutcome>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ENROLLMENT_WRITE).await?;
    let effective_on = w
        .effective_on
        .unwrap_or(crate::tenancy::today(&mut tx).await?);
    let offer: Uuid = sqlx::query_scalar(
        "update enrollment set status = 'withdrawn', withdrawn_at = now(), withdrawal_reason = $2,
                ended_on = $3
         where id = $1 and status not in ('withdrawn', 'rejected', 'transferred') returning offer_id",
    )
    .bind(id)
    .bind(w.reason.trim())
    .bind(effective_on)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let released =
        crate::credit::withdraw_charges(&mut tx, id, effective_on, w.reason.trim()).await?;
    let promoted = promote(&mut tx, &current, offer).await?;
    let addons = crate::addons::children(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(WithdrawOutcome {
        promoted,
        addons,
        released_cents: released,
    }))
}

/// Approva un'iscrizione in attesa di approvazione. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{id}/approval", tag = "offers", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Approvata"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn approve(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ENROLLMENT_WRITE).await?;
    let done = sqlx::query(
        "update enrollment set status = 'active', activated_at = now() where id = $1 and status = 'pending_approval'",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SignOutcome {
    /// Stato dell'iscrizione dopo la firma.
    pub status: String,
}

/// Registra la firma di un tutore su un'iscrizione e ne ricalcola lo stato: con l'ultima firma
/// che serve, l'iscrizione esce da "manca una firma". Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{id}/signatures", tag = "offers", params(("id" = Uuid, Path)),
    request_body = SignatureInput, security(("session" = [])),
    responses((status = 200, body = SignOutcome),
              (status = 400, body = ErrorBody, description = "`enrollment.signature_not_allowed`: non è un tutore che può firmare"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn sign(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(sig): Json<SignatureInput>,
) -> Result<Json<SignOutcome>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ENROLLMENT_WRITE).await?;
    let (ward, status): (Uuid, String) = sqlx::query_as(
        "select person_id, status from enrollment where id = $1 and status not in ('withdrawn', 'rejected', 'transferred')",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    signatures::record(&mut tx, "enrollment", id, ward, &sig, "desk").await?;
    let status = if status == "pending_signature" {
        settle(&mut tx, &current, id).await?
    } else {
        status
    };
    tx.commit().await?;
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
