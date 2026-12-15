//! Avvisi per email (analisi M14) a tutti, a una sezione, a un'attività o a un gruppo. Scrive a ogni
//! persona e ai tutori che ricevono le comunicazioni; un indirizzo riceve un'email sola anche con più
//! figli. Lo storico resta, e la famiglia ritrova gli avvisi nel portale.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::messages::NewEmail;
use crate::models::Enrollment;
use crate::sql::Fetch as _;

fn invalid(why: &str) -> AppError {
    AppError::AnnouncementInvalid(why.into())
}

/// Gli incarichi in corso oggi.
const STAFF: &str = "select g.person_id from engagement g
     where g.valid_from <= (now() at time zone 'Europe/Rome')::date
       and (g.valid_to is null or g.valid_to >= (now() at time zone 'Europe/Rome')::date)";

/// Le persone di un pubblico: `$1` è la sezione, l'attività o il gruppo, `$2` gli stati di chi ha il
/// posto (`Enrollment::ATTENDING`).
fn audience_sql(kind: &str) -> Option<String> {
    Some(match kind {
        "all" => format!(
            "select e.person_id from enrollment e where e.status = any($2) and $1::uuid is null
             union select m.person_id from membership m where m.ended_on is null and m.person_id is not null
             union {STAFF}"
        ),
        "section" => format!(
            "select e.person_id from enrollment e
             join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id
             where e.status = any($2) and f.section_id = $1
             union {STAFF} and g.section_id = $1"
        ),
        "offer" => {
            "select e.person_id from enrollment e where e.status = any($2) and e.offer_id = $1"
                .into()
        }
        "group" => "select m.person_id from standing_group_membership m
                    where m.standing_group_id = $1 and m.valid_to is null and $2::text[] is not null"
            .into(),
        _ => return None,
    })
}

/// Un indirizzo che riceve l'avviso: suo, o di un tutore.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AnnouncementAddress {
    pub person_id: Uuid,
    pub name: String,
    #[serde(skip)]
    pub first_name: String,
    pub email: String,
    /// Non riceve: ha spento gli avvisi, o l'indirizzo respinge le email.
    pub skipped: bool,
}

/// A chi arriva un avviso.
pub(crate) struct Audience {
    pub people: Vec<Uuid>,
    pub addresses: Vec<AnnouncementAddress>,
}

/// Le persone del pubblico e gli indirizzi (loro o dei tutori), senza doppioni.
pub(crate) async fn audience(kind: &str, id: Option<Uuid>) -> Result<Audience, AppError> {
    let sql = audience_sql(kind)
        .filter(|_| (kind == "all") == id.is_none())
        .ok_or_else(|| invalid("pubblico"))?;
    // SQL: unione delle persone secondo il pubblico
    let people: Vec<Uuid> = crate::sql::query_built(&format!(
        "select p.id from ({sql}) a join person p on p.id = a.person_id
         where p.deleted_at is null and p.deceased_on is null"
    ))
    .bind(id)
    .bind(Enrollment::ATTENDING.to_vec())
    .all::<(Uuid,)>()
    .await?
    .into_iter()
    .map(|(p,)| p)
    .collect();
    // SQL: `distinct on` per indirizzo, sul `union all` di persone e tutori; a parità di indirizzo
    // prima chi riceve davvero
    let addresses = crate::sql::query(
        "select distinct on (lower(r.email)) r.id as person_id, r.name, r.first_name, r.email,
                (exists (select 1 from notification_preference n
                         where n.person_id = r.id and n.category = 'news' and not n.enabled)
                 or exists (select 1 from platform.email_suppression s
                            where s.email = lower(r.email) and s.suppressed)) as skipped
         from (
             select p.id, p.email, p.first_name, p.first_name || ' ' || p.last_name as name
             from person p where p.id = any($1) and p.email is not null
             union all
             select g.id, g.email, g.first_name, g.first_name || ' ' || g.last_name
             from guardianship gs join person g on g.tenant_id = gs.tenant_id and g.id = gs.guardian_id
             where gs.ward_id = any($1) and gs.receives_communications and g.email is not null
               and gs.valid_from <= (now() at time zone 'Europe/Rome')::date
               and (gs.valid_to is null or gs.valid_to >= (now() at time zone 'Europe/Rome')::date)
               and g.deceased_on is null and g.deleted_at is null) r
         order by lower(r.email), skipped, r.id",
    )
    .bind(&people)
    .all()
    .await?;
    Ok(Audience { people, addresses })
}

