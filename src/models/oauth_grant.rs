use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// L'autorizzazione data da un account a un client MCP (OAuth): i suoi token valgono finché non
/// è revocata.
#[model(table = "oauth_grant")]
pub struct OauthGrant {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub client_id: Uuid,
    pub account_id: Uuid,
    pub scope: String,
    #[default]
    pub created_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
}
