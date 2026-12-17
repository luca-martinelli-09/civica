//! Avvisi (analisi M14) a tutti, a una sezione, a un'attività o a un gruppo, in due modi:
//! - per email, a ogni persona e ai tutori che ricevono le comunicazioni (un'email sola per
//!   indirizzo, anche con più figli): i destinatari restano fissi e la famiglia li ritrova nel portale;
//! - solo nell'area riservata, per un periodo: il pubblico si valuta quando si legge, così chi si
//!   iscrive dopo lo vede.
//!
//! Quelli «in primo piano» compaiono anche nella home del portale, nel loro periodo.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::messages::NewEmail;
use crate::models::Enrollment;
use crate::rich_text;
use crate::sql::Fetch as _;
use crate::support::time::to_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AnnouncementInput {
    #[validate(required, max_length(200))]
    pub title: String,
    /// HTML coi tag dell'editor (paragrafi, titoli `h2` e `h3`, grassetto, corsivo, elenchi, link,
    /// tabelle), ripulito dal resto, o testo semplice.
    #[validate(required, max_length(50000))]
    pub body: String,
    /// `all`, `section`, `offer`, `group`.
    pub audience_kind: String,
    /// La sezione, l'attività o il gruppo; assente per `all`.
    pub audience_id: Option<Uuid>,
    /// `false`: nessuna email, compare solo nell'area riservata.
    #[serde(default = "crate::support::yes")]
    pub send_email: bool,
    /// Primo giorno in cui si vede (per un avviso via email: in primo piano); assente = da subito.
    #[schema(value_type = Option<NaiveDate>)]
    pub visible_from: Option<laravel::time::civil::Date>,
    /// Ultimo giorno, compreso; assente = senza fine.
    #[schema(value_type = Option<NaiveDate>)]
    pub visible_until: Option<laravel::time::civil::Date>,
    /// In primo piano nella home del portale.
    #[serde(default)]
    pub featured: bool,
}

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

/// Oggetto, testo e periodo a posto: il testo in HTML sicuro.
fn checked(mut a: AnnouncementInput) -> Result<AnnouncementInput, AppError> {
    a.title = a.title.trim().to_owned();
    if a.title.is_empty() || rich_text::is_blank(&a.body) {
        return Err(invalid("oggetto e testo"));
    }
    a.body = rich_text::html(&a.body);
    if matches!((a.visible_from, a.visible_until), (Some(from), Some(until)) if until < from) {
        return Err(invalid("periodo"));
    }
    Ok(a)
}

/// Quante persone sono oggi nel pubblico di un avviso solo per l'area riservata. Può essere vuoto
/// (chi si iscrive dopo lo vede), ma la sezione, l'attività o il gruppo deve esserci.
async fn portal_people(a: &AnnouncementInput) -> Result<i32, AppError> {
    let people = audience(&a.audience_kind, a.audience_id)
        .await?
        .people
        .len();
    let table = match a.audience_kind.as_str() {
        "section" => "section",
        "offer" => "offer",
        "group" => "standing_group",
        _ => return Ok(people as i32),
    };
    let found = laravel::db::table(table)
        .filter(laravel::db::col("id").eq(a.audience_id))
        .exists()
        .await?;
    if !found {
        return Err(invalid("pubblico"));
    }
    Ok(people as i32)
}

/// Scrive l'avviso nello storico; se è per email accoda prima le email e ne fissa i destinatari.
pub(crate) async fn send(
    current: &CurrentAccount,
    origin: &str,
    a: AnnouncementInput,
) -> Result<Uuid, AppError> {
    let a = checked(a)?;
    if !a.send_email {
        let people = portal_people(&a).await?;
        return insert(current, &a, people, 0).await;
    }
    let text = rich_text::plain(&a.body);
    let to = audience(&a.audience_kind, a.audience_id).await?;
    if to.people.is_empty() {
        return Err(invalid("nessuna persona in questo pubblico"));
    }
    let mut queued = 0;
    for address in &to.addresses {
        let message = crate::messages::enqueue_optional(
            NewEmail {
                source: None,
                person_id: Some(address.person_id),
                recipient: &address.email,
                template: "announcement",
                locale: &current.tenant.default_locale,
                payload: json!({"name": address.first_name, "title": a.title, "body": text,
                                "body_html": a.body, "tenant": current.tenant.name}),
            },
            origin,
        )
        .await?;
        queued += i32::from(message.is_some());
    }
    let announcement = insert(current, &a, to.people.len() as i32, queued).await?;
    // SQL: i destinatari da un array
    crate::sql::query(
        "insert into announcement_recipient (announcement_id, person_id) select $1, unnest($2::uuid[])",
    )
    .bind(announcement)
    .bind(&to.people)
    .exec()
    .await?;
    Ok(announcement)
}

