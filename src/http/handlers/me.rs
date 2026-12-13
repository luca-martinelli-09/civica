//! Chi chiede: `GET /me`, l'account e la persona della sessione.

use laravel::http::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Me {
    pub account_id: Uuid,
    pub email: String,
    pub locale: Option<String>,
    /// Lingua predefinita dell'ente, per chi non ne ha scelta una.
    pub tenant_locale: String,
    pub first_name: String,
    pub last_name: String,
    pub tenant_slug: String,
    pub two_factor_enabled: bool,
    /// Ha una password (senza: passkey, SSO o link di accesso; la si sceglie dalla reimpostazione).
    pub has_password: bool,
    /// La nuova email di accesso chiesta e non ancora confermata dal link mandato lì.
    pub pending_email: Option<String>,
    /// Finché è vero, l'API risponde solo a `/me`, `/auth/logout` e `/auth/2fa/*`.
    pub two_factor_setup_required: bool,
    /// Ruoli validi oggi (per esempio per scrivere una nota visibile a uno di essi).
    #[sqlx(json)]
    pub roles: Vec<MyRole>,
    /// L'ente è in sola lettura per un abbonamento non pagato.
    pub read_only: bool,
    /// Moduli che l'ente ha tolto dal menu.
    #[sqlx(json)]
    pub hidden_modules: Vec<String>,
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct MyRole {
    pub id: Uuid,
    pub name: String,
}

/// Account e persona collegati alla sessione.
#[utoipa::path(get, path = "/me", tag = "auth", security(("session" = [])),
    responses((status = 200, body = Me),
              (status = 401, body = ErrorBody, description = "`auth.unauthenticated`")))]
pub async fn show(account: CurrentAccount) -> laravel::Result<Json<Me>> {
    // SQL: ruoli di oggi in un `jsonb_agg` e campi da tabelle della piattaforma
    let me = crate::sql::query(
        "select a.id as account_id, a.email, a.locale, p.first_name, p.last_name, $2 as tenant_slug,
                $4 as read_only, $5 as tenant_locale,
                (select t.hidden_modules from platform.tenant t where t.id = a.tenant_id) as hidden_modules,
                a.totp_enabled_at is not null as two_factor_enabled, a.password_hash is not null as has_password,
                (select t.email from auth_token t where t.tenant_id = a.tenant_id and t.account_id = a.id
                   and t.purpose = 'email_change' and t.used_at is null and t.expires_at > now()
                 order by t.created_at desc limit 1) as pending_email, $3 as two_factor_setup_required,
                coalesce((select jsonb_agg(distinct jsonb_build_object('id', r.id, 'name',
                                  coalesce(r.name_i18n ->> t.default_locale, r.name_i18n ->> 'it')))
                          from role_assignment ra
                          join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
                          join platform.tenant t on t.id = ra.tenant_id
                          where ra.account_id = a.id and (now() at time zone 'Europe/Rome')::date >= ra.valid_from
                            and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)), '[]') as roles
         from account a join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
         where a.id = $1",
    )
    .bind(account.id)
    .bind(&account.tenant.slug)
    .bind(account.two_factor_setup_required)
    .bind(account.tenant.read_only)
    .bind(&account.tenant.default_locale)
    .one::<Me>()
    .await?;
    Ok(Json(me))
}
