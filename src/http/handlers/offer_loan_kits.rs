//! Kit dell'iscrizione: l'offerta elenca le categorie di beni che ogni iscritto riceve (lo
//! strumento del corso, la giacca della divisa) e mostra a chi manca ancora la consegna: iscrizioni
//! in corso senza una consegna aperta, alla persona, di un bene o di un articolo di quella categoria.

use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{AssetCategory, Enrollment, Offer, OfferPolicy};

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
    current.authorize(OfferPolicy::view_any, ()).await?;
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

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct KitPending {
    pub enrollment_id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    /// Le categorie del kit ancora da consegnare.
    pub missing: Vec<String>,
}

/// Gli iscritti in corso a cui manca qualcosa del kit. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/loan-kit/pending", tag = "inventory", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<KitPending>)))]
pub async fn pending(
    current: CurrentAccount,
    offer: crate::models::Offer,
) -> laravel::Result<Json<Vec<KitPending>>> {
    let offer = offer.id;
    current.authorize(OfferPolicy::view_any, ()).await?;
    // SQL: le categorie del kit (operatore jsonb `?`) raccolte in un array per iscrizione
    let rows = crate::sql::query(
        "select e.id as enrollment_id, p.id as person_id, p.first_name || ' ' || p.last_name as person_name,
                array_agg(coalesce(c.name_i18n ->> $2, c.name_i18n ->> 'it') order by c.code) as missing
         from enrollment e
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join asset_category c on c.tenant_id = o.tenant_id and o.loan_kit ? c.code
         where o.id = $1 and e.status = any($3)
           and not exists (
               select 1 from asset_loan l
               left join asset a on a.tenant_id = l.tenant_id and a.id = l.asset_id
               left join asset_stock s on s.tenant_id = l.tenant_id and s.id = l.asset_stock_id
               where l.person_id = e.person_id and l.returned_on is null
                 and coalesce(a.asset_category_id, s.asset_category_id) = c.id)
         group by e.id, p.id, p.first_name, p.last_name
         order by p.last_name, p.first_name",
    )
    .bind(offer)
    .bind(&current.tenant.default_locale)
    .bind(Enrollment::ATTENDING.to_vec())
    .all()
    .await?;
    Ok(Json(rows))
}
