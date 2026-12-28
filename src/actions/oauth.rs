//! Autorizzazione OAuth 2.1 per il server MCP (`mcp.rs`): ogni ente è il suo authorization server,
//! con issuer il proprio dominio. Qui issuer e token di accesso; gli handler (RFC 8414, 9728,
//! 7591, 6749, 7009 e il consenso) sono in `oauth`, `oauth_authorizations` e `oauth_grants`.

use std::collections::BTreeMap;

use axum::http::{HeaderMap, Method};
use laravel::db::{self, values};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::token_hash;
use crate::models::OauthGrant;
use crate::sql::Fetch as _;
use crate::tenancy::origin;

/// `https://<dominio dell'ente>`: l'issuer, e la base degli indirizzi nei metadati.
pub fn issuer(state: &AppState, headers: &HeaderMap) -> String {
    origin(headers, state.secure_cookies)
}

/// Livello concesso a un client in un'area: nessuno, lettura (le GET) o scrittura.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    utoipa::ToSchema,
)]
#[serde(rename_all = "lowercase")]
#[schema(as = AccessLevel)]
pub enum Level {
    #[default]
    None,
    Read,
    Write,
}

/// Le aree del consenso e i percorsi dell'API di ciascuna (per segmenti, `*` è un segmento
/// qualunque). Vale il percorso più lungo che combacia; un percorso che non è in nessuna area è
/// di `settings`. La tabella è descritta in `docs/mcp-areas.md`.
pub const AREAS: [(&str, &[&str]); 8] = [
    (
        "registry",
        &[
            "/persons",
            "/organizations",
            // le modifiche in massa: di persone e soci; i permessi dell'account decidono il resto
            "/bulk-changes",
            "/parties",
            "/person-tags",
            "/person-relations",
            "/person-relationships",
            "/organization-relations",
            "/relation-types",
            "/relationship-types",
            "/guardianships",
            "/contact-points",
            "/contact-logs",
            "/contact-channels",
            "/tags",
            "/notes",
            "/merges",
            "/trash",
            "/search",
            "/tax-code",
            "/standing-groups",
            "/standing-group-members",
        ],
    ),
    (
        "membership",
        &[
            "/memberships",
            "/membership-applications",
            "/membership-types",
            "/membership-status-rules",
            "/members",
            "/cards",
            "/affiliation-bodies",
            "/insurance-policies",
            "/bodies",
            "/governance",
            "/persons/*/cards",
        ],
    ),
    (
        "activities",
        &[
            "/enrollments",
            "/offers",
            "/offer-types",
            "/offer-schedules",
            "/occurrences",
            "/seasons",
            "/units",
            "/unit-types",
            "/structure",
            "/payment-methods",
            "/teaching",
            "/engagements",
            "/staff-hours",
            "/staff-roles",
            "/staff-thresholds",
            "/volunteer-coverage",
            "/checkin-lists",
            "/checkin-accesses",
            "/conditions",
            "/holidays",
            "/places",
            "/offices",
            "/projects",
            "/tasks",
            "/task-files",
            "/task-statuses",
            "/practices",
            "/practice-types",
            "/persons/*/enrollments",
            "/persons/*/passes",
            "/persons/*/register",
        ],
    ),
    (
        "bookings",
        &[
            "/bookings",
            "/bookable-spaces",
            "/spaces",
            "/space-closures",
            "/assets",
            "/asset-categories",
            "/asset-files",
            "/asset-labels",
            "/asset-loans",
            "/asset-options",
            "/asset-stocks",
            "/inventory-sessions",
            "/loan-requests",
        ],
    ),
    (
        "accounting",
        &[
            "/movements",
            "/payments",
            "/charges",
            "/installments",
            "/installment-plans",
            "/reminders",
            "/bookings/*/payments",
            "/bank",
            "/cash",
            "/cash-accounts",
            "/cash-entries",
            "/cash-transfers",
            "/billing-documents",
            "/fiscal",
            "/fiscal-documents",
            "/invoices",
            "/invoice-drafts",
            "/document-issuances",
            "/estimates",
            "/expenses",
            "/expense-claims",
            "/donations",
            "/revenue",
            "/revenue-categories",
            "/revenue-natures",
            "/cost-centers",
            "/price-lists",
            "/price-rules",
            "/payee-accounts",
            "/payout-batches",
            "/tax-rules",
            "/compensations",
            "/persons/*/charges",
            "/persons/*/credit",
            "/persons/*/payments",
            "/persons/*/payee-account",
            "/persons/*/tax-summary",
            "/persons/*/expense-claims",
            "/persons/*/compensation-declaration",
            "/organizations/*/charges",
            "/organizations/*/estimates",
            "/organizations/*/invoices",
            "/organizations/*/payments",
            "/parties/*/estimates",
            "/parties/*/invoices",
            "/offers/*/prices",
            "/memberships/*/fees",
            "/memberships/*/periods/*/charge",
            "/memberships/*/periods/*/charge-candidates",
        ],
    ),
    (
        "documents",
        &[
            "/documents",
            "/document-requests",
            "/document-templates",
            "/document-types",
            "/issued-documents",
            "/notices",
            "/email-notices",
            "/persons/*/documents",
            "/persons/*/issued-documents",
        ],
    ),
    (
        "exports",
        &[
            "/exports",
            "/export-runs",
            // documenti di più aree in un solo PDF
            "/document-bundles",
            "/export-templates",
            "/queries",
            "/lists",
            "/imports",
            "/import-mappings",
            "/tenant-export",
            "/persons/export",
            // tutto ciò che c'è su una persona, anche contabilità e documenti
            "/persons/*/data-export",
            "/persons/import",
            "/persons/labels",
        ],
    ),
    // il resto: account, ruoli, configurazione dell'ente e ciò che non ha un'area sua
    ("settings", &[]),
];

