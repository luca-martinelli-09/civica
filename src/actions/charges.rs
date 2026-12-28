//! Addebiti e rate (analisi M6). Quando un'iscrizione prende il posto nasce un addebito per ogni
//! voce obbligatoria del listino (della categoria del partecipante) e per ogni supplemento delle
//! scelte, diviso in rate dal piano della voce (i supplementi da quello della prima voce che ne ha uno). Per costruzione la somma delle rate è uguale
//! all'importo di listino più le rettifiche (all'inizio nessuna).

use crate::sql::Fetch as _;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use laravel::db::{self, col, values};
use laravel::model::create;

use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models;
use crate::support::time::from_naive;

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
#[laravel::input]
#[derive(Serialize, Clone, utoipa::ToSchema)]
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
    section_split: Option<Value>,
}

pub(crate) async fn plan_lines(plan: Uuid) -> Result<Vec<PlanLine>, AppError> {
    let rows: Vec<(i32, Value, Option<i64>)> = db::table("installment_plan_line")
        .select(["share_bp", "due_rule", "min_amount_cents"])
        .filter(col("plan_id").eq(plan))
        .order_by("seq")
        .get()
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
    locale: &str,
    enrollment: Uuid,
    enrolled_on: NaiveDate,
) -> Result<
    (
        Vec<crate::actions::price_rules::Rule>,
        crate::actions::conditions::Facts,
    ),
    AppError,
> {
    let rules = crate::actions::price_rules::applicable(locale, enrolled_on).await?;
    if rules.is_empty() {
        return Ok((rules, Default::default()));
    }
    let facts = crate::actions::price_rules::enrollment_facts(enrollment, enrolled_on).await?;
    let rules = rules
        .into_iter()
        .filter(|r| crate::actions::conditions::evaluate(&r.condition, &facts))
        .collect();
    Ok((rules, facts))
}

/// Sconti e rincari delle regole su un importo scontabile: (codice, nome, importo).
pub(crate) fn adjustments(
    rules: &[crate::actions::price_rules::Rule],
    facts: &crate::actions::conditions::Facts,
    amount: i64,
) -> Vec<(String, String, i64)> {
    let candidates: Vec<(String, String, i64, bool)> = rules
        .iter()
        .map(|r| {
            let d = crate::actions::price_rules::delta(&r.effect, amount, facts);
            (r.code.clone(), r.name.clone(), d, r.combinable)
        })
        .filter(|c| c.2 != 0)
        .collect();
    crate::actions::price_rules::combine(amount, &candidates)
}

/// Le rettifiche delle regole sull'addebito, una per regola applicata.
pub(crate) async fn record_adjustments(
    charge: Uuid,
    applied: &[(String, String, i64)],
    account: Uuid,
) -> Result<(), AppError> {
    for (_, name, d) in applied {
        create!(models::ChargeAdjustment {
            charge_id: charge,
            kind: if *d < 0 { "discount" } else { "surcharge" },
            amount_cents: *d,
            reason: name,
            created_by_account_id: account,
        })
        .await?;
    }
    Ok(())
}

