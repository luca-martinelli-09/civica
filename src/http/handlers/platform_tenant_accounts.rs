//! Gli account con un ruolo di un ente, dalla console: quelli con cui si entra per assistenza.

use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::Operator;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TenantAccount {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub roles: Vec<String>,
}

/// Gli account con un ruolo di un ente: quelli con cui si può entrare per assistenza.
#[utoipa::path(get, path = "/platform/tenants/{tenant}/accounts", tag = "platform", params(("tenant" = Uuid, Path)),
    responses((status = 200, body = Vec<TenantAccount>)))]
pub async fn index(
    _operator: Operator,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Vec<TenantAccount>>> {
    crate::tenancy::run(id, async || {
        // SQL: i ruoli di oggi in un `array_agg`
        let rows = crate::sql::query(
            "select a.id, a.email, p.first_name || ' ' || p.last_name as name,
                array_agg(distinct coalesce(r.name_i18n ->> 'it', r.key)) as roles
         from account a
         join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
         join role_assignment ra on ra.tenant_id = a.tenant_id and ra.account_id = a.id
         join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
         where a.status = 'active' and (now() at time zone 'Europe/Rome')::date >= ra.valid_from
           and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
         group by a.id, a.email, p.first_name, p.last_name order by name",
        )
        .all()
        .await?;
        Ok(Json(rows))
    })
    .await
}
