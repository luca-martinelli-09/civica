//! Addebiti e rate (analisi M6). Quando un'iscrizione prende il posto nasce un addebito per ogni
//! voce obbligatoria del listino (della categoria del partecipante) e per ogni supplemento delle
//! scelte, diviso in rate dal piano della voce. Per costruzione la somma delle rate è uguale
//! all'importo di listino più le rettifiche (all'inizio nessuna).

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{OFFER_MANAGE, PAYMENT_RECORD, PERSON_READ};

/// Date di scadenza di una riga del piano: `{kind: fixed, date}`, `{kind: after_enrollment, days}`
/// o `{kind: monthly, day_of_month, count}` (dal primo giorno del mese utile dopo l'iscrizione).
pub fn due_dates(rule: &Value, enrolled_on: NaiveDate) -> Result<Vec<NaiveDate>, String> {
    let int = |k: &str| rule.get(k).and_then(Value::as_i64);
    match rule.get("kind").and_then(Value::as_str) {
        Some("fixed") => rule
            .get("date")
            .and_then(Value::as_str)
            .and_then(|d| d.parse().ok())
            .map(|d| vec![d])
            .ok_or_else(|| "data fissa mancante".into()),
        Some("after_enrollment") => match int("days") {
            Some(days) if days >= 0 => Ok(vec![enrolled_on + Duration::days(days)]),
            _ => Err("giorni dopo l'iscrizione mancanti".into()),
        },
        Some("monthly") => {
            let (Some(day), Some(count)) = (int("day_of_month"), int("count")) else {
                return Err("giorno del mese e numero di rate mancanti".into());
            };
            // fino al 28: ogni mese ha quel giorno
            if !(1..=28).contains(&day) || !(1..=60).contains(&count) {
                return Err("giorno del mese da 1 a 28, rate da 1 a 60".into());
            }
            let day = day as u32;
            let mut month = enrolled_on.with_day(day).expect("giorno fino al 28");
            if month < enrolled_on {
                month = month
                    .checked_add_months(chrono::Months::new(1))
                    .expect("data valida");
            }
            Ok((0..count as u32)
                .map(|i| {
                    month
                        .checked_add_months(chrono::Months::new(i))
                        .expect("data valida")
                })
                .collect())
        }
        _ => Err("regola di scadenza sconosciuta".into()),
    }
}

/// Riga del piano rate.
#[derive(Serialize, Deserialize, Clone, utoipa::ToSchema)]
pub struct PlanLine {
    /// Quota in punti base: la somma delle righe fa 10.000.
    pub share_bp: i32,
    #[schema(value_type = Object)]
    pub due_rule: Value,
    /// Rata generata solo sopra questa soglia; sotto si somma alla precedente.
    #[serde(default)]
    pub min_amount_cents: Option<i64>,
}

/// Divide un importo nelle rate del piano: ogni riga prende la sua quota (il resto all'ultima), una
/// riga mensile la divide fra i suoi mesi (il resto all'ultimo mese). Senza piano, una rata sola.
pub fn split(
    total: i64,
    lines: &[PlanLine],
    enrolled_on: NaiveDate,
) -> Result<Vec<(NaiveDate, i64)>, String> {
    if lines.is_empty() {
        return Ok(vec![(enrolled_on, total)]);
    }
    if lines.iter().map(|l| l.share_bp).sum::<i32>() != 10_000 {
        return Err("le quote delle righe devono fare 100%".into());
    }
    let mut rates: Vec<(NaiveDate, i64)> = vec![];
    let mut assigned = 0;
    for (i, line) in lines.iter().enumerate() {
        let amount = if i + 1 == lines.len() {
            total - assigned
        } else {
            total * i64::from(line.share_bp) / 10_000
        };
        assigned += amount;
        let dates = due_dates(&line.due_rule, enrolled_on)?;
        let each = amount / dates.len() as i64;
        for (j, d) in dates.iter().enumerate() {
            let part = if j + 1 == dates.len() {
                amount - each * (dates.len() as i64 - 1)
            } else {
                each
            };
            match rates.last_mut() {
                // sotto la soglia la rata non nasce: l'importo va alla precedente
                Some(prev) if line.min_amount_cents.is_some_and(|m| part < m) => prev.1 += part,
                _ => rates.push((*d, part)),
            }
        }
    }
    rates.retain(|(_, a)| *a > 0);
    Ok(rates)
}

