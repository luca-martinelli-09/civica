use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::actions::branding::INK;

/// Identità visiva di un'entità giuridica: colori e immagini (logo, firme) per impronta.
#[model(table = "branding")]
pub struct Branding {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub logo_sha256: Option<String>,
    #[default]
    pub primary_color: String,
    #[default]
    pub secondary_color: String,
    pub president_signature_sha256: Option<String>,
    pub secretary_signature_sha256: Option<String>,
    #[default]
    pub updated_at: Timestamp,
}

impl Branding {
    /// Il colore scelto per l'entità; `None` = segue quello dell'ente (`site_theme::paper_color`).
    // shortcut: «segue l'ente» è l'inchiostro predefinito della colonna, quindi non si può scegliere proprio #1f1d1a; colonna annullabile se servisse
    pub fn own_color(&self) -> Option<&str> {
        Some(self.primary_color.as_str()).filter(|c| *c != INK)
    }
}
