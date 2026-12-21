//! Riepilogo dell'iscrizione: quando l'iscrizione prende il posto e nascono gli addebiti, chi paga
//! riceve l'email `enrollment-summary` con le rate, il totale e come pagare (il testo dell'entità).
//! Come le altre notifiche si personalizza dai modelli.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::db::{self, col};
use laravel::time::civil::Date;
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::messages::{NewEmail, enqueue_email};
use crate::support::time::to_naive;

/// Importo come si scrive in una lettera: 1.234,50 €.
fn euros(cents: i64) -> String {
    let whole = (cents / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(c);
    }
    format!("{grouped},{:02} €", cents % 100)
}

/// Una riga per rata: cosa, quanto, entro quando.
fn lines(rates: &[(String, NaiveDate, i64)]) -> String {
    rates
        .iter()
        .map(|(what, due, cents)| {
            format!(
                "- {what}: {} entro il {}",
                euros(*cents),
                due.format("%d/%m/%Y")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Come si paga: i dati del bonifico, se è attivo per questa iscrizione, e le istruzioni dell'ente.
async fn how_to_pay(enrollment: Uuid, locale: &str) -> Result<String, AppError> {
    let first: Vec<Uuid> = db::table("installment as i")
        .join(
            "charge as c",
            col("c.tenant_id").eq(col("i.tenant_id")) & col("c.id").eq(col("i.charge_id")),
        )
        .select(["i.id"])
        .filter(col("c.enrollment_id").eq(enrollment))
        .filter(col("c.cancelled_at").is_null() & col("i.cancelled_at").is_null())
        .order_by("c.created_at")
        .limit(1)
        .get::<(Uuid,)>()
        .await?
        .into_iter()
        .map(|(id,)| id)
        .collect();
    let o = crate::actions::payment_methods::of_installments(&first).await?;
    let bank = o.iban.map(|iban| {
        crate::i18n::t(
            locale,
            "payment-how-bank",
            &[
                ("iban", &iban),
                ("holder", &o.holder),
                ("reference", &o.reference),
            ],
        )
    });
    Ok([bank, o.instructions]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n\n"))
}

/// Accoda il riepilogo per i tutori che pagano (se è minore) o per la persona.
pub(crate) async fn send(current: &CurrentAccount, enrollment: Uuid) -> Result<(), AppError> {
    let locale = &current.tenant.default_locale;
    let rates: Vec<(String, NaiveDate, i64)> = db::table("installment as i")
        .join(
            "charge as c",
            col("c.tenant_id").eq(col("i.tenant_id")) & col("c.id").eq(col("i.charge_id")),
        )
        .select(["c.description", "i.due_date", "i.amount_cents"])
        .filter(col("c.enrollment_id").eq(enrollment))
        .filter(col("c.cancelled_at").is_null() & col("i.cancelled_at").is_null())
        .filter(col("i.amount_cents").gt(0))
        .order_by("i.due_date")
        .order_by("c.created_at")
        .order_by("i.seq")
        .get::<(String, Date, i64)>()
        .await?
        .into_iter()
        .map(|(what, due, cents)| (what, to_naive(due), cents))
        .collect();
    if rates.is_empty() {
        return Ok(());
    }
    // SQL: nome e cognome uniti, nome dell'offerta dal jsonb i18n
    let (person, who, offer): (Uuid, String, String) = crate::sql::query(
        "select p.id, p.first_name || ' ' || p.last_name, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it')
         from enrollment e join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         where e.id = $1",
    )
    .bind(enrollment)
    .bind(locale).one()
    .await?;
    // come nei solleciti: i tutori che pagano per un minore, altrimenti la persona
    // SQL: `union` dei tutori che pagano e della persona maggiorenne, età con un `interval`
    let recipients: Vec<(Uuid, String, String)> = crate::sql::query(
        "select g.id, g.email, g.first_name
         from guardianship t join person g on g.tenant_id = t.tenant_id and g.id = t.guardian_id
         join person p on p.tenant_id = t.tenant_id and p.id = t.ward_id
         where t.ward_id = $1 and t.can_pay and g.email is not null and g.deleted_at is null
           and t.valid_from <= (now() at time zone 'Europe/Rome')::date and (t.valid_to is null or t.valid_to >= (now() at time zone 'Europe/Rome')::date)
           and p.birth_date > (now() at time zone 'Europe/Rome')::date - interval '18 years'
         union
         select p.id, p.email, p.first_name from person p
         where p.id = $1 and p.email is not null and p.deleted_at is null
           and (p.birth_date is null or p.birth_date <= (now() at time zone 'Europe/Rome')::date - interval '18 years')",
    )
    .bind(person)
    .all()
    .await?;
    let how = how_to_pay(enrollment, locale).await?;
    let total: i64 = rates.iter().map(|r| r.2).sum();
    for (id, email, name) in recipients {
        enqueue_email(NewEmail {
            source: Some(("enrollment", enrollment)),
            person_id: Some(id),
            recipient: &email,
            template: "enrollment-summary",
            locale,
            payload: json!({"name": name, "person": who, "offer": offer, "list": lines(&rates),
                                "total": euros(total), "how": how,
                                "tenant": current.tenant.name}),
        })
        .await?;
    }
    Ok(())
}

/// Il modello del riepilogo in PDF.
pub(crate) const TEMPLATE: &str = "riepilogo-iscrizione";

/// I dati del riepilogo in PDF per il modello `riepilogo-iscrizione`, con la persona iscritta:
/// `summary.person`, `offer`, `enrolled_on`, `rows` (voce, scadenza, importo, pagato), `total`,
/// `paid`, `due`, `how`.
pub(crate) async fn document_data(
    enrollment: Uuid,
    locale: &str,
) -> Result<(Uuid, serde_json::Value), AppError> {
    // SQL: nome e cognome uniti, nome dell'offerta dal jsonb i18n, giorno italiano dell'iscrizione
    let (person, who, offer, enrolled_on): (Uuid, String, String, NaiveDate) = crate::sql::query(
        "select p.id, p.first_name || ' ' || p.last_name, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it'),
                ((e.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date
         from enrollment e join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         where e.id = $1",
    )
    .bind(enrollment)
    .bind(locale)
    .optional()
    .await?
    .ok_or(AppError::NotFound)?;
    // SQL: le rate vive con l'incassato valido di ciascuna
    let rows: Vec<(String, NaiveDate, i64, i64)> = crate::sql::query(
        "select c.description, i.due_date, i.amount_cents,
                coalesce((select sum(pa.amount_cents) from payment_allocation pa
                          join payment y on y.tenant_id = pa.tenant_id and y.id = pa.payment_id
                          where pa.installment_id = i.id and y.status not in ('failed', 'cancelled')), 0)::bigint
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where c.enrollment_id = $1 and c.cancelled_at is null and i.cancelled_at is null and i.amount_cents > 0
         order by i.due_date, c.created_at, i.seq",
    )
    .bind(enrollment)
    .all()
    .await?;
    if rows.is_empty() {
        return Err(AppError::RequestInvalid("niente da riepilogare".into()));
    }
    let total: i64 = rows.iter().map(|r| r.2).sum();
    let paid: i64 = rows.iter().map(|r| r.3).sum();
    let how = how_to_pay(enrollment, locale).await?;
    let rows: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(description, due, amount, paid)| {
            json!({"description": description, "due_date": due.to_string(), "amount": amount, "paid": paid})
        })
        .collect();
    Ok((
        person,
        json!({"summary": {"person": who, "offer": offer, "enrolled_on": enrolled_on.to_string(),
            "rows": rows, "total": total, "paid": paid, "due": total - paid, "how": how}}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importi_e_righe_come_in_una_lettera() {
        assert_eq!(euros(5), "0,05 €");
        assert_eq!(euros(19000), "190,00 €");
        assert_eq!(euros(123456), "1.234,56 €");
        let due = NaiveDate::from_ymd_opt(2026, 9, 30).unwrap();
        assert_eq!(
            lines(&[("Corso".into(), due, 19000), ("Quota".into(), due, 500)]),
            "- Corso: 190,00 € entro il 30/09/2026\n- Quota: 5,00 € entro il 30/09/2026"
        );
    }
}
