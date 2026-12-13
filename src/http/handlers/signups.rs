//! Attivazione self-service (analisi §13): chi si iscrive dal sito della piattaforma crea l'ente in
//! prova con il suo indirizzo, l'amministratore e l'entità giuridica, accettando l'accordo sul
//! trattamento dei dati (DPA). Da lì entra nel suo back-office e incassa: il collegamento a Stripe e
//! il resto della configurazione li fa dall'ente.

use axum::http::HeaderMap;
use laravel::http::Created;
use laravel::prelude::Inject;
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::actions::signups::{self, DPA_VERSION};
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::SignupInvalid(why.into())
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct SignupInput {
    /// Il nome dell'ente, come lo vedono le famiglie.
    pub name: String,
    /// L'indirizzo: `<slug>.<dominio della piattaforma>`.
    pub slug: String,
    /// `asd`, `ssd`, `aps`, `odv`, `ets`, `other`.
    pub legal_form: String,
    /// Codice fiscale dell'entità giuridica (11 cifre).
    pub tax_code: String,
    pub first_name: String,
    pub last_name: String,
    #[validate(max_length(254).message("auth.email_too_long"))]
    pub email: String,
    #[validate(max_length(200).message("auth.password_too_long"))]
    pub password: String,
    /// Accetta l'accordo sul trattamento dei dati nella versione `DPA_VERSION`.
    pub accept_dpa: bool,
    /// Profilo da cui partire (`sport`, `banda`, `aps`, `oratorio`): configurazione pronta.
    pub profile: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Signup {
    pub slug: String,
    /// Dove accedere al nuovo back-office.
    pub login_url: String,
}

/// Crea un ente nuovo in prova con il suo amministratore. Pubblica.
#[utoipa::path(post, path = "/platform/signup", tag = "platform", request_body = SignupInput,
    responses((status = 201, body = Signup), (status = 400, body = ErrorBody), (status = 409, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    headers: HeaderMap,
    // solo JSON (415 altrimenti), come prima: un modulo di un altro sito non arriva fin qui
    Valid(s): Valid<SignupInput>,
) -> laravel::Result<Created<Signup>> {
    let new = signups::NewTenant {
        name: &s.name,
        slug: &s.slug,
        legal_form: &s.legal_form,
        tax_code: &s.tax_code,
        first_name: &s.first_name,
        last_name: &s.last_name,
        email: &s.email,
    };
    let (slug, email) = signups::check(&new)?;
    if !s.accept_dpa {
        return Err(invalid("serve l'accettazione dell'accordo sul trattamento dei dati").into());
    }
    if s.password.chars().count() < 12 {
        return Err(invalid("password di almeno 12 caratteri").into());
    }
    let profile = s.profile.as_deref().filter(|p| !p.is_empty());
    if profile.is_some_and(|p| !crate::actions::profiles::exists(p)) {
        return Err(invalid("profilo sconosciuto").into());
    }

    // l'ente nasce tutto o niente: transazione di Laravel, con l'ente impostato appena creato
    let _tenant = crate::sql::savepoint(async || -> Result<Uuid, AppError> {
        let (tenant, person, account) =
            signups::create(&new, &slug, &email, Some(DPA_VERSION), Some(&s.password)).await?;
        tracing::info!(tenant = %tenant, slug, "ente attivato dal sito");
        if let Some(profile) = profile {
            let current = crate::auth::CurrentAccount {
                id: account,
                person_id: person,
                tenant: crate::tenancy::by_id(tenant)
                    .await?
                    .ok_or(AppError::NotFound)?,
                two_factor_setup_required: false,
            };
            crate::actions::profiles::install(&state, &current, profile).await?;
        }
        Ok(tenant)
    })
    .await?;

    let scheme = if state.secure_cookies {
        "https"
    } else {
        "http"
    };
    let port = crate::tenancy::link_port(&headers);
    Ok(Created(Signup {
        login_url: format!("{scheme}://{slug}.{}{port}/login", state.base_domain),
        slug,
    }))
}
