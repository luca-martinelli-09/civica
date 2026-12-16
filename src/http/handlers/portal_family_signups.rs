//! I dati di una registrazione inviata da chi aveva già un account: nel portale la persona vede cosa
//! si aggiungerebbe alla sua scheda e decide. Riguarda solo chi accede, mai i suoi figli.

use chrono::{DateTime, Utc};
use laravel::http::{Json, NoContent};
use laravel::prelude::Inject;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::AppState;
use crate::actions::custom_fields::PrivacyClass;
use crate::actions::data::person_custom_values::log_read;
use crate::actions::family_signups::{SignupAdditions, accept, discard, pending};
use crate::actions::signup_flow::SignupNotice;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::Valid;
use crate::http::handlers::portal_custom_values::{PortalField, options};

/// Ciò che si aggiungerebbe alla scheda: solo dove è vuota.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PendingSignup {
    pub sent_at: DateTime<Utc>,
    pub person: SignupAdditions,
    pub fields: Vec<PortalField>,
    /// I valori di quei campi, per chiave.
    #[schema(value_type = Object)]
    pub values: Map<String, Value>,
    /// Le informative accettate, ancora in vigore e senza un consenso già dato.
    pub consents: Vec<SignupNotice>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PendingSignupAcceptance {
    /// `sent_at` dei dati mostrati: se nel frattempo ne sono arrivati altri, non si scrive niente.
    #[schema(value_type = DateTime<Utc>)]
    pub sent_at: laravel::time::Timestamp,
}

/// I dati della registrazione che chi accede può aggiungere alla sua scheda; `null` se non ce ne
/// sono. Basta l'accesso; la lettura di dati particolari resta nell'audit.
#[utoipa::path(get, path = "/portal/family-signup", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Option<PendingSignup>)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
) -> laravel::Result<Json<Option<PendingSignup>>> {
    let (tenant, locale) = (current.tenant.id, &current.tenant.default_locale);
    let Some(found) = pending(&state, tenant, locale, current.person_id).await? else {
        return Ok(Json(None));
    };
    let special: Vec<&str> = found
        .custom
        .iter()
        .filter(|(f, _)| f.privacy_class == PrivacyClass::Special)
        .map(|(f, _)| f.key.as_str())
        .collect();
    if !special.is_empty() {
        let what = json!({ "special_fields": special, "portal": true });
        log_read(current.id, current.person_id, what).await?;
    }
    let options = options(locale).await?;
    Ok(Json(Some(PendingSignup {
        sent_at: found.sent_at,
        person: found.person,
        fields: found
            .custom
            .iter()
            .map(|(f, _)| PortalField::new(f, &options))
            .collect(),
        values: found.custom.into_iter().map(|(f, v)| (f.key, v)).collect(),
        consents: found.consents,
    })))
}

/// Aggiunge alla propria scheda i dati della registrazione, solo dove è vuota, e registra i consensi.
#[utoipa::path(post, path = "/portal/family-signup", tag = "portal", request_body = PendingSignupAcceptance,
    security(("session" = [])),
    responses((status = 204, description = "Aggiunti"),
              (status = 400, body = ErrorBody, description = "`family_signup.replaced`: è arrivata un'altra registrazione, da rivedere"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(r): Valid<PendingSignupAcceptance>,
) -> laravel::Result<NoContent> {
    let (tenant, locale) = (current.tenant.id, &current.tenant.default_locale);
    accept(
        &state,
        tenant,
        locale,
        current.id,
        current.person_id,
        r.sent_at,
    )
    .await?;
    Ok(NoContent)
}

/// Scarta i dati della registrazione: la scheda resta com'è.
#[utoipa::path(delete, path = "/portal/family-signup", tag = "portal", security(("session" = [])),
    responses((status = 204, description = "Scartati")))]
pub async fn destroy(current: CurrentAccount) -> laravel::Result<NoContent> {
    discard(current.person_id).await?;
    Ok(NoContent)
}
