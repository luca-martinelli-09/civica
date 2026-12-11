//! Verifica pubblica di un documento dal codice stampato nel QR.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;

use crate::error::{AppError, ErrorBody};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Verification {
    /// `receipt`, `credit_note` o `document`.
    pub kind: String,
    pub title: String,
    pub issued_on: NaiveDate,
    pub issuer: String,
    /// Importo, per le ricevute.
    pub total_cents: Option<i64>,
}

/// Verifica pubblica di un documento dal suo codice (il QR stampato): dice chi l'ha emesso, quando
/// e per quanto, senza dati delle persone. Nessun accesso richiesto.
#[utoipa::path(get, path = "/public/documents/{code}", tag = "public", params(("code" = String, Path)),
    responses((status = 200, body = Verification), (status = 404, body = ErrorBody)))]
pub async fn show(
    _tenant: crate::tenancy::Tenant,
    Params(code): Params<String>,
) -> laravel::Result<Json<Verification>> {
    // SQL: `union all` di documenti fiscali e documenti emessi
    let found: Option<(String, String, NaiveDate, String, Option<i64>)> = crate::sql::query(
        "select d.kind, case d.kind when 'credit_note' then 'Nota di credito n. '
                                    when 'donation_receipt' then 'Ricevuta di erogazione liberale n. '
                                    else 'Ricevuta n. ' end
                    || d.year || '/' || lpad(d.number::text, greatest(4, length(d.number::text)), '0'), d.issued_on,
                coalesce(d.issuer ->> 'name', ''), d.total_cents
         from fiscal_document d where d.verification_code = $1
         union all
         select 'document', t.name, ((d.issued_at at time zone 'UTC') at time zone 'Europe/Rome')::date,
                coalesce(d.data -> 'org' ->> 'name', ''), null
         from issued_document d join document_template t on t.tenant_id = d.tenant_id and t.id = d.document_template_id
         where d.verification_code = $1",
    )
    .bind(code.trim().to_uppercase()).optional()
    .await?;
    let (kind, title, issued_on, issuer, total_cents) = found.ok_or(AppError::NotFound)?;
    Ok(Json(Verification {
        kind,
        title,
        issued_on,
        issuer,
        total_cents,
    }))
}
