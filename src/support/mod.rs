//! Valori condivisi fra i moduli.

pub mod time;

/// Versione del formato dei file esportati (backup dell'ente, configurazione, esportazioni dei
/// dati): 2 = ogni istante è in UTC senza fuso (`timestamp`), intervalli come interi, array jsonb.
pub const EXPORT_FORMAT: u32 = 2;

/// `true`, il predefinito dei campi booleani che mancano (`#[serde(default = "crate::support::yes")]`).
pub fn yes() -> bool {
    true
}
