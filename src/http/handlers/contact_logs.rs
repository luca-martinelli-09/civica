//! Storico dei contatti: chi è stato sentito, da chi, con quale mezzo e con che esito.

use chrono::NaiveDate;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use serde::{Deserialize, Serialize};
use sqlx::types::Json as Sql;
use uuid::Uuid;

use crate::actions::contacts::ensure_channels;
use crate::actions::tasks;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::person_relations::trim;
use crate::http::handlers::structure::Saved;
use crate::http::{Query, Valid};
use crate::models::{self, ContactPolicy};
use crate::sql::Fetch as _;
use crate::support::time::from_naive;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Channel {
    pub code: String,
    pub label: String,
}

/// Una parte del contatto: una persona o un'organizzazione.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct Party {
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub name: String,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ContactLog {
    pub id: Uuid,
    pub contacted_on: NaiveDate,
    pub by_person_id: Option<Uuid>,
    pub by_name: Option<String>,
    pub channel: String,
    pub channel_label: String,
    pub subject: String,
    pub outcome: Option<String>,
    pub task_id: Option<Uuid>,
    pub task_title: Option<String>,
    #[schema(value_type = Vec<Party>)]
    pub parties: Sql<Vec<Party>>,
}

/// Canali di contatto in uso (le voci attive). È configurazione, non dati personali: basta un
/// account (chi è assegnato a una cosa da fare registra il contatto anche senza `person.read`).
#[utoipa::path(get, path = "/contact-channels", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<Channel>)))]
pub async fn channels(current: CurrentAccount) -> laravel::Result<Json<Vec<Channel>>> {
    let locale = &current.tenant.default_locale;
    ensure_channels(locale).await?;
    // SQL: voci di un elenco configurabile, con l'etichetta dal jsonb i18n
    let rows = crate::sql::query(
        "select i.code, coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it', i.code) as label
         from option_item i join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
         where l.code = 'contact_channels' and i.active order by i.sort, i.code",
    )
    .bind(locale)
    .all()
    .await?;
    Ok(Json(rows))
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LogFilter {
    #[param(nullable)]
    pub person_id: Option<Uuid>,
    #[param(nullable)]
    pub organization_id: Option<Uuid>,
    #[param(nullable)]
    pub task_id: Option<Uuid>,
}

/// Contatti di una persona, di un'organizzazione o legati a una cosa da fare (un solo filtro),
/// dal più recente. Permesso `person.read`; per una cosa da fare basta vederla (`project.read` o
/// essere assegnati).
#[utoipa::path(get, path = "/contact-logs", tag = "persons", params(LogFilter), security(("session" = [])),
    responses((status = 200, body = Vec<ContactLog>),
              (status = 400, body = ErrorBody, description = "`contact.filter_invalid`")))]
