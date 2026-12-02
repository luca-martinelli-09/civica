//! Livello Rete (piano F13): un ente capofila apre una rete e invita altri enti per indirizzo;
//! ogni ente aderente accetta scegliendo quali aggregati concedere e li cambia o li ritira quando
//! vuole. La capofila vede, per ente e in totale, solo i numeri concessi: soci in corso, iscrizioni
//! attive, incassi dell'anno. Le persone non escono mai dall'ente. Permesso `network.manage`.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Datelike, Utc};
use laravel::db::{self, col, values};
use serde::{Deserialize, Serialize};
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
async fn aggregates(tenant: Uuid, shares: &[String]) -> Result<NetworkAggregates, AppError> {
    let has = |s: &str| shares.iter().any(|x| x == s);
    crate::tenancy::run(tenant, async || {
        let year = crate::tenancy::today().await?.year();
        let mut out = NetworkAggregates::default();
        if has("members") {
            out.members = Some(
                crate::models::Membership::query()
                    .filter(crate::models::Membership::ended_on.is_null())
                    .count()
                    .await? as i64,
            );
        }
        if has("enrollments") {
            out.enrollments = Some(
                crate::models::Enrollment::query()
                    .filter(crate::models::Enrollment::status.is_in(["active", "trial"]))
                    .count()
                    .await? as i64,
            );
        }
        if has("revenue") {
            out.revenue_cents = Some(
                db::table("payment")
                    .filter(col("status").eq("succeeded") & col("received_on").year().eq(year))
                    .sum::<i64>("amount_cents")
                    .await?
                    .unwrap_or(0),
            );
        }
        Ok(out)
    })
    .await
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
    State(_state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Option<Network>>, AppError> {
    current.require(NETWORK_MANAGE).await?;
    let Some((id, name)): Option<(Uuid, String)> = db::table("platform.network")
        .select(["id", "name"])
        .filter(col("owner_tenant_id").eq(current.tenant.id))
        .first()
        .await?
    else {
        return Ok(Json(None));
    };
    // SQL: gli aggregati concessi sono un `text[]`, con date chrono del contratto
    let rows: Vec<MemberRow> = crate::sql::query(
        "select t.id, t.name, t.slug, m.status, m.shares, m.joined_at
         from platform.network_member m join platform.tenant t on t.id = m.tenant_id
         where m.network_id = $1 order by m.status, t.name",
    )
    .bind(id)
    .all()
    .await?;
    let mut totals = NetworkAggregates::default();
    let mut members = Vec::with_capacity(rows.len());
    for (tenant_id, name, slug, status, shares, joined_at) in rows {
        let aggregates = if status == "active" {
            aggregates(tenant_id, &shares).await?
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
    current: CurrentAccount,
    Json(n): Json<NetworkInput>,
) -> Result<StatusCode, AppError> {
    if n.name.trim().is_empty() {
        return Err(invalid("nome della rete"));
    }
    current.require(NETWORK_MANAGE).await?;
    let done = db::table("platform.network")
        .insert_or_ignore(values! { owner_tenant_id: current.tenant.id, name: n.name.trim() })
        .await?;
    if done == 0 {
        return Err(invalid("l'ente ha già una rete"));
    }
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
    current: CurrentAccount,
    Json(i): Json<NetworkInvite>,
) -> Result<StatusCode, AppError> {
    current.require(NETWORK_MANAGE).await?;
    let network: Uuid = db::table("platform.network")
        .filter(col("owner_tenant_id").eq(current.tenant.id))
        .value("id")
        .await?
        .ok_or_else(|| invalid("prima si apre la rete"))?;
    let slug = &i.slug;
    let tenant: Uuid = db::table("platform.tenant")
        .filter(db::raw!("slug = lower(trim({slug}))") & col("status").eq("active"))
        .value("id")
        .await?
        .ok_or_else(|| invalid("ente sconosciuto"))?;
    if tenant == current.tenant.id {
        return Err(invalid("la capofila non si invita"));
    }
    // SQL: upsert con la `where`: si reinvita solo un ente uscito
    crate::sql::query(
        "insert into platform.network_member (network_id, tenant_id) values ($1, $2)
         on conflict (network_id, tenant_id) do update set status = 'invited', changed_at = now()
         where platform.network_member.status = 'left'",
    )
    .bind(network)
    .bind(tenant)
    .exec()
    .await?;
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
    current: CurrentAccount,
) -> Result<Json<Vec<NetworkMembership>>, AppError> {
    current.require(NETWORK_MANAGE).await?;
    // SQL: gli aggregati concessi sono un `text[]`
    let rows = crate::sql::query(
        "select n.id as network_id, n.name as network_name, t.name as owner_name, m.status, m.shares
         from platform.network_member m join platform.network n on n.id = m.network_id
         join platform.tenant t on t.id = n.owner_tenant_id
         where m.tenant_id = $1 order by n.name",
    )
    .bind(current.tenant.id).all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NetworkConsent {
    /// Aggregati concessi: `members`, `enrollments`, `revenue`.
    pub shares: Vec<String>,
}

/// Aderisce alla rete (o cambia gli aggregati concessi). Senza aggregati l'ente resta nella rete
/// ma la capofila non vede nulla.
#[utoipa::path(put, path = "/network-memberships/{network_membership}", tag = "network", params(("network_membership" = Uuid, Path)),
    request_body = NetworkConsent, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn consent(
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
    current.require(NETWORK_MANAGE).await?;
    // SQL: gli aggregati concessi sono un `text[]`, che il query builder non lega
    let done = crate::sql::query(
        "update platform.network_member set status = 'active', shares = $3, joined_at = coalesce(joined_at, now()),
                changed_at = now()
         where network_id = $1 and tenant_id = $2 and status in ('invited', 'active')",
    )
    .bind(id)
    .bind(current.tenant.id)
    .bind(&shares).exec()
    .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Esce dalla rete (o rifiuta l'invito): la capofila non vede più nulla.
#[utoipa::path(delete, path = "/network-memberships/{network_membership}", tag = "network", params(("network_membership" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn leave(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.require(NETWORK_MANAGE).await?;
    let done = db::table("platform.network_member")
        .filter(
            col("network_id").eq(id)
                & col("tenant_id").eq(current.tenant.id)
                & col("status").ne("left"),
        )
        .update(values! {
            status: "left",
            shares: db::raw!("'{{}}'"),
            changed_at: db::raw!("now()"),
        })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}
