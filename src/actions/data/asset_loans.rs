//! Le query di `http::handlers::asset_loans`.

use chrono::NaiveDate;
use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;
use crate::models::Enrollment;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Loan {
    pub id: Uuid,
    pub asset_id: Option<Uuid>,
    pub asset_stock_id: Option<Uuid>,
    /// Il bene o l'articolo (con la variante).
    pub item: String,
    pub code: Option<String>,
    pub quantity: i32,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub holder_name: String,
    pub kind: String,
    pub kind_label: String,
    pub starts_on: NaiveDate,
    pub due_on: Option<NaiveDate>,
    pub returned_on: Option<NaiveDate>,
    pub condition_out: Option<String>,
    pub condition_in: Option<String>,
    #[sqlx(json)]
    pub accessories: Vec<String>,
    /// Accessori non ancora rientrati dopo la restituzione.
    #[sqlx(json)]
    pub accessories_missing: Vec<String>,
    pub deposit_cents: Option<i64>,
    /// La cauzione risulta versata.
    pub deposit_paid: bool,
    pub signed_received_on: Option<NaiveDate>,
    pub note: Option<String>,
    /// Perché è negli avvisi: `overdue`, `left_course`, `not_member`, `missing_accessories` (in
    /// lettura).
    #[sqlx(json)]
    pub alerts: Vec<String>,
}

/// Le consegne con i motivi d'avviso: scaduta; ritirato dal corso (l'iscrizione della consegna o,
/// senza, tutte le sue iscrizioni chiuse dopo la consegna); non più socio dopo la consegna.
/// `$1` è la lingua, `$2` gli stati di chi frequenta (`Enrollment::ATTENDING`).
pub(crate) const LOANS: &str = "select l.id, l.asset_id, l.asset_stock_id,
        coalesce(a.name, coalesce(c.name_i18n ->> $1, c.name_i18n ->> 'it') || coalesce(' ' || nullif(s.variant, ''), '')) as item,
        a.code, l.quantity, l.person_id, l.organization_id,
        coalesce(p.first_name || ' ' || p.last_name, o.name) as holder_name, l.kind,
        coalesce((select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') from option_item i
                  join option_list ol on ol.tenant_id = i.tenant_id and ol.id = i.option_list_id
                  where ol.code = 'loan_kinds' and i.code = l.kind), l.kind) as kind_label,
        l.starts_on, l.due_on, l.returned_on, l.condition_out, l.condition_in, l.accessories,
        l.accessories_missing, ch.list_amount_cents as deposit_cents,
        coalesce((select sum(pa.amount_cents) from installment it join payment_allocation pa on pa.installment_id = it.id
                  join payment py on py.id = pa.payment_id and py.status = 'succeeded'
                  where it.charge_id = ch.id), 0) >= coalesce(ch.list_amount_cents, 1) as deposit_paid,
        l.signed_received_on, l.note,
        to_jsonb(array_remove(array[
            case when l.returned_on is null and l.due_on < (now() at time zone 'Europe/Rome')::date then 'overdue' end,
            case when l.returned_on is null and l.person_id is not null and (
                     exists (select 1 from enrollment e where e.id = l.enrollment_id
                             and (e.status in ('withdrawn', 'transferred') or e.ended_on <= (now() at time zone 'Europe/Rome')::date))
                  or (l.enrollment_id is null
                      and exists (select 1 from enrollment e where e.person_id = l.person_id
                                  and (e.status = 'withdrawn' or e.ended_on is not null)
                                  and coalesce(e.ended_on, ((e.withdrawn_at at time zone 'UTC') at time zone 'Europe/Rome')::date) >= l.starts_on)
                      and not exists (select 1 from enrollment e where e.person_id = l.person_id
                                      and e.status = any($2)
                                      and (e.ended_on is null or e.ended_on > (now() at time zone 'Europe/Rome')::date))))
                 then 'left_course' end,
            case when l.returned_on is null and l.person_id is not null
                  and exists (select 1 from membership m where m.person_id = l.person_id and m.ended_on >= l.starts_on)
                  and not exists (select 1 from membership m where m.person_id = l.person_id
                                  and (m.ended_on is null or m.ended_on > (now() at time zone 'Europe/Rome')::date))
                 then 'not_member' end,
            case when jsonb_array_length(l.accessories_missing) > 0 then 'missing_accessories' end], null)) as alerts
     from asset_loan l
     left join asset a on a.tenant_id = l.tenant_id and a.id = l.asset_id
     left join asset_stock s on s.tenant_id = l.tenant_id and s.id = l.asset_stock_id
     left join asset_category c on c.tenant_id = s.tenant_id and c.id = s.asset_category_id
     left join person p on p.tenant_id = l.tenant_id and p.id = l.person_id
     left join organization o on o.tenant_id = l.tenant_id and o.id = l.organization_id
     left join charge ch on ch.tenant_id = l.tenant_id and ch.id = l.deposit_charge_id";

