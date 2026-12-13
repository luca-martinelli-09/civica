//! Le query di `http::handlers::sent_email_resends`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// L'origine (`fiscal_document` o `estimate`, id) di un messaggio dal registro degli invii dei
/// documenti; `None` se il messaggio non è un invio di documento.
pub async fn logged_source(message: Uuid) -> laravel::Result<Option<(String, Uuid)>> {
    // SQL: il registro degli invii, per i messaggi scritti prima dell'origine
    crate::sql::query(
        "select case when fiscal_document_id is not null then 'fiscal_document' else 'estimate' end,
                    coalesce(fiscal_document_id, estimate_id)
             from document_email where message_id = $1",
    )
    .bind(message)
    .optional::<(String, Uuid)>()
    .await
}

/// Il messaggio accodato da un invio di documento.
pub async fn message_of(document_email: Uuid) -> laravel::Result<Uuid> {
    // SQL: il messaggio accodato dall'invio
    crate::sql::query("select message_id from document_email where id = $1")
        .bind(document_email)
        .scalar_one()
        .await
}
