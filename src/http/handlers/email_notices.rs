//! Le notifiche per email, col modello dell'ente se l'ha fatto: si parte dal testo di sistema
//! convertito, e da lì si modifica come gli altri modelli.

use std::collections::HashMap;

use laravel::db::{self, col};
use laravel::http::{Json, NoContent};
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;

use crate::actions::emails::{EMAIL_LAYOUT, catalog, default_sources, sample};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{DocumentTemplate, DocumentTemplatePolicy, PersonPolicy};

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

fn notice(locale: &str, code: &str, version: Option<i32>) -> EmailNotice {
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
    let versions: HashMap<String, i32> = db::table("document_template")
        .select(("code", col("version").max().alias("version")))
        .filter(col("kind").eq("email"))
        .group_by(["code"])
        .get::<(String, i32)>()
        .await?
        .into_iter()
        .collect();
    let locale = &current.tenant.default_locale;
    let mut list: Vec<EmailNotice> = catalog()
        .into_iter()
        .map(|code| notice(locale, code, versions.get(code).copied()))
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Json(list))
}

/// Fa il modello email di una notifica dal testo di sistema, nel template email di base: da lì si
/// modifica come gli altri modelli. Permesso `template.code`.
#[utoipa::path(post, path = "/email-notices/{code}/customize", tag = "documents", params(("code" = String, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Fatto (o c'era già)"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn customize(
    current: CurrentAccount,
    Params(code): Params<String>,
) -> laravel::Result<NoContent> {
    current.authorize(DocumentTemplatePolicy::code, ()).await?;
    crate::actions::document_templates::ensure_defaults().await?;
    if crate::actions::emails::WRITTEN_BY_SENDER.contains(&code.as_str()) {
        return Err(AppError::NotFound.into());
    }
    let (subject, html) =
        default_sources(&current.tenant.default_locale, &code).ok_or(AppError::NotFound)?;
    let info = notice(&current.tenant.default_locale, &code, None);
    let missing = !DocumentTemplate::query()
        .filter(DocumentTemplate::code.eq(&code))
        .exists()
        .await?;
    if missing {
        create!(DocumentTemplate {
            code: &code,
            kind: "email",
            version: 1,
            name: &info.name,
            subject,
            html,
            parent_code: EMAIL_LAYOUT,
            created_by_account_id: current.id,
            description: &info.description,
        })
        .await?;
    }
    Ok(NoContent)
}
