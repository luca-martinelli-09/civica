//! Le query di `http::handlers::membership_period_charges`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, utoipa::ToSchema, sqlx::FromRow)]
pub struct ChargeCandidate {
    pub id: Uuid,
    pub description: String,
    /// Importo con le rettifiche.
    pub amount_cents: i64,
    /// Incassato, esclusi gli incassi falliti o annullati.
    pub paid_cents: i64,
    /// Scadenza della prima rata.
    pub due_on: Option<NaiveDate>,
    /// È una quota associativa (natura `membership_fee` o prezzo di un tipo di tessera).
    pub is_fee: bool,
    /// Porta l'anno del periodo (nella descrizione o come anno fiscale).
    pub same_year: bool,
}

/// Gli addebiti del socio collegabili al periodo, prima le quote dell'anno, poi i più recenti.
pub async fn candidates(membership: Uuid, period: Uuid) -> laravel::Result<Vec<ChargeCandidate>> {
    // SQL: rettifiche e incassato per addebito, l'anno del periodo confrontato con descrizione e anno fiscale
    crate::sql::query(
        "select c.id, c.description,
                c.list_amount_cents + coalesce((select sum(a.amount_cents) from charge_adjustment a
                                                where a.tenant_id = c.tenant_id and a.charge_id = c.id), 0)::bigint as amount_cents,
                coalesce((select sum(pa.amount_cents) from installment i
                          join payment_allocation pa on pa.tenant_id = i.tenant_id and pa.installment_id = i.id
                          join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                          where i.charge_id = c.id and p.status not in ('failed', 'cancelled')), 0)::bigint as paid_cents,
                (select min(i.due_date) from installment i where i.tenant_id = c.tenant_id and i.charge_id = c.id) as due_on,
                (coalesce(rc.revenue_nature_code, c.revenue_nature_code) = 'membership_fee'
                 or op.membership_type_id is not null) as is_fee,
                (c.fiscal_year = extract(year from mp.ends_on)
                 or c.description like '%' || extract(year from mp.ends_on)::int::text || '%') as same_year
         from membership_period mp
         join membership m on m.tenant_id = mp.tenant_id and m.id = mp.membership_id
         join charge c on c.tenant_id = m.tenant_id and c.party_id = m.party_id
         left join revenue_category rc on rc.tenant_id = c.tenant_id and rc.id = c.revenue_category_id
         left join offer_price op on op.tenant_id = c.tenant_id and op.id = c.offer_price_id
         where mp.id = $1 and mp.membership_id = $2 and c.cancelled_at is null
           and not exists (select 1 from membership_period x where x.tenant_id = c.tenant_id and x.charge_id = c.id)
         order by is_fee desc, same_year desc, c.created_at desc, c.id",
    )
    .bind(period)
    .bind(membership)
    .all()
    .await
}

/// Blocca l'addebito se è del socio e non annullato; restituisce il suo id, o niente.
pub async fn lock_free(charge: Uuid, membership: Uuid) -> laravel::Result<Option<Uuid>> {
    // SQL: lucchetto sull'addebito (`for update of c`): due periodi non prendono lo stesso
    crate::sql::query(
        "select c.id from charge c
         join membership m on m.tenant_id = c.tenant_id and m.party_id = c.party_id
         where c.id = $1 and m.id = $2 and c.cancelled_at is null
         for update of c",
    )
    .bind(charge)
    .bind(membership)
    .scalar_optional()
    .await
}

/// L'addebito è una quota associativa, messa a mano o importata.
pub async fn is_fee(charge: Uuid) -> laravel::Result<bool> {
    // SQL: la natura è della categoria, se c'è, o dell'addebito
    crate::sql::query(
        "select exists (select 1 from charge c
             left join revenue_category rc on rc.tenant_id = c.tenant_id and rc.id = c.revenue_category_id
             where c.id = $1 and c.source in ('manual', 'import')
               and coalesce(rc.revenue_nature_code, c.revenue_nature_code) = 'membership_fee')",
    )
    .bind(charge)
    .scalar_one()
    .await
}

/// Persona, organizzazione ed entità del tesseramento.
pub async fn holder(membership: Uuid) -> laravel::Result<(Option<Uuid>, Option<Uuid>, Uuid)> {
    // SQL: tre colonne del tesseramento senza caricare il modello
    crate::sql::query(
        "select person_id, organization_id, legal_entity_id from membership where id = $1",
    )
    .bind(membership)
    .one()
    .await
}
