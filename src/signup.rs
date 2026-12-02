//! Attivazione self-service (analisi §13): chi si iscrive dal sito della piattaforma crea l'ente in
//! prova con il suo indirizzo, l'amministratore e l'entità giuridica, accettando l'accordo sul
//! trattamento dei dati (DPA). Da lì entra nel suo back-office e incassa: il collegamento a Stripe e
//! il resto della configurazione li fa dall'ente.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use laravel::model::create;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::error::{AppError, ErrorBody};
use crate::models;

/// La versione dell'accordo sul trattamento dei dati che si accetta oggi.
pub const DPA_VERSION: &str = "2026-11";

/// Indirizzi che non possono essere di un ente.
const RESERVED: &[&str] = &[
    "www", "api", "app", "admin", "console", "mail", "smtp", "status", "help", "supporto", "docs",
    "static",
];

fn invalid(why: impl Into<String>) -> AppError {
    AppError::SignupInvalid(why.into())
}

#[derive(Deserialize, utoipa::ToSchema)]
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
    pub email: String,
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
pub async fn signup(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(s): Json<SignupInput>,
) -> Result<(StatusCode, Json<Signup>), AppError> {
    let slug = s.slug.trim().to_lowercase();
    let valid_slug = (3..=30).contains(&slug.len())
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && !RESERVED.contains(&slug.as_str());
    if !valid_slug {
        return Err(invalid(
            "indirizzo: 3–30 lettere minuscole, cifre o trattini",
        ));
    }
    if !s.accept_dpa {
        return Err(invalid(
            "serve l'accettazione dell'accordo sul trattamento dei dati",
        ));
    }
    if s.name.trim().is_empty() || s.first_name.trim().is_empty() || s.last_name.trim().is_empty() {
        return Err(invalid("nomi"));
    }
    if !["asd", "ssd", "aps", "odv", "ets", "other"].contains(&s.legal_form.as_str()) {
        return Err(invalid("forma giuridica"));
    }
    let tax_code = s.tax_code.trim();
    if tax_code.len() != 11 || !tax_code.chars().all(|c| c.is_ascii_digit()) {
        return Err(invalid("codice fiscale dell'ente: 11 cifre"));
    }
    let email = s.email.trim().to_lowercase();
    if !email.contains('@') || email.len() < 5 {
        return Err(invalid("email"));
    }
    if s.password.chars().count() < 12 {
        return Err(invalid("password di almeno 12 caratteri"));
    }
    let profile = s.profile.as_deref().filter(|p| !p.is_empty());
    if profile.is_some_and(|p| !crate::actions::profiles::exists(p)) {
        return Err(invalid("profilo sconosciuto"));
    }

    // l'ente nasce tutto o niente: transazione di Laravel, con l'ente impostato appena creato
    let _tenant = crate::sql::savepoint(async || -> Result<Uuid, AppError> {
        // SQL: `on conflict do nothing returning` sull'indirizzo, in una sola istruzione
        let tenant: Option<Uuid> = crate::sql::query(
            "insert into platform.tenant (slug, name, status, dpa_accepted_at, dpa_version)
         values ($1, $2, 'active', now(), $3) on conflict (slug) do nothing returning id",
        )
        .bind(&slug)
        .bind(s.name.trim())
        .bind(DPA_VERSION)
        .scalar_optional()
        .await?;
        let tenant = tenant.ok_or(AppError::SlugTaken)?;
        // SQL: `set_config` del gancio della RLS sull'ente appena creato
        crate::sql::query(
        "select set_config('app.tenant_id', $1, true), set_config('timezone', 'Europe/Rome', true)",
    )
    .bind(tenant.to_string()).exec()
    .await?;
        let person = create!(models::Person {
            first_name: s.first_name.trim(),
            last_name: s.last_name.trim(),
            email: Some(email.clone()),
        })
        .await?
        .id;
        // la password in bcrypt, come `auth::hash_password`
        let account = create!(models::Account {
            person_id: person,
            email: &email,
            password: &s.password,
            status: "active",
        })
        .await?
        .id;
        let admin = create!(models::Role {
            key: "admin",
            name_i18n: serde_json::json!({ "it": "Amministratore", "en": "Administrator" }),
            is_system: true,
        })
        .await?;
        create!(models::RoleAssignment {
            account_id: account,
            role_id: admin.id,
        })
        .await?;
        create!(models::LegalEntity {
            code: "principale",
            name: s.name.trim(),
            legal_form: &s.legal_form,
            tax_code: tax_code,
        })
        .await?;
        tracing::info!(tenant = %tenant, slug, "ente attivato dal sito");
        if let Some(profile) = profile {
            let current = crate::auth::CurrentAccount {
                id: account,
                person_id: person,
                tenant: crate::tenancy::by_id(tenant)
                    .await?
                    .ok_or(AppError::NotFound)?,
                two_factor_setup_required: false,
                operator_id: None,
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
    Ok((
        StatusCode::CREATED,
        Json(Signup {
            login_url: format!("{scheme}://{slug}.{}{port}/login", state.base_domain),
            slug,
        }),
    ))
}
