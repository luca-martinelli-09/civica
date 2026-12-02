//! Riepilogo dell'iscrizione: quando l'iscrizione prende il posto e nascono gli addebiti, chi paga
//! riceve l'email `enrollment-summary` con le rate, il totale e come pagare (il testo dell'entità).
//! Come le altre notifiche si personalizza dai modelli.

use chrono::NaiveDate;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::messages::{NewEmail, enqueue_email};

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

/// Accoda il riepilogo per i tutori che pagano (se è minore) o per la persona.
pub(crate) async fn send(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    enrollment: Uuid,
) -> Result<(), AppError> {
    let locale = &current.tenant.default_locale;
    let rates: Vec<(String, NaiveDate, i64)> = sqlx::query_as(
        "select c.description, i.due_date, i.amount_cents from installment i
         join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where c.enrollment_id = $1 and c.cancelled_at is null and i.cancelled_at is null and i.amount_cents > 0
         order by i.due_date, c.created_at, i.seq",
    )
    .bind(enrollment)
    .fetch_all(&mut *conn)
    .await?;
    if rates.is_empty() {
        return Ok(());
    }
    let (person, who, offer, how): (Uuid, String, String, Option<String>) = sqlx::query_as(
        "select p.id, p.first_name || ' ' || p.last_name, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it'),
                (select l.payment_instructions from charge c join legal_entity l on l.tenant_id = c.tenant_id
                 and l.id = c.legal_entity_id where c.enrollment_id = e.id order by c.created_at limit 1)
         from enrollment e join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         where e.id = $1",
    )
    .bind(enrollment)
    .bind(locale)
    .fetch_one(&mut *conn)
    .await?;
    // come nei solleciti: i tutori che pagano per un minore, altrimenti la persona
    let recipients: Vec<(Uuid, String, String)> = sqlx::query_as(
        "select g.id, g.email, g.first_name
         from guardianship t join person g on g.tenant_id = t.tenant_id and g.id = t.guardian_id
         join person p on p.tenant_id = t.tenant_id and p.id = t.ward_id
         where t.ward_id = $1 and t.can_pay and g.email is not null and g.deleted_at is null
           and t.valid_from <= current_date and (t.valid_to is null or t.valid_to >= current_date)
           and p.birth_date > current_date - interval '18 years'
         union
         select p.id, p.email, p.first_name from person p
         where p.id = $1 and p.email is not null and p.deleted_at is null
           and (p.birth_date is null or p.birth_date <= current_date - interval '18 years')",
    )
    .bind(person)
    .fetch_all(&mut *conn)
    .await?;
    let total: i64 = rates.iter().map(|r| r.2).sum();
    for (id, email, name) in recipients {
        enqueue_email(
            conn,
            NewEmail {
                person_id: Some(id),
                recipient: &email,
                template: "enrollment-summary",
                locale,
                payload: json!({"name": name, "person": who, "offer": offer, "list": lines(&rates),
                                "total": euros(total), "how": how.clone().unwrap_or_default(),
                                "tenant": current.tenant.name}),
            },
        )
        .await?;
    }
    Ok(())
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
