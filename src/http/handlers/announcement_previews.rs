//! A chi arriverebbe un avviso, prima di inviarlo.

use crate::http::Valid;
use laravel::http::Json;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::announcements::{AnnouncementAddress, audience};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::permissions::COMMUNICATION_SEND;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AudienceInput {
    /// `all`, `section`, `offer`, `group`.
    pub audience_kind: String,
    /// La sezione, l'attività o il gruppo; assente per `all`.
    pub audience_id: Option<Uuid>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct AudiencePreview {
    /// Le persone del pubblico, anche senza email.
    pub people: i64,
    /// Le email che partirebbero.
    pub emails: i64,
    pub addresses: Vec<AnnouncementAddress>,
}

/// Le persone e gli indirizzi che un avviso raggiunge. Permesso `communication.send`.
#[utoipa::path(post, path = "/announcement-previews", tag = "communications", request_body = AudienceInput, security(("session" = [])),
    responses((status = 200, body = AudiencePreview), (status = 400, body = ErrorBody, description = "`announcement.invalid` (con `detail`)")))]
pub async fn store(
    current: CurrentAccount,
    Valid(a): Valid<AudienceInput>,
) -> laravel::Result<Json<AudiencePreview>> {
    current.require(COMMUNICATION_SEND).await?;
    let mut to = audience(&a.audience_kind, a.audience_id).await?;
    to.addresses
        .sort_by_key(|x| (x.name.to_lowercase(), x.email.clone()));
    Ok(Json(AudiencePreview {
        people: to.people.len() as i64,
        emails: to.addresses.iter().filter(|x| !x.skipped).count() as i64,
        addresses: to.addresses,
    }))
}