#[derive(sqlx::FromRow)]
struct PriceRow {
    id: Uuid,
    label: String,
    amount_cents: i64,
    revenue_category_id: Option<Uuid>,
    revenue_nature_code: Option<String>,
    installment_plan_id: Option<Uuid>,
    discountable: bool,
    /// Scelta dell'iscrizione da cui viene un supplemento.
    choice_id: Option<Uuid>,
}

async fn plan_lines(conn: &mut PgConnection, plan: Uuid) -> Result<Vec<PlanLine>, AppError> {
    let rows: Vec<(i32, Value, Option<i64>)> = sqlx::query_as(
        "select share_bp, due_rule, min_amount_cents from installment_plan_line where plan_id = $1 order by seq",
    )
    .bind(plan)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(share_bp, due_rule, min_amount_cents)| PlanLine {
            share_bp,
            due_rule,
            min_amount_cents,
        })
        .collect())
}

/// Le regole di prezzo che valgono per l'iscrizione nel giorno in cui è nata, con i fatti su cui
/// si valutano: le stesse all'iscrizione e per le scelte aggiunte dopo (modifications.rs).
pub(crate) async fn matching_rules(
    conn: &mut PgConnection,
    locale: &str,
    enrollment: Uuid,
    enrolled_on: NaiveDate,
) -> Result<(Vec<crate::price_rules::Rule>, crate::conditions::Facts), AppError> {
    let rules = crate::price_rules::applicable(conn, locale, enrolled_on).await?;
    if rules.is_empty() {
        return Ok((rules, Default::default()));
    }
    let facts = crate::price_rules::enrollment_facts(conn, enrollment, enrolled_on).await?;
    let rules = rules
        .into_iter()
        .filter(|r| crate::conditions::evaluate(&r.condition, &facts))
        .collect();
    Ok((rules, facts))
}

/// Sconti e rincari delle regole su un importo scontabile: (codice, nome, importo).
pub(crate) fn adjustments(
    rules: &[crate::price_rules::Rule],
    facts: &crate::conditions::Facts,
    amount: i64,
) -> Vec<(String, String, i64)> {
    let candidates: Vec<(String, String, i64, bool)> = rules
        .iter()
        .map(|r| {
            let d = crate::price_rules::delta(&r.effect, amount, facts);
            (r.code.clone(), r.name.clone(), d, r.combinable)
        })
        .filter(|c| c.2 != 0)
        .collect();
    crate::price_rules::combine(amount, &candidates)
}

