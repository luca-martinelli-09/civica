//! Le query SQL scritte a mano, sulla connessione predefinita di Laravel (`app_user`): entrano
//! nella transazione dell'ente aperta dal middleware o da `tenancy::run`, come i modelli e il
//! query builder, quindi la RLS vede solo l'ente. Si usano dove il query builder non basta
//! (CTE, funzioni di finestra, `jsonb`, ricerche per similarità); altrove modelli e builder.

use laravel::db::sqlx::postgres::PgRow;
use laravel::db::sqlx::{self, Decode, FromRow, Postgres, Row, Type};

pub type Query = laravel::db::Query<'static, Postgres>;

/// Una colonna `jsonb` letta in un tipo Rust (array di testi, di interi…) dove non basta `#[sqlx(json)]`.
pub use laravel::db::sqlx::types::Json as Jsonb;

/// Una query dal testo fisso (i valori si legano con `bind`).
pub fn query(sql: impl sqlx::SqlSafeStr) -> Query {
    laravel::db::default_connection_for::<Postgres>()
        .expect("la connessione predefinita è PostgreSQL")
        .query(sql)
}

/// Una query fuori dalla transazione della richiesta: resta anche se la richiesta finisce con un
/// errore (contatori dei limiti di frequenza, tentativi falliti).
pub fn query_outside(sql: impl sqlx::SqlSafeStr) -> Query {
    laravel::db::default_connection_for::<Postgres>()
        .expect("la connessione predefinita è PostgreSQL")
        .outside_transaction()
        .query(sql)
}

/// La connessione `owner` di Laravel (`app_owner`), fuori da ogni transazione aperta: per le righe
/// della piattaforma che `app_user` non può scrivere, e per backup e ripristino. Mai per i dati di
/// un ente.
pub fn owner() -> laravel::Result<laravel::db::Connection<Postgres>> {
    Ok(laravel::db::connection_for::<Postgres>("owner")?.outside_transaction())
}

/// Una query il cui testo si compone a runtime da parti fisse del codice (colonne, filtri,
/// ordinamenti da un elenco chiuso): mai testo dell'utente, che va sempre legato con `bind`.
pub fn query_built(sql: &str) -> Query {
    query(sqlx::AssertSqlSafe(sql.to_owned()))
}

/// I risultati tipizzati di una query.
// solo per i nostri tipi, nello stesso thread di Laravel: i limiti `Send` dei futuri non servono
#[allow(async_fn_in_trait)]
pub trait Fetch: Sized {
    /// Tutte le righe.
    async fn all<T: for<'r> FromRow<'r, PgRow>>(self) -> laravel::Result<Vec<T>>;
    /// La prima riga; nessuna riga è un errore (come `fetch_one`).
    async fn one<T: for<'r> FromRow<'r, PgRow>>(self) -> laravel::Result<T>;
    /// La prima riga, se c'è.
    async fn optional<T: for<'r> FromRow<'r, PgRow>>(self) -> laravel::Result<Option<T>>;
    /// La prima colonna della prima riga; nessuna riga è un errore.
    async fn scalar_one<T>(self) -> laravel::Result<T>
    where
        T: for<'r> Decode<'r, Postgres> + Type<Postgres>;
    /// La prima colonna della prima riga, se c'è una riga.
    async fn scalar_optional<T>(self) -> laravel::Result<Option<T>>
    where
        T: for<'r> Decode<'r, Postgres> + Type<Postgres>;
    /// La prima colonna di ogni riga.
    async fn scalar_all<T>(self) -> laravel::Result<Vec<T>>
    where
        T: for<'r> Decode<'r, Postgres> + Type<Postgres>;
    /// La prima riga così com'è; nessuna riga è un errore.
    async fn row(self) -> laravel::Result<PgRow>;
    /// Esegue la query e dice quante righe ha toccato.
    async fn exec(self) -> laravel::Result<u64>;
}

impl Fetch for Query {
    async fn all<T: for<'r> FromRow<'r, PgRow>>(self) -> laravel::Result<Vec<T>> {
        let rows = self.select().await?;
        Ok(rows.iter().map(T::from_row).collect::<Result<_, _>>()?)
    }