/// L'area di un percorso del contratto (senza `/api`), come indice in `AREAS`.
pub fn area(path: &str) -> usize {
    let fits = |pattern: &str| {
        let mut segments = path.split('/');
        pattern
            .split('/')
            .all(|p| segments.next().is_some_and(|s| p == "*" || p == s))
    };
    AREAS
        .iter()
        .enumerate()
        .flat_map(|(i, (_, prefixes))| prefixes.iter().map(move |p| (i, *p)))
        .filter(|(_, p)| fits(p))
        .max_by_key(|(_, p)| p.matches('/').count())
        .map_or(AREAS.len() - 1, |(i, _)| i)
}

/// Area → livello, come nel jsonb e nel contratto.
pub type LevelMap = BTreeMap<String, Level>;

/// I livelli di un'autorizzazione, nell'ordine di `AREAS`.
pub type Levels = [Level; AREAS.len()];

/// Il livello concesso basta per il metodo sul percorso: lettura per le GET, scrittura per il resto.
pub fn allows(levels: &Levels, method: &Method, path: &str) -> bool {
    let need = if method.is_safe() {
        Level::Read
    } else {
        Level::Write
    };
    levels[area(path)] >= need
}

/// Dalla mappa area → livello (jsonb, contratto); un'area assente è `none`.
pub fn levels(map: &BTreeMap<String, Level>) -> Levels {
    AREAS.map(|(a, _)| map.get(a).copied().unwrap_or_default())
}

/// Alla mappa area → livello, con tutte le aree.
pub fn level_map(levels: &Levels) -> BTreeMap<String, Level> {
    AREAS
        .iter()
        .zip(levels)
        .map(|((a, _), l)| ((*a).to_owned(), *l))
        .collect()
}

/// I livelli di `oauth_grant g` come jsonb, con i nomi delle aree in `$2`: un'autorizzazione data
/// prima dei livelli per area ha il suo `scope` (`read`, `write`) in ogni area.
pub const GRANT_LEVELS: &str =
    "coalesce(g.levels, (select jsonb_object_agg(a, g.scope) from unnest($2::text[]) a))";

/// I nomi delle aree, da legare a `GRANT_LEVELS`.
pub fn area_names() -> Vec<&'static str> {
    AREAS.iter().map(|(a, _)| *a).collect()
}

