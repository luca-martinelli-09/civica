//! Esportazioni con una richiesta OData (sottoinsieme, vedi `parse`): l'insieme di partenza, le
//! colonne, i filtri, le colonne calcolate sui collegamenti e l'ordine. La stessa richiesta la
//! scrive il costruttore della pagina Esportazioni, una persona a mano o un assistente via MCP.
//! Gira nella transazione dell'ente con la portata dell'account (RLS), controlla i permessi di ogni
//! insieme toccato e non tocca mai i dati particolari, che il catalogo non ha.

pub mod catalog;
mod compile;
pub mod parse;

use sqlx::Row;
use uuid::Uuid;

use crate::error::AppError;
use crate::sql::Fetch;
use crate::tabular::{Cell, Table};
use catalog::Kind;
pub use parse::{MAX_ROWS, Query, parse};

/// Una richiesta eseguita: la tabella (al più `limit` righe), il totale e la richiesta letta.
pub struct Outcome {
    pub table: Table,
    pub total: usize,
    pub query: Query,
}

/// Controlla una richiesta senza eseguirla: forma, campi e permessi dell'account.
pub async fn check(text: &str, account: Uuid) -> Result<(Query, Vec<String>), AppError> {
    let query = parse(text)?;
    let compiled = compile::compile(&query, 1)?;
    allowed(&compiled.permissions, account).await?;
    Ok((query, compiled.headers))
}

async fn allowed(permissions: &[&'static str], account: Uuid) -> Result<(), AppError> {
    let held = crate::permissions::held(account, permissions).await?;
    match permissions.iter().find(|p| !held.iter().any(|h| h == *p)) {
        Some(p) => Err(AppError::Forbidden(p)),
        None => Ok(()),
    }
}

fn cell(text: Option<String>, kind: Kind) -> Cell {
    let Some(t) = text else { return Cell::Empty };
    match kind {
        Kind::Date => t.parse().map_or(Cell::Text(t), Cell::Date),
        Kind::Money => t
            .parse::<f64>()
            .map_or(Cell::Empty, |e| Cell::Money((e * 100.0).round() as i64)),
        Kind::Bool => Cell::Text(if t == "true" { "sì" } else { "no" }.into()),
        Kind::Number if t.contains('.') => Cell::Text(
            t.parse::<f64>()
                .map_or(t, |n| format!("{:.2}", n).replace('.', ",")),
        ),
        Kind::Number | Kind::Text => Cell::Text(t),
    }
}

/// Esegue la richiesta per l'account (che deve avere i permessi di ogni insieme toccato).
pub async fn run(text: &str, account: Uuid, limit: u32) -> Result<Outcome, AppError> {
    let query = parse(text)?;
    let c = compile::compile(&query, limit)?;
    allowed(&c.permissions, account).await?;
    // un tetto al tempo: le sottoquery su enti grandi non devono tenere la connessione
    // SQL: impostazioni di sessione: `current_setting`/`set_config` locali alla transazione
    let previous: String = crate::sql::query("select current_setting('statement_timeout')")
        .scalar_one()
        .await?;
    crate::sql::query("select set_config('statement_timeout', '20s', true)")
        .select()
        .await?;
    // SQL: la query compilata dall'OData, con ogni valore legato con `bind`
    let mut q = crate::sql::query_built(&c.sql);
    for b in &c.binds {
        q = q.bind(b.clone());
    }
    // un errore annulla la transazione: il tetto si toglie solo se la query riesce
    let rows = q.select().await.map_err(|e| {
        match crate::sql::db_error(&e).and_then(|d| d.code()).as_deref() {
            Some("57014") => {
                AppError::ExportInvalid("la richiesta impiega troppo: restringi i filtri".into())
            }
            _ => e.into(),
        }
    })?;
    crate::sql::query("select set_config('statement_timeout', $1, true)")
        .bind(previous)
        .select()
        .await?;
    let total = rows
        .first()
        .and_then(|r| r.try_get::<i64, _>("total").ok())
        .unwrap_or(0) as usize;
    let total = query.top.map_or(total, |t| total.min(t as usize));
    let table = Table {
        name: query.entity.clone(),
        headers: c.headers,
        rows: rows
            .iter()
            .map(|r| {
                c.kinds
                    .iter()
                    .enumerate()
                    .map(|(i, k)| {
                        let text = r.try_get::<Option<String>, _>(i).ok().flatten();
                        // un codice diventa la sua etichetta
                        let text = text.map(|t| {
                            c.codes[i]
                                .iter()
                                .find(|(code, _)| *code == t)
                                .map_or(t, |(_, label)| (*label).into())
                        });
                        cell(text, *k)
                    })
                    .collect()
            })
            .collect(),
        archival: false,
    };
    Ok(Outcome {
        table,
        total,
        query,
    })
}
