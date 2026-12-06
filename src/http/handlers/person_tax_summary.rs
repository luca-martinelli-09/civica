//! Riepilogo per il 730 di chi paga: le detrazioni dell'anno e il documento emesso dal modello
//! `riepilogo-730`.

use crate::http::Query;
use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::fiscal::{
    DeductionSummary, TAX_TEMPLATE, summary, tax_document_data, year_or_last,
};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;
use crate::permissions::PERSON_WRITE;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SummaryQuery {
    /// Anno delle ricevute (predefinito: l'anno scorso, quello della dichiarazione).
    #[param(nullable)]
    pub year: Option<i16>,
}

/// Riepilogo delle detrazioni di chi paga, per anno: per i 730. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/tax-summary", tag = "money", params(("person" = Uuid, Path), SummaryQuery),
    security(("session" = [])), responses((status = 200, body = Vec<DeductionSummary>)))]
pub async fn show(
    current: CurrentAccount,
    payer: crate::models::Person,
    Query(q): Query<SummaryQuery>,
) -> laravel::Result<Json<Vec<DeductionSummary>>> {
    let payer = payer.id;
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = summary(
        "p.payer_person_id = $1",
        Some(payer),
        year_or_last(q.year),
        &current.tenant.default_locale,
    )
    .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TaxDocumentInput {
    pub year: i16,
}

/// Emette il riepilogo per il 730 di chi paga come documento, dal modello `riepilogo-730`, con
/// il QR della verifica: resta fra i documenti emessi della persona. Permesso `person.write`.
#[utoipa::path(post, path = "/persons/{person}/tax-summary/document", tag = "money", params(("person" = Uuid, Path)),
    request_body = TaxDocumentInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved),
              (status = 400, body = ErrorBody, description = "`request.invalid`: niente da riepilogare")))]
pub async fn issue(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(payer): Params<Uuid>,
    Valid(t): Valid<TaxDocumentInput>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    current.require(PERSON_WRITE).await?;
    let extra = tax_document_data(payer, t.year, &current.tenant.default_locale).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let id = crate::actions::document_templates::issue_verifiable(
        &current,
        TAX_TEMPLATE,
        payer,
        extra,
        &origin,
    )
    .await?;
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}
