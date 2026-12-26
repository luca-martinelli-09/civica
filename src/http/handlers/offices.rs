//! Cariche: nomina e chiusura, coi ruoli del gestionale che concedono.

use crate::http::Valid;
use laravel::http::Created;
use laravel::http::NoContent;
use laravel::model::{create, update as save};
use laravel::prelude::Authorizable as _;
use laravel::time::civil::Date;
use uuid::Uuid;

use crate::actions::governance::ensure_defaults;
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, GovernancePolicy};
use crate::support::time::from_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OfficeInput {
    pub body_id: Uuid,
    pub person_id: Uuid,
    pub role: String,
    #[schema(value_type = Option<NaiveDate>)]
    pub starts_on: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<NaiveDate>)]
    pub term_ends_on: Option<laravel::time::civil::Date>,
    /// Chi l'ha eletto o nominato, es. «Assemblea dei soci del 12/04/2025».
    #[serde(default)]
    pub appointed_by: Option<String>,
    /// Compenso annuo in centesimi; 0 = a titolo gratuito.
    #[serde(default)]
    pub compensation_cents: Option<i64>,
}

/// Il giorno d'inizio, con date e compenso controllati.
fn check(o: &OfficeInput) -> Result<Date, AppError> {
    let starts = o
        .starts_on
        .unwrap_or_else(|| from_naive(crate::tenancy::today_offline()));
    if o.term_ends_on.is_some_and(|t| t < starts) {
        return Err(AppError::GovernanceInvalid(
            "fine del mandato prima dell'inizio".into(),
        ));
    }
    if o.compensation_cents.is_some_and(|c| c < 0) {
        return Err(AppError::GovernanceInvalid("compenso".into()));
    }
    Ok(starts)
}

/// Una carica che dà ruoli del gestionale la assegna solo chi può darli (`role.manage`).
async fn may_grant(current: &CurrentAccount, office_role: &str) -> Result<(), AppError> {
    let roles = crate::actions::data::offices::granted(office_role).await?;
    if !roles.is_empty() {
        current.require(crate::permissions::ROLE_MANAGE).await?;
        crate::permissions::may_give_roles(current.id, &roles).await?;
    }
    Ok(())
}

/// Togliere i ruoli dati da una carica vuole `role.manage`, e non toglie l'ultimo amministratore.
pub(crate) async fn may_revoke(current: &CurrentAccount, office: Uuid) -> Result<(), AppError> {
    for assignment in crate::actions::data::offices::given(office).await? {
        current.require(crate::permissions::ROLE_MANAGE).await?;
        if crate::actions::data::role_assignments::is_last_admin(assignment).await? {
            return Err(AppError::LastAdmin);
        }
    }
    Ok(())
}

/// Nomina in una carica. Permesso `governance.manage`.
#[utoipa::path(post, path = "/offices", tag = "governance", request_body = OfficeInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(o): Valid<OfficeInput>,
) -> laravel::Result<Created<Saved>> {
    let starts = check(&o)?;
    current.authorize(GovernancePolicy::manage, ()).await?;
    ensure_defaults(&current.tenant.default_locale).await?;
    if !crate::actions::inventory::in_list("office_roles", &o.role).await? {
        return Err(AppError::GovernanceInvalid("carica fuori dall'elenco".into()).into());
    }
    may_grant(&current, &o.role).await?;
    let id = create!(models::Office {
        body_id: o.body_id,
        person_id: o.person_id,
        role: &o.role,
        starts_on: starts,
        term_ends_on: o.term_ends_on,
        appointed_by: o
            .appointed_by
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        compensation_cents: o.compensation_cents,
    })
    .await?
    .id;
    crate::actions::data::offices::grant_roles(id).await?;
    Ok(Created(Saved { id }))
}

/// Corregge una carica; cambiando persona o carica cambiano anche i ruoli del gestionale che dà.
/// Permesso `governance.manage`.
#[utoipa::path(put, path = "/offices/{office}", tag = "governance", params(("office" = Uuid, Path)),
    request_body = OfficeInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`governance.invalid`"), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    mut office: models::Office,
    Valid(o): Valid<OfficeInput>,
) -> laravel::Result<NoContent> {
    let starts = check(&o)?;
    current.authorize(GovernancePolicy::manage, ()).await?;
    if office.ended_on.is_some_and(|end| end < starts) {
        return Err(AppError::GovernanceInvalid("inizio dopo la fine della carica".into()).into());
    }
    // una carica tolta dall'elenco resta a chi l'aveva
    if o.role != office.role && !crate::actions::inventory::in_list("office_roles", &o.role).await?
    {
        return Err(AppError::GovernanceInvalid("carica fuori dall'elenco".into()).into());
    }
    let moved = o.role != office.role || o.person_id != office.person_id;
    if moved || o.term_ends_on != office.term_ends_on || starts != office.starts_on {
        may_grant(&current, &o.role).await?;
        may_revoke(&current, office.id).await?;
    }
    let was_until = office.ended_on.or(office.term_ends_on);
    save!(office {
        body_id: o.body_id,
        person_id: o.person_id,
        role: &o.role,
        starts_on: starts,
        term_ends_on: o.term_ends_on,
        appointed_by: o
            .appointed_by
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        compensation_cents: o.compensation_cents,
    })
    .await?;
    if moved {
        crate::actions::data::offices::revoke_roles(office.id).await?;
        crate::actions::data::offices::grant_roles(office.id).await?;
    } else {
        crate::actions::data::offices::move_roles(office.id, was_until).await?;
    }
    Ok(NoContent)
}

/// Elimina una carica inserita per errore, con i ruoli del gestionale che dava; una finita si
/// chiude, e una già comunicata al RUNTS resta. Permesso `governance.manage`.
#[utoipa::path(delete, path = "/offices/{office}", tag = "governance", params(("office" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminata"), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`office.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    office: models::Office,
) -> laravel::Result<NoContent> {
    current.authorize(GovernancePolicy::manage, ()).await?;
    may_revoke(&current, office.id).await?;
    removals::refuse_if(office.runts_notified_on.is_some(), "office.in_use")?;
    crate::actions::data::offices::revoke_roles(office.id).await?;
    removals::remove("office", office.id, "office.in_use").await?;
    Ok(NoContent)
}
