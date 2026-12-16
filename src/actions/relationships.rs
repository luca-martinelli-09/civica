//! Rapporti con l'ente fuori dalle richieste: l'entità dei campi personalizzati e i nomi tradotti.

/// L'entità dei campi personalizzati dei rapporti.
pub(crate) const ENTITY: &str = "relationship";
/// Il nome nella lingua `$1` dal jsonb `name_i18n`.
pub(crate) const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";
