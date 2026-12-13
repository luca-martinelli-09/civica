//! L'ordine e la scelta dei widget della home di chi accede.

use crate::http::Valid;
use laravel::http::NoContent;

use crate::auth::CurrentAccount;
use crate::http::handlers::home::CATALOG;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct HomeLayout {
    /// I widget nell'ordine scelto; quelli assenti sono nascosti. Null torna al predefinito.
    pub widgets: Option<Vec<String>>,
}

/// Salva l'ordine e la scelta dei widget di chi accede.
#[utoipa::path(put, path = "/home/layout", tag = "home", request_body = HomeLayout,
    security(("session" = [])), responses((status = 204)))]
pub async fn update(
    current: CurrentAccount,
    Valid(l): Valid<HomeLayout>,
) -> laravel::Result<NoContent> {
    let widgets: Option<Vec<String>> = l.widgets.map(|w| {
        w.into_iter()
            .filter(|w| CATALOG.contains(&w.as_str()))
            .collect()
    });
    crate::actions::data::home_layout::save_widgets(current.id, widgets).await?;
    Ok(NoContent)
}
