use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::auth::CurrentAccount;
use crate::permissions::DOMAIN_MANAGE;
use crate::widgets::WidgetStyle;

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
