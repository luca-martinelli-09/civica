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
