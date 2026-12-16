//! Tipi di tessera di ogni entità: periodo, durata, categorie dei soci e modo di ammissione.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::Value;
use uuid::Uuid;

use crate::actions::data::membership_types::{MembershipType, MembershipTypeInput};
use crate::actions::memberships::{conflict, slug_ok};
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::memberships::Saved;
use crate::membership;
use crate::models::MembershipPolicy;

/// Tipi di tessera di tutte le entità. Permesso `person.read`.
#[utoipa::path(get, path = "/membership-types", tag = "members", security(("session" = [])),
    responses((status = 200, body = Vec<MembershipType>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<MembershipType>>> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    let rows = crate::actions::data::membership_types::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}

/// Codice del tipo, codici delle categorie e mappa codice → nome.
fn check_type(t: &MembershipTypeInput) -> Result<(String, Vec<String>, Value), AppError> {
    let code = t.code.trim().to_lowercase();
    if !slug_ok(&code) {
        return Err(AppError::CodeInvalid);
    }
    if t.name.trim().is_empty() {
        return Err(AppError::NameRequired);
    }
    let rule = t.guardian_signature_rule.as_deref().unwrap_or("one");
    if !(1..=120).contains(&t.duration_months) || !crate::actions::signatures::RULES.contains(&rule)
    {
        return Err(AppError::MembershipInvalid);
    }
    let mut codes: Vec<String> = Vec::new();
    let mut names = serde_json::Map::new();
    for c in &t.categories {
        let (c_code, c_name) = (c.code.trim(), c.name.trim());
        if c_code.is_empty() || codes.iter().any(|x| x == c_code) {
            return Err(AppError::MembershipInvalid);
        }
        names.insert(
            c_code.to_owned(),
            Value::from(if c_name.is_empty() { c_code } else { c_name }),
        );
        codes.push(c_code.to_owned());
    }
    // minorenni e categoria a 18 anni vanno scelti fra le categorie del tipo
    let known = |c: &String| codes.is_empty() || codes.contains(c);
    let adult = t.adult_category.as_ref().filter(|c| !c.is_empty());
    if !t.minor_categories.iter().all(known) || !adult.is_none_or(known) {
        return Err(AppError::MembershipInvalid);
    }
    Ok((code, codes, Value::Object(names)))
}

async fn save_type(
    current: &CurrentAccount,
    id: Option<Uuid>,
    t: &MembershipTypeInput,
) -> Result<Uuid, AppError> {
    let (code, codes, names) = check_type(t)?;
    let locale = &current.tenant.default_locale;
    crate::actions::data::membership_types::save(id, t, code, locale, codes, names)
        .await
        .map_err(conflict)?
        .ok_or(AppError::NotFound)
}

/// Nuovo tipo di tessera. Permesso `structure.manage`.
#[utoipa::path(post, path = "/membership-types", tag = "members", request_body = MembershipTypeInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`membership.invalid`, `structure.code_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(t): Valid<MembershipTypeInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(MembershipPolicy::manage, ()).await?;
    let id = save_type(&current, None, &t).await?;
    Ok(Created(Saved { id }))
}

/// Modifica un tipo di tessera. Permesso `structure.manage`.
#[utoipa::path(put, path = "/membership-types/{membership_type}", tag = "members", params(("membership_type" = Uuid, Path)),
    request_body = MembershipTypeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(t): Valid<MembershipTypeInput>,
) -> laravel::Result<NoContent> {
    current.authorize(MembershipPolicy::manage, ()).await?;
    save_type(&current, Some(id), &t).await?;
    let today = crate::tenancy::today().await?;
    membership::recompute(None, today, "modifica del tipo di tessera").await?;
    Ok(NoContent)
}

/// Elimina un tipo senza soci, domande né periodi. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/membership-types/{membership_type}", tag = "members", params(("membership_type" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`membership_type.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(MembershipPolicy::manage, ()).await?;
    removals::remove("membership_type", id, "membership_type.in_use").await?;
    Ok(NoContent)
}
