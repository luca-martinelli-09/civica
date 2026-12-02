//! Livello Rete (piano F13): un ente capofila apre una rete e invita altri enti per indirizzo;
//! ogni ente aderente accetta scegliendo quali aggregati concedere e li cambia o li ritira quando
//! vuole. La capofila vede, per ente e in totale, solo i numeri concessi: soci in corso, iscrizioni
//! attive, incassi dell'anno. Le persone non escono mai dall'ente. Permesso `network.manage`.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::NETWORK_MANAGE;

/// Aggregati che un ente può concedere.
const SHARES: [&str; 3] = ["members", "enrollments", "revenue"];

fn invalid(why: impl Into<String>) -> AppError {
    AppError::NetworkInvalid(why.into())
}

/// I numeri di un ente aderente; assente = non concesso.
#[derive(Serialize, Default, utoipa::ToSchema)]
pub struct NetworkAggregates {
    /// Soci in corso.
    pub members: Option<i64>,
    /// Iscrizioni attive o in prova.
    pub enrollments: Option<i64>,
    /// Incassi riusciti dell'anno in corso.
    pub revenue_cents: Option<i64>,
}

/// Gli aggregati concessi da un ente, letti con la RLS di quell'ente.
async fn aggregates(
    pool: &PgPool,
    tenant: Uuid,
    shares: &[String],
) -> Result<NetworkAggregates, AppError> {
    let has = |s: &str| shares.iter().any(|x| x == s);
    let mut tx = crate::tenancy::begin(pool, tenant).await?;
    let year = crate::tenancy::today(&mut tx).await?.year();
    let mut out = NetworkAggregates::default();
    if has("members") {
        out.members = Some(
            sqlx::query_scalar("select count(*) from membership where ended_on is null")
                .fetch_one(&mut *tx)
                .await?,
        );
    }
    if has("enrollments") {
        out.enrollments = Some(
            sqlx::query_scalar(
                "select count(*) from enrollment where status in ('active', 'trial')",
            )
            .fetch_one(&mut *tx)
            .await?,
        );
    }
    if has("revenue") {
        out.revenue_cents = Some(
            sqlx::query_scalar(
                "select coalesce(sum(amount_cents), 0)::bigint from payment
                 where status = 'succeeded' and extract(year from received_on) = $1",
            )
            .bind(year)
            .fetch_one(&mut *tx)
            .await?,
        );
    }
    tx.rollback().await?;
    Ok(out)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct NetworkMemberRow {
    pub tenant_id: Uuid,
    pub name: String,
    pub slug: String,
    /// `invited`, `active`, `left`.
    pub status: String,
    pub shares: Vec<String>,
    pub joined_at: Option<DateTime<Utc>>,
    pub aggregates: NetworkAggregates,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Network {
    pub id: Uuid,
    pub name: String,
    pub members: Vec<NetworkMemberRow>,
    /// Somme sugli enti che hanno concesso ciascun numero.
    pub totals: NetworkAggregates,
}

type MemberRow = (
    Uuid,
    String,
    String,
    String,
    Vec<String>,
    Option<DateTime<Utc>>,
);

/// La rete di cui l'ente è capofila, con gli aggregati concessi; assente se non ne ha una.
#[utoipa::path(get, path = "/network", tag = "network", security(("session" = [])),
    responses((status = 200, body = Option<Network>)))]
