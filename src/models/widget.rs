use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::auth::CurrentAccount;
use crate::permissions::DOMAIN_MANAGE;

/// Lo stile di un widget: colori, angoli e carattere.
#[derive(
    serde::Serialize,
    serde::Deserialize,
    Clone,
    Debug,
    PartialEq,
    laravel::db::Json,
    utoipa::ToSchema,
)]
#[serde(default)]
pub struct WidgetStyle {
    /// Pulsanti e scelte, `#rrggbb`.
    pub primary: String,
    /// Sfondo della pagina, `#rrggbb`.
    pub background: String,
    /// `none`, `small`, `medium` o `large`.
    pub radius: String,
    /// `sans`, `serif` o `system` (quello del sito che lo ospita, se il sito lo eredita).
    pub font: String,
    /// Mostra il titolo sopra il contenuto.
    pub title: bool,
}

impl Default for WidgetStyle {
    fn default() -> Self {
        Self {
            primary: "#161616".into(),
            background: "#ffffff".into(),
            radius: "medium".into(),
            font: "sans".into(),
            title: false,
        }
    }
}

/// Widget per i siti dell'ente: attività o spazi da prenotare, con il suo stile.
#[model(table = "widget")]
pub struct Widget {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub target: Option<String>,
    #[default]
    pub style: WidgetStyle,
    #[default]
    pub created_at: Timestamp,
}

/// Sito autorizzato a mostrare i widget (`https://www.esempio.it`).
#[model(table = "widget_origin")]
pub struct WidgetOrigin {
    #[default]
    pub tenant_id: Uuid,
    #[key]
    pub origin: String,
}

pub struct WidgetPolicy;

#[policy]
impl WidgetPolicy {
    /// Widget e siti autorizzati.
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(DOMAIN_MANAGE).await
    }
}
