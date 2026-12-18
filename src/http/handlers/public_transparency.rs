//! Pagina trasparenza pubblica dell'ente: i contributi pubblici incassati nell'anno, il responsabile
//! della tutela dei minori se l'ente ha scelto di mostrarlo e gli organi pubblicati. Soglie e
//! obblighi di pubblicazione da far rivedere a un commercialista [S]: qui si pubblica tutto ciò che
//! è segnato da pubblicare.

use crate::http::Query;
use laravel::http::Json;
use serde::Serialize;

use crate::actions::data::notice_pages::PublicNoticeLink;
use crate::actions::data::public_transparency::{PublicBody, PublicGrant};
use crate::models::LegalEntity;

#[derive(Serialize, utoipa::ToSchema)]
pub struct PublicOfficer {
    pub name: String,
    pub contact_email: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TransparencyEntity {
    pub name: String,
    pub tax_code: Option<String>,
    pub grants: Vec<PublicGrant>,
    pub safeguarding_officer: Option<PublicOfficer>,
    /// Gli organi che l'ente pubblica, con cariche e compensi.
    pub bodies: Vec<PublicBody>,
    /// Le informative pubblicate all'indirizzo `/informative/<slug>`.
    pub notices: Vec<PublicNoticeLink>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Transparency {
    pub year: i32,
    /// Gli anni da scegliere, dal più recente: dal primo con una carica o un contributo pubblicato
    /// a oggi.
    pub years: Vec<i32>,
    pub entities: Vec<TransparencyEntity>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TransparencyQuery {
    /// Predefinito l'anno in corso.
    #[param(nullable)]
    pub year: Option<i32>,
}

/// Pagina trasparenza: i contributi pubblici incassati nell'anno, il responsabile della tutela e
/// gli organi pubblicati con le cariche dell'anno e i compensi, le informative pubbliche.
/// Pubblica, senza accesso.
#[utoipa::path(get, path = "/public/transparency", tag = "public", params(TransparencyQuery),
    responses((status = 200, body = Transparency)))]
pub async fn show(
    tenant: crate::tenancy::Tenant,
    Query(q): Query<TransparencyQuery>,
) -> laravel::Result<Json<Transparency>> {
    use chrono::Datelike;
    let now = crate::tenancy::today_offline().year();
    let first = crate::actions::data::public_transparency::first_year()
        .await?
        .unwrap_or(now)
        .min(now);
    let years: Vec<i32> = (first..=now).rev().collect();
    let year = q.year.unwrap_or(now);
    let entities = LegalEntity::query()
        .order_by(LegalEntity::name)
        .get()
        .await?;
    let mut out = Vec::with_capacity(entities.len());
    for entity in entities {
        let id = entity.id;
        let grants = crate::actions::data::public_transparency::grants(id, year).await?;
        let safeguarding_officer = crate::actions::safeguarding::officer_of(id)
            .await?
            .filter(|o| o.public)
            .map(|o| PublicOfficer {
                contact_email: o.contact(),
                name: format!("{} {}", o.person.first_name, o.person.last_name),
            });
        let bodies =
            crate::actions::data::public_transparency::bodies(id, year, &tenant.default_locale)
                .await?;
        let notices = crate::actions::data::notice_pages::links(id, &tenant.default_locale).await?;
        out.push(TransparencyEntity {
            name: entity.name,
            tax_code: Some(entity.tax_code),
            grants,
            safeguarding_officer,
            bodies,
            notices,
        });
    }
    Ok(Json(Transparency {
        year,
        years,
        entities: out,
    }))
}
