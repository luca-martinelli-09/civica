//! Il documento del riepilogo per il 730 di chi paga, emesso dal modello `riepilogo-730` col QR
//! della verifica.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Created;
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::fiscal::{TAX_TEMPLATE, tax_document_data};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::PERSON_WRITE;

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
pub async fn store(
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
