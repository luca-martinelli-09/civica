//! Le query di `http::handlers::public_transparency`.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PublicGrant {
    pub grantor: String,
    pub title: String,
    pub received_on: NaiveDate,
    pub received_cents: i64,
}

#[derive(Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PublicOffice {
    pub name: String,
    pub role: String,
    pub starts_on: NaiveDate,
    pub ended_on: Option<NaiveDate>,
    /// Compenso annuo; 0 = a titolo gratuito, assente = non indicato.
    pub compensation_cents: Option<i64>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PublicBody {
    pub name: String,
    /// Le cariche in essere nell'anno.
    #[sqlx(json)]
    pub offices: Vec<PublicOffice>,
}

/// I contributi pubblici pubblicati dell'entità incassati nell'anno.
pub async fn grants(entity: Uuid, year: i32) -> laravel::Result<Vec<PublicGrant>> {
    // SQL: contributi con il nome dell'ente che li dà, contratto in chrono
    crate::sql::query(
        "select coalesce(o.name, '') as grantor, p.title, p.received_on, p.received_cents
             from practice p
             join practice_type t on t.tenant_id = p.tenant_id and t.id = p.practice_type_id
             left join organization o on o.tenant_id = p.tenant_id and o.id = p.organization_id
             where p.legal_entity_id = $1 and t.public_grant and p.published and p.deleted_at is null
               and p.received_on is not null and extract(year from p.received_on) = $2
             order by p.received_on desc, p.created_at desc",
    )
    .bind(entity)
    .bind(year)
    .all()
    .await
}

/// Gli organi pubblicati dell'entità con le cariche dell'anno, nella lingua data: prima il
/// presidente, poi le altre nell'ordine dell'elenco delle cariche.
pub async fn bodies(entity: Uuid, year: i32, locale: &str) -> laravel::Result<Vec<PublicBody>> {
    // SQL: le cariche dell'anno in `jsonb_agg`, con l'etichetta dall'elenco
    crate::sql::query(
        "select coalesce(b.name_i18n ->> $3, b.name_i18n ->> 'it') as name,
                    coalesce((select jsonb_agg(jsonb_build_object(
                                 'name', p.first_name || ' ' || p.last_name,
                                 'role', coalesce(r.label, o.role),
                                 'starts_on', o.starts_on, 'ended_on', o.ended_on,
                                 'compensation_cents', o.compensation_cents)
                                 order by r.sort nulls last, o.starts_on, p.last_name)
                              from office o join person p on p.tenant_id = o.tenant_id and p.id = o.person_id
                              left join lateral (select coalesce(i.label_i18n ->> $3, i.label_i18n ->> 'it') as label, i.sort
                                                 from option_item i
                                                 join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
                                                 where l.code = 'office_roles' and i.code = o.role) r on true
                              where o.body_id = b.id and extract(year from o.starts_on) <= $2
                                and (o.ended_on is null or extract(year from o.ended_on) >= $2)), '[]') as offices
             from body b where b.legal_entity_id = $1 and b.published order by name",
    )
    .bind(entity)
    .bind(year)
    .bind(locale)
    .all()
    .await
}

/// Il primo anno con qualcosa da pubblicare: una carica di un organo pubblicato o un contributo
/// pubblicato, in tutte le entità; assente se non c'è niente.
pub async fn first_year() -> laravel::Result<Option<i32>> {
    // SQL: il minimo fra due tabelle
    crate::sql::query(
        "select least((select min(extract(year from o.starts_on))::int from office o
                         join body b on b.tenant_id = o.tenant_id and b.id = o.body_id where b.published),
                      (select min(extract(year from p.received_on))::int from practice p
                         join practice_type t on t.tenant_id = p.tenant_id and t.id = p.practice_type_id
                         where t.public_grant and p.published and p.deleted_at is null))",
    )
    .scalar_one()
    .await
}
