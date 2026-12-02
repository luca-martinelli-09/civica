//! Notifiche (analisi M14): le comunicazioni di servizio partono sempre, il riepilogo serale, facoltativo,
//! si spegne dal portale o con il link in un clic dell'email. Gli indirizzi
//! che rimbalzano arrivano dal webhook del provider ed entrano nell'elenco di soppressione della
//! piattaforma. La segreteria riceve un solo riepilogo serale delle nuove iscrizioni. Il centro
//! notifiche rimostra nell'app le comunicazioni ricevute da chi accede, senza quelle d'accesso.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::messages::NewEmail;
use crate::permissions::{ENROLLMENT_WRITE, has};

const CATEGORIES: &[&str] = &["digest"];

#[derive(Serialize, utoipa::ToSchema)]
pub struct Preference {
    /// `digest` (riepilogo serale per chi gestisce le iscrizioni).
    pub category: String,
    pub enabled: bool,
}

/// Le preferenze di chi accede: le categorie facoltative che lo riguardano. Basta l'accesso.
#[utoipa::path(get, path = "/portal/notification-preferences", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<Preference>)))]
pub async fn preferences(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Preference>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let mut categories = vec![];
    if has(&mut tx, current.id, ENROLLMENT_WRITE).await? {
        categories.push("digest");
    }
    let mut out = vec![];
    for category in categories {
        let enabled: Option<bool> = sqlx::query_scalar(
            "select enabled from notification_preference where person_id = $1 and category = $2",
        )
        .bind(current.person_id)
        .bind(category)
        .fetch_optional(&mut *tx)
        .await?;
        out.push(Preference {
            category: category.into(),
            enabled: enabled.unwrap_or(true),
        });
    }
    tx.commit().await?;
    Ok(Json(out))
}

async fn set(
    conn: &mut sqlx::PgConnection,
    person: Uuid,
    category: &str,
    enabled: bool,
) -> Result<(), AppError> {
    if !CATEGORIES.contains(&category) {
        return Err(AppError::NotFound);
    }
    sqlx::query(
        "insert into notification_preference (person_id, category, enabled) values ($1, $2, $3)
         on conflict (tenant_id, person_id, category) do update set enabled = excluded.enabled, updated_at = now()",
    )
    .bind(person)
    .bind(category)
    .bind(enabled)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PreferenceInput {
    pub category: String,
    pub enabled: bool,
}

/// Accende o spegne una categoria facoltativa per chi accede. Basta l'accesso.
#[utoipa::path(put, path = "/portal/notification-preferences", tag = "portal", request_body = PreferenceInput,
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn set_preference(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(p): Json<PreferenceInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    set(&mut tx, current.person_id, &p.category, p.enabled).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Unsubscribe {
    pub category: String,
}

/// Che cosa disiscrive il link di un'email. Pubblica, senza accesso.
#[utoipa::path(get, path = "/public/unsubscribe/{token}", tag = "public", params(("token" = String, Path)),
    responses((status = 200, body = Unsubscribe), (status = 404, body = ErrorBody)))]
pub async fn unsubscribe_info(
    State(state): State<AppState>,
    tenant: crate::tenancy::Tenant,
    Path(token): Path<String>,
) -> Result<Json<Unsubscribe>, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let category: String =
        sqlx::query_scalar("select category from unsubscribe_token where token_hash = $1")
            .bind(token_hash(&token))
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    Ok(Json(Unsubscribe { category }))
}

