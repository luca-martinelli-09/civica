//! Kit dell'iscrizione: l'offerta elenca le categorie di beni che ogni iscritto riceve (lo
//! strumento del corso, la giacca della divisa) e mostra a chi manca ancora la consegna: iscrizioni
//! in corso senza una consegna aperta, alla persona, di un bene o di un articolo di quella categoria.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{OFFER_MANAGE, PERSON_READ};

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct LoanKit {
    /// Codici delle categorie di beni.
    pub categories: Vec<String>,
}

/// Il kit dell'offerta. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{id}/loan-kit", tag = "inventory", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = LoanKit), (status = 404, body = ErrorBody)))]
pub async fn get(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
) -> Result<Json<LoanKit>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let categories: sqlx::types::Json<Vec<String>> =
        sqlx::query_scalar("select loan_kit from offer where id = $1")
            .bind(offer)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    Ok(Json(LoanKit {
        categories: categories.0,
    }))
}

/// Salva il kit dell'offerta: categorie esistenti, senza doppioni. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{id}/loan-kit", tag = "inventory", params(("id" = Uuid, Path)),
    request_body = LoanKit, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn set(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
    Json(k): Json<LoanKit>,
) -> Result<StatusCode, AppError> {
    let mut codes = k.categories.clone();
    codes.sort();
    codes.dedup();
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, OFFER_MANAGE).await?;
    let known: i64 = sqlx::query_scalar("select count(*) from asset_category where code = any($1)")
        .bind(&codes)
        .fetch_one(&mut *tx)
        .await?;
    if known != codes.len() as i64 {
        return Err(AppError::OfferInvalid(
            "categoria di beni sconosciuta".into(),
        ));
    }
    let done = sqlx::query("update offer set loan_kit = $2 where id = $1")
        .bind(offer)
        .bind(serde_json::json!(codes))
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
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
#[utoipa::path(get, path = "/offers/{id}/loan-kit/pending", tag = "inventory", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<KitPending>)))]
pub async fn pending(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
) -> Result<Json<Vec<KitPending>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select e.id as enrollment_id, p.id as person_id, p.first_name || ' ' || p.last_name as person_name,
                array_agg(coalesce(c.name_i18n ->> $2, c.name_i18n ->> 'it') order by c.code) as missing
         from enrollment e
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join asset_category c on c.tenant_id = o.tenant_id and o.loan_kit ? c.code
         where o.id = $1 and e.status in ('active', 'trial', 'suspended')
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
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}
