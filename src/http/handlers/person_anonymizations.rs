//! Anonimizzazione di una persona (diritto alla cancellazione compatibile con gli obblighi
//! contabili), confermata riscrivendo il nome.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::gdpr::{AnonymizeReport, anonymize};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::Person;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AnonymizeInput {
    /// Nome e cognome della persona, riscritti per conferma.
    pub confirm_name: String,
}

/// Anonimizza una persona (diritto alla cancellazione compatibile con gli obblighi contabili):
/// la scheda perde nome, codice fiscale, nascita, recapiti, indirizzo e campi personalizzati;
/// documenti, note, messaggi e preferenze si cancellano; l'account si disattiva. Non si torna
/// indietro. Permesso `person.erase`.
#[utoipa::path(post, path = "/persons/{person}/anonymize", tag = "persons", params(("person" = uuid::Uuid, Path)),
    request_body = AnonymizeInput, security(("session" = [])),
    responses((status = 200, body = AnonymizeReport), (status = 400, body = crate::error::ErrorBody), (status = 404, body = crate::error::ErrorBody)))]
// la persona si legge bloccata (`lock_for_update`): niente binding del modello
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<AnonymizeInput>,
) -> laravel::Result<Json<AnonymizeReport>> {
    current.require(crate::permissions::PERSON_ERASE).await?;
    let person = Person::query()
        .filter(Person::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let name = format!("{} {}", person.first_name, person.last_name);
    let normalize = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    if normalize(&input.confirm_name) != normalize(&name) {
        return Err(AppError::EraseNotConfirmed.into());
    }
    crate::actions::data::role_assignments::may_close_accounts(&current, id).await?;
    let report = anonymize(id, Some(current.id)).await?;
    Ok(Json(report))
}
