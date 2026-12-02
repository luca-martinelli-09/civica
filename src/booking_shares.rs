//! Partecipanti di una prenotazione e quota divisa (analisi M9): una partita a 4 si paga in
//! quattro quote. I partecipanti sono persone dell'ente: dal portale si indicano col numero di
//! tessera e il cognome, la segreteria li sceglie. Con la quota divisa ognuno ha il suo addebito
//! (il resto dei centesimi a chi prenota) e la prenotazione è pagata quando lo sono tutte.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::AppError;

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ParticipantInput {
    /// Persona scelta (segreteria, o un familiare dal portale)…
    pub person_id: Option<Uuid>,
    /// …oppure socio riconosciuto dal numero di tessera e dal cognome.
    pub member_number: Option<i32>,
    pub last_name: Option<String>,
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct Participant {
    pub person_id: Uuid,
    pub name: String,
    /// La sua quota, se la quota è divisa.
    pub share_cents: Option<i64>,
    pub paid: bool,
}

/// Gli addebiti di una prenotazione `b`: di chi prenota e le quote dei partecipanti.
pub const CHARGES_OF: &str =
    "(select b.charge_id union select bp.share_charge_id from booking_participant bp
                               where bp.booking_id = b.id and bp.share_charge_id is not null)";

/// L'addebito `c` è pagato da incassi riusciti.
pub const PAID: &str = "(c.list_amount_cents = 0 or (select coalesce(sum(pa.amount_cents), 0) from payment_allocation pa
        join payment y on y.tenant_id = pa.tenant_id and y.id = pa.payment_id
        join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
        where i.charge_id = c.id and y.status = 'succeeded') >= c.list_amount_cents)";

/// Riconosce i partecipanti: una persona per volta, mai chi prenota né due volte la stessa.
pub(crate) async fn resolve(
    conn: &mut PgConnection,
    entity: Uuid,
    booker: Uuid,
    office: bool,
    family: &[Uuid],
    list: &[ParticipantInput],
) -> Result<Vec<Uuid>, AppError> {
    let invalid = |why: &str| AppError::SpaceInvalid(why.into());
    let mut out = vec![];
    for p in list {
        let person = match (p.person_id, p.member_number, p.last_name.as_deref()) {
            (Some(id), _, _) if office || family.contains(&id) => id,
            (Some(_), _, _) => return Err(invalid("i partecipanti si indicano col numero di tessera")),
            (None, Some(number), Some(last)) => sqlx::query_scalar(
                "select m.person_id from membership m join person x on x.tenant_id = m.tenant_id and x.id = m.person_id
                 where m.legal_entity_id = $1 and m.member_number = $2 and m.ended_on is null
                   and lower(x.last_name) = lower(trim($3))",
            )
            .bind(entity)
            .bind(number)
            .bind(last)
            .fetch_optional(&mut *conn)
            .await?
            .ok_or_else(|| invalid("socio non trovato: numero di tessera e cognome"))?,
            _ => return Err(invalid("partecipante: persona o numero di tessera e cognome")),
        };
        if person == booker || out.contains(&person) {
            return Err(invalid("un partecipante compare una volta sola"));
        }
        out.push(person);
    }
    Ok(out)
}

/// Divide l'importo in quote uguali; il resto dei centesimi va alla prima (chi prenota).
pub fn shares(amount: i64, people: usize) -> Vec<i64> {
    let n = people.max(1) as i64;
    let mut out = vec![amount / n; n as usize];
    out[0] += amount % n;
    out
}

/// Un addebito di prenotazione con la sua rata unica, dovuta subito.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn charge(
    conn: &mut PgConnection,
    source: &str,
    entity: Uuid,
    section: Uuid,
    person: Uuid,
    description: &str,
    day: NaiveDate,
    amount: i64,
    nature: &str,
    account: Option<Uuid>,
) -> Result<Uuid, AppError> {
    let charge: Uuid = sqlx::query_scalar(
        "insert into charge (legal_entity_id, section_id, person_id, source, description, fiscal_year,
                             list_amount_cents, revenue_nature_code, created_by_account_id)
         values ($1, $2, $3, $9, $4, extract(year from $5::date)::smallint, $6, $7, $8) returning id",
    )
    .bind(entity)
    .bind(section)
    .bind(person)
    .bind(description)
    .bind(day)
    .bind(amount)
    .bind(nature)
    .bind(account)
    .bind(source)
    .fetch_one(&mut *conn)
    .await?;
    sqlx::query("insert into installment (charge_id, seq, due_date, amount_cents) values ($1, 1, current_date, $2)")
        .bind(charge)
        .bind(amount)
        .execute(conn)
        .await?;
    Ok(charge)
}

#[cfg(test)]
mod tests {
    use super::shares;

    #[test]
    fn quattro_quote() {
        assert_eq!(shares(4000, 4), [1000, 1000, 1000, 1000]);
        assert_eq!(shares(5000, 3), [1668, 1666, 1666]);
        assert_eq!(shares(5000, 3).iter().sum::<i64>(), 5000);
    }
}