/// Autorizzazione valida per un token di accesso.
#[derive(Clone, Copy, Debug)]
pub struct Grant {
    pub id: Uuid,
    pub account_id: Uuid,
    pub levels: Levels,
}

/// L'autorizzazione del token di accesso, se il token è valido e l'account attivo.
pub async fn bearer(token: &str) -> laravel::Result<Option<Grant>> {
    // SQL: `update … from … returning`: token valido, autorizzazione e account attivi in una sola
    // istruzione, che segna anche l'uso
    let row: Option<(Uuid, Uuid, crate::sql::Jsonb<LevelMap>)> = crate::sql::query_built(&format!(
        "update oauth_grant g set last_used_at = now()
         from oauth_token t, account a
         where t.token_hash = $1 and t.kind = 'access' and t.expires_at > now()
           and g.tenant_id = t.tenant_id and g.id = t.grant_id and g.revoked_at is null
           and a.tenant_id = g.tenant_id and a.id = g.account_id and a.status = 'active'
         returning g.id, g.account_id, {GRANT_LEVELS}"
    ))
    .bind(token_hash(token))
    .bind(area_names())
    .optional()
    .await?;
    Ok(row.map(|(id, account_id, map)| Grant {
        id,
        account_id,
        levels: levels(&map.0),
    }))
}

/// Revoca un'autorizzazione: i suoi token smettono subito di valere. Dà 0 se non c'è o è già
/// revocata.
pub async fn revoke_grant(grant: Uuid) -> laravel::Result<u64> {
    OauthGrant::query()
        .filter(OauthGrant::id.eq(grant) & OauthGrant::revoked_at.is_null())
        .update_values(values! { revoked_at: db::raw!("now()") })
        .await
}

/// Toglie le app registrate da più di 30 giorni che nessuno ha mai autorizzato: la registrazione è
/// aperta a tutti, e le righe si accumulerebbero.
pub async fn forget_unused_clients() -> Result<u64, crate::error::AppError> {
    let tenants: Vec<Uuid> = db::table("platform.tenant")
        .filter(db::col("status").eq("active"))
        .pluck("id")
        .await?;
    let mut removed = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || {
            Ok::<_, crate::error::AppError>(
                db::table("oauth_client")
                    .filter(db::raw!(
                        "created_at < (now() at time zone 'utc') - interval '30 days'
                         and not exists (select 1 from oauth_grant g where g.client_id = oauth_client.id)"
                    ))
                    .delete()
                    .await?,
            )
        })
        .await;
        removed += crate::tenancy::logged(tenant, "app mai autorizzate", one);
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aree_dei_percorsi() {
        let name = |p: &str| AREAS[area(p)].0;
        assert_eq!(name("/persons"), "registry");
        assert_eq!(name("/persons/1"), "registry");
        assert_eq!(name("/persons/1/charges"), "accounting");
        assert_eq!(name("/persons/export"), "exports");
        assert_eq!(name("/persons/1/data-export"), "exports");
        assert_eq!(name("/persons-x"), "settings");
        assert_eq!(name("/movements/1"), "accounting");
        assert_eq!(name("/roles"), "settings");
        // le sotto-risorse nate dai verbi (docs/sub-resource-routes.md) restano nell'area del padre
        assert_eq!(name("/invoice-drafts/1/issuance"), "accounting");
        assert_eq!(name("/bank/imports"), "accounting");
        assert_eq!(name("/person-relations/1/ending"), "registry");
        assert_eq!(name("/standing-group-members/1/ending"), "registry");
        assert_eq!(name("/conditions/person/checks"), "activities");
        assert_eq!(name("/bookings/1/status"), "bookings");
        assert_eq!(name("/persons/1/summary"), "registry");
        let mut read = [Level::Read; AREAS.len()];
        assert!(allows(&read, &Method::GET, "/persons"));
        assert!(!allows(&read, &Method::POST, "/persons"));
        read[area("/movements")] = Level::None;
        assert!(!allows(&read, &Method::GET, "/movements"));
        assert_eq!(levels(&level_map(&read)), read);
    }
}
