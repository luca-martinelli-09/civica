//! La lettera d'incarico dal modello `lettera-incarico`.

use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use laravel::model::update;
use laravel::time::Timestamp;

use crate::actions::staff::letter_data;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::structure::Saved;
use crate::models::{Engagement as Assigned, StaffPolicy};

/// Emette la lettera d'incarico dal modello `lettera-incarico`: la presa visione si rifà da capo.
/// Permesso `staff.manage`.
#[utoipa::path(post, path = "/engagements/{engagement}/letter", tag = "staff", params(("engagement" = Uuid, Path)),
    security(("session" = [])), responses((status = 201, body = Saved), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(StaffPolicy::manage, ()).await?;
    let (person, extra) = letter_data(&current.tenant.default_locale, id).await?;
    let doc =
        crate::actions::document_templates::issue_with(&current, "lettera-incarico", person, extra)
            .await?;
    update!(Assigned::query().filter(Assigned::id.eq(id)) {
        letter_document_id: doc,
        letter_acknowledged_at: None::<Timestamp>,
    })
    .await?;
    Ok(Created(Saved { id: doc }))
}
