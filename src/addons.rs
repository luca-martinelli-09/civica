//! Add-on (analisi §18.1): offerte che si comprano solo insieme a un'iscrizione a un'altra
//! offerta, dalla stessa persona. Ritirare l'iscrizione principale propone il ritiro degli add-on.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{OFFER_MANAGE, PERSON_READ};

/// Controlla l'iscrizione principale di un add-on: serve se l'offerta è un add-on, ed è
/// un'iscrizione viva della stessa persona a un'offerta che ha questo add-on.
pub(crate) async fn check_parent(
    offer: Uuid,
    person: Uuid,
    parent: Option<Uuid>,
) -> Result<(), AppError> {
    let is_addon: bool =
        crate::sql::query("select exists (select 1 from offer_addon where addon_offer_id = $1)")
            .bind(offer)
            .scalar_one()
            .await?;
    let Some(parent) = parent else {
        return if is_addon {
            Err(AppError::AddonParentRequired)
        } else {
            Ok(())
        };
    };
    let ok: bool = crate::sql::query(
        "select exists (select 1 from enrollment e
                        join offer_addon a on a.tenant_id = e.tenant_id and a.offer_id = e.offer_id
                        where e.id = $1 and e.person_id = $2 and a.addon_offer_id = $3
                          and e.status not in ('withdrawn', 'rejected', 'transferred'))",
    )
    .bind(parent)
    .bind(person)
    .bind(offer)
    .scalar_one()
    .await?;
    if ok {
        Ok(())
    } else {
        Err(AppError::AddonParentInvalid)
    }
}

/// Iscrizioni vive agli add-on di un'iscrizione: da proporre al ritiro della principale.
pub(crate) async fn children(parent: Uuid) -> Result<Vec<Uuid>, AppError> {
    Ok(crate::sql::query(
        "select id from enrollment where parent_enrollment_id = $1
           and status not in ('withdrawn', 'rejected', 'transferred') order by created_at",
    )
    .bind(parent)
    .scalar_all()
    .await?)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Addon {
    pub offer_id: Uuid,
    pub name: String,
}

/// Add-on di un'offerta. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{id}/addons", tag = "offers", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Addon>)))]
pub async fn list(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
) -> Result<Json<Vec<Addon>>, AppError> {
    current.require(PERSON_READ).await?;
    let rows = crate::sql::query(
        "select o.id as offer_id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as name
         from offer_addon a join offer o on o.tenant_id = a.tenant_id and o.id = a.addon_offer_id
         where a.offer_id = $1 and o.deleted_at is null order by name",
    )
    .bind(offer)
    .bind(&current.tenant.default_locale)
    .all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AddonsInput {
    pub addon_offer_ids: Vec<Uuid>,
}

/// Sostituisce gli add-on dell'offerta. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{id}/addons", tag = "offers", params(("id" = Uuid, Path)),
    request_body = AddonsInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`enrollment.addon_invalid`")))]
pub async fn put(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(a): Json<AddonsInput>,
) -> Result<StatusCode, AppError> {
    if a.addon_offer_ids.contains(&offer) {
        return Err(AppError::AddonParentInvalid);
    }
    current.require(OFFER_MANAGE).await?;
    crate::sql::query("delete from offer_addon where offer_id = $1 and addon_offer_id <> all($2)")
        .bind(offer)
        .bind(&a.addon_offer_ids)
        .exec()
        .await?;
    crate::sql::query(
        "insert into offer_addon (offer_id, addon_offer_id) select $1, unnest($2::uuid[])
         on conflict (tenant_id, offer_id, addon_offer_id) do nothing",
    )
    .bind(offer)
    .bind(&a.addon_offer_ids)
    .exec()
    .await
    .map_err(|_| AppError::NotFound)?;
    Ok(StatusCode::NO_CONTENT)
}