/// Crea gli addebiti di un'iscrizione che ha preso il posto, una volta sola.
pub(crate) async fn ensure_for_enrollment(
    current: &CurrentAccount,
    enrollment: Uuid,
) -> Result<(), AppError> {
    // un trasferimento porta con sé gli addebiti dell'iscrizione di prima
    let exists = models::Charge::query()
        .filter(models::Charge::enrollment_id.eq(enrollment))
        .exists()
        .await?
        || models::Enrollment::query()
            .filter(models::Enrollment::id.eq(enrollment))
            .filter(models::Enrollment::transferred_from_enrollment_id.is_not_null())
            .exists()
            .await?;
    if exists {
        return Ok(());
    }
    let locale = &current.tenant.default_locale;
    // SQL: join di quattro tabelle con la data nel fuso dell'ente
    let (person, offer, category, enrolled_on, entity, section, season, start_month): (
        Uuid,
        Uuid,
        Option<String>,
        NaiveDate,
        Uuid,
        Uuid,
        Option<Uuid>,
        i16,
    ) = crate::sql::query(
        "select e.person_id, e.offer_id, e.participant_category, ((e.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date,
                s.legal_entity_id, s.id, o.season_id, l.fiscal_year_start_month
         from enrollment e
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join section s on s.tenant_id = o.tenant_id and s.id = o.section_id
         join legal_entity l on l.tenant_id = s.tenant_id and l.id = s.legal_entity_id
         where e.id = $1",
    )
    .bind(enrollment).one()
    .await?;
    // esercizio: l'anno in cui comincia quello che contiene la data d'iscrizione
    let fiscal_year = if enrolled_on.month() >= start_month as u32 {
        enrolled_on.year()
    } else {
        enrolled_on.year() - 1
    };
    let for_category = match &category {
        Some(c) => models::OfferPrice::participant_category.eq(c.clone()),
        None => models::OfferPrice::participant_category.is_null(),
    };
    let mut prices: Vec<PriceRow> = models::OfferPrice::query()
        .filter(models::OfferPrice::offer_id.eq(offer))
        .filter(models::OfferPrice::mandatory.eq(true))
        .filter(models::OfferPrice::participant_category.is_null() | for_category)
        .order_by(models::OfferPrice::sort)
        .order_by(models::OfferPrice::code)
        .get()
        .await?
        .into_iter()
        .map(|p| PriceRow {
            label: models::localized(&p.label_i18n, locale).unwrap_or_default(),
            id: p.id,
            amount_cents: p.amount_cents,
            revenue_category_id: p.revenue_category_id,
            revenue_nature_code: p.revenue_nature_code,
            installment_plan_id: p.installment_plan_id,
            discountable: p.discountable,
            choice_id: None,
            section_split: p.section_split,
        })
        .collect();
    // supplementi delle scelte: corrispettivo, con il piano rate della prima voce che ne ha uno
    // (il corso a 0 € dei corsi con il prezzo nelle scelte), se no in un'unica rata
    let course_plan = prices.iter().find_map(|p| p.installment_plan_id);
    // SQL: join con l'etichetta nella lingua dal jsonb
    let supplements: Vec<(String, i64, Uuid)> = crate::sql::query(
        "select coalesce(c.label_i18n ->> $2, c.label_i18n ->> 'it'), c.price_cents, c.id
         from enrollment_option x join offer_option_choice c on c.tenant_id = x.tenant_id and c.id = x.offer_option_choice_id
         where x.enrollment_id = $1 and x.removed_at is null and c.price_cents > 0",
    )
    .bind(enrollment)
    .bind(locale).all()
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
                installment_plan_id: course_plan,
                discountable: true,
                choice_id: Some(choice),
                section_split: None,
            }),
    );
    // regole di prezzo: condizione sulla persona e sull'iscrizione, effetto sulle voci scontabili
    let (matching, facts) = matching_rules(locale, enrollment, enrolled_on).await?;
    for p in prices.into_iter().filter(|p| p.amount_cents > 0) {
        let lines = match p.installment_plan_id {
            Some(plan) => plan_lines(plan).await?,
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
        let applied_rules = Value::Array(applied_json);
        let charge = create!(models::Charge {
            legal_entity_id: entity,
            section_id: section,
            person_id: person,
            enrollment_id: enrollment,
            source: "enrollment",
            description: &p.label,
            season_id: season,
            fiscal_year: fiscal_year as i16,
            list_amount_cents: p.amount_cents,
            created_by_account_id: current.id,
            revenue_category_id: p.revenue_category_id,
            revenue_nature_code: p.revenue_nature_code.clone(),
            offer_price_id: Some(p.id).filter(|id| !id.is_nil()),
            applied_rules,
            offer_option_choice_id: p.choice_id,
            section_split: p.section_split.clone(),
        })
        .await?
        .id;
        record_adjustments(charge, &applied, current.id).await?;
        for (seq, (due, amount)) in rates.into_iter().enumerate() {
            create!(models::Installment {
                charge_id: charge,
                seq: seq as i16 + 1,
                due_date: from_naive(due),
                amount_cents: amount,
            })
            .await?;
        }
    }
    Ok(())
}

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, utoipa::ToSchema)]
pub struct InstallmentPlan {
    pub code: String,
    pub name: String,
    pub lines: Vec<PlanLine>,
}

