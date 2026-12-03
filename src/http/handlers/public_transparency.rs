//! Pagina trasparenza pubblica dell'ente: i contributi pubblici incassati nell'anno, il responsabile
//! della tutela dei minori se l'ente ha scelto di mostrarlo e gli organi pubblicati. Soglie e
//! obblighi di pubblicazione da far rivedere a un commercialista [S]: qui si pubblica tutto ciò che
//! è segnato da pubblicare.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Query;
use serde::{Deserialize, Serialize};

use crate::models::LegalEntity;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PublicGrant {
    pub grantor: String,
    pub title: String,
    pub received_on: NaiveDate,
    pub received_cents: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PublicOfficer {
    pub name: String,
    pub contact_email: Option<String>,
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

#[derive(Serialize, utoipa::ToSchema)]
pub struct TransparencyEntity {
    pub name: String,
    pub tax_code: Option<String>,
    pub grants: Vec<PublicGrant>,
    pub safeguarding_officer: Option<PublicOfficer>,
    /// Gli organi che l'ente pubblica, con cariche e compensi.
    pub bodies: Vec<PublicBody>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Transparency {
    pub year: i32,
    pub entities: Vec<TransparencyEntity>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TransparencyQuery {
    /// Predefinito l'anno scorso, quello da pubblicare entro giugno.
    #[param(nullable)]
    pub year: Option<i32>,
}

/// Pagina trasparenza: i contributi pubblici incassati nell'anno, il responsabile della tutela e
/// gli organi pubblicati con le cariche dell'anno e i compensi.
/// Pubblica, senza accesso.
#[utoipa::path(get, path = "/public/transparency", tag = "public", params(TransparencyQuery),
    responses((status = 200, body = Transparency)))]
pub async fn show(
    tenant: crate::tenancy::Tenant,
    Query(q): Query<TransparencyQuery>,
) -> laravel::Result<Json<Transparency>> {
    use chrono::Datelike;
    let year = q
        .year
        .unwrap_or_else(|| crate::tenancy::today_offline().year() - 1);
    let entities = LegalEntity::query()
        .order_by(LegalEntity::name)
        .get()
        .await?;
    let mut out = Vec::with_capacity(entities.len());
    for entity in entities {
        let id = entity.id;
        // SQL: contributi con il nome dell'ente che li dà, contratto in chrono
        let grants = crate::sql::query(
            "select coalesce(o.name, '') as grantor, p.title, p.received_on, p.received_cents
             from practice p
             join practice_type t on t.tenant_id = p.tenant_id and t.id = p.practice_type_id
             left join organization o on o.tenant_id = p.tenant_id and o.id = p.organization_id
             where p.legal_entity_id = $1 and t.public_grant and p.published and p.deleted_at is null
               and p.received_on is not null and extract(year from p.received_on) = $2
             order by p.received_on",
        )
        .bind(id)
        .bind(year).all()
        .await?;
        let safeguarding_officer = crate::actions::safeguarding::officer_of(id)
            .await?
            .filter(|o| o.public)
            .map(|o| PublicOfficer {
                contact_email: o.contact(),
                name: format!("{} {}", o.person.first_name, o.person.last_name),
            });
        // SQL: le cariche dell'anno in `jsonb_agg`, con l'etichetta dall'elenco
        let bodies = crate::sql::query(
            "select coalesce(b.name_i18n ->> $3, b.name_i18n ->> 'it') as name,
                    coalesce((select jsonb_agg(jsonb_build_object(
                                 'name', p.first_name || ' ' || p.last_name,
                                 'role', coalesce((select coalesce(i.label_i18n ->> $3, i.label_i18n ->> 'it') from option_item i
                                                   join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
                                                   where l.code = 'office_roles' and i.code = o.role), o.role),
                                 'starts_on', o.starts_on, 'ended_on', o.ended_on,
                                 'compensation_cents', o.compensation_cents) order by o.starts_on, p.last_name)
                              from office o join person p on p.tenant_id = o.tenant_id and p.id = o.person_id
                              where o.body_id = b.id and extract(year from o.starts_on) <= $2
                                and (o.ended_on is null or extract(year from o.ended_on) >= $2)), '[]') as offices
             from body b where b.legal_entity_id = $1 and b.published order by name",
        )
        .bind(id)
        .bind(year)
        .bind(&tenant.default_locale).all()
        .await?;
        out.push(TransparencyEntity {
            name: entity.name,
            tax_code: Some(entity.tax_code),
            grants,
            safeguarding_officer,
            bodies,
        });
    }
    Ok(Json(Transparency {
        year,
        entities: out,
    }))
}
