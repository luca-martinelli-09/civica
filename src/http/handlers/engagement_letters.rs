//! La lettera d'incarico dal modello `lettera-incarico`.

use crate::sql::Fetch as _;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Params};
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::model::update;
use laravel::time::Timestamp;

use crate::actions::staff::{ENGAGEMENTS, Engagement};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{Engagement as Assigned, StaffPolicy};

fn classification_label(c: &str) -> &'static str {
    match c {
        "volunteer" => "volontario",
        "sport_work" => "lavoro sportivo",
        "occasional" => "prestazione occasionale",
        "employee" => "lavoro dipendente",
        _ => "lavoro autonomo con partita IVA",
    }
}

fn rate_label(rate: &Value) -> Option<String> {
    let amount = crate::bank_files::euros(rate["amount_cents"].as_i64()?).replace('.', ",");
    Some(match rate["kind"].as_str()? {
        "hourly" => format!("{amount} € l'ora"),
        "per_lesson" => format!("{amount} € a lezione"),
        _ => format!("{amount} € forfettari"),
    })
}

/// Emette la lettera d'incarico dal modello `lettera-incarico`: la presa visione si rifà da capo.
/// Permesso `staff.manage`.
#[utoipa::path(post, path = "/engagements/{engagement}/letter", tag = "staff", params(("engagement" = Uuid, Path)),
    security(("session" = [])), responses((status = 201, body = Saved), (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(StaffPolicy::manage, ()).await?;
    // SQL: `ENGAGEMENTS`, vedi sopra
    let e: Engagement = crate::sql::query_built(&format!("{ENGAGEMENTS} where g.id = $2"))
        .bind(&current.tenant.default_locale)
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)?;
    let extra = json!({"engagement": {
        "role": e.role_label, "classification": classification_label(&e.classification), "section": e.section_name,
        "valid_from": e.valid_from.to_string(), "valid_to": e.valid_to.map(|d| d.to_string()),
        "rate": e.rate.as_ref().and_then(rate_label),
    }});
    let doc = crate::actions::document_templates::issue_with(
        &current,
        "lettera-incarico",
        e.person_id,
        extra,
    )
    .await?;
    update!(Assigned::query().filter(Assigned::id.eq(id)) {
        letter_document_id: doc,
        letter_acknowledged_at: None::<Timestamp>,
    })
    .await?;
    Ok(Created(Saved { id: doc }))
}
