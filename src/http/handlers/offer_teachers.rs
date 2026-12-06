//! Gli insegnanti di un corso collettivo: tengono le lezioni del corso e ne mettono l'orario.

use crate::http::Valid;
use laravel::db::{self, col, values};
use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::OfferPolicy;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct Teacher {
    pub person_id: Uuid,
    pub name: String,
}

/// Gli insegnanti del corso. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/teachers", tag = "register", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Teacher>)))]
pub async fn index(
    current: CurrentAccount,
    offer: crate::models::Offer,
) -> laravel::Result<Json<Vec<Teacher>>> {
    let offer = offer.id;
    current.authorize(OfferPolicy::view_any, ()).await?;
    let rows = db::table("offer_teacher as t")
        .join("person as p", col("p.id").eq(col("t.person_id")))
        .select(["p.id as person_id"])
        .add_select([db::raw!("concat_ws(' ', p.first_name, p.last_name)").alias("name")])
        .filter(col("t.offer_id").eq(offer))
        .order_by("p.last_name")
        .order_by("p.first_name")
        .get()
        .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TeachersInput {
    pub person_ids: Vec<Uuid>,
}

/// Sostituisce gli insegnanti del corso: tengono le lezioni del corso (tutti gli iscritti fra
/// presenti e assenti) e ne possono mettere l'orario. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}/teachers", tag = "register", params(("offer" = Uuid, Path)),
    request_body = TeachersInput, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(t): Valid<TeachersInput>,
) -> laravel::Result<NoContent> {
    current.authorize(OfferPolicy::manage, ()).await?;
    db::table("offer_teacher")
        .filter(col("offer_id").eq(offer) & col("person_id").is_not_in(&t.person_ids))
        .delete()
        .await?;
    if !t.person_ids.is_empty() {
        // quelli che ci sono già restano (`on conflict do nothing`)
        let rows: Vec<_> = t
            .person_ids
            .iter()
            .map(|person| values! { offer_id: offer, person_id: *person })
            .collect();
        db::table("offer_teacher")
            .insert_or_ignore(rows)
            .await
            .map_err(|e| match laravel::db::is_foreign_key_violation(&e) {
                true => AppError::NotFound,
                false => e.into(),
            })?;
    }
    Ok(NoContent)
}
