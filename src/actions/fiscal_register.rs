//! Il riepilogo per il commercialista: i documenti fiscali emessi in un periodo (ricevute,
//! ricevute per erogazioni liberali, fatture, note di credito) e le loro serie, con i totali e il
//! controllo che i numeri siano progressivi e senza buchi.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;
use crate::sql::Fetch as _;

/// Numeri mancanti consecutivi, estremi compresi.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct NumberRange {
    pub from: i32,
    pub to: i32,
}

/// Una serie di documenti con almeno un documento nel periodo. Il controllo dei numeri guarda
/// tutta la serie dell'anno, anche fuori dal periodo.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FiscalSeries {
    pub legal_entity_id: Uuid,
    pub legal_entity: String,
    /// `receipt`, `donation_receipt`, `invoice`, `credit_note`.
    pub kind: String,
    /// Il prefisso, vuoto se non c'è; `fe` per le note di credito elettroniche.
    pub series: String,
    pub year: i16,
    /// Documenti del periodo.
    pub count: i64,
    /// Primo numero del periodo.
    pub first: i32,
    /// Ultimo numero del periodo.
    pub last: i32,
    /// Totale del periodo; negativo per le note di credito.
    pub total_cents: i64,
    /// Il primo numero dell'anno: più di 1 se la serie è partita da un numero scelto.
    pub starts_at: i32,
    /// I numeri saltati fra il primo e l'ultimo dell'anno.
    #[sqlx(json)]
    pub missing: Vec<NumberRange>,
    /// Documenti con una data precedente a quella del numero prima.
    pub out_of_order: i64,
}

/// Le serie con documenti nel periodo, per entità (o di una sola).
pub(crate) async fn series(
    legal_entity_id: Option<Uuid>,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<FiscalSeries>, AppError> {
    // SQL: il documento precedente della serie con `lag`, aggregati filtrati e i buchi in un jsonb
    Ok(crate::sql::query(
        "with d as (
             select d.legal_entity_id, d.kind, d.series, d.year, d.number, d.issued_on, d.total_cents,
                    d.issued_on between $2 and $3 as inside,
                    lag(d.number) over w as previous, lag(d.issued_on) over w as previous_on
             from fiscal_document d
             where ($1::uuid is null or d.legal_entity_id = $1)
               and d.year between extract(year from $2) and extract(year from $3)
             window w as (partition by d.legal_entity_id, d.kind, d.series, d.year order by d.number)
         )
         select d.legal_entity_id, e.name as legal_entity, d.kind, d.series, d.year,
                count(*) filter (where inside) as count,
                min(d.number) filter (where inside) as first,
                max(d.number) filter (where inside) as last,
                (sum(d.total_cents) filter (where inside))::bigint as total_cents,
                min(d.number) as starts_at,
                coalesce(jsonb_agg(jsonb_build_object('from', previous + 1, 'to', d.number - 1) order by d.number)
                         filter (where d.number > previous + 1), '[]') as missing,
                count(*) filter (where d.issued_on < previous_on) as out_of_order
         from d join legal_entity e on e.id = d.legal_entity_id
         group by d.legal_entity_id, e.name, d.kind, d.series, d.year
         having count(*) filter (where inside) > 0
         order by e.name, d.year, array_position(array['receipt', 'donation_receipt', 'invoice', 'credit_note'], d.kind), d.series",
    )
    .bind(legal_entity_id)
    .bind(from)
    .bind(to)
    .all()
    .await?)
}
