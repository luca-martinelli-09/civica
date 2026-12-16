//! I vincoli che il codice riconosce per nome (`sql::constraint`, `DatabaseError::constraint`) e
//! traduce in un codice dell'API esistono nello schema costruito dalle migrazioni: se una
//! migrazione cambia un nome, la violazione diventerebbe un 500 invece del codice atteso.

use std::path::Path;

/// I nomi dei vincoli tradotti in un errore dell'API: nei file di `src/` che leggono il nome del
/// vincolo, i `Some("nome")` sulle righe che portano a un `AppError`.
fn nomi_nel_codice(dir: &Path, nomi: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            nomi_nel_codice(&path, nomi);
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        if !text.contains("constraint(") {
            continue;
        }
        for line in text.lines().filter(|l| l.contains("AppError::")) {
            for (_, rest) in line
                .match_indices("Some(\"")
                .map(|(i, _)| line.split_at(i + 6))
            {
                let nome = &rest[..rest.find('"').unwrap()];
                if !nomi.iter().any(|n| n == nome) {
                    nomi.push(nome.to_owned());
                }
            }
        }
    }
}

#[laravel::test]
async fn i_vincoli_tradotti_dal_codice_esistono(app: laravel::Application) {
    crate::common::migrate(&app).await;
    let mut nomi = Vec::new();
    nomi_nel_codice(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut nomi,
    );
    assert!(
        nomi.len() >= 2,
        "nessun vincolo trovato nel codice: {nomi:?}"
    );
    let pool = sqlx::PgPool::connect(&crate::common::env("DATABASE_URL"))
        .await
        .unwrap();
    let presenti: Vec<String> = sqlx::query_scalar(
        "select conname::text from pg_constraint union select indexname::text from pg_indexes",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let mancanti: Vec<&String> = nomi.iter().filter(|n| !presenti.contains(n)).collect();
    assert!(
        mancanti.is_empty(),
        "vincoli usati dal codice ma assenti dallo schema: {mancanti:?}"
    );
}
