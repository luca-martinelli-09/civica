//! Esportazioni con una richiesta OData (sottoinsieme, vedi `parse`): l'insieme di partenza, le
//! colonne, i filtri, le colonne calcolate sui collegamenti e l'ordine. La stessa richiesta la
//! scrive il costruttore della pagina Esportazioni, una persona a mano o un assistente via MCP.
//! Gira nella transazione dell'ente con la portata dell'account (RLS), controlla i permessi di ogni
//! insieme toccato; i dati particolari dei campi personalizzati non ci sono, e il registro infortuni
//! vuole il suo permesso.

pub mod catalog;
pub(crate) mod compile;
pub mod dynamic;
pub mod parse;
mod sets;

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

/// I campi decisi dall'ente, se la richiesta ne nomina.
async fn fields(text: &str, account: Uuid) -> Result<Vec<dynamic::DynamicField>, AppError> {
    if text.contains("custom/") || text.contains("answers/") {
        dynamic::load(account).await
    } else {
        Ok(vec![])
    }
}

/// Controlla una richiesta senza eseguirla: forma, campi e permessi dell'account.
pub async fn check(text: &str, account: Uuid) -> Result<(Query, Vec<String>), AppError> {
    let query = parse(text)?;
    let compiled = compile::compile(&query, &fields(text, account).await?, 1, 0)?;
    allowed(&compiled.permissions, account).await?;
    Ok((query, compiled.headers))
}

/// Tutte le righe della richiesta, per un file: oltre il tetto è un errore, mai un file tagliato.
pub async fn run_all(text: &str, account: Uuid) -> Result<Outcome, AppError> {
    let out = run(text, account, MAX_ROWS, 0).await?;
    if out.total > out.table.rows.len() {
        return Err(AppError::ExportInvalid(format!(
            "{} righe, al massimo {MAX_ROWS}: restringi i filtri",
            out.total
        )));
    }
    Ok(out)
}

async fn allowed(permissions: &[&'static str], account: Uuid) -> Result<(), AppError> {
    let held = crate::permissions::held(account, permissions).await?;
    match permissions.iter().find(|p| !held.iter().any(|h| h == *p)) {
        Some(p) => Err(AppError::Forbidden(p)),
        None => Ok(()),
    }
}

/// Come `OfferPolicy::view`: con un ruolo che arriva solo a chi segue, l'insieme `offers` ha le sole
/// attività in cui insegna (`app.offers`, che il catalogo legge; vuoto = tutte).
async fn limit_offers(account: Uuid) -> Result<(), AppError> {
    use crate::permissions::{OFFER_READ, PERSON_READ, beyond_own};
    let ids = if beyond_own(account, &[PERSON_READ, OFFER_READ]).await? {
        String::new()
    } else {
        let person: Uuid = laravel::db::table("account")
            .filter(laravel::db::col("id").eq(account))
            .value("person_id")
            .await?
            .ok_or(AppError::NotFound)?;
        let taught = crate::actions::data::teaching::offers(person).await?;
        let ids: Vec<String> = taught.iter().map(Uuid::to_string).collect();
        format!("{{{}}}", ids.join(","))
    };
    // SQL: impostazione della transazione
    crate::sql::query("select set_config('app.offers', $1, true)")
        .bind(ids)
        .select()
        .await?;
    Ok(())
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

/// Esegue la richiesta per l'account (che deve avere i permessi di ogni insieme toccato): `limit`
/// righe dopo le prime `offset`.
pub async fn run(text: &str, account: Uuid, limit: u32, offset: u32) -> Result<Outcome, AppError> {
    let query = parse(text)?;
    let c = compile::compile(&query, &fields(text, account).await?, limit, offset)?;
    allowed(&c.permissions, account).await?;
    limit_offers(account).await?;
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
    // oltre l'ultima pagina non c'è una riga che porti il totale
    if rows.is_empty() && offset > 0 {
        let mut first = Box::pin(run(text, account, 1, 0)).await?;
        first.table.rows.clear();
        return Ok(first);
    }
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
                                .map_or(t, |(_, label)| label.clone())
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
