//! Enti di affiliazione (FSN, EPS, reti nazionali come ANBIMA).

use crate::http::Valid;
use laravel::http::Json;
use laravel::model::row;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, AffiliationBodyPolicy};

const KINDS: [&str; 5] = ["fsn", "dsa", "eps", "national_network", "other"];

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, utoipa::ToSchema)]
pub struct AffiliationBody {
    /// Assente in ingresso.
    #[serde(default)]
    pub id: Option<Uuid>,
    pub code: String,
    pub name: String,
    /// `fsn`, `dsa`, `eps`, `national_network`, `other`.
    pub kind: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

/// Enti di affiliazione. Permesso `person.read`.
#[utoipa::path(get, path = "/affiliation-bodies", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<AffiliationBody>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<AffiliationBody>>> {
    current
        .authorize(AffiliationBodyPolicy::view_any, ())
        .await?;
    let rows = models::AffiliationBody::query()
        .order_by(models::AffiliationBody::name)
        .get()
        .await?
        .into_iter()
        .map(|b| AffiliationBody {
            id: Some(b.id),
            code: b.code,
            name: b.name,
            kind: b.kind,
        })
        .collect();
    Ok(Json(rows))
}

fn check_body(b: &AffiliationBody) -> Result<String, AppError> {
    let code = b.code.trim().to_lowercase();
    let ok = !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok {
        return Err(AppError::CodeInvalid);
    }
    if b.name.trim().is_empty() || !KINDS.contains(&b.kind.as_str()) {
        return Err(AppError::NameRequired);
    }
    Ok(code)
}

/// Nuovo ente di affiliazione, o modifica di quello con lo stesso codice. Permesso `structure.manage`.
#[utoipa::path(put, path = "/affiliation-bodies", tag = "structure", request_body = AffiliationBody,
    security(("session" = [])),
    responses((status = 200, body = Saved), (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`")))]
pub async fn update(
    current: CurrentAccount,
    Valid(b): Valid<AffiliationBody>,
) -> laravel::Result<Json<Saved>> {
    let code = check_body(&b)?;
    current.authorize(AffiliationBodyPolicy::manage, ()).await?;
    models::AffiliationBody::upsert(
        [row!(models::AffiliationBody {
            code: &code,
            name: b.name.trim(),
            kind: &b.kind,
        })],
        (
            models::AffiliationBody::tenant_id,
            models::AffiliationBody::code,
        ),
        [models::AffiliationBody::name, models::AffiliationBody::kind],
    )
    .await?;
    let id = models::AffiliationBody::query()
        .filter(models::AffiliationBody::code.eq(&code))
        .value(models::AffiliationBody::id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(Saved { id }))
}