/// Accoda le email e scrive l'avviso nello storico, con le email davvero partite.
pub(crate) async fn send(
    current: &CurrentAccount,
    origin: &str,
    title: &str,
    body: &str,
    kind: &str,
    id: Option<Uuid>,
) -> Result<Uuid, AppError> {
    let to = audience(kind, id).await?;
    if to.people.is_empty() {
        return Err(invalid("nessuna persona in questo pubblico"));
    }
    let mut queued = 0;
    for a in &to.addresses {
        let message = crate::messages::enqueue_optional(
            NewEmail {
                source: None,
                person_id: Some(a.person_id),
                recipient: &a.email,
                template: "announcement",
                locale: &current.tenant.default_locale,
                payload: json!({"name": a.first_name, "title": title, "body": body,
                                "tenant": current.tenant.name}),
            },
            origin,
        )
        .await?;
        queued += i32::from(message.is_some());
    }
    // SQL: `returning id`, poi i destinatari da un array
    let announcement: Uuid = crate::sql::query(
        "insert into announcement (title, body, audience_kind, audience_id, people, emails, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(title)
    .bind(body)
    .bind(kind)
    .bind(id)
    .bind(to.people.len() as i32)
    .bind(queued)
    .bind(current.id)
    .scalar_one()
    .await?;
    crate::sql::query(
        "insert into announcement_recipient (announcement_id, person_id) select $1, unnest($2::uuid[])",
    )
    .bind(announcement)
    .bind(&to.people)
    .exec()
    .await?;
    Ok(announcement)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Announcement {
    pub id: Uuid,
    pub title: String,
    pub body: String,
    /// `all`, `section`, `offer`, `group`.
    pub audience_kind: String,
    /// La sezione, l'attività o il gruppo, finché c'è.
    pub audience_name: Option<String>,
    pub people: i32,
    /// Le email partite.
    pub emails: i32,
    pub sent_by: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
}

// SQL (con `ROWS`): il nome del pubblico da tre tabelle secondo il tipo
const ROWS: &str = "select a.id, a.title, a.body, a.audience_kind,
        case a.audience_kind
            when 'section' then (select coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') from section s where s.id = a.audience_id)
            when 'offer' then (select coalesce(f.name_i18n ->> $1, f.name_i18n ->> 'it') from offer f where f.id = a.audience_id)
            when 'group' then (select coalesce(g.name_i18n ->> $1, g.name_i18n ->> 'it') from standing_group g where g.id = a.audience_id)
        end as audience_name,
        a.people, a.emails,
        (select p.first_name || ' ' || p.last_name from account c join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         where c.id = a.created_by_account_id) as sent_by,
        a.created_at
     from announcement a";

/// Lo storico, dal più recente.
pub(crate) async fn history(locale: &str) -> laravel::Result<Vec<Announcement>> {
    // shortcut: gli ultimi 200, a pagine se un ente ne manda di più
    // SQL: `ROWS`, vedi sopra
    crate::sql::query_built(&format!("{ROWS} order by a.created_at desc limit 200"))
        .bind(locale)
        .all()
        .await
}

/// Gli ultimi avvisi arrivati a una di queste persone (la famiglia di chi accede).
pub(crate) async fn received(
    locale: &str,
    people: Vec<Uuid>,
) -> laravel::Result<Vec<Announcement>> {
    // SQL: `ROWS`, vedi sopra
    crate::sql::query_built(&format!(
        "{ROWS} where exists (select 1 from announcement_recipient r
                              where r.announcement_id = a.id and r.person_id = any($2))
         order by a.created_at desc limit 50"
    ))
    .bind(locale)
    .bind(people)
    .all()
    .await
}
