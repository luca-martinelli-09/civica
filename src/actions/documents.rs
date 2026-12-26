//! Documenti a scadenza (analisi M8): certificato medico, casellario, brevetti. Ogni tipo dice
//! se scade e con quanti giorni di anticipo avvisare; il semaforo (`ok`, `expiring`, `expired`)
//! guarda l'ultimo documento di ogni tipo della persona. Qui quello che usano anche il portale,
//! gli elenchi e gli avvisi del mattino.

use chrono::NaiveDate;
use laravel::db::{self, col, values};
use laravel::model::create;
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::media::Collection;
use crate::error::AppError;
use crate::events;
use crate::messages::{NewEmail, enqueue_email};
use crate::models::PersonDocument as Document;
use crate::sql::Fetch as _;

/// Semaforo di un documento: scaduto, in scadenza entro il più lungo dei giorni di avviso (o 30),
/// altrimenti a posto. `d` è il documento, `t` il suo tipo.
pub(crate) const LIGHT: &str = "case when d.expires_on is null then 'ok'
         when d.expires_on < (now() at time zone 'Europe/Rome')::date then 'expired'
         when d.expires_on <= (now() at time zone 'Europe/Rome')::date + coalesce((select max(x::int) from jsonb_array_elements_text(t.reminder_days) x where x::int >= 0), 30) then 'expiring'
         else 'ok' end";

/// Il documento conta per il semaforo e gli avvisi: non rifiutato e, se il tipo lo chiede, verificato.
/// Le date le può scrivere anche la famiglia. `d` è il documento, `t` il suo tipo.
const TRUSTED: &str =
    "(d.status <> 'rejected' and (not t.needs_verification or d.status = 'verified'))";

/// Il semaforo dei documenti di una persona (la colonna `person`): il peggiore fra l'ultimo
/// documento di ogni tipo attivo, `expired`, `expiring` o `ok`; null senza documenti.
pub(crate) fn light_of(person: &str) -> String {
    format!(
        "(select case max(case l when 'expired' then 2 when 'expiring' then 1 else 0 end)
                 when 2 then 'expired' when 1 then 'expiring' when 0 then 'ok' end
          from (select distinct on (d.document_type_id) {LIGHT} as l
                from person_document d join document_type t on t.tenant_id = d.tenant_id and t.id = d.document_type_id
                where d.person_id = {person} and t.active
                order by d.document_type_id, {TRUSTED} desc, d.expires_on desc nulls last, d.created_at desc) x)"
    )
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct DocumentSaved {
    pub id: Uuid,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PersonDocument {
    pub id: Uuid,
    pub document_type_id: Uuid,
    pub type_name: String,
    pub issued_on: Option<NaiveDate>,
    pub expires_on: Option<NaiveDate>,
    /// `uploaded`, `verified`, `rejected`.
    pub status: String,
    /// `ok`, `expiring`, `expired`.
    pub light: String,
    /// L'ultimo documento di questo tipo: quello che vale per il semaforo.
    pub current: bool,
    /// Nome del file caricato, se c'è.
    pub file_name: Option<String>,
    /// Il file caricato: si rimanda verificando il documento, che nel frattempo può averne un altro.
    pub file_id: Option<Uuid>,
    /// Indirizzo https al posto del file; nullo per un documento particolare a chi non ha `health_data.read`.
    pub link_url: Option<String>,
    /// Nascosto alla famiglia nel portale.
    pub portal_hidden: bool,
    #[schema(value_type = serde_json::Value)]
    pub attrs: Value,
}

/// Chi legge l'elenco: la segreteria (con o senza `health_data.read`) o la famiglia dal portale.
#[derive(Clone, Copy)]
pub(crate) enum Audience {
    Staff { health: bool },
    Portal,
}

/// Documenti di una persona col semaforo: dal back-office o dal portale.
pub(crate) async fn list(
    person: Uuid,
    locale: &str,
    audience: Audience,
) -> Result<Vec<PersonDocument>, AppError> {
    // il portale non vede i documenti nascosti e legge i link come chi ha `health_data.read`
    let (health, portal) = match audience {
        Audience::Staff { health } => (health, false),
        Audience::Portal => (true, true),
    };
    // SQL: funzione di finestra (`row_number`) per l'ultimo documento di ogni tipo, calcolata prima di
    // togliere i nascosti: un nascosto resta il corrente e il più vecchio non lo diventa
    Ok(crate::sql::query_built(&format!(
        "select * from (select d.id, d.document_type_id,
                coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name,
                d.issued_on, d.expires_on, d.status, {LIGHT} as light,
                row_number() over (partition by d.document_type_id
                                   order by {TRUSTED} desc, d.expires_on desc nulls last, d.created_at desc) = 1 as current,
                case when t.privacy_class = 'special' and not $5 then jsonb_build_object() else d.attrs end as attrs,
                case when t.privacy_class = 'special' and not $5 then null else (select m.file_name from media m where m.model_type = $3 and m.model_id = d.id and m.collection = $4 order by m.created_at desc limit 1) end as file_name,
                (select m.id from media m where m.model_type = $3 and m.model_id = d.id and m.collection = $4 order by m.created_at desc limit 1) as file_id,
                case when t.privacy_class = 'special' and not $5 then null else d.link_url end as link_url,
                d.portal_hidden, d.created_at
         from person_document d join document_type t on t.tenant_id = d.tenant_id and t.id = d.document_type_id
         where d.person_id = $2) x
         where not ($6 and x.portal_hidden)
         order by x.current desc, x.expires_on desc nulls last, x.created_at desc"
    ))
    .bind(locale)
    .bind(person)
    .bind(Collection::DocumentFile.model_type())
    .bind(Collection::DocumentFile.name())
    .bind(health)
    .bind(portal)
    .all()
    .await?)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct DocumentInput {
    pub document_type_id: Uuid,
    #[schema(value_type = Option<NaiveDate>)]
    pub issued_on: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<NaiveDate>)]
    pub expires_on: Option<laravel::time::civil::Date>,
    /// Dati del tipo: sport, medico o centro, numero…
    #[schema(value_type = serde_json::Value)]
    #[serde(default)]
    pub attrs: Value,
}

