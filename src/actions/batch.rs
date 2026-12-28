//! Le azioni in blocco degli elenchi: la stessa azione su più record, ognuno nel suo savepoint.
//! Un record che non si può trattare (un errore di dominio, 4xx) si salta col suo codice e non
//! lascia scritture a metà; un errore del server annulla tutto.

use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;

/// Record al massimo in un'azione in blocco.
pub const MAX_ITEMS: usize = 500;

#[derive(Serialize, serde::Deserialize, utoipa::ToSchema, Debug)]
pub struct SkippedItem {
    pub id: Uuid,
    /// Il codice dell'errore che l'azione avrebbe dato sul record da solo (`not_found`…).
    pub reason: String,
}

/// L'esito di un'azione in blocco: i record trattati e quelli saltati, col perché.
#[derive(Serialize, utoipa::ToSchema, Debug, Default)]
pub struct BatchOutcome {
    pub done: Vec<Uuid>,
    pub skipped: Vec<SkippedItem>,
}

/// Gli id senza doppioni, nell'ordine dato: almeno uno, al più [`MAX_ITEMS`].
pub fn ids(ids: &[Uuid]) -> Result<Vec<Uuid>, AppError> {
    let mut seen = std::collections::HashSet::new();
    let ids: Vec<Uuid> = ids.iter().copied().filter(|id| seen.insert(*id)).collect();
    if ids.is_empty() {
        return Err(AppError::BulkChangeInvalid("bulk.target_empty"));
    }
    if ids.len() > MAX_ITEMS {
        return Err(AppError::BulkChangeInvalid("bulk.too_many"));
    }
    Ok(ids)
}

/// Esegue `work` su ogni id (senza doppioni, nell'ordine dato), al più [`MAX_ITEMS`].
pub async fn each<F>(
    ids: &[Uuid],
    mut work: impl FnMut(Uuid) -> F,
) -> Result<BatchOutcome, AppError>
where
    F: Future<Output = Result<(), AppError>> + Send,
{
    let ids = self::ids(ids)?;
    let mut out = BatchOutcome::default();
    for id in ids {
        let job = work(id);
        match crate::sql::savepoint(async move || job.await).await {
            Ok(()) => out.done.push(id),
            Err(e) => match e.client_code() {
                Some(reason) => out.skipped.push(SkippedItem { id, reason }),
                None => return Err(e),
            },
        }
    }
    Ok(out)
}
