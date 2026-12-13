//! Le query di `http::handlers::home_layout`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Salva i widget della home di un account (`None` torna al predefinito).
pub async fn save_widgets(account: Uuid, widgets: Option<Vec<String>>) -> laravel::Result<()> {
    // SQL: `home_widgets` è un array jsonb, che il query builder non lega
    crate::sql::query("update account set home_widgets = $2 where id = $1")
        .bind(account)
        .bind(widgets.map(|w| serde_json::json!(w)))
        .exec()
        .await?;
    Ok(())
}
