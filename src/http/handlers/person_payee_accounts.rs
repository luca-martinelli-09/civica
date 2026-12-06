//! L'IBAN del collaboratore, cifrato: vale per i bonifici solo dopo la verifica del tesoriere.

use crate::http::Valid;
use chrono::{DateTime, NaiveDate, Utc};
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::db::{self, values};
use laravel::model::create;

use crate::AppState;
use crate::actions::staff::IBAN_CONTEXT;
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{PayeeBankAccount, StaffPolicy};
use crate::support::time::{to_naive, to_utc};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PayeeAccount {
    pub id: Uuid,
    pub iban_last4: String,
    pub holder_name: String,
    pub valid_from: NaiveDate,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub verified_at: Option<DateTime<Utc>>,
    /// Inserito da chi accede: lui non può verificarlo.
    pub entered_by_me: bool,
}

/// Il conto valido del collaboratore (solo le ultime cifre). Lo staff o la persona stessa.
#[utoipa::path(get, path = "/persons/{person}/payee-account", tag = "staff", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Option<PayeeAccount>)))]
pub async fn show(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Option<PayeeAccount>>> {
    let person = person.id;
    current.authorize(StaffPolicy::edit_person, &person).await?;
    let row = PayeeBankAccount::query()
        .filter(PayeeBankAccount::person_id.eq(person) & PayeeBankAccount::valid_to.is_null())
        .first()
        .await?
        .map(|a| PayeeAccount {
            id: a.id,
            iban_last4: a.iban_last4,
            holder_name: a.holder_name,
            valid_from: to_naive(a.valid_from),
            verified_at: a.verified_at.map(to_utc),
            entered_by_me: a.entered_by_account_id == Some(current.id),
        });
    Ok(Json(row))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PayeeInput {
    pub iban: String,
    pub holder_name: String,
}

/// Nuovo IBAN del collaboratore: sostituisce il precedente e non vale per i bonifici finché il
/// tesoriere non lo verifica. Lo staff o la persona stessa.
#[utoipa::path(post, path = "/persons/{person}/payee-account", tag = "staff", params(("person" = Uuid, Path)),
    request_body = PayeeInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(p): Valid<PayeeInput>,
) -> laravel::Result<Created<Saved>> {
    let iban = crate::bank_files::iban(&p.iban)
        .ok_or_else(|| AppError::StaffInvalid("IBAN non valido".into()))?;
    if p.holder_name.trim().is_empty() {
        return Err(AppError::StaffInvalid("intestatario".into()).into());
    }
    current.authorize(StaffPolicy::edit_person, &person).await?;
    PayeeBankAccount::query()
        .filter(PayeeBankAccount::person_id.eq(person) & PayeeBankAccount::valid_to.is_null())
        .update_values(values! { valid_to: db::raw!("(now() at time zone 'Europe/Rome')::date") })
        .await?;
    let enc = crypto::encrypt(
        &state.master_key,
        current.tenant.id,
        IBAN_CONTEXT,
        iban.as_bytes(),
    )
    .await?;
    let id = create!(PayeeBankAccount {
        person_id: person,
        iban_enc: enc,
        iban_last4: &iban[iban.len() - 4..],
        holder_name: p.holder_name.trim(),
        entered_by_account_id: current.id,
    })
    .await?
    .id;
    Ok(Created(Saved { id }))
}
