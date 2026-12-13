//! Soci entrati al pagamento e da ratificare dal consiglio, e la ratifica in blocco con la delibera.

use crate::http::Query;
use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::memberships::Member;
use crate::models::{Membership, MembershipPolicy};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EntityFilter {
    #[param(nullable)]
    pub legal_entity_id: Option<Uuid>,
}

pub(crate) async fn members_where(
    current: &CurrentAccount,
    entity: Option<Uuid>,
    filter: &'static str,
) -> Result<Vec<Member>, AppError> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    Ok(
        crate::actions::data::membership_ratifications::members_where(
            &current.tenant.default_locale,
            entity,
            filter,
        )
        .await?,
    )
}

/// Soci entrati al pagamento e non ancora ratificati dal consiglio. Permesso `person.read`.
#[utoipa::path(get, path = "/memberships/to-ratify", tag = "members", params(EntityFilter),
    security(("session" = [])), responses((status = 200, body = Vec<Member>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<EntityFilter>,
) -> laravel::Result<Json<Vec<Member>>> {
    Ok(Json(
        members_where(&current, q.legal_entity_id, "m.ratified_on is null").await?,
    ))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct Ratification {
    pub membership_ids: Vec<Uuid>,
    #[schema(value_type = NaiveDate)]
    pub ratified_on: laravel::time::civil::Date,
    /// Delibera del consiglio.
    pub decision_ref: String,
}

/// Ratifica in blocco le ammissioni al pagamento con la delibera. Permesso `membership.admit`.
#[utoipa::path(post, path = "/memberships/ratification", tag = "members", request_body = Ratification,
    security(("session" = [])),
    responses((status = 204, description = "Ratificati"),
              (status = 400, body = ErrorBody, description = "`membership.resolution_required`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(r): Valid<Ratification>,
) -> laravel::Result<NoContent> {
    let reference = r.decision_ref.trim();
    if reference.is_empty() {
        return Err(AppError::ResolutionRequired.into());
    }
    current.authorize(MembershipPolicy::admit, ()).await?;
    let to_ratify = Membership::query()
        .filter(Membership::id.is_in(&r.membership_ids))
        .filter(Membership::ratified_on.is_null() & Membership::is_active());
    update!(to_ratify {
        ratified_on: r.ratified_on,
        admission_ref: reference,
    })
    .await?;
    Ok(NoContent)
}
