//! Valori condivisi fra i moduli.

pub mod money;
pub mod time;
pub mod yaml;

/// Versione del formato dei file esportati (backup dell'ente, configurazione, esportazioni dei
/// dati): 2 = ogni istante è in UTC senza fuso (`timestamp`), intervalli come interi, array jsonb;
/// 3 = allegati e immagini nella tabella `media`.
pub const EXPORT_FORMAT: u32 = 3;

/// `true`, il predefinito dei campi booleani che mancano (`#[serde(default = "crate::support::yes")]`).
pub fn yes() -> bool {
    true
}
