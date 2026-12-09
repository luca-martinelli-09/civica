//! I documenti a scadenza di una persona della famiglia (certificato medico…), dal portale.

use crate::http::Valid;
use laravel::db::{self, col};
use laravel::http::{Created, Json};
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::portal::visible;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct PortalDocumentType {
    pub id: Uuid,
    pub name: String,
    pub has_expiry: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalDocuments {
    pub documents: Vec<crate::actions::documents::PersonDocument>,
    /// Tipi che la famiglia può registrare.
    pub types: Vec<PortalDocumentType>,
}

/// Documenti a scadenza di una persona della famiglia (certificato medico…), col semaforo.
/// Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/documents", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = PortalDocuments), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<PortalDocuments>> {
    let locale = &current.tenant.default_locale;
    visible(current.person_id, id).await?;
    let documents =
        crate::actions::documents::list(id, locale, crate::actions::documents::Audience::Portal)
            .await?;
    let types = db::table("document_type")
        .select((
            "id",
            crate::models::name_in(locale).alias("name"),
            "has_expiry",
        ))
        .filter(col("active").eq(true))
        .order_by(crate::models::name_in(locale))
        .get()
        .await?;
    Ok(Json(PortalDocuments { documents, types }))
}

/// La famiglia registra un documento (es. il nuovo certificato medico): resta da verificare per
/// la segreteria. Basta l'accesso.
#[utoipa::path(post, path = "/portal/people/{person}/documents", tag = "portal", params(("person" = Uuid, Path)),
    request_body = crate::actions::documents::DocumentInput, security(("session" = [])),
    responses((status = 201, body = crate::actions::documents::DocumentSaved), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`document.expiry_required`, `structure.dates_invalid`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(d): Valid<crate::actions::documents::DocumentInput>,
) -> laravel::Result<Created<crate::actions::documents::DocumentSaved>> {
    visible(current.person_id, id).await?;
    let saved = crate::actions::documents::insert(id, &d, current.id).await?;
    Ok(Created(crate::actions::documents::DocumentSaved {
        id: saved,
    }))
}