pub async fn network(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Option<Network>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, NETWORK_MANAGE).await?;
    let Some((id, name)): Option<(Uuid, String)> =
        sqlx::query_as("select id, name from platform.network where owner_tenant_id = $1")
            .bind(current.tenant.id)
            .fetch_optional(&mut *tx)
            .await?
    else {
        return Ok(Json(None));
    };
    let rows: Vec<MemberRow> = sqlx::query_as(
        "select t.id, t.name, t.slug, m.status, m.shares, m.joined_at
         from platform.network_member m join platform.tenant t on t.id = m.tenant_id
         where m.network_id = $1 order by m.status, t.name",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut totals = NetworkAggregates::default();
    let mut members = Vec::with_capacity(rows.len());
    for (tenant_id, name, slug, status, shares, joined_at) in rows {
        let aggregates = if status == "active" {
            aggregates(&state.pool, tenant_id, &shares).await?
        } else {
            NetworkAggregates::default()
        };
        let add = |total: &mut Option<i64>, v: Option<i64>| {
            if let Some(v) = v {
                *total = Some(total.unwrap_or(0) + v);
            }
        };
        add(&mut totals.members, aggregates.members);
        add(&mut totals.enrollments, aggregates.enrollments);
        add(&mut totals.revenue_cents, aggregates.revenue_cents);
        members.push(NetworkMemberRow {
            tenant_id,
            name,
            slug,
            status,
            shares,
            joined_at,
            aggregates,
        });
    }
    Ok(Json(Some(Network {
        id,
        name,
        members,
        totals,
    })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NetworkInput {
    pub name: String,
}

/// Apre la rete di cui l'ente è capofila (una per ente).
#[utoipa::path(post, path = "/network", tag = "network", request_body = NetworkInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`network.invalid`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(n): Json<NetworkInput>,
) -> Result<StatusCode, AppError> {
    if n.name.trim().is_empty() {
        return Err(invalid("nome della rete"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, NETWORK_MANAGE).await?;
    let done = sqlx::query(
        "insert into platform.network (owner_tenant_id, name) values ($1, $2) on conflict (owner_tenant_id) do nothing",
    )
    .bind(current.tenant.id)
    .bind(n.name.trim())
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(invalid("l'ente ha già una rete"));
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NetworkInvite {
    /// Indirizzo dell'ente da invitare.
    pub slug: String,
}

/// Invita un ente nella rete; un ente uscito si può reinvitare.
#[utoipa::path(post, path = "/network/invitations", tag = "network", request_body = NetworkInvite,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody, description = "`network.invalid`")))]
pub async fn invite(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(i): Json<NetworkInvite>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, NETWORK_MANAGE).await?;
    let network: Uuid =
        sqlx::query_scalar("select id from platform.network where owner_tenant_id = $1")
            .bind(current.tenant.id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| invalid("prima si apre la rete"))?;
    let tenant: Uuid = sqlx::query_scalar(
        "select id from platform.tenant where slug = lower(trim($1)) and status = 'active'",
    )
    .bind(&i.slug)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| invalid("ente sconosciuto"))?;
    if tenant == current.tenant.id {
        return Err(invalid("la capofila non si invita"));
    }
    sqlx::query(
        "insert into platform.network_member (network_id, tenant_id) values ($1, $2)
         on conflict (network_id, tenant_id) do update set status = 'invited', changed_at = now()
         where platform.network_member.status = 'left'",
    )
    .bind(network)
    .bind(tenant)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct NetworkMembership {
    pub network_id: Uuid,
    pub network_name: String,
    /// L'ente capofila.
    pub owner_name: String,
    pub status: String,
    pub shares: Vec<String>,
}

/// Le reti a cui l'ente è invitato o aderisce, con gli aggregati che concede.
#[utoipa::path(get, path = "/network-memberships", tag = "network", security(("session" = [])),
    responses((status = 200, body = Vec<NetworkMembership>)))]
pub async fn memberships(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<NetworkMembership>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, NETWORK_MANAGE).await?;
    let rows = sqlx::query_as(
        "select n.id as network_id, n.name as network_name, t.name as owner_name, m.status, m.shares
         from platform.network_member m join platform.network n on n.id = m.network_id
         join platform.tenant t on t.id = n.owner_tenant_id
         where m.tenant_id = $1 order by n.name",
    )
    .bind(current.tenant.id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NetworkConsent {
    /// Aggregati concessi: `members`, `enrollments`, `revenue`.
    pub shares: Vec<String>,
}

/// Aderisce alla rete (o cambia gli aggregati concessi). Senza aggregati l'ente resta nella rete
/// ma la capofila non vede nulla.
#[utoipa::path(put, path = "/network-memberships/{id}", tag = "network", params(("id" = Uuid, Path)),
    request_body = NetworkConsent, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn consent(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(c): Json<NetworkConsent>,
) -> Result<StatusCode, AppError> {
    if c.shares.iter().any(|s| !SHARES.contains(&s.as_str())) {
        return Err(invalid("aggregato sconosciuto"));
    }
    let mut shares = c.shares;
    shares.sort();
    shares.dedup();
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, NETWORK_MANAGE).await?;
    let done = sqlx::query(
        "update platform.network_member set status = 'active', shares = $3, joined_at = coalesce(joined_at, now()),
                changed_at = now()
         where network_id = $1 and tenant_id = $2 and status in ('invited', 'active')",
    )
    .bind(id)
    .bind(current.tenant.id)
    .bind(&shares)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Esce dalla rete (o rifiuta l'invito): la capofila non vede più nulla.
#[utoipa::path(delete, path = "/network-memberships/{id}", tag = "network", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn leave(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, NETWORK_MANAGE).await?;
    let done = sqlx::query(
        "update platform.network_member set status = 'left', shares = '{}', changed_at = now()
         where network_id = $1 and tenant_id = $2 and status <> 'left'",
    )
    .bind(id)
    .bind(current.tenant.id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
