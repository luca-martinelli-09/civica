//! Livello Rete (piano F13): un ente capofila apre una rete e invita altri enti per indirizzo;
//! ogni ente aderente accetta scegliendo quali aggregati concedere e li cambia o li ritira quando
//! vuole. La capofila vede, per ente e in totale, solo i numeri concessi: soci in corso, iscrizioni
//! attive, incassi dell'anno. Le persone non escono mai dall'ente. Permesso `network.manage`.

use crate::http::Valid;
use chrono::{DateTime, Datelike, Utc};
use laravel::http::{Json, NoContent};
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::NETWORK_MANAGE;

pub(crate) fn invalid(why: impl Into<String>) -> AppError {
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
            out.revenue_cents = Some(crate::actions::data::networks::revenue_of_year(year).await?);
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

/// La rete di cui l'ente è capofila, con gli aggregati concessi; assente se non ne ha una.
#[utoipa::path(get, path = "/network", tag = "network", security(("session" = [])),
    responses((status = 200, body = Option<Network>)))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<Option<Network>>> {
    current.require(NETWORK_MANAGE).await?;
    let Some((id, name)) = crate::actions::data::networks::owned_by(current.tenant.id).await?
    else {
        return Ok(Json(None));
    };
    let rows = crate::actions::data::networks::members(id).await?;
    let mut totals = NetworkAggregates::default();
    let mut members = Vec::with_capacity(rows.len());
    for (tenant_id, name, slug, status, shares, joined_at) in rows {
        let aggregates = if status == "active" {
            aggregates(tenant_id, &shares.0).await?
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
            shares: shares.0,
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NetworkInput {
    pub name: String,
}

/// Apre la rete di cui l'ente è capofila (una per ente).
#[utoipa::path(post, path = "/network", tag = "network", request_body = NetworkInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`network.invalid`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(n): Valid<NetworkInput>,
) -> laravel::Result<NoContent> {
    if n.name.trim().is_empty() {
        return Err(invalid("nome della rete").into());
    }
    current.require(NETWORK_MANAGE).await?;
    let done = crate::actions::data::networks::create(current.tenant.id, n.name.trim()).await?;
    if done == 0 {
        return Err(invalid("l'ente ha già una rete").into());
    }
    Ok(NoContent)
}
