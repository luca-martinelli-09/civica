//! Notifiche (analisi M14): le comunicazioni di servizio partono sempre, il riepilogo serale, facoltativo,
//! si spegne dal portale o con il link in un clic dell'email. Gli indirizzi
//! che rimbalzano arrivano dal webhook del provider ed entrano nell'elenco di soppressione della
//! piattaforma. La segreteria riceve un solo riepilogo serale delle nuove iscrizioni. Il centro
//! notifiche rimostra nell'app le comunicazioni ricevute da chi accede, senza quelle d'accesso.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use laravel::db::{self, col, values};
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::auth::{CurrentAccount, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::messages::NewEmail;
use crate::permissions::{ENROLLMENT_WRITE, has};
use crate::support::time::{from_naive, from_utc, to_naive, to_utc};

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
pub async fn preferences(current: CurrentAccount) -> Result<Json<Vec<Preference>>, AppError> {
    let mut categories = vec![];
    if has(current.id, ENROLLMENT_WRITE).await? {
        categories.push("digest");
    }
    let mut out = vec![];
    for category in categories {
        let enabled: Option<bool> = db::table("notification_preference")
            .filter(col("person_id").eq(current.person_id) & col("category").eq(category))
            .value("enabled")
            .await?;
        out.push(Preference {
            category: category.into(),
            enabled: enabled.unwrap_or(true),
        });
    }
    Ok(Json(out))
}

async fn set(person: Uuid, category: &str, enabled: bool) -> Result<(), AppError> {
    if !CATEGORIES.contains(&category) {
        return Err(AppError::NotFound);
    }
    db::table("notification_preference")
        .upsert(
            values! { person_id: person, category: category, enabled: enabled },
            ["tenant_id", "person_id", "category"],
            values! { enabled: db::excluded("enabled"), updated_at: db::raw!("now()") },
        )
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
    current: CurrentAccount,
    Json(p): Json<PreferenceInput>,
) -> Result<StatusCode, AppError> {
    set(current.person_id, &p.category, p.enabled).await?;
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
    _tenant: crate::tenancy::Tenant,
    Path(token): Path<String>,
) -> Result<Json<Unsubscribe>, AppError> {
    let category: String = db::table("unsubscribe_token")
        .filter(col("token_hash").eq(token_hash(&token)))
        .value("category")
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(Unsubscribe { category }))
}

