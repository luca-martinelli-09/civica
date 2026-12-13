//! Le query di `http::handlers::invoice_drafts`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::invoices::InvoiceLine;
use crate::error::AppError;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct InvoiceDraft {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub party_id: Uuid,
    pub party_name: Option<String>,
    #[sqlx(json)]
    pub lines: Vec<InvoiceLine>,
    pub tax_regime: Option<String>,
    pub total_cents: i64,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub updated_at: DateTime<Utc>,
}

const DRAFTS: &str = "select x.id, x.legal_entity_id, coalesce(x.person_id, x.organization_id) as party_id,
            (select s.display_name from party s where s.id = coalesce(x.person_id, x.organization_id)) as party_name,
            x.lines, x.tax_regime, x.total_cents, x.updated_at
     from invoice_draft x";

/// Una bozza col destinatario; `NotFound` se non c'è.
pub async fn find(id: Uuid) -> Result<InvoiceDraft, AppError> {
    // SQL: il destinatario dalla coppia (sottoquery), come nell'elenco
    crate::sql::query_built(&format!("{DRAFTS} where x.id = $1"))
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)
}

/// Le bozze dell'ente, dalle ultime modificate.
pub async fn list() -> laravel::Result<Vec<InvoiceDraft>> {
    // SQL: l'elenco delle bozze
    crate::sql::query_built(&format!("{DRAFTS} order by x.updated_at desc"))
        .all()
        .await
}