/// Disiscrizione in un clic (anche dal client di posta, RFC 8058): spegne solo quella categoria,
/// ricevute e solleciti continuano. Pubblica, senza accesso.
#[utoipa::path(post, path = "/public/unsubscribe/{token}", tag = "public", params(("token" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn unsubscribe(
    State(state): State<AppState>,
    tenant: crate::tenancy::Tenant,
    Path(token): Path<String>,
) -> Result<StatusCode, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let (person, category): (Uuid, String) =
        sqlx::query_as("select person_id, category from unsubscribe_token where token_hash = $1")
            .bind(token_hash(&token))
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::NotFound)?;
    set(&mut tx, person, &category, false).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct BounceEvent {
    pub email: String,
    /// `permanent`, `temporary`, `complaint`.
    pub kind: String,
    pub reason: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BounceOutcome {
    /// L'indirizzo non riceve più nulla.
    pub suppressed: bool,
}

/// Rimbalzi e segnalazioni di spam dal provider delle email (`EMAIL_WEBHOOK_SECRET` nell'intestazione
/// `X-Webhook-Secret`): permanente o spam sospende subito l'indirizzo, tre temporanei anche.
#[utoipa::path(post, path = "/webhooks/email", tag = "public", request_body = BounceEvent,
    responses((status = 200, body = BounceOutcome), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn bounce(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(e): Json<BounceEvent>,
) -> Result<Json<BounceOutcome>, AppError> {
    let secret = std::env::var("EMAIL_WEBHOOK_SECRET").map_err(|_| AppError::NotFound)?;
    let given = headers
        .get("x-webhook-secret")
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    if token_hash(given) != token_hash(&secret) {
        return Err(AppError::TokenInvalid);
    }
    if !["permanent", "temporary", "complaint"].contains(&e.kind.as_str()) || !e.email.contains('@')
    {
        return Err(AppError::NotificationInvalid("evento".into()));
    }
    let suppressed: bool = sqlx::query_scalar(
        "insert into platform.email_suppression (email, kind, reason, soft_count, suppressed)
         values (lower(trim($1)), $2, $3, case when $2 = 'temporary' then 1 else 0 end, $2 <> 'temporary')
         on conflict (email) do update set
             kind = excluded.kind, reason = excluded.reason, updated_at = now(),
             soft_count = platform.email_suppression.soft_count + excluded.soft_count,
             suppressed = platform.email_suppression.suppressed or excluded.suppressed
                          or platform.email_suppression.soft_count + excluded.soft_count >= 3
         returning suppressed",
    )
    .bind(&e.email)
    .bind(&e.kind)
    .bind(&e.reason)
    .fetch_one(&state.pool)
    .await?;
    Ok(Json(BounceOutcome { suppressed }))
}

/// Il riepilogo serale delle nuove iscrizioni a chi le gestisce: dalle 19 (ora italiana), una volta
/// al giorno, solo se ce ne sono. Il worker passa l'ora corrente e tutti gli enti; i test l'ora che
/// serve e il loro ente.
pub async fn send_digests(
    pool: &PgPool,
    now: DateTime<Utc>,
    only: Option<Uuid>,
    // l'indirizzo dell'ente per il link di disiscrizione (sottodominio della piattaforma)
    base_domain: &str,
    secure: bool,
) -> Result<usize, AppError> {
    let tenants: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "select id, name, default_locale, slug from platform.tenant
         where status = 'active' and ($1::uuid is null or id = $1)",
    )
    .bind(only)
    .fetch_all(pool)
    .await?;
    let (hour, today): (f64, chrono::NaiveDate) = sqlx::query_as(
        "select extract(hour from $1 at time zone 'Europe/Rome')::float8, ($1 at time zone 'Europe/Rome')::date",
    )
    .bind(now)
    .fetch_one(pool)
    .await?;
    if hour < 19.0 {
        return Ok(0);
    }
    let mut sent = 0;
    for (tenant, tenant_name, locale, slug) in tenants {
        let origin = format!(
            "{}://{slug}.{base_domain}",
            if secure { "https" } else { "http" }
        );
        let one = async {
            let mut tx = crate::tenancy::begin(pool, tenant).await?;
            let last: Option<(DateTime<Utc>, chrono::NaiveDate)> = sqlx::query_as(
                "select sent_until, sent_on from notification_digest where kind = 'enrollments' for update",
            )
            .fetch_optional(&mut *tx)
            .await?;
            if last.is_some_and(|(_, on)| on >= today) {
                return Ok(());
            }
            let since = last.map_or(now - chrono::Duration::days(1), |(until, _)| until);
            let lines: Vec<String> = sqlx::query_scalar(
                "select '- ' || p.first_name || ' ' || p.last_name || ' · ' || coalesce(f.name_i18n ->> $3, f.name_i18n ->> 'it')
                 from enrollment e
                 join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
                 join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id
                 where e.created_at > $1 and e.created_at <= $2
                 order by e.created_at",
            )
            .bind(since)
            .bind(now)
            .bind(&locale)
            .fetch_all(&mut *tx)
            .await?;
            sqlx::query(
                "insert into notification_digest (kind, sent_until, sent_on) values ('enrollments', $1, $2)
                 on conflict (tenant_id, kind) do update set sent_until = excluded.sent_until, sent_on = excluded.sent_on",
            )
            .bind(now)
            .bind(today)
            .execute(&mut *tx)
            .await?;
            if !lines.is_empty() {
                // chi gestisce le iscrizioni di tutto l'ente (o è amministratore)
                let staff: Vec<(Uuid, String, String)> = sqlx::query_as(
                    "select distinct p.id, p.email, p.first_name
                     from account a
                     join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
                     join role_assignment ra on ra.tenant_id = a.tenant_id and ra.account_id = a.id
                     join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
                     left join role_permission rp on rp.tenant_id = r.tenant_id and rp.role_id = r.id
                                                    and rp.permission = $1
                     where a.status = 'active' and p.email is not null
                       and num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0
                       and current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to)
                       and ((r.is_system and r.key = 'admin') or rp.permission is not null)",
                )
                .bind(ENROLLMENT_WRITE)
                .fetch_all(&mut *tx)
                .await?;
                // email facoltativa: col link per disiscriversi (List-Unsubscribe)
                for (person, email, name) in staff {
                    crate::messages::enqueue_optional(
                        &mut tx,
                        NewEmail {
                            person_id: Some(person),
                            recipient: &email,
                            template: "enrollments-digest",
                            locale: &locale,
                            payload: json!({"name": name, "count": lines.len().to_string(),
                                            "list": lines.join("\n"), "tenant": tenant_name}),
                        },
                        &origin,
                    )
                    .await?;
                    sent += 1;
                }
            }
            tx.commit().await?;
            Ok::<_, AppError>(())
        }
        .await;
        crate::tenancy::logged(tenant, "riepilogo serale delle iscrizioni", one);
    }
    Ok(sent)
}