/// Le consegne filtrate: solo quelle ancora fuori, solo quelle con un avviso, di una persona.
pub async fn list(
    locale: &str,
    open: bool,
    alerts: bool,
    person_id: Option<Uuid>,
) -> laravel::Result<Vec<Loan>> {
    // SQL: gli avvisi di ogni consegna (array dai `case`, sottoquery su iscrizioni e tessere)
    crate::sql::query_built(&format!(
        "select * from ({LOANS}) x
         where (not $3 or x.returned_on is null) and (not $4 or jsonb_array_length(x.alerts) > 0)
           and ($5::uuid is null or x.person_id = $5)
         order by x.returned_on is not null, x.starts_on desc"
    ))
    .bind(locale)
    .bind(Enrollment::ATTENDING.to_vec())
    .bind(open)
    .bind(alerts)
    .bind(person_id)
    .all()
    .await
}

/// Una consegna, se esiste.
pub async fn find(locale: &str, id: Uuid) -> laravel::Result<Option<Loan>> {
    // SQL: la stessa lettura dell'elenco (`LOANS`)
    crate::sql::query_built(&format!("{LOANS} where l.id = $3"))
        .bind(locale)
        .bind(Enrollment::ATTENDING.to_vec())
        .bind(id)
        .optional()
        .await
}

/// Per il verbale: l'ente giuridico della sezione, la matricola del bene e l'etichetta della
/// condizione alla consegna.
pub async fn pdf_details(
    id: Uuid,
    locale: &str,
) -> laravel::Result<(Uuid, Option<String>, Option<String>)> {
    // SQL: l'etichetta della condizione da una sottoquery sull'elenco, la sezione dal bene o dall'articolo
    crate::sql::query(
        "select u.legal_entity_id, a.serial_number,
                (select coalesce(i.label_i18n ->> $2, i.label_i18n ->> 'it') from option_item i
                 join option_list ol on ol.tenant_id = i.tenant_id and ol.id = i.option_list_id
                 where ol.code = 'asset_conditions' and i.code = l.condition_out)
         from asset_loan l
         left join asset a on a.tenant_id = l.tenant_id and a.id = l.asset_id
         left join asset_stock s on s.tenant_id = l.tenant_id and s.id = l.asset_stock_id
         join section u on u.tenant_id = l.tenant_id and u.id = coalesce(a.section_id, s.section_id)
         where l.id = $1",
    )
    .bind(id)
    .bind(locale)
    .one()
    .await
}

/// Il nome del tutore che firma per un minore (prima chi può firmare), se la persona è minorenne.
pub async fn signing_guardian(person_id: Option<Uuid>) -> laravel::Result<Option<String>> {
    db::table("person as w")
        .join(
            "guardianship as gs",
            col("gs.ward_id").eq(col("w.id")) & col("gs.valid_to").is_null(),
        )
        .join("person as g", col("g.id").eq(col("gs.guardian_id")))
        .select([db::raw!("g.first_name || ' ' || g.last_name").alias("name")])
        .filter(col("w.id").eq(person_id))
        .filter(db::raw!(
            "w.birth_date > (now() at time zone 'Europe/Rome')::date - interval '18 years'"
        ))
        .order_by(col("gs.can_sign").desc())
        .first()
        .await
}

/// Per l'addebito dei danni: la persona della consegna, la sezione e il nome del bene.
pub async fn damage_target(id: Uuid) -> Result<(Option<Uuid>, Uuid, String), AppError> {
    db::table("asset_loan as l")
        .left_join("asset as a", col("a.id").eq(col("l.asset_id")))
        .left_join("asset_stock as s", col("s.id").eq(col("l.asset_stock_id")))
        .select(["l.person_id"])
        .add_select([
            db::raw!("coalesce(a.section_id, s.section_id)").alias("section_id"),
            db::raw!("coalesce(a.code || ' ' || a.name, 'articolo')").alias("item"),
        ])
        .filter(col("l.id").eq(id))
        .first()
        .await?
        .ok_or(AppError::NotFound)
}