async fn check_document(d: &DocumentInput) -> Result<Value, AppError> {
    if d.issued_on.zip(d.expires_on).is_some_and(|(i, e)| e < i) {
        return Err(AppError::DatesInvalid);
    }
    let has_expiry: bool = db::table("document_type")
        .filter(col("id").eq(d.document_type_id) & col("active").eq(true))
        .value("has_expiry")
        .await?
        .ok_or(AppError::NotFound)?;
    if has_expiry && d.expires_on.is_none() {
        return Err(AppError::ExpiryRequired);
    }
    // solo testi brevi nei dati del tipo
    match &d.attrs {
        Value::Null => Ok(json!({})),
        Value::Object(map)
            if map.len() <= 20
                && map.iter().all(|(key, v)| {
                    key.chars().count() <= 40
                        && v.as_str().is_some_and(|s| s.chars().count() <= 200)
                }) =>
        {
            Ok(d.attrs.clone())
        }
        _ => Err(AppError::CustomValueInvalid),
    }
}

/// Registra un documento della persona, da verificare: dal back-office o dal portale.
pub(crate) async fn insert(
    person: Uuid,
    d: &DocumentInput,
    account: Uuid,
) -> Result<Uuid, AppError> {
    let attrs = check_document(d).await?;
    let id = create!(Document {
        person_id: person,
        document_type_id: d.document_type_id,
        issued_on: d.issued_on,
        expires_on: d.expires_on,
        attrs,
        uploaded_by_account_id: account,
    })
    .await
    .map_err(|e| match laravel::db::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?
    .id;
    events::emit(
        "document.registered",
        "person_document",
        id,
        json!({"person_id": person}),
    )
    .await?;
    Ok(id)
}

// ───────────────────────── Avvisi di scadenza ─────────────────────────

/// L'ultimo documento di un tipo che ha una persona, con gli avvisi già partiti.
#[derive(sqlx::FromRow)]
pub(crate) struct Expiring {
    document_id: Uuid,
    pub(crate) document_type_id: Uuid,
    /// Giorni alla scadenza da oggi; negativi se è passata.
    pub(crate) left: i32,
    pub(crate) person_id: Uuid,
    pub(crate) person_name: String,
    pub(crate) type_name: String,
    pub(crate) expires_on: NaiveDate,
    #[sqlx(json)]
    pub(crate) reminder_days: Vec<i32>,
    #[sqlx(json)]
    pub(crate) sent: Vec<i32>,
}

/// Se il giorno giusto salta (server fermo) l'avviso parte entro questi giorni; dopo no, così chi
/// accende gli avvisi non scrive a tutti i documenti scaduti da anni.
const CATCH_UP_DAYS: i32 = 3;

/// L'avviso da mandare quando mancano `left` giorni: il giorno della lista appena raggiunto
/// (positivo prima della scadenza, negativo dopo), se non è già partito.
pub(crate) fn reminder_due(days: &[i32], left: i32, sent: &[i32]) -> Option<i32> {
    let day = days.iter().copied().filter(|d| *d >= left).min()?;
    (left > day - CATCH_UP_DAYS && !sent.contains(&day)).then_some(day)
}

/// I documenti che scadono o sono scaduti entro un anno da oggi, quelli che gli avvisi guardano:
/// solo l'ultimo di ogni tipo (un certificato già rinnovato non va ricordato).
pub(crate) async fn expiring(locale: &str) -> laravel::Result<Vec<Expiring>> {
    // SQL: `not exists` correlato, giorni fra date e gli avvisi partiti in un jsonb
    crate::sql::query(
        "select d.id as document_id, d.document_type_id, (d.expires_on - (now() at time zone 'Europe/Rome')::date) as \"left\",
                p.id as person_id, p.first_name || ' ' || p.last_name as person_name,
                coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name, d.expires_on, t.reminder_days,
                coalesce((select jsonb_agg(r.days_before) from document_reminder r where r.person_document_id = d.id), '[]') as sent
         from person_document d
         join document_type t on t.tenant_id = d.tenant_id and t.id = d.document_type_id
         join person p on p.tenant_id = d.tenant_id and p.id = d.person_id
         where t.active
           and d.expires_on between (now() at time zone 'Europe/Rome')::date - 370 and (now() at time zone 'Europe/Rome')::date + 400
           and p.deleted_at is null and p.merged_into_person_id is null and p.deceased_on is null
           and not exists (select 1 from person_document n where n.tenant_id = d.tenant_id
                           and n.person_id = d.person_id and n.document_type_id = d.document_type_id
                           and n.expires_on > d.expires_on and n.status <> 'rejected'
                           and (not t.needs_verification or n.status = 'verified'))
         order by d.expires_on, person_name",
    )
    .bind(locale)
    .all()
    .await
}

/// A chi scrivere dei documenti di queste persone: loro e i tutori che ricevono le comunicazioni,
/// se hanno un'email. Chi non ha nessuno manca.
pub(crate) async fn recipients(
    people: Vec<Uuid>,
) -> laravel::Result<std::collections::HashMap<Uuid, crate::actions::dunning::Recipients>> {
    // SQL: `union` delle persone con i loro tutori
    let rows = crate::sql::query(
        "select p.id, p.id, p.email, p.first_name from person p where p.id = any($1) and p.email is not null
         union
         select gs.ward_id, g.id, g.email, g.first_name from guardianship gs
         join person g on g.tenant_id = gs.tenant_id and g.id = gs.guardian_id
         where gs.ward_id = any($1) and gs.valid_to is null and gs.receives_communications and g.email is not null
         order by 1, 2",
    )
    .bind(people)
    .all()
    .await?;
    Ok(crate::actions::dunning::by_person(rows))
}

/// Avvisi del giorno, per ogni ente: a chi ha il documento in scadenza o scaduto (se ha un'email)
/// e ai suoi tutori che ricevono le comunicazioni. Ogni avviso parte una volta sola. Restituisce
/// quanti documenti hanno avuto l'avviso.
pub async fn send_reminders() -> Result<usize, AppError> {
    let tenants: Vec<(Uuid, String, String)> = db::table("platform.tenant")
        .select(["id", "name", "default_locale"])
        .filter(col("status").eq("active"))
        .get()
        .await?;
    let mut sent = 0;
    for (tenant, tenant_name, locale) in tenants {
        let one = crate::tenancy::run(tenant, async || {
            let expiring = expiring(&locale).await?;
            let recipients = recipients(expiring.iter().map(|d| d.person_id).collect()).await?;
            for d in expiring {
                let Some(day) = reminder_due(&d.reminder_days, d.left, &d.sent) else {
                    continue;
                };
                let template = if d.left < 0 {
                    "document-expired"
                } else {
                    "document-expiring"
                };
                for (person_id, email, first_name) in
                    recipients.get(&d.person_id).into_iter().flatten()
                {
                    enqueue_email(NewEmail {
                        source: None,
                        person_id: Some(*person_id),
                        recipient: email,
                        template,
                        locale: &locale,
                        payload: json!({
                            "name": first_name,
                            "person": d.person_name,
                            "document": d.type_name,
                            "date": d.expires_on.format("%d/%m/%Y").to_string(),
                            "tenant": tenant_name,
                        }),
                    })
                    .await?;
                }
                db::table("document_reminder")
                    .insert(values! { person_document_id: d.document_id, days_before: day })
                    .await?;
                sent += 1;
            }
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "avvisi dei documenti", one);
    }
    Ok(sent)
}

#[cfg(test)]
mod tests {
    use super::reminder_due;

    #[test]
    fn avvisi_prima_e_dopo_la_scadenza() {
        let days = [30, 15, 0, -7];
        assert_eq!(reminder_due(&days, 31, &[]), None);
        assert_eq!(reminder_due(&days, 30, &[]), Some(30));
        assert_eq!(reminder_due(&days, 28, &[]), Some(30), "recuperato");
        assert_eq!(reminder_due(&days, 28, &[30]), None, "già partito");
        assert_eq!(reminder_due(&days, 27, &[]), None, "troppo tardi");
        assert_eq!(reminder_due(&days, 0, &[30, 15]), Some(0));
        assert_eq!(reminder_due(&days, -7, &[30, 15, 0]), Some(-7));
        assert_eq!(reminder_due(&days, -400, &[]), None, "scaduto da anni");
        assert_eq!(reminder_due(&[], 0, &[]), None);
    }
}
