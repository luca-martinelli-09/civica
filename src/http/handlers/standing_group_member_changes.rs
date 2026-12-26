//! Il passaggio di gruppo o di posizione: chiude il periodo in corso e ne apre uno nuovo.

use crate::http::Valid;
use chrono::Days;
use laravel::http::Created;
use laravel::model::update as save;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::standing_group_members::{check_position, insert};
use crate::http::handlers::standing_groups::Saved;
use crate::models::{StandingGroupMembership as Membership, StandingGroupMembershipPolicy};
use crate::support::time::{from_naive, to_naive};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ChangeInput {
    /// Gruppo di destinazione (lo stesso per un cambio di sola posizione).
    pub standing_group_id: Uuid,
    pub position: Option<String>,
    /// Giorno del passaggio: il periodo vecchio finisce il giorno prima.
    #[schema(value_type = NaiveDate)]
    pub on: laravel::time::civil::Date,
}

/// Passaggio di gruppo o di posizione: chiude il periodo in corso e ne apre uno nuovo, così lo
/// storico resta. Permesso `person.write`.
#[utoipa::path(post, path = "/standing-group-members/{standing_group_member}/change", tag = "structure", params(("standing_group_member" = Uuid, Path)),
    request_body = ChangeInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`group.position_invalid`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: periodo inesistente o già chiuso")))]
// il periodo si legge bloccato e solo se in corso: niente binding del modello
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(c): Valid<ChangeInput>,
) -> laravel::Result<Created<Saved>> {
    current
        .authorize(StandingGroupMembershipPolicy::update, ())
        .await?;
    let new = change(&current, id, &c).await?;
    Ok(Created(Saved { id: new }))
}

/// Passa il periodo in corso a un altro gruppo o posizione; lo usa anche il passaggio in blocco.
pub(crate) async fn change(
    current: &CurrentAccount,
    id: Uuid,
    c: &ChangeInput,
) -> Result<Uuid, AppError> {
    let on = to_naive(c.on);
    let position = c.position.as_deref().filter(|p| !p.is_empty());
    let mut membership = Membership::query()
        .filter(Membership::id.eq(id) & Membership::valid_to.is_null())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    if c.on <= membership.valid_from {
        return Err(AppError::DatesInvalid);
    }
    for group in [membership.standing_group_id, c.standing_group_id] {
        crate::permissions::covers_group(current.id, group).await?;
    }
    check_position(c.standing_group_id, position).await?;
    let valid_to = on
        .checked_sub_days(Days::new(1))
        .ok_or(AppError::DatesInvalid)?;
    save!(membership {
        valid_to: from_naive(valid_to),
    })
    .await?;
    insert(c.standing_group_id, membership.person_id, position, on).await
}
