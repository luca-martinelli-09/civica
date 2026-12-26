//! Partecipanti di una prenotazione e quota divisa (analisi M9): una partita a 4 si paga in
//! quattro quote. I partecipanti sono persone dell'ente: dal portale si indicano col numero di
//! tessera e il cognome, la segreteria li sceglie. Con la quota divisa ognuno ha il suo addebito
//! (il resto dei centesimi a chi prenota) e la prenotazione è pagata quando lo sono tutte.

use chrono::{Datelike, NaiveDate};
use laravel::db::{self, col};
use laravel::model::create;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;
use crate::models;
use crate::support::time::from_naive;

#[laravel::input]
#[derive(utoipa::ToSchema)]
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

/// Il dovuto dell'addebito `c`: il listino con sconti, abbuoni e cambi d'importo. Le rettifiche
/// dell'annullo no: una prenotazione chiusa tiene il suo prezzo.
macro_rules! total {
    () => {
        "(c.list_amount_cents + coalesce((select sum(a.amount_cents) from charge_adjustment a
          where a.tenant_id = c.tenant_id and a.charge_id = c.id and a.kind <> 'cancellation'), 0))"
    };
}

/// Il dovuto dell'addebito `c` (vedi `total!`).
pub const TOTAL: &str = total!();

/// L'addebito `c` è pagato da incassi riusciti (o gratis).
pub const PAID: &str = concat!(
    "(",
    total!(),
    " = 0 or (select coalesce(sum(pa.amount_cents), 0) from payment_allocation pa
        join payment y on y.tenant_id = pa.tenant_id and y.id = pa.payment_id
        join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
        where i.charge_id = c.id and y.status = 'succeeded') >= ",
    total!(),
    ")"
);

/// Riconosce i partecipanti: una persona per volta, mai chi prenota né due volte la stessa.
pub(crate) async fn resolve(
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
            (Some(_), _, _) => {
                return Err(invalid("i partecipanti si indicano col numero di tessera"));
            }
            // numero e cognome giusti danno la persona: non se ne provano tanti
            (None, Some(_), Some(_))
                if !office
                    && crate::guard::hit(&format!("participant|{booker}"), 3600).await? > 40 =>
            {
                return Err(AppError::RateLimited);
            }
            (None, Some(number), Some(last)) => db::table("membership as m")
                .join(
                    "person as x",
                    col("x.tenant_id").eq(col("m.tenant_id")) & col("x.id").eq(col("m.person_id")),
                )
                .filter(col("m.legal_entity_id").eq(entity) & col("m.member_number").eq(number))
                .filter(col("m.ended_on").is_null())
                .filter(db::raw!("lower(x.last_name) = lower(trim({last}))"))
                .value("m.person_id")
                .await?
                .ok_or(AppError::MemberNotFound)?,
            _ => {
                return Err(invalid(
                    "partecipante: persona o numero di tessera e cognome",
                ));
            }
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
    let charge = create!(models::Charge {
        legal_entity_id: entity,
        section_id: section,
        person_id: person,
        source,
        description,
        fiscal_year: day.year() as i16,
        list_amount_cents: amount,
        revenue_nature_code: nature,
        created_by_account_id: account,
    })
    .await?
    .id;
    create!(models::Installment {
        charge_id: charge,
        seq: 1_i16,
        due_date: from_naive(crate::tenancy::today().await?),
        amount_cents: amount,
    })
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