async fn insert(
    current: &CurrentAccount,
    a: &AnnouncementInput,
    people: i32,
    emails: i32,
) -> Result<Uuid, AppError> {
    // SQL: `returning id`
    Ok(crate::sql::query(
        "insert into announcement (title, body, audience_kind, audience_id, people, emails, created_by_account_id,
                                   send_email, visible_from, visible_until, featured)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) returning id",
    )
    .bind(&a.title)
    .bind(&a.body)
    .bind(&a.audience_kind)
    .bind(a.audience_id)
    .bind(people)
    .bind(emails)
    .bind(current.id)
    .bind(a.send_email)
    .bind(a.visible_from.map(to_naive))
    .bind(a.visible_until.map(to_naive))
    .bind(a.featured)
    .scalar_one()
    .await?)
}

/// Cambia un avviso: tutto se è solo nell'area riservata; periodo e primo piano se è già partito
/// per email.
pub(crate) async fn update(locale: &str, id: Uuid, a: AnnouncementInput) -> Result<(), AppError> {
    let old = find(locale, id).await?.ok_or(AppError::NotFound)?;
    let a = checked(a)?;
    if a.send_email != old.send_email {
        return Err(invalid(
            "un avviso non passa da email ad area riservata, o viceversa",
        ));
    }
    let people = if old.send_email {
        if (&a.title, &a.body, &a.audience_kind, a.audience_id)
            != (
                &old.title,
                &rich_text::html(&old.body),
                &old.audience_kind,
                old.audience_id,
            )
        {
            return Err(invalid(
                "è già partito per email: testo e destinatari non cambiano",
            ));
        }
        old.people
    } else {
        portal_people(&a).await?
    };
    // SQL: `updated_at` dall'ora del database
    crate::sql::query(
        "update announcement set title = $2, body = $3, audience_kind = $4, audience_id = $5, people = $6,
                visible_from = $7, visible_until = $8, featured = $9, updated_at = (now() at time zone 'utc')
         where id = $1",
    )
    .bind(id)
    .bind(&a.title)
    .bind(&a.body)
    .bind(&a.audience_kind)
    .bind(a.audience_id)
    .bind(people)
    .bind(a.visible_from.map(to_naive))
    .bind(a.visible_until.map(to_naive))
    .bind(a.featured)
    .exec()
    .await?;
    Ok(())
}