    async fn one<T: for<'r> FromRow<'r, PgRow>>(self) -> laravel::Result<T> {
        self.optional()
            .await?
            .ok_or_else(|| sqlx::Error::RowNotFound.into())
    }

    async fn optional<T: for<'r> FromRow<'r, PgRow>>(self) -> laravel::Result<Option<T>> {
        match self.select_one().await? {
            Some(row) => Ok(Some(T::from_row(&row)?)),
            None => Ok(None),
        }
    }

    async fn scalar_one<T>(self) -> laravel::Result<T>
    where
        T: for<'r> Decode<'r, Postgres> + Type<Postgres>,
    {
        self.scalar_optional()
            .await?
            .ok_or_else(|| sqlx::Error::RowNotFound.into())
    }

    async fn scalar_optional<T>(self) -> laravel::Result<Option<T>>
    where
        T: for<'r> Decode<'r, Postgres> + Type<Postgres>,
    {
        match self.select_one().await? {
            Some(row) => Ok(Some(row.try_get(0)?)),
            None => Ok(None),
        }
    }

    async fn scalar_all<T>(self) -> laravel::Result<Vec<T>>
    where
        T: for<'r> Decode<'r, Postgres> + Type<Postgres>,
    {
        let rows = self.select().await?;
        Ok(rows
            .iter()
            .map(|row| row.try_get(0))
            .collect::<Result<_, _>>()?)
    }

    async fn row(self) -> laravel::Result<PgRow> {
        self.select_one()
            .await?
            .ok_or_else(|| sqlx::Error::RowNotFound.into())
    }

    async fn exec(self) -> laravel::Result<u64> {
        Ok(self.statement().await?.rows_affected())
    }
}

/// Il vincolo del database violato da un errore, se è una violazione di vincolo.
pub fn constraint(error: &laravel::Error) -> Option<&str> {
    error
        .downcast_ref::<sqlx::Error>()
        .and_then(|e| e.as_database_error())
        .and_then(|e| e.constraint())
}

/// L'errore è una chiave esterna che punta a una riga che non c'è (o non è visibile all'ente).
pub fn is_foreign_key_violation(error: &laravel::Error) -> bool {
    error
        .downcast_ref::<sqlx::Error>()
        .and_then(|e| e.as_database_error())
        .is_some_and(|e| e.is_foreign_key_violation())
}

/// L'errore è un valore doppio su un indice unico.
pub fn is_unique_violation(error: &laravel::Error) -> bool {
    error
        .downcast_ref::<sqlx::Error>()
        .and_then(|e| e.as_database_error())
        .is_some_and(|e| e.is_unique_violation())
}

/// L'errore è "nessuna riga" (`one`, `scalar_one`).
pub fn is_row_not_found(error: &laravel::Error) -> bool {
    matches!(
        error.downcast_ref::<sqlx::Error>(),
        Some(sqlx::Error::RowNotFound)
    )
}

/// L'errore del database dentro un errore di Laravel, per riconoscere i vincoli violati.
pub fn db_error(error: &laravel::Error) -> Option<&dyn sqlx::error::DatabaseError> {
    error
        .downcast_ref::<sqlx::Error>()
        .and_then(|e| e.as_database_error())
}

/// Esegue `work` in un savepoint della transazione corrente: se `work` fallisce si annullano solo
/// le sue scritture, e l'errore torna com'era (es. per saltare un'occorrenza in conflitto).
pub async fn savepoint<T, E>(work: impl AsyncFnOnce() -> Result<T, E>) -> Result<T, E>
where
    E: From<laravel::Error>,
{
    let mut failed = None;
    let result = laravel::db::transaction(async |_| match work().await {
        Ok(value) => Ok(value),
        Err(e) => {
            failed = Some(e);
            Err(laravel::Error::msg("savepoint annullato"))
        }
    })
    .await;
    match (result, failed) {
        (Ok(value), _) => Ok(value),
        (Err(_), Some(e)) => Err(e),
        (Err(e), None) => Err(e.into()),
    }
}
