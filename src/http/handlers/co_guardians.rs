//! L'altro genitore di un figlio, invitato dal portale da chi ne è tutore.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http;
use laravel::prelude::{Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::accounts::invite_person;
use crate::actions::families::{adult, email_is, parent_of, person_for};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::guardianships::Created;
use crate::models::{Account, Guardianship};
use crate::tenancy::origin;

/// Quanti tutori aperti può avere un figlio dal portale; gli altri li aggiunge la segreteria.
const MAX_GUARDIANS: u64 = 6;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CoGuardianInput {
    #[validate(required.message("person.name_required"))]
    pub first_name: String,
    #[validate(required.message("person.name_required"))]
    pub last_name: String,
    pub email: String,
}

/// Invita l'altro genitore di un figlio: diventa suo tutore con tutti i permessi e riceve il link per
/// scegliere la password (se ha già un account, ritrova il figlio al prossimo accesso). Lo può fare
/// chi ne è tutore; la segreteria vede e può cambiare la tutela come tutte le altre.
#[utoipa::path(post, path = "/portal/people/{person}/guardians", tag = "portal", params(("person" = Uuid, Path)),
    request_body = CoGuardianInput, security(("session" = [])),
    responses((status = 201, body = Created),
              (status = 400, body = ErrorBody, description = "`person.name_required`, `person.email_invalid`, `guardianship.self`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`: la tutela di chi invita è limitata"),
              (status = 404, body = ErrorBody, description = "`not_found`: non è un figlio di chi accede"),
              (status = 409, body = ErrorBody, description = "`guardianship.exists`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(ward): Params<Uuid>,
    Valid(g): Valid<CoGuardianInput>,
) -> laravel::Result<http::Created<Created>> {
    let input = adult(g.first_name, g.last_name, g.email)?;
    let email = input.email.clone().unwrap_or_default();
    let child = crate::actions::portal::visible(current.person_id, ward).await?;
    if child.relation != "ward" {
        return Err(AppError::NotFound.into());
    }
    // il nuovo tutore ha tutti i permessi: invita solo chi li ha già (una tutela limitata non si allarga)
    let today = crate::support::time::from_naive(crate::tenancy::today().await?);
    let full = Guardianship::query()
        .filter(Guardianship::guardian_id.eq(current.person_id))
        .filter(Guardianship::ward_id.eq(ward))
        .filter(
            Guardianship::can_sign.eq(true)
                & Guardianship::can_enroll.eq(true)
                & Guardianship::can_pay.eq(true),
        )
        .filter(Guardianship::valid_from.le(today))
        .filter(Guardianship::valid_to.is_null() | Guardianship::valid_to.ge(today))
        .exists()
        .await?;
    if !full {
        return Err(AppError::Forbidden("guardianship.limited").into());
    }
    // ogni invito manda un'email a un indirizzo scritto da chi invita
    let guardians = Guardianship::query()
        .filter(Guardianship::ward_id.eq(ward) & Guardianship::valid_to.is_null())
        .count()
        .await?;
    if guardians >= MAX_GUARDIANS
        || crate::guard::hit(&format!("co-guardian|{}", current.id), 3600).await? > 10
    {
        return Err(AppError::RateLimited.into());
    }
    let guardian = person_for(&input).await?;
    if guardian == current.person_id || guardian == ward {
        return Err(AppError::GuardianshipSelf.into());
    }
    let id = parent_of(guardian, ward).await?;
    let has_account = Account::query()
        .filter(Account::person_id.eq(guardian))
        .exists()
        .await?;
    let taken = Account::query().filter(email_is(&email)).exists().await?;
    // l'email di un altro account non si riusa: la tutela resta, l'accesso lo dà la segreteria
    if has_account || !taken {
        let origin = origin(&headers, state.secure_cookies);
        invite_person(&current.tenant, guardian, &email, &origin).await?;
    }
    Ok(http::Created(Created { id }))
}