/// Elimina un avviso solo per l'area riservata; quelli per email restano nello storico.
pub(crate) async fn delete(locale: &str, id: Uuid) -> Result<(), AppError> {
    if find(locale, id)
        .await?
        .ok_or(AppError::NotFound)?
        .send_email
    {
        return Err(invalid("è già partito per email: resta nello storico"));
    }
    laravel::db::table("announcement")
        .filter(laravel::db::col("id").eq(id))
        .delete()
        .await?;
    Ok(())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Announcement {
    pub id: Uuid,
    pub title: String,
    /// In HTML sicuro, anche se è stato scritto come testo semplice.
    #[serde(serialize_with = "rich_text::serialize")]
    pub body: String,
    /// `all`, `section`, `offer`, `group`.
    pub audience_kind: String,
    pub audience_id: Option<Uuid>,
    /// La sezione, l'attività o il gruppo, finché c'è.
    pub audience_name: Option<String>,
    pub people: i32,
    /// Le email partite.
    pub emails: i32,
    pub sent_by: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    /// `false`: solo nell'area riservata.
    pub send_email: bool,
    /// Il periodo in cui si vede nell'area riservata (per un avviso via email: in primo piano).
    pub visible_from: Option<NaiveDate>,
    pub visible_until: Option<NaiveDate>,
    pub featured: bool,
    /// L'ultima modifica, se ce n'è stata una.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub updated_at: Option<DateTime<Utc>>,
}

// SQL (con `ROWS`): il nome del pubblico da tre tabelle secondo il tipo
const ROWS: &str = "select a.id, a.title, a.body, a.audience_kind, a.audience_id,
        case a.audience_kind
            when 'section' then (select coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') from section s where s.id = a.audience_id)
            when 'offer' then (select coalesce(f.name_i18n ->> $1, f.name_i18n ->> 'it') from offer f where f.id = a.audience_id)
            when 'group' then (select coalesce(g.name_i18n ->> $1, g.name_i18n ->> 'it') from standing_group g where g.id = a.audience_id)
        end as audience_name,
        a.people, a.emails,
        (select p.first_name || ' ' || p.last_name from account c join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         where c.id = a.created_by_account_id) as sent_by,
        a.created_at, a.send_email, a.visible_from, a.visible_until, a.featured, a.updated_at
     from announcement a";

/// Oggi (in Italia) è nel periodo dell'avviso.
const ACTIVE: &str = "(coalesce(a.visible_from <= (now() at time zone 'Europe/Rome')::date, true)
     and coalesce(a.visible_until >= (now() at time zone 'Europe/Rome')::date, true))";

/// Lo storico, dal più recente.
pub(crate) async fn history(locale: &str) -> laravel::Result<Vec<Announcement>> {
    // shortcut: gli ultimi 200, a pagine se un ente ne manda di più
    // SQL: `ROWS`, vedi sopra
    crate::sql::query_built(&format!("{ROWS} order by a.created_at desc limit 200"))
        .bind(locale)
        .all()
        .await
}

pub(crate) async fn find(locale: &str, id: Uuid) -> laravel::Result<Option<Announcement>> {
    // SQL: `ROWS`, vedi sopra
    crate::sql::query_built(&format!("{ROWS} where a.id = $2"))
        .bind(locale)
        .bind(id)
        .optional()
        .await
}

/// Gli avvisi solo per l'area riservata che si vedono oggi e il cui pubblico, adesso, comprende una
/// di queste persone.
async fn on_show(people: &[Uuid]) -> laravel::Result<Vec<Uuid>> {
    let active: Vec<(Uuid, String, Option<Uuid>)> = crate::sql::query_built(&format!(
        "select a.id, a.audience_kind, a.audience_id from announcement a where not a.send_email and {ACTIVE}"
    ))
    .all()
    .await?;
    let mut mine = vec![];
    // shortcut: una query per avviso, sono pochi; una sola con tutti i pubblici se diventano decine
    for (id, kind, target) in active {
        let Some(sql) = audience_sql(&kind) else {
            continue;
        };
        let reached: bool = crate::sql::query_built(&format!(
            "select exists (select 1 from ({sql}) x where x.person_id = any($3))"
        ))
        .bind(target)
        .bind(Enrollment::ATTENDING.to_vec())
        .bind(people.to_vec())
        .scalar_one()
        .await?;
        if reached {
            mine.push(id);
        }
    }
    Ok(mine)
}

/// Gli avvisi di queste persone (la famiglia di chi accede), dal più recente: gli ultimi arrivati
/// per email e quelli dell'area riservata che si vedono oggi. `featured` vale solo nel periodo.
pub(crate) async fn received(
    locale: &str,
    people: Vec<Uuid>,
) -> laravel::Result<Vec<Announcement>> {
    let on_show = on_show(&people).await?;
    let today = crate::tenancy::today().await?;
    // SQL: `ROWS`, vedi sopra; prima quelli da mostrare oggi, che il limite non deve togliere
    let mut rows: Vec<Announcement> = crate::sql::query_built(&format!(
        "{ROWS} where a.id = any($3)
            or exists (select 1 from announcement_recipient r
                       where r.announcement_id = a.id and r.person_id = any($2))
         order by a.id = any($3) desc, (a.featured and {ACTIVE}) desc, a.created_at desc limit 50"
    ))
    .bind(locale)
    .bind(people)
    .bind(on_show)
    .all()
    .await?;
    for a in &mut rows {
        a.featured &= a.visible_from.is_none_or(|from| from <= today)
            && a.visible_until.is_none_or(|until| until >= today);
    }
    rows.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    Ok(rows)
}
