//! L'emissione in blocco di ricevute, fatture dalle bozze e riepiloghi per il 730.

use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::Inject;
use uuid::Uuid;

use crate::AppState;
use crate::actions::document_issuances::{self, Issuance, IssuanceKind, IssuanceOutcome};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::Valid;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct DocumentIssuanceInput {
    pub kind: IssuanceKind,
    /// Incassi, bozze di fattura o persone che pagano, secondo `kind`; al più 500.
    pub ids: Vec<Uuid>,
    /// L'anno del riepilogo per il 730; senza, l'anno scorso.
    pub year: Option<i16>,
    /// Solo l'anteprima: la stessa risposta, senza emettere niente.
    #[serde(default)]
    pub preview: bool,
}

/// Emette i documenti di più record, numerati in ordine di data; chi ce l'ha già o non può averlo si
/// salta col motivo e non consuma numeri. Non invia niente, né per email né a SDI. Permesso
/// `payment.record`, per il 730 `person.write`.
#[utoipa::path(post, path = "/document-issuances", tag = "money", request_body = DocumentIssuanceInput,
    security(("session" = [])),
    responses((status = 200, body = IssuanceOutcome),
              (status = 400, body = ErrorBody, description = "`bulk.target_empty`, `bulk.too_many`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(input): Valid<DocumentIssuanceInput>,
) -> laravel::Result<Json<IssuanceOutcome>> {
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let issuance = Issuance {
        kind: input.kind,
        ids: &input.ids,
        year: input.year,
        origin: &origin,
    };
    Ok(Json(
        document_issuances::run(&current, issuance, input.preview).await?,
    ))
}
