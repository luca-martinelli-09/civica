use laravel::model::{MorphTo, MorphType, model, morph};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::{Asset, Expense, Injury, Party, PersonDocument, Project, Task};

/// I modelli che hanno allegati o immagini: i nomi sono quelli di `media.model_type`.
#[morph]
pub enum Mediable {
    PersonDocument(PersonDocument),
    Asset(Asset),
    Expense(Expense),
    Task(Task),
    Project(Project),
    /// Le foto di persone e organizzazioni.
    Party(Party),
    Injury(Injury),
}

/// Un file di un modello, in una sua collezione (`actions::media`): il contenuto è cifrato sul
/// disco di Laravel (`files`), qui il percorso.
#[model(table = "media")]
pub struct Media {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub model_type: MorphType<Mediable>,
    pub model_id: Uuid,
    pub collection: String,
    pub file_name: String,
    pub content_type: String,
    /// Nulla nei giustificativi delle spese caricati prima che si contasse.
    pub size_bytes: Option<i32>,
    /// Nulla anche nei file di beni e cose da fare copiati dalle tabelle vecchie.
    pub sha256: Option<String>,
    /// I byte sono cifrati anche con la chiave del documento particolare (art. 9).
    #[default]
    pub encrypted: bool,
    #[default]
    pub custom_properties: serde_json::Value,
    pub path: String,
    pub uploaded_by_account_id: Option<Uuid>,
    #[default]
    pub created_at: Timestamp,

    #[morph_to]
    pub model: MorphTo<Mediable>,
}
