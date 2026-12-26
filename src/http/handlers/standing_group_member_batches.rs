//! Le uscite e i passaggi in blocco dei componenti di un gruppo stabile: per ognuno come da solo,
//! chi non si può trattare (periodo già chiuso, date sbagliate) si salta.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::batch::{self, BatchOutcome};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::standing_group_member_changes::{ChangeInput, change};
use crate::http::handlers::standing_group_member_endings::leave;
use crate::models::StandingGroupMembershipPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct MemberBatch {
    /// I periodi in corso dei componenti.
    pub member_ids: Vec<Uuid>,
    /// `leave` (escono, `on` è l'ultimo giorno nel gruppo) o `change` (passano a
    /// `standing_group_id` con `position` dal giorno `on`).
    pub action: String,
    #[schema(value_type = NaiveDate)]
    pub on: laravel::time::civil::Date,
    pub standing_group_id: Option<Uuid>,
    pub position: Option<String>,
}

/// Uscita o passaggio di gruppo e posizione per più componenti insieme. Permesso `person.write`.
#[utoipa::path(post, path = "/standing-group-members/batch", tag = "structure", request_body = MemberBatch,
    security(("session" = [])),
    responses((status = 200, body = BatchOutcome),
              (status = 400, body = ErrorBody, description = "`enrollment.bulk_invalid` (azione sconosciuta o gruppo mancante), `bulk.target_empty`, `bulk.too_many`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(b): Valid<MemberBatch>,
) -> laravel::Result<Json<BatchOutcome>> {
    current
        .authorize(StandingGroupMembershipPolicy::update, ())
        .await?;
    let out = match (b.action.as_str(), b.standing_group_id) {
        ("leave", _) => batch::each(&b.member_ids, |id| leave(id, b.on)).await?,
        ("change", Some(group)) => {
            let input = ChangeInput {
                standing_group_id: group,
                position: b.position.clone(),
                on: b.on,
            };
            batch::each(&b.member_ids, |id| {
                let (current, input) = (&current, &input);
                async move { change(current, id, input).await.map(|_| ()) }
            })
            .await?
        }
        _ => return Err(AppError::BulkInvalid.into()),
    };
    Ok(Json(out))
}
