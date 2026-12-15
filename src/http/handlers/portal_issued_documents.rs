//! I documenti emessi a una persona della famiglia (attestati, lettere), dal portale.

use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::data::person_issued_documents::{IssuedDocument, list};
use crate::actions::portal::visible;
use crate::actions::signatures;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;

/// Documenti emessi a una persona della famiglia, con le firme dei tutori; il PDF è su
/// `/issued-documents/{issued_document}/pdf`. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/issued-documents", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<IssuedDocument>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
) -> laravel::Result<Json<Vec<IssuedDocument>>> {
    visible(current.person_id, person).await?;
    Ok(Json(signed(person).await?))
}

/// I documenti emessi alla persona, con le firme.
pub(crate) async fn signed(person: Uuid) -> laravel::Result<Vec<IssuedDocument>> {
    let mut rows = list(person).await?;
    for d in &mut rows {
        d.signatures =
            signatures::of_subject("issued_document", d.id, person, d.signature_rule.take())
                .await?;
    }
    Ok(rows)
}
