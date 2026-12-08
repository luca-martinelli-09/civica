//! Tipi di consenso dell'ente. I cinque di sempre restano nel codice con i valori di partenza; la
//! tabella `consent_kind` tiene solo i tipi aggiunti dall'ente e le modifiche ai cinque (nome,
//! obbligatorietà, archiviazione). Così un ente nuovo non va preparato.

use serde::Serialize;

use crate::error::AppError;
use crate::sql::Fetch as _;

/// I tipi di sempre: codice e obbligatorietà di partenza (per iscriversi dal portale).
pub const BUILTIN: [(&str, bool); 5] = [
    ("privacy", true),
    ("images", false),
    ("regulation", true),
    ("marketing", false),
    ("code_of_conduct", false),
];

pub fn is_builtin(code: &str) -> bool {
    BUILTIN.iter().any(|(c, _)| *c == code)
}

/// Un tipo di consenso dell'elenco effettivo dell'ente.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ConsentKind {
    pub code: String,
    /// Assente per un tipo di sempre non rinominato: si usa la traduzione.
    pub name: Option<String>,
    /// Da accettare per iscriversi dal portale.
    pub required: bool,
    /// Non si chiede più: niente portale né informative nuove.
    pub archived: bool,
    /// Uno dei cinque tipi di sempre.
    pub builtin: bool,
}

/// L'elenco effettivo: i cinque di sempre nell'ordine di `BUILTIN`, ciascuno con la sua riga
/// sovrapposta se c'è, poi i tipi dell'ente per data di creazione.
pub async fn all(locale: &str) -> Result<Vec<ConsentKind>, AppError> {
    // SQL: il nome dal jsonb nella lingua data, altrimenti nella prima che c'è
    let rows: Vec<(String, Option<String>, bool, bool)> = crate::sql::query(
        "select code, coalesce(name_i18n ->> $1, (select value from jsonb_each_text(name_i18n) limit 1)),
                required, archived_at is not null
         from consent_kind order by created_at, code",
    )
    .bind(locale)
    .all()
    .await?;
    let row = |code: &str| rows.iter().find(|r| r.0 == code);
    let builtin = BUILTIN.iter().map(|&(code, required)| match row(code) {
        Some((_, name, required, archived)) => ConsentKind {
            code: code.into(),
            name: name.clone(),
            required: *required,
            archived: *archived,
            builtin: true,
        },
        None => ConsentKind {
            code: code.into(),
            name: None,
            required,
            archived: false,
            builtin: true,
        },
    });
    let own = rows
        .iter()
        .filter(|r| !is_builtin(&r.0))
        .map(|(code, name, required, archived)| ConsentKind {
            code: code.clone(),
            name: name.clone(),
            required: *required,
            archived: *archived,
            builtin: false,
        });
    Ok(builtin.chain(own).collect())
}
