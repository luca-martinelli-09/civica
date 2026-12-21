//! Lo storico degli stati di un socio corretto a mano: chi gestisce aggiunge, corregge o toglie
//! una voce con la sua data (uno storico registrato dopo, o portato da un altro gestionale). Lo
//! stato attuale non cambia: lo decidono il calcolo o lo stato fissato a mano.

use crate::http::Valid;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{Membership, MembershipPolicy, MembershipStatusChange};
use crate::sql::Fetch as _;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct StatusChangeInput {
    /// Il giorno del cambio, non nel futuro.
    #[schema(value_type = chrono::NaiveDate)]
    pub changed_on: laravel::time::civil::Date,
    /// Stato di prima; assente = nessuno (l'ingresso).
    pub from_code: Option<String>,
    /// Stato di dopo; assente = nessuno (l'uscita dal calcolo).
    pub to_code: Option<String>,
    pub reason: String,
    /// Delibera, se c'è.
    pub r#ref: Option<String>,
}

/// La voce controllata: giorno non futuro, motivo, stati dell'entità del socio.
async fn checked(
    membership: Uuid,
    c: &StatusChangeInput,
) -> laravel::Result<(laravel::time::Timestamp, String, Option<String>)> {
    let day = crate::support::time::to_naive(c.changed_on);
    let reason = c.reason.trim();
    if reason.is_empty() || day > crate::tenancy::today().await? {
        return Err(AppError::MembershipInvalid.into());
    }
    let entity = Membership::query()
        .filter(Membership::id.eq(membership))
        .value(Membership::legal_entity_id)
        .await?
        .ok_or(AppError::NotFound)?;
    for code in [&c.from_code, &c.to_code].into_iter().flatten() {
        let known: bool = crate::sql::query(
            "select exists (select 1 from membership_status_rule where legal_entity_id = $1 and code = $2)",
        )
        .bind(entity)
        .bind(code)
        .scalar_one()
        .await?;
        if !known {
            return Err(AppError::MembershipInvalid.into());
        }
    }
    let at = crate::support::time::from_utc(crate::actions::register::midnight(day));
    let r#ref = c.r#ref.as_deref().map(str::trim).filter(|r| !r.is_empty());
    Ok((at, reason.to_owned(), r#ref.map(str::to_owned)))
}

/// Aggiunge una voce allo storico degli stati. Permesso `membership.status_set`.
#[utoipa::path(post, path = "/memberships/{membership}/status-changes", tag = "members", params(("membership" = Uuid, Path)),
    request_body = StatusChangeInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`membership.invalid`: giorno futuro, motivo mancante o stato sconosciuto"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(membership): Params<Uuid>,
    Valid(c): Valid<StatusChangeInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(MembershipPolicy::set_status, ()).await?;
    let (changed_at, reason, decision_ref) = checked(membership, &c).await?;
    let row = create!(MembershipStatusChange {
        membership_id: membership,
        from_code: c.from_code.clone(),
        to_code: c.to_code.clone(),
        changed_at,
        by_account_id: Some(current.id),
        reason,
        decision_ref,
    })
    .await?;
    Ok(Created(Saved { id: row.id }))
}

/// La voce di quel socio, o 404.
async fn find(membership: Uuid, change: Uuid) -> laravel::Result<MembershipStatusChange> {
    Ok(MembershipStatusChange::query()
        .filter(MembershipStatusChange::id.eq(change))
        .filter(MembershipStatusChange::membership_id.eq(membership))
        .first()
        .await?
        .ok_or(AppError::NotFound)?)
}

/// Corregge una voce dello storico, anche una del calcolo automatico (diventa di chi la corregge).
/// Permesso `membership.status_set`.
#[utoipa::path(put, path = "/memberships/{membership}/status-changes/{change}", tag = "members",
    params(("membership" = Uuid, Path), ("change" = Uuid, Path)),
    request_body = StatusChangeInput, security(("session" = [])),
    responses((status = 204, description = "Corretta"),
              (status = 400, body = ErrorBody, description = "`membership.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params((membership, change)): Params<(Uuid, Uuid)>,
    Valid(c): Valid<StatusChangeInput>,
) -> laravel::Result<NoContent> {
    current.authorize(MembershipPolicy::set_status, ()).await?;
    let mut row = find(membership, change).await?;
    let (changed_at, reason, decision_ref) = checked(membership, &c).await?;
    update!(row {
        from_code: c.from_code.clone(),
        to_code: c.to_code.clone(),
        changed_at,
        by_account_id: Some(current.id),
        reason,
        decision_ref,
    })
    .await?;
    Ok(NoContent)
}

/// Toglie una voce dallo storico (registrata per errore, o rifatta con la data giusta). Permesso
/// `membership.status_set`.
#[utoipa::path(delete, path = "/memberships/{membership}/status-changes/{change}", tag = "members",
    params(("membership" = Uuid, Path), ("change" = Uuid, Path)), security(("session" = [])),
    responses((status = 204, description = "Tolta"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params((membership, change)): Params<(Uuid, Uuid)>,
) -> laravel::Result<NoContent> {
    current.authorize(MembershipPolicy::set_status, ()).await?;
    find(membership, change).await?;
    MembershipStatusChange::query()
        .filter(MembershipStatusChange::id.eq(change))
        .delete()
        .await?;
    Ok(NoContent)
}
