//! I codici di condotta da accettare dal portale, per sé e per i minori di cui si è tutori.

use crate::sql::Fetch as _;
use laravel::http::{Json, NoContent};
use laravel::prelude::Valid;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::safeguarding::{ACCEPTED, ConductCode, REQUIRED, latest_code};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::LegalEntity;

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalConduct {
    pub person_id: Uuid,
    pub person_name: String,
    pub code: ConductCode,
}

/// I codici da accettare per chi accede e i minori di cui è tutore. Basta l'accesso.
#[utoipa::path(get, path = "/portal/conduct", tag = "safeguarding", security(("session" = [])),
    responses((status = 200, body = Vec<PortalConduct>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<PortalConduct>>> {
    let family = crate::actions::portal::family(current.person_id).await?;
    let entities = LegalEntity::query()
        .order_by(LegalEntity::name)
        .pluck(LegalEntity::id)
        .await?;
    let mut out = vec![];
    for entity in entities {
        let Some(code) = latest_code(entity).await? else {
            continue;
        };
        // SQL: chi deve accettare (`REQUIRED`) e chi non l'ha fatto (`ACCEPTED`)
        let due: Vec<Uuid> = crate::sql::query_built(&format!(
            "select r.person_id from ({REQUIRED}) r where r.person_id = any($3) and not {ACCEPTED}"
        ))
        .bind(entity)
        .bind(code.id)
        .bind(family.iter().map(|p| p.id).collect::<Vec<_>>())
        .scalar_all()
        .await?;
        for p in family.iter().filter(|p| due.contains(&p.id)) {
            out.push(PortalConduct {
                person_id: p.id,
                person_name: format!("{} {}", p.first_name, p.last_name),
                code: code.clone(),
            });
        }
    }
    Ok(Json(out))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PortalAcceptInput {
    pub conduct_code_id: Uuid,
    pub person_id: Uuid,
}

/// Accetta il codice per sé o per un minore di cui si è tutori. Basta l'accesso.
#[utoipa::path(post, path = "/portal/conduct/accept", tag = "safeguarding", request_body = PortalAcceptInput,
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn accept(
    current: CurrentAccount,
    Valid(a): Valid<PortalAcceptInput>,
) -> laravel::Result<NoContent> {
    crate::actions::portal::visible(current.person_id, a.person_id).await?;
    crate::actions::safeguarding::accept(a.conduct_code_id, a.person_id, "portal", current.id)
        .await?;
    Ok(NoContent)
}
