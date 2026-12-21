//! Il riepilogo dell'iscrizione in PDF, generato a mano dalla pagina dell'iscrizione.

use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::EnrollmentPolicy;

/// Emette il riepilogo dell'iscrizione (voci, scadenze, pagato, come pagare) dal modello
/// `riepilogo-iscrizione`, intestato alla persona iscritta: resta fra i suoi documenti emessi e si
/// scarica in PDF. Si rigenera quando serve, con le rate di quel momento. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{enrollment}/summary-document", tag = "offers",
    params(("enrollment" = Uuid, Path)), security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved),
              (status = 400, body = ErrorBody, description = "`request.invalid`: nessuna rata da riepilogare"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let (person, extra) =
        crate::enrollment_summary::document_data(id, &current.tenant.default_locale).await?;
    let id = crate::actions::document_templates::issue_with(
        &current,
        crate::enrollment_summary::TEMPLATE,
        person,
        extra,
    )
    .await?;
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}
