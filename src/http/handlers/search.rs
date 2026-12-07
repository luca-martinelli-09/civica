//! Ricerca globale (barra in alto).

use crate::http::Query;
use laravel::db;
use laravel::http::Json;
use laravel::prelude::Authorizable;

use crate::actions::persons::like_escape;
use crate::auth::CurrentAccount;
use crate::http::handlers::persons::PersonRow;
use crate::models::{self, PersonPolicy};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SearchQuery {
    /// Nome, codice fiscale, email o telefono; tollera piccoli errori di battitura nel nome.
    pub q: String,
}

/// Ricerca globale (barra in alto): le 8 persone più vicine. Senza `person.read` non trova nessuno.
#[utoipa::path(get, path = "/search", tag = "persons", params(SearchQuery), security(("session" = [])),
    responses((status = 200, body = Vec<PersonRow>)))]
pub async fn index(
    current: CurrentAccount,
    Query(query): Query<SearchQuery>,
) -> laravel::Result<Json<Vec<PersonRow>>> {
    let q = query.q.trim();
    if q.chars().count() < 2 || !current.can(PersonPolicy::view_any, ()).await? {
        return Ok(Json(vec![]));
    }
    let like = format!("%{}%", like_escape(q));
    let digits: String = q.chars().filter(char::is_ascii_digit).collect();
    let people = models::Person::query()
        .filter(models::Person::is_current())
        .filter(
            db::raw!(
                "(first_name || ' ' || last_name) % {q} or (last_name || ' ' || first_name) ilike {like}
                 or (first_name || ' ' || last_name) ilike {like}"
            ) | models::Person::tax_code.contains(q)
                | models::Person::email.contains(q)
                | db::raw!("length({digits}) >= 5 and phone like '%' || {digits} || '%'"),
        )
        .order_by(
            db::raw!(
                "greatest(similarity(first_name || ' ' || last_name, {q}),
                          similarity(last_name || ' ' || first_name, {q}))"
            )
            .desc(),
        )
        .order_by(db::raw!("lower(last_name)").asc())
        .order_by(db::raw!("lower(first_name)").asc())
        .limit(8)
        .get()
        .await?;
    let rows = people.into_iter().map(PersonRow::from).collect();
    Ok(Json(
        crate::http::handlers::persons::with_photos(rows).await?,
    ))
}