/// Comunicazioni che restano solo nell'email: oltre a quelle `auth-*`, quelle con un link segreto
/// (che il worker toglie dal database dopo l'invio).
const PRIVATE_TEMPLATES: &[&str] = &["access-recovery-notice", "export-ready"];

/// La comunicazione si rimostra nell'app e come notifica push.
pub fn in_app(template: &str) -> bool {
    !template.starts_with("auth-") && !PRIVATE_TEMPLATES.contains(&template)
}

/// L'inizio del testo, su una riga; vuoto se il testo non si compone più (un argomento tolto).
pub fn excerpt(template: &str, body: &str) -> String {
    if body == format!("{template}-body") {
        return String::new();
    }
    let flat = body.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.char_indices().nth(240) {
        Some((i, _)) => format!("{}…", &flat[..i]),
        None => flat,
    }
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Notification {
    pub id: Uuid,
    pub template: String,
    pub subject: String,
    /// Il testo, accorciato.
    pub excerpt: String,
    pub queued_at: DateTime<Utc>,
    pub unread: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct NotificationCenter {
    pub unread: i64,
    pub items: Vec<Notification>,
}

/// Le ultime 30 comunicazioni ricevute da chi accede, con quante sono nuove. Restano fuori quelle
/// d'accesso (con un link segreto, che vale solo nell'email) e quelle non partite. Basta l'accesso.
#[utoipa::path(get, path = "/notifications", tag = "portal", security(("session" = [])),
    responses((status = 200, body = NotificationCenter)))]
pub async fn center(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<NotificationCenter>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let filter = format!(
        "m.person_id = $1 and m.channel = 'email' and m.status in ('queued', 'sent')
         and m.template not like 'auth-%' and m.template <> all('{{{}}}')
         and not exists (select 1 from jsonb_object_keys(m.payload) k
                         where starts_with(k, '{}') and k <> 'secret_unsubscribe')",
        PRIVATE_TEMPLATES.join(","),
        crate::messages::SECRET_PREFIX
    );
    let rows: Vec<(Uuid, String, String, serde_json::Value, DateTime<Utc>, bool)> =
        sqlx::query_as(&format!(
            "select m.id, m.template, m.locale, m.payload, m.queued_at,
                    m.queued_at > coalesce((select notifications_seen_at from account where id = $2), '-infinity')
             from message m where {filter} order by m.queued_at desc limit 30"
        ))
        .bind(current.person_id)
        .bind(current.id)
        .fetch_all(&mut *tx)
        .await?;
    let unread: i64 = sqlx::query_scalar(&format!(
        "select count(*) from message m where {filter}
           and m.queued_at > coalesce((select notifications_seen_at from account where id = $2), '-infinity')"
    ))
    .bind(current.person_id)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    let items = rows
        .into_iter()
        .map(|(id, template, locale, mut payload, queued_at, unread)| {
            // il link per disiscriversi resta nell'email
            payload["secret_unsubscribe"] = serde_json::json!("");
            let (subject, body) = crate::messages::render(&template, &locale, &payload);
            let excerpt = excerpt(&template, &body);
            Notification {
                id,
                template,
                subject,
                excerpt,
                queued_at,
                unread,
            }
        })
        .collect();
    Ok(Json(NotificationCenter { unread, items }))
}

/// Segna come viste tutte le comunicazioni ricevute fin qui. Basta l'accesso.
#[utoipa::path(post, path = "/notifications/seen", tag = "portal", security(("session" = [])),
    responses((status = 204)))]
pub async fn seen(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    sqlx::query("update account set notifications_seen_at = now() where id = $1")
        .bind(current.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
