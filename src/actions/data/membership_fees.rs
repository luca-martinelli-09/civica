//! Le query di `http::handlers::membership_fees`.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::actions::data::memberships::Period;
use crate::sql::Fetch as _;

/// Socio e tipo di tessera di un rapporto: persona, ente socio, entità, tipo, modo del periodo,
/// mesi, giorni, inizio fisso, giorno di passaggio, cessazione.
pub type FeeTerms = (
    Option<Uuid>,
    Option<Uuid>,
    Uuid,
    Uuid,
    String,
    i32,
    i32,
    Option<String>,
    Option<String>,
    Option<NaiveDate>,
);

/// Il socio e la durata del tipo di tessera di un rapporto.
pub async fn fee_terms(id: Uuid) -> laravel::Result<Option<FeeTerms>> {
    // SQL: durata del tipo di tessera da un `interval`
    crate::sql::query(
        "select m.person_id, m.organization_id, m.legal_entity_id, t.id, t.period_kind,
                t.duration_months, 0, t.fixed_start, t.rollover_day, m.ended_on
         from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
         where m.id = $1",
    )
    .bind(id)
    .optional()
    .await
}

/// Il periodo coperto dalla quota, se il giorno di fine non è già coperto.
pub async fn insert_period(
    id: Uuid,
    type_id: Uuid,
    starts_on: NaiveDate,
    ends_on: NaiveDate,
    source: &str,
) -> laravel::Result<Option<Period>> {
    // SQL: `insert … where not exists` in una sola istruzione (niente doppioni con due richieste)
    crate::sql::query(
        "insert into membership_period (membership_id, membership_type_id, starts_on, ends_on, source)
         -- dopo il giorno del rinnovo il periodo copre anche l'anno dopo: parte dal giorno dopo
         -- la fine di un periodo che c'è già, senza sovrapporsi
         select $1, $2, greatest($3, coalesce((select max(ends_on) + 1 from membership_period
                                                where membership_id = $1 and ends_on >= $3 and ends_on < $4), $3)),
                $4, $5
         -- l'anno che la quota paga è già coperto (anche da un periodo più lungo): niente doppioni
         where not exists (select 1 from membership_period where membership_id = $1 and starts_on <= $4 and ends_on >= $4)
         returning id, starts_on, ends_on, source",
    )
    .bind(id)
    .bind(type_id)
    .bind(starts_on)
    .bind(ends_on)
    .bind(source)
    .optional()
    .await
}

/// Il periodo che copre già il giorno `on`, bloccato, e se la sua quota c'è già: un addebito
/// collegato, il corso che la comprende o l'esenzione.
pub async fn covering_period(id: Uuid, on: NaiveDate) -> laravel::Result<Option<(Period, bool)>> {
    // SQL: lucchetto sul periodo (`for update`) letto con lo stesso confronto di `insert_period`
    let row: Option<(Uuid, NaiveDate, NaiveDate, String, bool)> = crate::sql::query(
        "select id, starts_on, ends_on, source,
                charge_id is not null or enrollment_id is not null or exempt_reason is not null
         from membership_period where membership_id = $1 and starts_on <= $2 and ends_on >= $2
         order by starts_on limit 1 for update",
    )
    .bind(id)
    .bind(on)
    .optional()
    .await?;
    Ok(row.map(|(id, starts_on, ends_on, source, charged)| {
        (
            Period {
                id,
                starts_on,
                ends_on,
                source,
            },
            charged,
        )
    }))
}
