//! Le notifiche per email, col modello dell'ente se l'ha fatto: si parte dal testo di sistema
//! convertito, e da lì si modifica come gli altri modelli.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::actions::emails::{catalog, sample};
use crate::auth::CurrentAccount;
use crate::models::PersonPolicy;

/// Un dato che il testo di una notifica può usare.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Placeholder {
    /// Come si scrive: `name` diventa `{{ name }}`.
    pub name: String,
    pub description: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct EmailNotice {
    /// Il codice della notifica, anche codice del suo modello email.
    pub code: String,
    pub name: String,
    /// Quando parte e a chi.
    pub description: String,
    /// Versione del modello dell'ente; assente = testo di sistema.
    pub version: Option<i32>,
    /// I dati che oggetto e testo possono usare.
    pub placeholders: Vec<Placeholder>,
}

pub(crate) fn notice(locale: &str, code: &str, version: Option<i32>) -> EmailNotice {
    let t = |id: String| crate::i18n::t(locale, &id, &[]);
    let mut names: Vec<String> = sample(code).into_iter().map(|(k, _)| k).collect();
    // in ordine alfabetico, come quando la mappa di serde_json era ordinata (prima di Laravel)
    names.sort();
    names.extend(["subject".to_owned(), "org".to_owned()]);
    EmailNotice {
        code: code.to_owned(),
        name: t(format!("notice-{code}-name")),
        description: t(format!("notice-{code}-description")),
        version,
        placeholders: names
            .into_iter()
            .map(|n| Placeholder {
                description: t(format!("email-arg-{n}")),
                name: n,
            })
            .collect(),
    }
}

/// Le notifiche per email, con il modello dell'ente se l'ha fatto. Permesso `person.read`.
#[utoipa::path(get, path = "/email-notices", tag = "documents", security(("session" = [])),
    responses((status = 200, body = Vec<EmailNotice>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<EmailNotice>>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    let versions = crate::actions::data::email_notices::versions().await?;
    let locale = &current.tenant.default_locale;
    let mut list: Vec<EmailNotice> = catalog()
        .into_iter()
        .map(|code| notice(locale, code, versions.get(code).copied()))
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Json(list))
}
