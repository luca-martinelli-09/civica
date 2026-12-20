//! Lettura dei record TXT per la verifica dei domini. Nei test un elenco fisso sostituisce il DNS.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use hickory_resolver::TokioResolver;

pub type TxtFuture = Pin<Box<dyn Future<Output = Result<Vec<String>, String>> + Send>>;

pub trait TxtResolver: Send + Sync {
    /// Valori dei record TXT del nome (vuoto se non ce ne sono).
    fn txt(&self, name: String) -> TxtFuture;
}

pub struct SystemDns(TokioResolver);

impl SystemDns {
    pub fn new() -> Result<Self, String> {
        Ok(Self(
            TokioResolver::builder_tokio()
                .map_err(|e| e.to_string())?
                .build()
                .map_err(|e| e.to_string())?,
        ))
    }
}

impl TxtResolver for SystemDns {
    fn txt(&self, name: String) -> TxtFuture {
        let resolver = self.0.clone();
        Box::pin(async move {
            match resolver.txt_lookup(name).await {
                Ok(lookup) => Ok(lookup
                    .answers()
                    .iter()
                    .filter_map(|record| match &record.data {
                        hickory_resolver::proto::rr::RData::TXT(txt) => Some(txt),
                        _ => None,
                    })
                    .map(|txt| {
                        txt.txt_data
                            .iter()
                            .map(|part| String::from_utf8_lossy(part))
                            .collect()
                    })
                    .collect()),
                Err(e) if e.is_no_records_found() => Ok(vec![]),
                Err(e) => Err(e.to_string()),
            }
        })
    }
}

/// Record fissi: per i test e per lo sviluppo senza DNS pubblico.
#[derive(Default)]
pub struct StaticDns(pub std::sync::Mutex<HashMap<String, Vec<String>>>);

impl TxtResolver for StaticDns {
    fn txt(&self, name: String) -> TxtFuture {
        let records = self
            .0
            .lock()
            .expect("mutex")
            .get(&name)
            .cloned()
            .unwrap_or_default();
        Box::pin(async move { Ok(records) })
    }
}

pub type Dns = Arc<dyn TxtResolver>;
