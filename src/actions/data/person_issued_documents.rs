//! Le query di `http::handlers::person_issued_documents`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::signatures;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct IssuedDocument {
    pub id: Uuid,
    pub template_name: String,
    pub template_version: i32,
    pub verification_code: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub issued_at: DateTime<Utc>,
    #[serde(skip)]
    pub person_id: Option<Uuid>,
    /// Regola delle firme, se il modello la chiede e la persona è minorenne.
    #[serde(skip)]
    pub signature_rule: Option<String>,
    #[sqlx(skip)]
    pub signatures: signatures::DocumentSignatures,
}

const ISSUED_COLUMNS: &str = "d.id, t.name as template_name, t.version as template_version, d.verification_code, d.issued_at,
    d.person_id, case when (select p.birth_date from person p where p.tenant_id = d.tenant_id and p.id = d.person_id)
                           > (now() at time zone 'Europe/Rome')::date - interval '18 years' then t.guardian_signature_rule end as signature_rule";

/// I documenti emessi a una persona, dal più recente (senza le firme).
pub async fn list(person: Uuid) -> laravel::Result<Vec<IssuedDocument>> {
    // SQL: join col modello, firme dei tutori solo per i minorenni (età dal database)
    crate::sql::query_built(&format!(
        "select {ISSUED_COLUMNS} from issued_document d
         join document_template t on t.tenant_id = d.tenant_id and t.id = d.document_template_id
         where d.person_id = $1 order by d.issued_at desc"
    ))
    .bind(person)
    .all()
    .await
}

/// Un documento emesso (senza le firme).
pub async fn find(id: Uuid) -> laravel::Result<IssuedDocument> {
    // SQL: join col modello, firme dei tutori solo per i minorenni (età dal database)
    crate::sql::query_built(&format!(
        "select {ISSUED_COLUMNS} from issued_document d
         join document_template t on t.tenant_id = d.tenant_id and t.id = d.document_template_id where d.id = $1"
    ))
    .bind(id)
    .one()
    .await
}
