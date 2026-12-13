//! Firme dei tutori e consensi dei minori di una prenotazione, per la segreteria: chi ha firmato,
//! chi manca e quali informative obbligatorie il minore non ha accettato; allo sportello si
//! aggiunge la firma che manca.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::booking_guardians::{MinorSigning, of_booking, subject_of};
use crate::actions::enrollments::SignatureInput;
use crate::actions::signatures;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Booking, BookingPolicy};

/// Firme e consensi dei minori della prenotazione (la persona e i partecipanti); vuoto se non ce
/// ne sono. Permesso `payment.record`.
#[utoipa::path(get, path = "/bookings/{booking}/signatures", tag = "bookings", params(("booking" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<MinorSigning>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
) -> laravel::Result<Json<Vec<MinorSigning>>> {
    current.authorize(BookingPolicy::manage, ()).await?;
    let b = Booking::find(booking).await?.ok_or(AppError::NotFound)?;
    Ok(Json(of_booking(&b, &current.tenant.default_locale).await?))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BookingSignatureInput {
    /// Il minore della prenotazione.
    pub person_id: Uuid,
    pub guardian_id: Uuid,
    /// Il tutore che firma dichiara che l'altro è d'accordo.
    #[serde(default)]
    pub declaration: bool,
}

/// Registra allo sportello la firma di un tutore per un minore della prenotazione e restituisce
/// lo stato aggiornato; la prenotazione in attesa si conferma poi come le altre. Permesso
/// `payment.record`.
#[utoipa::path(post, path = "/bookings/{booking}/signatures", tag = "bookings", params(("booking" = Uuid, Path)),
    request_body = BookingSignatureInput, security(("session" = [])),
    responses((status = 200, body = Vec<MinorSigning>),
              (status = 400, body = ErrorBody, description = "`enrollment.signature_not_allowed`: non è un tutore che può firmare"),
              (status = 404, body = ErrorBody, description = "`not_found`: la prenotazione o il minore non c'è")))]
pub async fn store(
    current: CurrentAccount,
    Params(booking): Params<Uuid>,
    Valid(s): Valid<BookingSignatureInput>,
) -> laravel::Result<Json<Vec<MinorSigning>>> {
    current.authorize(BookingPolicy::manage, ()).await?;
    let b = Booking::find(booking).await?.ok_or(AppError::NotFound)?;
    let locale = &current.tenant.default_locale;
    if !of_booking(&b, locale)
        .await?
        .iter()
        .any(|m| m.person_id == s.person_id)
    {
        return Err(AppError::NotFound.into());
    }
    let (table, subject) = subject_of(&b, s.person_id).await?;
    let sig = SignatureInput {
        guardian_id: s.guardian_id,
        declaration: s.declaration,
    };
    signatures::record(table, subject, s.person_id, &sig, "desk").await?;
    Ok(Json(of_booking(&b, locale).await?))
}