pub async fn index(
    current: CurrentAccount,
    Query(f): Query<LogFilter>,
) -> laravel::Result<Json<Vec<ContactLog>>> {
    let task_visible = match f.task_id {
        Some(t) => tasks::can_see(&current, t).await?,
        None => false,
    };
    if !task_visible {
        current.authorize(ContactPolicy::view_any, ()).await?;
    }
    let given = [f.person_id, f.organization_id, f.task_id];
    if given.iter().flatten().count() != 1 {
        return Err(AppError::ContactFilterInvalid.into());
    }
    let locale = &current.tenant.default_locale;
    ensure_channels(locale).await?;
    // SQL: parti aggregate in json, nomi e etichette da altre tabelle, filtro su `exists`
    let rows = crate::sql::query(
        "select l.id, l.contacted_on, l.by_person_id,
                (select p.first_name || ' ' || p.last_name from person p
                 where p.tenant_id = l.tenant_id and p.id = l.by_person_id) as by_name,
                l.channel,
                coalesce((select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it')
                          from option_item i join option_list ol on ol.tenant_id = i.tenant_id and ol.id = i.option_list_id
                          where ol.code = 'contact_channels' and i.code = l.channel), l.channel) as channel_label,
                l.subject, l.outcome, l.task_id,
                (select t.title from task t where t.tenant_id = l.tenant_id and t.id = l.task_id) as task_title,
                coalesce((select jsonb_agg(jsonb_build_object('person_id', s.person_id, 'organization_id', s.organization_id,
                              'name', coalesce(sp.first_name || ' ' || sp.last_name, so.name)) order by s.id)
                          from contact_log_party s
                          left join person sp on sp.tenant_id = s.tenant_id and sp.id = s.person_id
                          left join organization so on so.tenant_id = s.tenant_id and so.id = s.organization_id
                          where s.tenant_id = l.tenant_id and s.contact_log_id = l.id), '[]') as parties
         from contact_log l
         where ($2::uuid is null or exists (select 1 from contact_log_party s where s.contact_log_id = l.id and s.person_id = $2))
           and ($3::uuid is null or exists (select 1 from contact_log_party s where s.contact_log_id = l.id and s.organization_id = $3))
           and ($4::uuid is null or l.task_id = $4)
         order by l.contacted_on desc, l.created_at desc",
    )
    .bind(locale)
    .bind(f.person_id)
    .bind(f.organization_id)
    .bind(f.task_id)
    .all()
    .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ContactLogInput {
    /// Il giorno del contatto; oggi se manca.
    #[schema(value_type = Option<NaiveDate>)]
    pub contacted_on: Option<laravel::time::civil::Date>,
    /// Chi ha fatto il contatto; la persona dell'account se manca.
    pub by_person_id: Option<Uuid>,
    /// Codice di una voce dell'elenco `contact_channels`.
    pub channel: String,
    pub subject: String,
    pub outcome: Option<String>,
    pub task_id: Option<Uuid>,
    pub persons: Vec<Uuid>,
    pub organizations: Vec<Uuid>,
}

/// Chi può scrivere il contatto: `person.write` (`true`), oppure chi lavora sulla cosa da fare
/// indicata (`false`: allora le parti restano quelle della cosa da fare, vedi `within_task`).
async fn authorize_write(current: &CurrentAccount, task_id: Option<Uuid>) -> laravel::Result<bool> {
    if let Some(t) = task_id
        && tasks::can_work_on(current, t).await?
        && !tasks::holds(current, crate::permissions::PERSON_WRITE).await?
    {
        return Ok(false);
    }
    current.authorize(ContactPolicy::write, ()).await?;
    Ok(true)
}

/// Senza `person.write` il contatto riguarda solo chi è citato o assegnato nella cosa da fare
/// (e chi scrive): non si tocca l'anagrafica fuori da lì.
async fn within_task(
    current: &CurrentAccount,
    task: Uuid,
    persons: &[Uuid],
    organizations: &[Uuid],
    by: Option<Uuid>,
) -> laravel::Result<()> {
    // SQL: persone e organizzazioni ammesse, citate o assegnate nella cosa da fare
    let people: Vec<Uuid> = crate::sql::query(
        "select person_id from task_contact where task_id = $1 and person_id is not null
         union select person_id from task_assignee where task_id = $1",
    )
    .bind(task)
    .scalar_all()
    .await?;
    let orgs: Vec<Uuid> = crate::sql::query(
        "select organization_id from task_contact where task_id = $1 and organization_id is not null",
    )
    .bind(task)
    .scalar_all()
    .await?;
    let allowed = |id: &Uuid| *id == current.person_id || people.contains(id);
    if persons.iter().chain(by.iter()).all(allowed)
        && organizations.iter().all(|o| orgs.contains(o))
    {
        Ok(())
    } else {
        Err(AppError::Forbidden(crate::permissions::PERSON_WRITE).into())
    }
}

/// Controlla l'input e legge ciò a cui rimanda con la portata dell'account (fuori vista: 404).
/// Restituisce persone e organizzazioni senza doppioni.
async fn check(
    current: &CurrentAccount,
    c: &ContactLogInput,
) -> laravel::Result<(Vec<Uuid>, Vec<Uuid>)> {
    let mut persons = c.persons.clone();
    let mut organizations = c.organizations.clone();
    persons.sort();
    persons.dedup();
    organizations.sort();
    organizations.dedup();
    if persons.is_empty() && organizations.is_empty() {
        return Err(AppError::ContactPartiesRequired.into());
    }
    if c.subject.trim().is_empty() {
        return Err(AppError::ContactSubjectRequired.into());
    }
    ensure_channels(&current.tenant.default_locale).await?;
    // SQL: la voce deve esistere e essere attiva nell'elenco dei canali
    let known: bool = crate::sql::query(
        "select exists (select 1 from option_item i join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
                        where l.code = 'contact_channels' and i.code = $1 and i.active)",
    )
    .bind(&c.channel)
    .scalar_one()
    .await?;
    if !known {
        return Err(AppError::ContactChannelInvalid.into());
    }
    for p in persons.iter().chain(c.by_person_id.iter()) {
        models::Person::find_or_fail(*p).await?;
    }
    for o in &organizations {
        models::Organization::find_or_fail(*o).await?;
    }
    if let Some(t) = c.task_id {
        models::Task::find_or_fail(t).await?;
    }
    Ok((persons, organizations))
}

