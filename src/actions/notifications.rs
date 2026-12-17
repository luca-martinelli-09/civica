//! Notifiche (analisi M14): le comunicazioni di servizio partono sempre, il riepilogo serale, facoltativo,
//! si spegne dal portale o con il link in un clic dell'email. Gli indirizzi
//! che rimbalzano arrivano dal webhook del provider ed entrano nell'elenco di soppressione della
//! piattaforma. La segreteria riceve un solo riepilogo serale delle nuove iscrizioni. Il centro
//! notifiche rimostra nell'app le comunicazioni ricevute da chi accede, senza quelle d'accesso.

use crate::sql::Fetch as _;
use chrono::{DateTime, Utc};
use serde_json::json;
use uuid::Uuid;

use laravel::db::{self, col, values};
use laravel::time::Timestamp;
use laravel::time::civil::Date;

use crate::error::AppError;
use crate::messages::NewEmail;
use crate::permissions::ENROLLMENT_WRITE;
use crate::support::time::{from_naive, from_utc, to_naive, to_utc};

const CATEGORIES: &[&str] = &["digest", "news"];
/// Accende o spegne una categoria facoltativa per la persona; una categoria che non c'è è un 404.
pub(crate) async fn set(person: Uuid, category: &str, enabled: bool) -> Result<(), AppError> {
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
                       and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
                       and ((r.is_system and r.key = 'admin') or rp.permission is not null)",
                )
                .bind(ENROLLMENT_WRITE).all()
                .await?;
                // email facoltativa: col link per disiscriversi (List-Unsubscribe)
                for (person, email, name) in staff {
                    crate::messages::enqueue_optional(
                        NewEmail {
                            source: None,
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
pub(crate) const PRIVATE_TEMPLATES: &[&str] = &["access-recovery-notice", "export-ready"];

/// L'inizio del testo, su una riga; vuoto se il testo non si compone più (un argomento tolto).
pub fn excerpt(template: &str, body: &str) -> String {
    if body == format!("{template}-body") {
        return String::new();
    }
    shorten(body)
}

/// L'inizio di un testo, su una riga.
pub(crate) fn shorten(text: &str) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.char_indices().nth(240) {
        Some((i, _)) => format!("{}…", &flat[..i]),
        None => flat,
    }
}
