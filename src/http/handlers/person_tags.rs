//! I tag delle persone: testi liberi per raggruppare l'anagrafica, da filtrare e da cambiare anche
//! in massa (`/bulk-changes`).

use crate::http::Valid;
use laravel::http::Json;
use laravel::model::update;
use serde::Serialize;
use serde_json::json;

use crate::actions::persons::clean_tags;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::events;
use crate::models::{Person, PersonPolicy};
use crate::permissions::PERSON_WRITE;
use crate::sql::Fetch as _;
use laravel::prelude::Authorizable as _;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TagsInput {
    /// Tutti i tag della persona: sostituiscono quelli di prima. Da 1 a 40 caratteri l'uno; i
    /// doppioni (senza badare alle maiuscole) si tolgono.
    pub tags: Vec<String>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TagCount {
    pub tag: String,
    /// Persone dell'anagrafica con il tag.
    pub people: i64,
}

/// I tag in uso fra le persone dell'anagrafica, con quante persone li hanno. Permesso `person.read`.
#[utoipa::path(get, path = "/person-tags", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<TagCount>),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<TagCount>>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    // SQL: i tag sono un array jsonb; si raggruppano senza badare alle maiuscole
    let rows: Vec<TagCount> = crate::sql::query(
        "select min(t) as tag, count(distinct p.id) as people
         from person p, jsonb_array_elements_text(p.tags) t
         where p.archived_at is null and p.deleted_at is null and p.merged_into_person_id is null
         group by lower(t) order by lower(min(t))",
    )
    .all()
    .await?;
    Ok(Json(rows))
}

/// Sostituisce i tag della persona. Permesso `person.write`.
#[utoipa::path(put, path = "/persons/{person}/tags", tag = "persons", params(("person" = uuid::Uuid, Path)),
    request_body = TagsInput, security(("session" = [])),
    responses((status = 200, body = Vec<String>, description = "I tag salvati"),
              (status = 400, body = ErrorBody, description = "`person.tag_invalid`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut person: Person,
    Valid(input): Valid<TagsInput>,
) -> laravel::Result<Json<Vec<String>>> {
    current.require(PERSON_WRITE).await?;
    let tags = clean_tags(input.tags.iter().map(String::as_str))?;
    update!(person { tags: json!(tags) }).await?;
    events::emit("person.updated", "person", person.id, json!({})).await?;
    Ok(Json(tags))
}