/// Disiscrizione in un clic (anche dal client di posta, RFC 8058): spegne solo quella categoria,
/// ricevute e solleciti continuano. Pubblica, senza accesso.
#[utoipa::path(post, path = "/public/unsubscribe/{token}", tag = "public", params(("token" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn unsubscribe(
    _tenant: crate::tenancy::Tenant,
    Path(token): Path<String>,
) -> Result<StatusCode, AppError> {
    let (person, category): (Uuid, String) = db::table("unsubscribe_token")
        .select(["person_id", "category"])
        .filter(col("token_hash").eq(token_hash(&token)))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    set(person, &category, false).await?;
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
    // SQL: upsert che somma i rimbalzi temporanei e restituisce l'esito
    let suppressed: bool = crate::sql::query(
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
    .bind(&e.reason).scalar_one()
    .await?;
    Ok(Json(BounceOutcome { suppressed }))
}

/// Il riepilogo serale delle nuove iscrizioni a chi le gestisce: dalle 19 (ora italiana), una volta
/// al giorno, solo se ce ne sono. Il worker passa l'ora corrente e tutti gli enti; i test l'ora che
/// serve e il loro ente.
pub async fn send_digests(
    now: DateTime<Utc>,
    only: Option<Uuid>,
    // l'indirizzo dell'ente per il link di disiscrizione (sottodominio della piattaforma)
    base_domain: &str,
    secure: bool,
) -> Result<usize, AppError> {
    let tenants: Vec<(Uuid, String, String, String)> = db::table("platform.tenant")
        .select(["id", "name", "default_locale", "slug"])
        .filter(col("status").eq("active"))
        .filter(only.map(|id| col("id").eq(id)))
        .get()
        .await?;
    // l'ora e il giorno in Italia
    let local = now.with_timezone(&chrono_tz::Europe::Rome);
    let today = local.date_naive();
    if chrono::Timelike::hour(&local) < 19 {
        return Ok(0);
    }
    let mut sent = 0;
    for (tenant, tenant_name, locale, slug) in tenants {
        let origin = format!(
            "{}://{slug}.{base_domain}",
            if secure { "https" } else { "http" }
        );
        let one = crate::tenancy::run(tenant, async || {
            let last = db::table("notification_digest")
                .select(["sent_until", "sent_on"])
                .filter(col("kind").eq("enrollments"))
                .lock_for_update()
                .first::<(Timestamp, Date)>()
                .await?
                .map(|(until, on)| (to_utc(until), to_naive(on)));
            if last.is_some_and(|(_, on)| on >= today) {
                return Ok(());
            }
            let since = last.map_or(now - chrono::Duration::days(1), |(until, _)| until);
            let lines: Vec<String> = db::table("enrollment as e")
                .join("person as p", col("p.id").eq(col("e.person_id")))
                .join("offer as f", col("f.id").eq(col("e.offer_id")))
                .select([db::raw!(
                    "'- ' || p.first_name || ' ' || p.last_name || ' · ' || coalesce(f.name_i18n ->> {locale}, f.name_i18n ->> 'it')"
                )
                .alias("line")])
                .filter(col("e.created_at").gt(from_utc(since)) & col("e.created_at").le(from_utc(now)))
                .order_by("e.created_at")
                .get()
                .await?;
            db::table("notification_digest")
                .upsert(
                    values! {
                        kind: "enrollments",
                        sent_until: from_utc(now),
                        sent_on: from_naive(today),
                    },
                    ["tenant_id", "kind"],
                    ["sent_until", "sent_on"],
                )
                .await?;
            if !lines.is_empty() {
                // chi gestisce le iscrizioni di tutto l'ente (o è amministratore)
                // SQL: ruoli validi oggi su tutto l'ente (`num_nonnulls`), col permesso o amministratori
                let staff: Vec<(Uuid, String, String)> = crate::sql::query(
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
                .bind(ENROLLMENT_WRITE).all()
                .await?;
                // email facoltativa: col link per disiscriversi (List-Unsubscribe)
                for (person, email, name) in staff {
                    crate::messages::enqueue_optional(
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
            Ok::<_, AppError>(())
        })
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
pub async fn center(current: CurrentAccount) -> Result<Json<NotificationCenter>, AppError> {
    let filter = format!(
        "m.person_id = $1 and m.channel = 'email' and m.status in ('queued', 'sent')
         and m.template not like 'auth-%' and m.template <> all('{{{}}}')
         and not exists (select 1 from jsonb_object_keys(m.payload) k
                         where starts_with(k, '{}') and k <> 'secret_unsubscribe')",
        PRIVATE_TEMPLATES.join(","),
        crate::messages::SECRET_PREFIX
    );
    // SQL: le chiavi del payload (`jsonb_object_keys`) e la lettura dell'account, date del contratto
    let rows: Vec<(Uuid, String, String, serde_json::Value, DateTime<Utc>, bool)> =
        crate::sql::query_built(&format!(
            "select m.id, m.template, m.locale, m.payload, m.queued_at,
                    m.queued_at > coalesce((select notifications_seen_at from account where id = $2), '-infinity')
             from message m where {filter} order by m.queued_at desc limit 30"
        ))
        .bind(current.person_id)
        .bind(current.id).all()
        .await?;
    // SQL: lo stesso filtro, contato
    let unread: i64 = crate::sql::query_built(&format!(
        "select count(*) from message m where {filter}
           and m.queued_at > coalesce((select notifications_seen_at from account where id = $2), '-infinity')"
    ))
    .bind(current.person_id)
    .bind(current.id).scalar_one()
    .await?;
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
pub async fn seen(current: CurrentAccount) -> Result<StatusCode, AppError> {
    // l'ora del database, la stessa di `queued_at` con cui si confronta
    db::table("account")
        .filter(col("id").eq(current.id))
        .update(values! { notifications_seen_at: db::raw!("now()") })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
