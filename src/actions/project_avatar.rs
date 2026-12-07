//! Colore e icona di un progetto: i valori ammessi.

use crate::error::AppError;

/// Le icone di Lucide (nome in kebab-case, come i file di `@lucide/svelte`) fra cui scegliere.
// `music` non c'è nella versione installata di Lucide: al suo posto `list-music`.
pub const ICONS: &[&str] = &[
    "list-music",
    "drum",
    "guitar",
    "piano",
    "mic",
    "trophy",
    "dumbbell",
    "bike",
    "volleyball",
    "calendar",
    "megaphone",
    "tent",
    "book-open",
    "graduation-cap",
    "heart",
    "users",
    "star",
    "flag",
    "camera",
    "palette",
    "utensils",
    "bus",
    "map",
    "church",
    "tree-pine",
    "sun",
    "gift",
    "ticket",
    "wrench",
    "hammer",
    "briefcase",
    "clipboard-list",
    "euro",
    "handshake",
    "lightbulb",
    "rocket",
    "shield",
    "sparkles",
    "theater",
    "party-popper",
];

/// `#rrggbb` con le cifre minuscole (come il vincolo `project_color_check`).
pub fn check_color(color: &str) -> Result<(), AppError> {
    let hex = color.strip_prefix('#').unwrap_or("");
    let ok = hex.len() == 6 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    ok.then_some(()).ok_or(AppError::ProjectColorInvalid)
}

pub fn check_icon(icon: &str) -> Result<(), AppError> {
    ICONS
        .contains(&icon)
        .then_some(())
        .ok_or(AppError::ProjectIconInvalid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colore_minuscolo_di_sei_cifre() {
        assert!(check_color("#1a2b3c").is_ok());
        for bad in ["#1A2B3C", "red", "#123", "1a2b3c", "#1a2b3cc", "#1a2b3g"] {
            assert!(check_color(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn icone_note() {
        assert!(check_icon("drum").is_ok());
        assert!(check_icon("nope").is_err());
    }
}
