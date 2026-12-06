//! Assegnazioni dei ruoli agli account, con date e, per i ruoli limitati, la sezione o il gruppo:
//! una delega temporanea è un'assegnazione con la data di fine.

use crate::http::Valid;
use laravel::db::{self, values};
use laravel::http::{Created, NoContent};
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::http::handlers::roles::RoleSaved;
use crate::models::{self, RoleAssignment, RolePolicy};
use crate::sql::Fetch as _;
use crate::support::time::from_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NewAssignment {
    pub account_id: Uuid,
    pub role_id: Uuid,
    /// Solo per un ruolo limitato a una sezione.
    pub section_id: Option<Uuid>,
    /// Solo per un ruolo limitato a un gruppo.
    pub standing_group_id: Option<Uuid>,
    /// Predefinito: oggi.
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_from: Option<laravel::time::civil::Date>,
    /// Con la data di fine è una delega temporanea: dal giorno dopo non vale più.
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_to: Option<laravel::time::civil::Date>,
    pub note: Option<String>,
}

/// Assegna un ruolo a un account. Permesso `role.manage`.
#[utoipa::path(post, path = "/role-assignments", tag = "roles", request_body = NewAssignment,
    security(("session" = [])),
    responses((status = 201, body = RoleSaved),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`, `role.scope_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: account, ruolo o ambito inesistenti")))]
pub async fn store(
    current: CurrentAccount,
    Valid(a): Valid<NewAssignment>,
) -> laravel::Result<Created<RoleSaved>> {
    let from = a
        .valid_from
        .unwrap_or_else(|| from_naive(crate::tenancy::today_offline()));
    if a.valid_to.is_some_and(|to| to < from) {
        return Err(AppError::DatesInvalid.into());
    }
    current.authorize(RolePolicy::manage, ()).await?;
    let reach = models::Role::find(a.role_id)
        .await?
        .ok_or(AppError::NotFound)?
        .reach;
    let scope_ok = match reach.as_str() {
        "section" => a.section_id.is_some() && a.standing_group_id.is_none(),
        "group" => a.standing_group_id.is_some() && a.section_id.is_none(),
        _ => a.section_id.is_none() && a.standing_group_id.is_none(),
    };
    if !scope_ok {
        return Err(AppError::ScopeInvalid.into());
    }
    let note = a.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let id = create!(RoleAssignment {
        account_id: a.account_id,
        role_id: a.role_id,
        section_id: a.section_id,
        standing_group_id: a.standing_group_id,
        valid_from: from,
        valid_to: a.valid_to,
        note,
    })
    .await
    .map_err(|e| match laravel::db::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?
    .id;
    events::emit(
        "role.assigned",
        "role_assignment",
        id,
        json!({"account_id": a.account_id, "role_id": a.role_id}),
    )
    .await?;
    Ok(Created(RoleSaved { id }))
}

/// Toglie un ruolo da oggi: l'assegnazione resta nello storico con la data di fine (o sparisce se
/// non era ancora cominciata). L'ultimo amministratore non si toglie. Permesso `role.manage`.
#[utoipa::path(post, path = "/role-assignments/{role_assignment}/end", tag = "roles", params(("role_assignment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolto"),
              (status = 400, body = ErrorBody, description = "`role.last_admin`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
// prima si contano gli amministratori bloccandoli, poi si cerca l'assegnazione: niente binding
pub async fn end(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
    current.authorize(RolePolicy::manage, ()).await?;
    // le assegnazioni del ruolo admin si contano bloccandole: due rimozioni insieme non lasciano l'ente senza
    // SQL: CTE con `for update` sulle assegnazioni dell'admin
    let last_admin: bool = crate::sql::query(
        "with admins as (
             select ra.id from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
             where r.is_system and r.key = 'admin' and num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0
               and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
             for update of ra)
         select $1 in (select id from admins) and (select count(*) from admins) = 1",
    )
    .bind(id).scalar_one()
    .await?;
    if last_admin {
        return Err(AppError::LastAdmin.into());
    }
    let assignment = RoleAssignment::query()
        .filter(RoleAssignment::id.eq(id))
        .filter(db::raw!(
            "valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date"
        ))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    // cominciata: resta nello storico, finita ieri; non ancora cominciata: sparisce
    let ended = RoleAssignment::query()
        .filter(RoleAssignment::id.eq(id))
        .filter(db::raw!(
            "valid_from < (now() at time zone 'Europe/Rome')::date"
        ))
        .update_values(
            values! { valid_to: db::raw!("(now() at time zone 'Europe/Rome')::date - 1") },
        )
        .await?;
    if ended == 0 {
        assignment.delete().await?;
    }
    events::emit("role.unassigned", "role_assignment", id, json!({})).await?;
    Ok(NoContent)
}