/// Salva un piano rate (nuovo o con lo stesso codice): le righe si sostituiscono.
pub(crate) async fn save_plan(locale: &str, p: &InstallmentPlan) -> Result<(), AppError> {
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
    split(100_000, &p.lines, crate::tenancy::today().await?).map_err(AppError::PriceInvalid)?;
    // SQL: upsert che fonde il nome nella lingua col jsonb delle altre e restituisce l'id
    let id: Uuid = crate::sql::query(
        "insert into installment_plan (code, name_i18n) values ($1, jsonb_build_object($2::text, $3::text))
         on conflict (tenant_id, code) do update set name_i18n = installment_plan.name_i18n || excluded.name_i18n
         returning id",
    )
    .bind(&p.code)
    .bind(locale)
    .bind(p.name.trim()).scalar_one()
    .await?;
    db::table("installment_plan_line")
        .filter(col("plan_id").eq(id))
        .delete()
        .await?;
    let lines: Vec<_> = p
        .lines
        .iter()
        .enumerate()
        .map(|(seq, l)| {
            values! {
                plan_id: id,
                seq: seq as i16 + 1,
                share_bp: l.share_bp,
                due_rule: l.due_rule.clone(),
                min_amount_cents: l.min_amount_cents,
            }
        })
        .collect();
    db::table("installment_plan_line").insert(lines).await?;
    Ok(())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Installment {
    pub id: Uuid,
    pub seq: i16,
    pub due_date: NaiveDate,
    pub amount_cents: i64,
    /// Già incassato (incassi riusciti, come la vista `installment_status`: un pagamento online
    /// lasciato a metà non conta).
    pub paid_cents: i64,
    pub cancelled: bool,
    /// Rata di mora di un'altra rata: resta fuori dagli importi delle rate.
    pub late_fee: bool,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Charge {
    pub id: Uuid,
    pub description: String,
    pub offer_name: Option<String>,
    /// L'offerta dell'iscrizione che ha generato l'addebito.
    pub offer_id: Option<Uuid>,
    /// Da dove viene: `enrollment`, `booking`, `loan`, `practice`, `manual`, `late_fee`, `import`, `ticket`.
    pub source: String,
    pub revenue_name: Option<String>,
    pub list_amount_cents: i64,
    /// Somma delle rettifiche (negativa = riduzione).
    pub adjustments_cents: i64,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    pub cancelled: bool,
    /// Gratis: azzerato con un abbuono (`write_off`).
    pub free: bool,
    #[sqlx(skip)]
    pub installments: Vec<Installment>,
}

/// Addebiti di un soggetto (persona o ente socio) con le rate: dal back-office o dal portale.
pub(crate) async fn list(person: Uuid, locale: &str) -> Result<Vec<Charge>, AppError> {
    // SQL: quattro join, nomi nella lingua dal jsonb e la somma delle rettifiche
    let mut rows: Vec<Charge> = crate::sql::query(
        "select c.id, c.description, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as offer_name, o.id as offer_id, c.source,
                coalesce(coalesce(rc.name_i18n, n.name_i18n) ->> $2, coalesce(rc.name_i18n, n.name_i18n) ->> 'it') as revenue_name,
                c.list_amount_cents,
                (select coalesce(sum(a.amount_cents), 0)::bigint from charge_adjustment a where a.charge_id = c.id) as adjustments_cents,
                c.created_at, c.cancelled_at is not null as cancelled,
                c.cancelled_at is null
                  and c.list_amount_cents + (select coalesce(sum(a.amount_cents), 0) from charge_adjustment a where a.charge_id = c.id) = 0
                  and exists (select 1 from charge_adjustment a where a.charge_id = c.id and a.kind = 'write_off') as free
         from charge c
         left join enrollment e on e.tenant_id = c.tenant_id and e.id = c.enrollment_id
         left join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         left join revenue_category rc on rc.tenant_id = c.tenant_id and rc.id = c.revenue_category_id
         left join platform.revenue_nature n on n.code = coalesce(rc.revenue_nature_code, c.revenue_nature_code)
         where c.party_id = $1 order by c.created_at desc, c.id",
    )
    .bind(person)
    .bind(locale).all()
    .await?;
    #[derive(sqlx::FromRow)]
    struct OfCharge {
        charge_id: Uuid,
        #[sqlx(flatten)]
        installment: Installment,
    }
    // SQL: l'incassato di ogni rata, solo dagli incassi riusciti
    let installments: Vec<OfCharge> = crate::sql::query(
        "select i.charge_id, i.id, i.seq, i.due_date, i.amount_cents,
                coalesce((select sum(pa.amount_cents) from payment_allocation pa
                          join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                          where pa.installment_id = i.id and p.status = 'succeeded'), 0)::bigint as paid_cents,
                i.cancelled_at is not null as cancelled,
                i.late_fee_for_installment_id is not null as late_fee
         from installment i where i.charge_id = any($1) order by i.seq",
    )
    .bind(rows.iter().map(|c| c.id).collect::<Vec<_>>())
    .all()
    .await?;
    let mut of_charge: std::collections::HashMap<Uuid, Vec<Installment>> = Default::default();
    for i in installments {
        of_charge
            .entry(i.charge_id)
            .or_default()
            .push(i.installment);
    }
    for c in &mut rows {
        c.installments = of_charge.remove(&c.id).unwrap_or_default();
    }
    Ok(rows)
}

/// Come cambia il dovuto di un addebito: un importo nuovo, uno sconto (minore di prima) o
/// «gratis» (zero), registrati come rettifica `modification`, `discount` o `write_off`.
pub const AMOUNT_KINDS: &[&str] = &["modification", "discount", "write_off"];

/// Porta il dovuto dell'addebito a `total` con una rettifica del tipo `kind` e il motivo (l'audit
/// la registra con autore e ora). Le rate seguono: la riduzione toglie dalle ultime rate ancora
/// aperte (annullando quelle che si azzerano), l'aumento va sull'ultima rata, o su una nuova dovuta
/// oggi se non ce n'è. Si rifiuta se un incasso dell'addebito ha già una ricevuta o una fattura
/// (`charge.documented`) o se il nuovo importo è sotto il già pagato (`charge.paid_beyond`): lì si
/// passa dalla nota di credito o dal rimborso. L'addebito annullato, anche con la sua prenotazione
/// o iscrizione, non cambia.
pub(crate) async fn change_total(
    charge: Uuid,
    total: i64,
    kind: &str,
    reason: &str,
    account: Uuid,
) -> Result<(), AppError> {
    let invalid = |d: &str| Err(AppError::PaymentInvalid(d.into()));
    // SQL: lucchetto sull'addebito, col dovuto e le rettifiche dell'annullo
    let (cancelled, closed, current): (bool, bool, i64) = crate::sql::query(
        "select c.cancelled_at is not null,
                exists (select 1 from charge_adjustment a where a.charge_id = c.id and a.kind = 'cancellation')
                  and not exists (select 1 from installment i where i.charge_id = c.id and i.cancelled_at is null),
                c.list_amount_cents + coalesce((select sum(a.amount_cents) from charge_adjustment a where a.charge_id = c.id), 0)::bigint
         from charge c where c.id = $1 for update",
    )
    .bind(charge)
    .optional()
    .await?
    .ok_or(AppError::NotFound)?;
    if cancelled || closed {
        return invalid("addebito annullato");
    }
    if total < 0
        || !AMOUNT_KINDS.contains(&kind)
        || (kind == "write_off" && total != 0)
        || (kind == "discount" && total >= current)
    {
        return invalid("importo");
    }
    if total == current {
        return invalid("l'importo è già questo");
    }
    // SQL: un documento fiscale su un incasso valido ripartito sulle rate dell'addebito
    let documented: bool = crate::sql::query(
        "select exists (select 1 from fiscal_document d
                        join payment y on y.id = d.payment_id and y.status not in ('failed', 'cancelled')
                        join payment_allocation pa on pa.payment_id = y.id
                        join installment i on i.id = pa.installment_id
                        where i.charge_id = $1 and d.kind in ('receipt', 'invoice'))",
    )
    .bind(charge)
    .scalar_one()
    .await?;
    if documented {
        return Err(AppError::ChargeDocumented);
    }
    // SQL: lucchetto sulle rate aperte (`for update of i`) con l'incassato di ciascuna
    let rates: Vec<(Uuid, i64, i64)> = crate::sql::query(
        "select i.id, i.amount_cents,
                coalesce((select sum(pa.amount_cents) from payment_allocation pa
                          join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                          where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint
         from installment i where i.charge_id = $1 and i.cancelled_at is null
         order by i.seq for update of i",
    )
    .bind(charge)
    .all()
    .await?;
    if total < rates.iter().map(|r| r.2).sum::<i64>() {
        return Err(AppError::ChargePaidBeyond);
    }
    let delta = total - current;
    if delta < 0 {
        let mut left = -delta;
        for (id, amount, paid) in rates.iter().rev() {
            let take = (amount - paid).min(left);
            if take <= 0 {
                continue;
            }
            if take == *amount {
                crate::actions::transfers::cancel_installment(*id, reason).await?;
            } else {
                db::table("installment")
                    .filter(col("id").eq(*id))
                    .update(values! { amount_cents: amount - take })
                    .await?;
            }
            left -= take;
        }
        if left > 0 {
            return invalid("rate non coerenti con l'addebito");
        }
    } else if let Some((id, amount, _)) = rates.last() {
        db::table("installment")
            .filter(col("id").eq(*id))
            .update(values! { amount_cents: amount + delta })
            .await?;
    } else {
        create!(models::Installment {
            charge_id: charge,
            seq: crate::actions::transfers::next_seq(charge).await?,
            due_date: from_naive(crate::tenancy::today().await?),
            amount_cents: delta,
        })
        .await?;
    }
    create!(models::ChargeAdjustment {
        charge_id: charge,
        kind,
        amount_cents: delta,
        reason,
        created_by_account_id: account,
    })
    .await?;
    Ok(())
}

/// Cambia gli importi delle rate vive di un addebito (escluse quelle di mora) tenendo lo stesso
/// dovuto: `amounts` sono tutte e sole quelle rate, ognuna sopra zero e non sotto il suo già pagato.
/// Incassi e ripartizioni non cambiano, perciò nemmeno ricevute e fatture; niente rettifica.
pub(crate) async fn set_installment_amounts(
    charge: Uuid,
    amounts: &[(Uuid, i64)],
) -> Result<(), AppError> {
    let invalid = |d: &str| Err(AppError::PaymentInvalid(d.into()));
    // SQL: lucchetto sull'addebito
    let (cancelled,): (bool,) =
        crate::sql::query("select cancelled_at is not null from charge where id = $1 for update")
            .bind(charge)
            .optional()
            .await?
            .ok_or(AppError::NotFound)?;
    if cancelled {
        return invalid("addebito annullato");
    }
    // SQL: le rate vive del piano con l'incassato di ciascuna, con lucchetto (`for update of i`)
    let rates: Vec<(Uuid, i64, i64)> = crate::sql::query(
        "select i.id, i.amount_cents,
                coalesce((select sum(pa.amount_cents) from payment_allocation pa
                          join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                          where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint
         from installment i
         where i.charge_id = $1 and i.cancelled_at is null and i.late_fee_for_installment_id is null
         order by i.seq for update of i",
    )
    .bind(charge)
    .all()
    .await?;
    let mut sent: Vec<Uuid> = amounts.iter().map(|a| a.0).collect();
    sent.sort();
    sent.dedup();
    let mut live: Vec<Uuid> = rates.iter().map(|r| r.0).collect();
    live.sort();
    if sent.len() != amounts.len() || sent != live {
        return invalid("rate");
    }
    if amounts.iter().any(|a| a.1 <= 0) {
        return invalid("importo");
    }
    if amounts.iter().map(|a| a.1).sum::<i64>() != rates.iter().map(|r| r.1).sum::<i64>() {
        return invalid("la somma delle rate deve restare il dovuto");
    }
    let new = |id: &Uuid| amounts.iter().find(|a| a.0 == *id).map_or(0, |a| a.1);
    if rates.iter().any(|(id, _, paid)| new(id) < *paid) {
        return Err(AppError::ChargePaidBeyond);
    }
    for (id, _, _) in rates.iter().filter(|(id, amount, _)| new(id) != *amount) {
        db::table("installment")
            .filter(col("id").eq(*id))
            .update(values! { amount_cents: new(id) })
            .await?;
    }
    Ok(())
}

/// Unisce le rate di un addebito nella prima: la prima prende tutto il dovuto e gli incassi delle
/// altre, che si annullano col motivo. Le rate di mora restano a parte. Il totale non cambia.
pub(crate) async fn merge_installments(charge: Uuid) -> Result<(), AppError> {
    // SQL: lucchetto sull'addebito non annullato
    crate::sql::query("select 1 from charge where id = $1 and cancelled_at is null for update")
        .bind(charge)
        .optional::<(i32,)>()
        .await?
        .ok_or(AppError::NotFound)?;
    // SQL: le rate vive del piano (non di mora), in ordine, con lucchetto
    let rates: Vec<(Uuid, i64)> = crate::sql::query(
        "select id, amount_cents from installment
         where charge_id = $1 and cancelled_at is null and late_fee_for_installment_id is null
         order by seq for update",
    )
    .bind(charge)
    .all()
    .await?;
    let Some(((first, _), rest)) = rates.split_first() else {
        return Err(AppError::PaymentInvalid("nessuna rata".into()));
    };
    if rest.is_empty() {
        return Err(AppError::PaymentInvalid("una rata sola".into()));
    }
    let others: Vec<Uuid> = rest.iter().map(|r| r.0).collect();
    let total: i64 = rates.iter().map(|r| r.1).sum();
    // SQL: la prima rata prende il dovuto di tutte
    crate::sql::query("update installment set amount_cents = $2 where id = $1")
        .bind(first)
        .bind(total)
        .exec()
        .await?;
    // SQL: gli incassi delle altre rate sulla prima, sommati per incasso
    crate::sql::query(
        "insert into payment_allocation (tenant_id, payment_id, installment_id, amount_cents)
         select tenant_id, payment_id, $1, sum(amount_cents)::bigint from payment_allocation
         where installment_id = any($2) group by tenant_id, payment_id
         on conflict (tenant_id, payment_id, installment_id)
         do update set amount_cents = payment_allocation.amount_cents + excluded.amount_cents",
    )
    .bind(first)
    .bind(&others)
    .exec()
    .await?;
    // SQL: via le ripartizioni delle rate unite, la mora punta alla prima, le altre si annullano
    crate::sql::query("delete from payment_allocation where installment_id = any($1)")
        .bind(&others)
        .exec()
        .await?;
    crate::sql::query(
        "update installment set late_fee_for_installment_id = $1 where late_fee_for_installment_id = any($2)",
    )
    .bind(first)
    .bind(&others)
    .exec()
    .await?;
    crate::sql::query(
        "update installment set cancelled_at = (now() at time zone 'utc'), cancel_reason = 'Unita alla prima rata'
         where id = any($1)",
    )
    .bind(&others)
    .exec()
    .await?;
    Ok(())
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
