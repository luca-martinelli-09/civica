//! Widget per i siti dell'ente (analisi F5): le pagine /widget/… si mostrano in un iframe solo dai
//! siti autorizzati. L'elenco lo legge il server delle pagine per l'intestazione `frame-ancestors`,
//! che il browser applica: su un sito non autorizzato il widget non si apre.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::model::row;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{WidgetOrigin, WidgetPolicy};

/// Origine valida: schema http o https, host e porta facoltativa, niente percorso. In minuscolo.
pub fn normalize(origin: &str) -> Option<String> {
    let o = origin.trim().trim_end_matches('/').to_lowercase();
    let rest = o
        .strip_prefix("https://")
        .or_else(|| o.strip_prefix("http://"))?;
    let (host, port) = rest.split_once(':').unwrap_or((rest, ""));
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    let port_ok = port.is_empty() || (port.len() <= 5 && port.chars().all(|c| c.is_ascii_digit()));
    (host_ok && port_ok).then_some(o)
}

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, utoipa::ToSchema)]
pub struct WidgetOrigins {
    /// Es. `https://www.bandadisona.it`.
    pub origins: Vec<String>,
}

pub(crate) async fn load() -> Result<Vec<String>, AppError> {
    Ok(WidgetOrigin::query()
        .order_by(WidgetOrigin::origin)
        .pluck(WidgetOrigin::origin)
        .await?)
}

/// Siti che possono mostrare i widget. Permesso `domain.manage`.
#[utoipa::path(get, path = "/widget-origins", tag = "structure", security(("session" = [])),
    responses((status = 200, body = WidgetOrigins)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<WidgetOrigins>> {
    current.authorize(WidgetPolicy::manage, ()).await?;
    let origins = load().await?;
    Ok(Json(WidgetOrigins { origins }))
}

/// Sostituisce i siti autorizzati. Permesso `domain.manage`.
#[utoipa::path(put, path = "/widget-origins", tag = "structure", request_body = WidgetOrigins,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`domain.invalid`")))]
pub async fn update(
    current: CurrentAccount,
    Valid(w): Valid<WidgetOrigins>,
) -> laravel::Result<NoContent> {
    let mut origins: Vec<String> = w
        .origins
        .iter()
        .filter(|o| !o.trim().is_empty())
        .map(|o| normalize(o).ok_or(AppError::DomainInvalid))
        .collect::<Result<_, _>>()?;
    current.authorize(WidgetPolicy::manage, ()).await?;
    WidgetOrigin::query().delete().await?;
    origins.sort();
    origins.dedup();
    if !origins.is_empty() {
        WidgetOrigin::insert(
            origins
                .into_iter()
                .map(|origin| row!(WidgetOrigin { origin })),
        )
        .await?;
    }
    Ok(NoContent)
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn origini_dei_siti() {
        assert_eq!(
            normalize(" https://WWW.Banda.it/ "),
            Some("https://www.banda.it".into())
        );
        assert_eq!(
            normalize("http://localhost:8099"),
            Some("http://localhost:8099".into())
        );
        assert_eq!(
            normalize("https://banda.it/pagina"),
            None,
            "niente percorso"
        );
        assert_eq!(normalize("ftp://banda.it"), None);
        assert_eq!(normalize("https://banda.it:abc"), None);
    }
}
