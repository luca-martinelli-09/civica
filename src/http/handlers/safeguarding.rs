//! Responsabile della protezione e codice di condotta in vigore di ogni entità.

use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::safeguarding::{ConductCode, latest_code, officer_of};
use crate::auth::CurrentAccount;
use crate::models::{LegalEntity, SafeguardingPolicy};
use crate::support::time::to_naive;

#[derive(Serialize, utoipa::ToSchema)]
pub struct Officer {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub valid_from: NaiveDate,
    pub contact_email: Option<String>,
    pub public: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct EntitySafeguarding {
    pub legal_entity_id: Uuid,
    pub legal_entity_name: String,
    pub officer: Option<Officer>,
    pub code: Option<ConductCode>,
}

/// Responsabile e codice in vigore di ogni entità. Permesso `safeguarding.manage`.
#[utoipa::path(get, path = "/safeguarding", tag = "safeguarding", security(("session" = [])),
    responses((status = 200, body = Vec<EntitySafeguarding>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<EntitySafeguarding>>> {
    current.authorize(SafeguardingPolicy::manage, ()).await?;
    let entities = LegalEntity::query()
        .order_by(LegalEntity::name)
        .get()
        .await?;
    let mut out = Vec::with_capacity(entities.len());
    for entity in entities {
        let officer = officer_of(entity.id).await?.map(|o| Officer {
            contact_email: o.contact(),
            person_name: format!("{} {}", o.person.first_name, o.person.last_name),
            id: o.id,
            person_id: o.person_id,
            valid_from: to_naive(o.valid_from),
            public: o.public,
        });
        out.push(EntitySafeguarding {
            legal_entity_id: entity.id,
            legal_entity_name: entity.name,
            officer,
            code: latest_code(entity.id).await?,
        });
    }
    Ok(Json(out))
}
