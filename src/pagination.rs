//! Elenchi a pagine: stessa forma per ogni endpoint (`items`, `total`, `page`, `per_page`).

use serde::Serialize;

pub const MAX_PER_PAGE: u32 = 200;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    /// Da 1 (predefinito 1).
    pub page: Option<u32>,
    /// Righe per pagina, da 1 a 200 (predefinito 25).
    pub per_page: Option<u32>,
}

impl PageQuery {
    pub fn page(&self) -> u32 {
        self.page.unwrap_or(1).max(1)
    }
    pub fn per_page(&self) -> u32 {
        self.per_page.unwrap_or(25).clamp(1, MAX_PER_PAGE)
    }
    pub fn limit(&self) -> i64 {
        self.per_page().into()
    }
    pub fn offset(&self) -> i64 {
        i64::from(self.page() - 1) * self.limit()
    }
    /// Le righe della pagina e gli aggregati di finestra (`count(*) over ()`…) letti dalla prima.
    /// Oltre l'ultima pagina non c'è una riga da cui leggerli: si rilegge la prima riga in assoluto.
    pub async fn fetch<T, A: Default>(
        &self,
        query: impl Fn(i64, i64) -> crate::sql::Query,
        aggregates: impl Fn(&T) -> A,
    ) -> laravel::Result<(Vec<T>, A)>
    where
        T: for<'r> sqlx::FromRow<'r, sqlx::postgres::PgRow>,
    {
        use crate::sql::Fetch;
        let rows: Vec<T> = query(self.limit(), self.offset()).all().await?;
        let head = match rows.first() {
            Some(row) => aggregates(row),
            None if self.offset() > 0 => query(1, 0)
                .all::<T>()
                .await?
                .first()
                .map(&aggregates)
                .unwrap_or_default(),
            None => A::default(),
        };
        Ok((rows, head))
    }
    pub fn wrap<T>(&self, items: Vec<T>, total: i64) -> Page<T> {
        Page {
            items,
            total,
            page: self.page(),
            per_page: self.per_page(),
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// Righe in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
}

/// I filtri chiesti vuoti (`?empty=tag_id,method`, la scelta «Nessuno» del web) fra quelli
/// dell'elenco; un nome che non c'è è un 400: ignorarlo allargherebbe la risposta.
pub fn empty_filters(raw: Option<&str>, allowed: &[&str]) -> laravel::Result<Vec<String>> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| {
            allowed.contains(&n).then(|| n.to_owned()).ok_or_else(|| {
                laravel::abort_with(laravel::http::StatusCode::BAD_REQUEST, "request.invalid")
            })
        })
        .collect()
}

/// Una scelta di un filtro, presa dai dati dell'elenco.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FilterChoice {
    pub id: uuid::Uuid,
    pub name: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtri_vuoti_solo_fra_quelli_ammessi() {
        let of = |raw| empty_filters(raw, &["tag_id", "method"]);
        assert!(of(None).unwrap().is_empty());
        assert!(of(Some("")).unwrap().is_empty());
        assert_eq!(of(Some("method, tag_id")).unwrap(), ["method", "tag_id"]);
        assert!(of(Some("method,boh")).is_err());
    }

    #[test]
    fn limiti_delle_pagine() {
        let q = PageQuery {
            page: Some(0),
            per_page: Some(10_000),
        };
        assert_eq!((q.page(), q.per_page(), q.offset()), (1, 200, 0));
        let q = PageQuery {
            page: Some(3),
            per_page: None,
        };
        assert_eq!((q.limit(), q.offset()), (25, 50));
    }
}
