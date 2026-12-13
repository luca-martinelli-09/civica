//! Un ente nuovo col suo primo amministratore: dall'attivazione self-service sul sito della
//! piattaforma (handler `signups`) e dalla console (`platform_tenants`).

use laravel::model::create;
use uuid::Uuid;

use crate::error::AppError;
use crate::models;
use crate::sql::Fetch as _;

/// La versione dell'accordo sul trattamento dei dati che si accetta oggi.
pub const DPA_VERSION: &str = "2026-11";

/// Indirizzi che non possono essere di un ente.
const RESERVED: &[&str] = &[
    "www", "api", "app", "admin", "console", "mail", "smtp", "status", "help", "supporto", "docs",
    "static",
];

/// Le forme giuridiche dell'entità principale.
pub const LEGAL_FORMS: &[&str] = &["asd", "ssd", "aps", "odv", "ets", "other"];

/// I dati di un ente nuovo e del suo primo amministratore.
pub struct NewTenant<'a> {
    pub name: &'a str,
    pub slug: &'a str,
    pub legal_form: &'a str,
    pub tax_code: &'a str,
    pub first_name: &'a str,
    pub last_name: &'a str,
    pub email: &'a str,
}

fn invalid(why: &str) -> AppError {
    AppError::SignupInvalid(why.into())
}

/// Controlla i dati; restituisce indirizzo ed email normalizzati.
pub fn check(t: &NewTenant<'_>) -> Result<(String, String), AppError> {
    let slug = t.slug.trim().to_lowercase();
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
    if t.name.trim().is_empty() || t.first_name.trim().is_empty() || t.last_name.trim().is_empty() {
        return Err(invalid("nomi"));
    }
    if !LEGAL_FORMS.contains(&t.legal_form) {
        return Err(invalid("forma giuridica"));
    }
    let tax_code = t.tax_code.trim();
    if tax_code.len() != 11 || !tax_code.chars().all(|c| c.is_ascii_digit()) {
        return Err(invalid("codice fiscale dell'ente: 11 cifre"));
    }
    let email = t.email.trim().to_lowercase();
    if !email.contains('@') || email.len() < 5 {
        return Err(invalid("email"));
    }
    Ok((slug, email))
}

/// Crea l'ente, il ruolo di sistema, l'entità giuridica principale e l'account del primo
/// amministratore: attivo con la password, altrimenti invitato (l'invito lo manda chi chiama).
/// Va chiamata in una transazione (`sql::savepoint`): lascia impostato l'ente nuovo.
/// Restituisce ente, persona e account.
pub async fn create(
    t: &NewTenant<'_>,
    slug: &str,
    email: &str,
    dpa_version: Option<&str>,
    password: Option<&str>,
) -> Result<(Uuid, Uuid, Uuid), AppError> {
    // SQL: `on conflict do nothing returning` sull'indirizzo, in una sola istruzione
    let tenant: Option<Uuid> = crate::sql::query(
        "insert into platform.tenant (slug, name, status, dpa_accepted_at, dpa_version)
         values ($1, $2, 'active', case when $3::text is null then null else now() end, $3)
         on conflict (slug) do nothing returning id",
    )
    .bind(slug)
    .bind(t.name.trim())
    .bind(dpa_version)
    .scalar_optional()
    .await?;
    let tenant = tenant.ok_or(AppError::SlugTaken)?;
    // SQL: `set_config` del gancio della RLS sull'ente appena creato
    crate::sql::query("select set_config('app.tenant_id', $1, true)")
        .bind(tenant.to_string())
        .exec()
        .await?;
    let person = create!(models::Person {
        first_name: t.first_name.trim(),
        last_name: t.last_name.trim(),
        email: Some(email.to_owned()),
    })
    .await?
    .id;
    let account = match password {
        // la password in bcrypt, come `auth::hash_password`
        Some(password) => {
            create!(models::Account {
                person_id: person,
                email: email,
                password: password,
                status: "active",
            })
            .await?
            .id
        }
        None => crate::actions::accounts::invited(person, email).await?,
    };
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
        name: t.name.trim(),
        legal_form: t.legal_form,
        tax_code: t.tax_code.trim(),
    })
    .await?;
    // la lingua predefinita di un ente nuovo
    crate::actions::tenant_defaults::create("it").await?;
    Ok((tenant, person, account))
}