async fn set_parties(
    log: Uuid,
    persons: Vec<Uuid>,
    organizations: Vec<Uuid>,
) -> laravel::Result<()> {
    for p in persons {
        create!(models::ContactLogParty {
            contact_log_id: log,
            person_id: Some(p),
            organization_id: None,
        })
        .await?;
    }
    for o in organizations {
        create!(models::ContactLogParty {
            contact_log_id: log,
            person_id: None,
            organization_id: Some(o),
        })
        .await?;
    }
    Ok(())
}

/// Registra un contatto. Permesso `person.write`, o lavorare sulla cosa da fare indicata.
#[utoipa::path(post, path = "/contact-logs", tag = "persons", request_body = ContactLogInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`contact.parties_required`, `contact.channel_invalid`, `contact.subject_required`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(c): Valid<ContactLogInput>,
) -> laravel::Result<Created<Saved>> {
    let full = authorize_write(&current, c.task_id).await?;
    if let Some(t) = c.task_id {
        tasks::ensure_writable(t).await?;
    }
    let (persons, organizations) = check(&current, &c).await?;
    if let (false, Some(t)) = (full, c.task_id) {
        within_task(&current, t, &persons, &organizations, c.by_person_id).await?;
    }
    let id = create!(models::ContactLog {
        contacted_on: c
            .contacted_on
            .unwrap_or_else(|| from_naive(crate::tenancy::today_offline())),
        by_person_id: Some(c.by_person_id.unwrap_or(current.person_id)),
        channel: c.channel,
        subject: c.subject.trim().to_owned(),
        outcome: trim(c.outcome),
        task_id: c.task_id,
        created_by_account_id: Some(current.id),
    })
    .await?
    .id;
    set_parties(id, persons, organizations).await?;
    Ok(Created(Saved { id }))
}

/// Modifica un contatto; le parti indicate sostituiscono le precedenti. Permesso `person.write`,
/// o lavorare sulla cosa da fare del contatto.
#[utoipa::path(put, path = "/contact-logs/{contact_log}", tag = "persons", params(("contact_log" = Uuid, Path)),
    request_body = ContactLogInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`contact.parties_required`, `contact.channel_invalid`, `contact.subject_required`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut contact_log: models::ContactLog,
    Valid(c): Valid<ContactLogInput>,
) -> laravel::Result<NoContent> {
    let old = authorize_write(&current, contact_log.task_id).await?;
    let full = authorize_write(&current, c.task_id).await?;
    for t in contact_log.task_id.iter().chain(c.task_id.iter()) {
        tasks::ensure_writable(*t).await?;
    }
    let (persons, organizations) = check(&current, &c).await?;
    if let (false, Some(t)) = (old && full, c.task_id) {
        within_task(&current, t, &persons, &organizations, c.by_person_id).await?;
    }
    let contacted_on = c.contacted_on.unwrap_or(contact_log.contacted_on);
    let by_person_id = c.by_person_id.or(contact_log.by_person_id);
    update!(contact_log {
        contacted_on: contacted_on,
        by_person_id: by_person_id,
        channel: c.channel,
        subject: c.subject.trim().to_owned(),
        outcome: trim(c.outcome),
        task_id: c.task_id,
    })
    .await?;
    laravel::db::table("contact_log_party")
        .filter(laravel::db::col("contact_log_id").eq(contact_log.id))
        .delete()
        .await?;
    set_parties(contact_log.id, persons, organizations).await?;
    Ok(NoContent)
}

/// Toglie un contatto. Permesso `person.write`, o lavorare sulla sua cosa da fare.
#[utoipa::path(delete, path = "/contact-logs/{contact_log}", tag = "persons", params(("contact_log" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolto"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let log = models::ContactLog::find_or_fail(id).await?;
    authorize_write(&current, log.task_id).await?;
    if let Some(t) = log.task_id {
        tasks::ensure_writable(t).await?;
    }
    log.delete().await?;
    Ok(NoContent)
}
