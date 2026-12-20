//! Le richieste di revisione dei dati di una persona, dalla scheda: la persona (o il tutore) le
//! vede entrando nel portale e conferma i dati, anche senza cambiarli. Una sola aperta per volta;
//! quelle confermate restano come storico e non si toccano.

use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data_reviews::{self as reviews, DataReview, clean_reason};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::structure::Saved;
use crate::models::{Person, PersonPolicy};
use crate::permissions::PERSON_READ;
use crate::sql::Fetch as _;

#[derive(Serialize, utoipa::ToSchema)]
pub struct DataReviews {
    /// Qualcuno può vederle nel portale: la persona ha un account, o ha un tutore con account che
    /// può iscriverla (e quindi cambiarne i dati).
    pub reachable: bool,
    /// La più recente prima.
    pub items: Vec<DataReview>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct DataReviewInput {
    /// Perché si chiede di rivedere i dati: lo legge chi accede al portale. Da 1 a 1000 caratteri.
    pub reason: String,
}

/// Le richieste di revisione dei dati della persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/data-reviews", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = DataReviews), (status = 404, body = ErrorBody)))]
pub async fn index(current: CurrentAccount, person: Person) -> laravel::Result<Json<DataReviews>> {
    current.require(PERSON_READ).await?;
    Ok(Json(DataReviews {
        reachable: reviews::unreachable(&[person.id]).await?.is_empty(),
        items: reviews::list(person.id).await?,
    }))
}

/// Chiede alla persona di rivedere i dati nel portale. Permesso `person.write`.
#[utoipa::path(post, path = "/persons/{person}/data-reviews", tag = "persons", params(("person" = Uuid, Path)),
    request_body = DataReviewInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`data_review.reason_invalid`"),
              (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`data_review.open_exists`: ce n'è già una aperta")))]
pub async fn store(
    current: CurrentAccount,
    person: Person,
    Valid(input): Valid<DataReviewInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(PersonPolicy::update, &person).await?;
    let reason = clean_reason(&input.reason)?;
    if reviews::open_reason(person.id).await?.is_some() {
        return Err(AppError::InUse("data_review.open_exists").into());
    }
    let id = reviews::open(person.id, &reason).await?;
    Ok(Created(Saved { id }))
}

/// La richiesta della persona, se è ancora aperta: altrimenti `data_review.closed`.
async fn open_one(current: &CurrentAccount, person: Uuid, review: Uuid) -> laravel::Result<()> {
    let person = Person::find_or_fail(person).await?;
    current.authorize(PersonPolicy::update, &person).await?;
    let open: Option<(bool,)> = crate::sql::query(
        "select completed_at is null from data_review_request where id = $1 and person_id = $2",
    )
    .bind(review)
    .bind(person.id)
    .optional()
    .await?;
    match open {
        None => Err(AppError::NotFound.into()),
        Some((false,)) => Err(AppError::InUse("data_review.closed").into()),
        Some((true,)) => Ok(()),
    }
}

/// Cambia il motivo di una richiesta aperta. Permesso `person.write`.
#[utoipa::path(patch, path = "/persons/{person}/data-reviews/{review}", tag = "persons",
    params(("person" = Uuid, Path), ("review" = Uuid, Path)), request_body = DataReviewInput,
    security(("session" = [])),
    responses((status = 204),
              (status = 400, body = ErrorBody, description = "`data_review.reason_invalid`"),
              (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`data_review.closed`: già confermata")))]
pub async fn update(
    current: CurrentAccount,
    Params((person, review)): Params<(Uuid, Uuid)>,
    Valid(input): Valid<DataReviewInput>,
) -> laravel::Result<NoContent> {
    open_one(&current, person, review).await?;
    let reason = clean_reason(&input.reason)?;
    reviews::open(person, &reason).await?;
    Ok(NoContent)
}

/// Elimina una richiesta aperta; quelle confermate restano come storico. Permesso `person.write`.
#[utoipa::path(delete, path = "/persons/{person}/data-reviews/{review}", tag = "persons",
    params(("person" = Uuid, Path), ("review" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`data_review.closed`: già confermata")))]
pub async fn destroy(
    current: CurrentAccount,
    Params((person, review)): Params<(Uuid, Uuid)>,
) -> laravel::Result<NoContent> {
    open_one(&current, person, review).await?;
    reviews::drop_open(person).await?;
    Ok(NoContent)
}
