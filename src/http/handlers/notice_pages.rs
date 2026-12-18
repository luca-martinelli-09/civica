//! Gli indirizzi pubblici delle informative: per entità e tipo, `/informative/<slug>` mostra la
//! versione in vigore e quelle precedenti, e la pagina trasparenza le elenca.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::data::notice_pages::{self as data, NoticePage};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{LegalEntity, NoticePolicy};

/// Gli indirizzi pubblici delle informative. Permesso `person.read`.
#[utoipa::path(get, path = "/notice-pages", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<NoticePage>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<NoticePage>>> {
    current.authorize(NoticePolicy::view_any, ()).await?;
    Ok(Json(data::all().await?))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NoticePageInput {
    pub legal_entity_id: Uuid,
    /// Codice del tipo di consenso (`GET /consent-kinds`).
    pub kind: String,
    /// Lettere minuscole, cifre e trattini, fino a 80 caratteri; `null` toglie l'informativa dalle
    /// pagine pubbliche.
    pub slug: Option<String>,
    /// L'ordine nella pagina trasparenza, dal più piccolo (a pari posizione per titolo); assente =
    /// resta quella che c'è.
    pub position: Option<i32>,
}

/// L'indirizzo è fatto di parole minuscole senza accenti separate da un trattino.
fn valid_slug(slug: &str) -> bool {
    slug.len() <= 80
        && !slug.is_empty()
        && slug.split('-').all(|w| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// Pubblica le informative di un tipo dell'entità all'indirizzo `/informative/<slug>`, con tutte le
/// versioni pubblicate, e le elenca nella pagina trasparenza; `slug: null` le toglie. Una bozza
/// non si vede mai. Permesso `structure.manage`.
#[utoipa::path(put, path = "/notice-pages", tag = "persons", request_body = NoticePageInput,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`notice_page.invalid`"),
              (status = 409, body = ErrorBody, description = "`notice_page.slug_taken`")))]
pub async fn update(
    current: CurrentAccount,
    Valid(p): Valid<NoticePageInput>,
) -> laravel::Result<NoContent> {
    current.authorize(NoticePolicy::create, ()).await?;
    let slug = p.slug.as_deref().map(str::trim);
    let kind_ok = crate::actions::consent_kinds::all("it")
        .await?
        .iter()
        .any(|k| k.code == p.kind);
    if !kind_ok
        || slug.is_some_and(|s| !valid_slug(s))
        || LegalEntity::find(p.legal_entity_id).await?.is_none()
    {
        return Err(AppError::NoticePageInvalid.into());
    }
    data::set(p.legal_entity_id, &p.kind, slug, p.position)
        .await
        .map_err(|e| match laravel::db::is_unique_violation(&e) {
            true => AppError::NoticePageSlugTaken,
            false => e.into(),
        })?;
    Ok(NoContent)
}

#[cfg(test)]
mod tests {
    #[test]
    fn indirizzi() {
        assert!(super::valid_slug("privacy-soci-2026"));
        for bad in [
            "",
            "Privacy",
            "privacy--soci",
            "-privacy",
            "privacy-",
            "perché",
            "a b",
        ] {
            assert!(!super::valid_slug(bad), "{bad}");
        }
    }
}
