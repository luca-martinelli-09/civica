//! Kit dell'iscrizione: l'offerta elenca le categorie di beni che ogni iscritto riceve (lo
//! strumento del corso, la giacca della divisa) e mostra a chi manca ancora la consegna: iscrizioni
//! in corso senza una consegna aperta, alla persona, di un bene o di un articolo di quella categoria.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{AssetCategory, Offer, OfferPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, utoipa::ToSchema)]
pub struct LoanKit {
    /// Codici delle categorie di beni.
    pub categories: Vec<String>,
}

/// Il kit dell'offerta. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/loan-kit", tag = "inventory", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = LoanKit), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
) -> laravel::Result<Json<LoanKit>> {
    current.authorize(OfferPolicy::view, &offer).await?;
    let offer = Offer::find(offer).await?.ok_or(AppError::NotFound)?;
    Ok(Json(LoanKit {
        categories: serde_json::from_value(offer.loan_kit)
            .map_err(|e| AppError::Internal(e.to_string()))?,
    }))
}

/// Salva il kit dell'offerta: categorie esistenti, senza doppioni. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}/loan-kit", tag = "inventory", params(("offer" = Uuid, Path)),
    request_body = LoanKit, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(k): Valid<LoanKit>,
) -> laravel::Result<NoContent> {
    let mut codes = k.categories.clone();
    codes.sort();
    codes.dedup();
    current.authorize(OfferPolicy::manage, ()).await?;
    current.authorize(OfferPolicy::view, &offer).await?;
    let known = AssetCategory::query()
        .filter(AssetCategory::code.is_in(codes.clone()))
        .count()
        .await?;
    if known != codes.len() as u64 {
        return Err(AppError::OfferInvalid("categoria di beni sconosciuta".into()).into());
    }
    let done = update!(Offer::query().filter(Offer::id.eq(offer)) {
        loan_kit: serde_json::json!(codes),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}