/// Le rettifiche delle regole sull'addebito, una per regola applicata.
pub(crate) async fn record_adjustments(
    conn: &mut PgConnection,
    charge: Uuid,
    applied: &[(String, String, i64)],
    account: Uuid,
) -> Result<(), AppError> {
    for (_, name, d) in applied {
        sqlx::query(
            "insert into charge_adjustment (charge_id, kind, amount_cents, reason, created_by_account_id)
             values ($1, $2, $3, $4, $5)",
        )
        .bind(charge)
        .bind(if *d < 0 { "discount" } else { "surcharge" })
        .bind(d)
        .bind(name)
        .bind(account)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Crea gli addebiti di un'iscrizione che ha preso il posto, una volta sola.
pub(crate) async fn ensure_for_enrollment(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    enrollment: Uuid,
) -> Result<(), AppError> {
    // un trasferimento porta con sé gli addebiti dell'iscrizione di prima
    let exists: bool = sqlx::query_scalar(
        "select exists (select 1 from charge where enrollment_id = $1)
             or exists (select 1 from enrollment where id = $1 and transferred_from_enrollment_id is not null)",
    )
    .bind(enrollment)
    .fetch_one(&mut *conn)
    .await?;
    if exists {
        return Ok(());
    }
    let locale = &current.tenant.default_locale;
    let (person, offer, category, enrolled_on, entity, section, season, start_month): (
        Uuid,
        Uuid,
        Option<String>,
        NaiveDate,
        Uuid,
        Uuid,
        Option<Uuid>,
        i16,
    ) = sqlx::query_as(
        "select e.person_id, e.offer_id, e.participant_category, (e.created_at at time zone 'Europe/Rome')::date,
                s.legal_entity_id, s.id, o.season_id, l.fiscal_year_start_month
         from enrollment e
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join section s on s.tenant_id = o.tenant_id and s.id = o.section_id
         join legal_entity l on l.tenant_id = s.tenant_id and l.id = s.legal_entity_id
         where e.id = $1",
    )
    .bind(enrollment)
    .fetch_one(&mut *conn)
    .await?;
    // esercizio: l'anno in cui comincia quello che contiene la data d'iscrizione
    let fiscal_year = if enrolled_on.month() >= start_month as u32 {
        enrolled_on.year()
    } else {
        enrolled_on.year() - 1
    };
    let mut prices: Vec<PriceRow> = sqlx::query_as(
        "select id, coalesce(label_i18n ->> $3, label_i18n ->> 'it') as label, amount_cents,
                revenue_category_id, revenue_nature_code, installment_plan_id, discountable, null::uuid as choice_id
         from offer_price
         where offer_id = $1 and mandatory and (participant_category is null or participant_category = $2)
         order by sort, code",
    )
    .bind(offer)
    .bind(&category)
    .bind(locale)
    .fetch_all(&mut *conn)
    .await?;
    // supplementi delle scelte: corrispettivo, in un'unica rata
    let supplements: Vec<(String, i64, Uuid)> = sqlx::query_as(
        "select coalesce(c.label_i18n ->> $2, c.label_i18n ->> 'it'), c.price_cents, c.id
         from enrollment_option x join offer_option_choice c on c.tenant_id = x.tenant_id and c.id = x.offer_option_choice_id
         where x.enrollment_id = $1 and x.removed_at is null and c.price_cents > 0",
    )
    .bind(enrollment)
    .bind(locale)
    .fetch_all(&mut *conn)
    .await?;
    prices.extend(
        supplements
            .into_iter()
            .map(|(label, amount_cents, choice)| PriceRow {
                id: Uuid::nil(),
                label,
                amount_cents,
                revenue_category_id: None,
                // shortcut: i supplementi prendono il corrispettivo; la natura per scelta arriva se serve
                revenue_nature_code: Some("specific_consideration".into()),
                installment_plan_id: None,
                discountable: true,
                choice_id: Some(choice),
            }),
    );
    // regole di prezzo: condizione sulla persona e sull'iscrizione, effetto sulle voci scontabili
    let (matching, facts) = matching_rules(conn, locale, enrollment, enrolled_on).await?;
    for p in prices.into_iter().filter(|p| p.amount_cents > 0) {
        let lines = match p.installment_plan_id {
            Some(plan) => plan_lines(conn, plan).await?,
            None => vec![],
        };
        let applied = if p.discountable {
            adjustments(&matching, &facts, p.amount_cents)
        } else {
            vec![]
        };
        let total = p.amount_cents + applied.iter().map(|a| a.2).sum::<i64>();
        let rates = split(total, &lines, enrolled_on).map_err(AppError::PriceInvalid)?;
        let applied_json: Vec<Value> = applied
            .iter()
            .map(|(code, name, d)| serde_json::json!({"code": code, "name": name, "amount_cents": d}))
            .collect();
        let charge: Uuid = sqlx::query_scalar(
            "insert into charge (legal_entity_id, section_id, person_id, enrollment_id, source, description, season_id,
                                 fiscal_year, list_amount_cents, created_by_account_id, revenue_category_id,
                                 revenue_nature_code, offer_price_id, applied_rules, offer_option_choice_id, section_split)
             values ($1, $2, $3, $4, 'enrollment', $5, $6, $7, $8, $9, $10, $11, $12, $13, $14,
                     (select section_split from offer_price where id = $12)) returning id",
        )
        .bind(entity)
        .bind(section)
        .bind(person)
        .bind(enrollment)
        .bind(&p.label)
        .bind(season)
        .bind(fiscal_year as i16)
        .bind(p.amount_cents)
        .bind(current.id)
        .bind(p.revenue_category_id)
        .bind(&p.revenue_nature_code)
        .bind(Some(p.id).filter(|id| !id.is_nil()))
        .bind(Value::Array(applied_json))
        .bind(p.choice_id)
        .fetch_one(&mut *conn)
        .await?;
        record_adjustments(conn, charge, &applied, current.id).await?;
        for (seq, (due, amount)) in rates.into_iter().enumerate() {
            sqlx::query("insert into installment (charge_id, seq, due_date, amount_cents) values ($1, $2, $3, $4)")
                .bind(charge)
                .bind(seq as i16 + 1)
                .bind(due)
                .bind(amount)
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct InstallmentPlan {
    pub code: String,
    pub name: String,
    pub lines: Vec<PlanLine>,
}

/// Piani rate dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/installment-plans", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<InstallmentPlan>)))]
pub async fn plans(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<InstallmentPlan>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "select id, code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') from installment_plan order by 3",
    )
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    let mut out = vec![];
    for (id, code, name) in rows {
        let lines = plan_lines(&mut tx, id).await?;
        out.push(InstallmentPlan { code, name, lines });
    }
    tx.commit().await?;
    Ok(Json(out))
}

/// Salva un piano rate (nuovo o con lo stesso codice): le righe si sostituiscono.
pub(crate) async fn save_plan(
    conn: &mut PgConnection,
    locale: &str,
    p: &InstallmentPlan,
) -> Result<(), AppError> {
    let ok = !p.code.is_empty()
        && p.code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok || p.name.trim().is_empty() || p.lines.is_empty() {
        return Err(AppError::PriceInvalid(
            "codice, nome e righe del piano".into(),
        ));
    }
    // un piano si valida provandolo: deve dividere un importo qualsiasi
    split(100_000, &p.lines, crate::tenancy::today(conn).await?).map_err(AppError::PriceInvalid)?;
    let id: Uuid = sqlx::query_scalar(
        "insert into installment_plan (code, name_i18n) values ($1, jsonb_build_object($2::text, $3::text))
         on conflict (tenant_id, code) do update set name_i18n = installment_plan.name_i18n || excluded.name_i18n
         returning id",
    )
    .bind(&p.code)
    .bind(locale)
    .bind(p.name.trim())
    .fetch_one(&mut *conn)
    .await?;
    sqlx::query("delete from installment_plan_line where plan_id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    for (seq, l) in p.lines.iter().enumerate() {
        sqlx::query(
            "insert into installment_plan_line (plan_id, seq, share_bp, due_rule, min_amount_cents)
             values ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(seq as i16 + 1)
        .bind(l.share_bp)
        .bind(&l.due_rule)
        .bind(l.min_amount_cents)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Nuovo piano rate, o modifica di quello con lo stesso codice. Vale per gli addebiti futuri.
/// Permesso `offer.manage`.
#[utoipa::path(put, path = "/installment-plans", tag = "money", request_body = InstallmentPlan,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`price.invalid` (con `detail`)")))]
pub async fn put_plan(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(p): Json<InstallmentPlan>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    save_plan(&mut tx, &current.tenant.default_locale, &p).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Installment {
    pub id: Uuid,
    pub seq: i16,
    pub due_date: NaiveDate,
    pub amount_cents: i64,
    /// Già incassato (incassi non falliti né annullati).
    pub paid_cents: i64,
    pub cancelled: bool,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Charge {
    pub id: Uuid,
    pub description: String,
    pub offer_name: Option<String>,
    pub revenue_name: Option<String>,
    pub list_amount_cents: i64,
    /// Somma delle rettifiche (negativa = riduzione).
    pub adjustments_cents: i64,
    pub created_at: DateTime<Utc>,
    pub cancelled: bool,
    #[sqlx(skip)]
    pub installments: Vec<Installment>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ManualCharge {
    pub legal_entity_id: Uuid,
    /// Sezione (centro di costo); assente = l'ente.
    #[serde(default)]
    pub section_id: Option<Uuid>,
    /// Cosa si paga, come compare sulla ricevuta.
    pub description: String,
    pub amount_cents: i64,
    /// Voce d'entrata dell'ente (codice); in alternativa `revenue_nature`.
    #[serde(default)]
    pub revenue_category: Option<String>,
    #[serde(default)]
    pub revenue_nature: Option<String>,
    /// Scadenza della rata unica; assente = oggi.
    #[serde(default)]
    pub due_on: Option<NaiveDate>,
}

/// Addebito a mano, fuori da un'offerta (un libro di spartiti, un rimborso spese): una rata sola,
/// che poi si incassa e si riceve come le altre. Permesso `payment.record`.
#[utoipa::path(post, path = "/persons/{id}/charges", tag = "money", params(("id" = Uuid, Path)),
    request_body = ManualCharge, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved),
              (status = 400, body = ErrorBody, description = "`payment.invalid`")))]
pub async fn create_manual(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(c): Json<ManualCharge>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let description = c.description.trim();
    if description.is_empty() || description.chars().count() > 200 || c.amount_cents <= 0 {
        return Err(AppError::PaymentInvalid("descrizione e importo".into()));
    }
    if c.revenue_category.is_some() == c.revenue_nature.is_some() {
        return Err(AppError::PaymentInvalid(
            "serve una voce d'entrata o una natura".into(),
        ));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let due = match c.due_on {
        Some(d) => d,
        None => crate::tenancy::today(&mut tx).await?,
    };
    let category: Option<Uuid> = match &c.revenue_category {
        Some(code) => Some(
            sqlx::query_scalar("select id from revenue_category where code = $1")
                .bind(code)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| AppError::PaymentInvalid(format!("voce d'entrata {code}")))?,
        ),
        None => None,
    };
    let id: Uuid = sqlx::query_scalar(
        "insert into charge (legal_entity_id, section_id, person_id, source, description, fiscal_year,
                             list_amount_cents, revenue_category_id, revenue_nature_code, created_by_account_id)
         values ($1, $2, $3, 'manual', $4, $5, $6, $7, $8, $9) returning id",
    )
    .bind(c.legal_entity_id)
    .bind(c.section_id)
    .bind(person)
    .bind(description)
    .bind(due.year() as i16)
    .bind(c.amount_cents)
    .bind(category)
    .bind(&c.revenue_nature)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => {
            AppError::PaymentInvalid("entità, sezione, persona o natura".into())
        }
        _ => e.into(),
    })?;
    sqlx::query(
        "insert into installment (charge_id, seq, due_date, amount_cents) values ($1, 1, $2, $3)",
    )
    .bind(id)
    .bind(due)
    .bind(c.amount_cents)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

/// Addebiti della persona con le loro rate. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{id}/charges", tag = "money", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Charge>)))]
pub async fn of_person(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<Charge>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = list(&mut tx, person, &current.tenant.default_locale).await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Addebiti di una persona con le rate: dal back-office o dal portale.
pub(crate) async fn list(
    conn: &mut PgConnection,
    person: Uuid,
    locale: &str,
) -> Result<Vec<Charge>, AppError> {
    let mut rows: Vec<Charge> = sqlx::query_as(
        "select c.id, c.description, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as offer_name,
                coalesce(coalesce(rc.name_i18n, n.name_i18n) ->> $2, coalesce(rc.name_i18n, n.name_i18n) ->> 'it') as revenue_name,
                c.list_amount_cents,
                (select coalesce(sum(a.amount_cents), 0)::bigint from charge_adjustment a where a.charge_id = c.id) as adjustments_cents,
                c.created_at, c.cancelled_at is not null as cancelled
         from charge c
         left join enrollment e on e.tenant_id = c.tenant_id and e.id = c.enrollment_id
         left join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         left join revenue_category rc on rc.tenant_id = c.tenant_id and rc.id = c.revenue_category_id
         left join platform.revenue_nature n on n.code = coalesce(rc.revenue_nature_code, c.revenue_nature_code)
         where c.person_id = $1 order by c.created_at desc, c.id",
    )
    .bind(person)
    .bind(locale)
    .fetch_all(&mut *conn)
    .await?;
    for c in &mut rows {
        c.installments = sqlx::query_as(
            "select i.id, i.seq, i.due_date, i.amount_cents,
                    coalesce((select sum(pa.amount_cents) from payment_allocation pa
                              join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                              where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint as paid_cents,
                    i.cancelled_at is not null as cancelled
             from installment i where i.charge_id = $1 order by i.seq",
        )
        .bind(c.id)
        .fetch_all(&mut *conn)
        .await?;
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn nove_rate_il_5_di_ogni_mese() {
        let rule = json!({"kind": "monthly", "day_of_month": 5, "count": 9});
        let from_20 = due_dates(&rule, d("2026-09-20")).unwrap();
        assert_eq!(
            (from_20[0], from_20[8], from_20.len()),
            (d("2026-10-05"), d("2027-06-05"), 9)
        );
        let from_5 = due_dates(&rule, d("2026-10-05")).unwrap();
        assert_eq!(from_5[0], d("2026-10-05"), "il giorno stesso vale");
        let from_31 = due_dates(&rule, d("2027-01-31")).unwrap();
        assert_eq!(from_31[0], d("2027-02-05"));
    }

    #[test]
    fn la_somma_delle_rate_e_il_totale() {
        let monthly = |count: i64| PlanLine {
            share_bp: 10_000,
            due_rule: json!({"kind": "monthly", "day_of_month": 5, "count": count}),
            min_amount_cents: None,
        };
        let rates = split(100_000, &[monthly(9)], d("2026-09-01")).unwrap();
        assert_eq!(rates.len(), 9);
        assert_eq!(rates.iter().map(|r| r.1).sum::<i64>(), 100_000);
        assert_eq!((rates[0].1, rates[8].1), (11_111, 11_112));
        // acconto del 30% subito, il resto a giugno; la seconda solo sopra i 50 €
        let lines = [
            PlanLine {
                share_bp: 3_000,
                due_rule: json!({"kind": "after_enrollment", "days": 0}),
                min_amount_cents: None,
            },
            PlanLine {
                share_bp: 7_000,
                due_rule: json!({"kind": "fixed", "date": "2027-06-01"}),
                min_amount_cents: Some(5_000),
            },
        ];
        assert_eq!(
            split(10_000, &lines, d("2026-09-01")).unwrap(),
            [(d("2026-09-01"), 3_000), (d("2027-06-01"), 7_000)]
        );
        assert_eq!(
            split(6_000, &lines, d("2026-09-01")).unwrap(),
            [(d("2026-09-01"), 6_000)],
            "sotto la soglia la seconda rata si somma alla prima"
        );
        let bad = PlanLine {
            share_bp: 5_000,
            ..lines[0].clone()
        };
        assert!(split(1_000, &[bad], d("2026-09-01")).is_err());
    }
}
