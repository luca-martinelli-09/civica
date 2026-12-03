//! Valori condivisi fra i moduli.

pub mod time;

/// `true`, il predefinito dei campi booleani che mancano (`#[serde(default = "crate::support::yes")]`).
pub fn yes() -> bool {
    true
}
