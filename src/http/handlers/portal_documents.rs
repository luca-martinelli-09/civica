//! I documenti di tutta la famiglia, dal portale: quelli a scadenza e quelli emessi.

use laravel::http::Json;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::person_issued_documents::IssuedDocument;
use crate::actions::data::portal_person_documents::{PortalDocumentType, types};
use crate::actions::documents::{Audience, PersonDocument, list};
use crate::actions::portal::family;
use crate::auth::CurrentAccount;
use crate::http::handlers::portal_issued_documents::signed;

#[derive(Serialize, utoipa::ToSchema)]
pub struct FamilyDocuments {
    pub people: Vec<FamilyPersonDocuments>,
    /// Tipi che la famiglia può registrare.
    pub types: Vec<PortalDocumentType>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FamilyPersonDocuments {
    pub person_id: Uuid,
    /// Documenti a scadenza (certificato medico…), col semaforo.
    pub documents: Vec<PersonDocument>,
    /// Documenti emessi dalla segreteria, con le firme dei tutori.
    pub issued: Vec<IssuedDocument>,
}

/// I documenti di tutta la famiglia, in una risposta. Basta l'accesso.
#[utoipa::path(get, path = "/portal/documents", tag = "portal", security(("session" = [])),
    responses((status = 200, body = FamilyDocuments)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<FamilyDocuments>> {
    let locale = &current.tenant.default_locale;
    let mut people = vec![];
    for p in family(current.person_id).await? {
        people.push(FamilyPersonDocuments {
            person_id: p.id,
            documents: list(p.id, locale, Audience::Portal).await?,
            issued: signed(p.id).await?,
        });
    }
    let types = types(locale).await?;
    Ok(Json(FamilyDocuments { people, types }))
}
