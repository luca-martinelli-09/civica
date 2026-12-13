//! Registro delle modifiche di un soggetto, persona o organizzazione: le righe dell'audit della
//! scheda e delle tabelle collegate (contatti, tesseramento, pagamenti, consensi, documenti,
//! iscrizioni, tutele, invii dei documenti), dalla più recente, campo per campo.

use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Params;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Query;
use crate::models;
use crate::permissions::PERSON_READ;
use crate::sql::Fetch as _;

const PAGE: i64 = 50;
/// Colonne che non dicono niente a chi legge (chiavi, copie generate, istanti tecnici).
const NOISE: &[&str] = &[
    "author_account_id",
    "role_id",
    "tenant_id",
    "id",
    "party_id",
    "party_kind",
    "created_at",
    "updated_at",
    "person_id",
    "organization_id",
    "payer_person_id",
    "payer_organization_id",
    "payer_party_id",
    "legal_entity_id",
    "ip",
    "user_agent",
    "applied_rules",
    "section_split",
    "enrollment_id",
    "parent_enrollment_id",
    "transferred_from_enrollment_id",
    "offer_price_id",
    "offer_option_choice_id",
    "application_id",
    "cash_closing_id",
    "created_by_account_id",
    "enrolled_by_account_id",
    "recorded_by_account_id",
    "voided_by_account_id",
    "deleted_by_account_id",
    "sent_by_account_id",
    "fiscal_document_id",
    "estimate_id",
    "message_id",
    "relationship_id",
    "sent_at",
];
/// Le chiavi che si mostrano col nome di ciò a cui puntano (la tabella del nome in `names`).
const REFERENCES: &[&str] = &[
    "membership_type_id",
    "season_id",
    "section_id",
    "offer_id",
    "affiliation_body_id",
    "revenue_category_id",
    "cash_account_id",
    "document_type_id",
    "representative_person_id",
    "guardian_id",
    "ward_id",
    "merged_into_person_id",
    "space_id",
];
/// Valori che il registro non mostra: identificativi personali e contenuto dei documenti.
const MASKED: &[&str] = &[
    "tax_code",
    "iban",
    "attrs",
    "file_key",
    "provider_ref",
    "custom_special_enc",
];

#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ActivityCategory {
    Registry,
    Membership,
    Payments,
    Consents,
    Documents,
    Activities,
}

impl ActivityCategory {
    fn of(entity: &str) -> Self {
        match entity {
            "membership" | "card" => Self::Membership,
            "charge" | "payment" => Self::Payments,
            "consent" => Self::Consents,
            "person_document" | "document_email" => Self::Documents,
            "enrollment" => Self::Activities,
            _ => Self::Registry,
        }
    }

    fn entities(self) -> &'static [&'static str] {
        match self {
            Self::Registry => &[
                "person",
                "organization",
                "contact_point",
                "guardianship",
                "person_relationship",
                "person_relationship_guardian_consent",
                "person_note",
            ],
            Self::Membership => &["membership", "card"],
            Self::Payments => &["charge", "payment"],
            Self::Consents => &["consent"],
            Self::Documents => &["person_document", "document_email"],
            Self::Activities => &["enrollment"],
        }
    }
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ActivityQuery {
    /// Solo un tipo di voci; assente = tutte.
    #[param(nullable)]
    pub category: Option<ActivityCategory>,
    /// Le voci più vecchie di questa (il `next` della pagina prima).
    #[param(nullable)]
    pub before: Option<i64>,
    /// Dal giorno (italiano), compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Fino al giorno (italiano), compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
}

/// Un campo cambiato. Per le creazioni c'è solo `after`, per le eliminazioni solo `before`.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ActivityChange {
    /// Nome della colonna, o `custom.<chiave>` per un campo personalizzato.
    pub field: String,
    /// Etichetta dei campi personalizzati.
    pub label: Option<String>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    /// Il valore non si mostra (identificativi, dati particolari).
    pub masked: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ActivityEntry {
    pub id: i64,
    pub at: DateTime<Utc>,
    /// Chi ha fatto la modifica; assente per i processi automatici.
    pub author: Option<String>,
    /// Fatta dall'assistenza della piattaforma.
    pub by_operator: bool,
    /// `create`, `update`, `delete`, `restore`, `merge`, `undo`, `purge`.
    pub action: String,
    /// La tabella: `person`, `contact_point`, `membership`…
    pub entity: String,
    pub category: ActivityCategory,
    pub changes: Vec<ActivityChange>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ActivityPage {
    pub items: Vec<ActivityEntry>,
    /// Da passare come `before` per le voci più vecchie; assente se non ce ne sono.
    pub next: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: i64,
    #[sqlx(try_from = "crate::support::time::Instant")]
    at: DateTime<Utc>,
    author: Option<String>,
    by_operator: bool,
    action: String,
    entity: String,
    before: Option<sqlx::types::Json<Map<String, Value>>>,
    after: Option<sqlx::types::Json<Map<String, Value>>>,
}

/// Registro delle modifiche di una persona o di un'organizzazione. Permesso `person.read`.
#[utoipa::path(get, path = "/parties/{party}/activity", tag = "persons", params(("party" = Uuid, Path), ActivityQuery),
    security(("session" = [])),
    responses((status = 200, body = ActivityPage), (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Params(party): Params<Uuid>,
    Query(query): Query<ActivityQuery>,
) -> laravel::Result<Json<ActivityPage>> {
    current.require(PERSON_READ).await?;
    models::Party::find(party)
        .await?
        .ok_or(AppError::NotFound)?;
    let entities: Vec<&str> = match query.category {
        Some(c) => c.entities().to_vec(),
        None => [
            ActivityCategory::Registry,
            ActivityCategory::Membership,
            ActivityCategory::Payments,
            ActivityCategory::Consents,
            ActivityCategory::Documents,
            ActivityCategory::Activities,
        ]
        .iter()
        .flat_map(|c| c.entities().iter().copied())
        .collect(),
    };
    // SQL: le righe collegate si riconoscono dalle tabelle vive e, per quelle eliminate, dalla
    // copia intera che l'audit tiene alla cancellazione; un `update` registra solo i campi cambiati
    // shortcut: i jsonb dell'audit si leggono senza indice, da rivedere se il registro cresce molto
    let rows: Vec<Row> = crate::sql::query(
        "with owned(entity, id) as (
             select 'contact_point', id from contact_point where party_id = $1
             union all select 'consent', id from consent where person_id = $1
             union all select 'membership', id from membership where party_id = $1
             union all select 'card', id from card where person_id = $1
             union all select 'charge', id from charge where party_id = $1
             union all select 'payment', id from payment where payer_party_id = $1
             union all select 'person_document', id from person_document where person_id = $1
             union all select 'enrollment', id from enrollment where person_id = $1
             union all select 'guardianship', id from guardianship where $1 in (guardian_id, ward_id)
             union all select 'person_relationship', id from person_relationship where person_id = $1
             union all select 'person_relationship_guardian_consent', c.id from person_relationship_guardian_consent c
              where c.guardian_id = $1 or c.relationship_id in (select id from person_relationship where person_id = $1)
             union all select 'person_note', id from person_note where party_id = $1
             union all select 'document_email', id from document_email where party_id = $1
             union all select l.entity, l.entity_id from audit_log l
              where l.action = 'delete' and l.entity <> all ('{person,organization}')
                and $1::text in (l.before ->> 'person_id', l.before ->> 'organization_id', l.before ->> 'payer_person_id',
                                 l.before ->> 'payer_organization_id', l.before ->> 'guardian_id', l.before ->> 'ward_id'))
         select l.id, l.at,
                (select p.first_name || ' ' || p.last_name from account a
                 join person p on p.tenant_id = a.tenant_id and p.id = a.person_id where a.id = l.account_id) as author,
                l.operator_id is not null as by_operator, l.action, l.entity, l.before, l.after
         from audit_log l
         where l.entity = any ($2)
           and l.action in ('create', 'update', 'delete', 'restore', 'merge', 'undo', 'purge')
           and ($3::bigint is null or l.id < $3)
           and ($5::date is null or ((l.at at time zone 'UTC') at time zone 'Europe/Rome')::date >= $5)
           and ($6::date is null or ((l.at at time zone 'UTC') at time zone 'Europe/Rome')::date <= $6)
           and ((l.entity in ('person', 'organization') and l.entity_id = $1)
                or (l.entity, l.entity_id) in (select entity, id from owned))
         order by l.id desc
         limit $4",
    )
    .bind(party)
    .bind(&entities)
    .bind(query.before)
    .bind(PAGE + 1)
    .bind(query.from.map(crate::support::time::to_naive))
    .bind(query.to.map(crate::support::time::to_naive))
    .all()
    .await?;

    let labels = custom_labels(&current.tenant.default_locale).await?;
    let more = rows.len() as i64 > PAGE;
    let mut items: Vec<ActivityEntry> = rows
        .into_iter()
        .take(PAGE as usize)
        .map(|r| ActivityEntry {
            category: ActivityCategory::of(&r.entity),
            changes: hide_private_note(
                &r,
                current.id,
                changes(
                    r.before.clone().map(|j| j.0),
                    r.after.clone().map(|j| j.0),
                    &labels,
                ),
            ),
            id: r.id,
            at: r.at,
            author: r.author,
            by_operator: r.by_operator,
            action: r.action,
            entity: r.entity,
        })
        .collect();
    name_references(&mut items, &current.tenant.default_locale).await?;
    let next = more.then(|| items.last().map(|e| e.id)).flatten();
    Ok(Json(ActivityPage { items, next }))
}

/// Il testo di una nota che non è «per tutti» si vede nel registro solo da chi l'ha scritta.
fn hide_private_note(
    r: &Row,
    account: Uuid,
    mut changes: Vec<ActivityChange>,
) -> Vec<ActivityChange> {
    if r.entity != "person_note" {
        return changes;
    }
    let field = |key: &str| {
        [&r.after, &r.before]
            .into_iter()
            .flatten()
            .find_map(|m| m.0.get(key).and_then(Value::as_str).map(str::to_owned))
    };
    let shared = field("visibility").as_deref() == Some("staff");
    let mine = field("author_account_id") == Some(account.to_string());
    if !shared && !mine {
        for c in changes.iter_mut().filter(|c| c.field == "body") {
            c.before = None;
            c.after = None;
            c.masked = true;
        }
    }
    changes
}

/// Al posto degli id di `REFERENCES`, il nome di ciò a cui puntano (tipo di tessera, stagione,
/// persona…); un id che non si trova più, o fuori dalla portata, resta com'è.
pub(crate) async fn name_references(
    items: &mut [ActivityEntry],
    locale: &str,
) -> laravel::Result<()> {
    let ids: Vec<Uuid> = items
        .iter()
        .flat_map(|e| &e.changes)
        .filter(|c| REFERENCES.contains(&c.field.as_str()))
        .flat_map(|c| [&c.before, &c.after])
        .filter_map(|v| v.as_ref()?.as_str()?.parse().ok())
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    // SQL: i nomi delle tabelle che le chiavi del registro possono puntare
    let names: std::collections::HashMap<String, String> = crate::sql::query(
        "select id::text, coalesce(name_i18n ->> $2, name_i18n ->> 'it', code) from membership_type where id = any($1)
         union all select id::text, code from season where id = any($1)
         union all select id::text, coalesce(name_i18n ->> $2, name_i18n ->> 'it', code) from section where id = any($1)
         union all select id::text, coalesce(name_i18n ->> $2, name_i18n ->> 'it', code) from offer where id = any($1)
         union all select id::text, name from affiliation_body where id = any($1)
         union all select id::text, coalesce(name_i18n ->> $2, name_i18n ->> 'it', code) from revenue_category where id = any($1)
         union all select id::text, name from cash_account where id = any($1)
         union all select id::text, coalesce(name_i18n ->> $2, name_i18n ->> 'it', code) from document_type where id = any($1)
         union all select id::text, display_name from party where id = any($1)
         union all select id::text, coalesce(name_i18n ->> $2, name_i18n ->> 'it', code) from space where id = any($1)",
    )
    .bind(&ids)
    .bind(locale)
    .all::<(String, String)>()
    .await?
    .into_iter()
    .collect();
    let named = |v: &mut Option<Value>| {
        if let Some(name) = v
            .as_ref()
            .and_then(Value::as_str)
            .and_then(|id| names.get(id))
        {
            *v = Some(Value::String(name.clone()));
        }
    };
    for c in items
        .iter_mut()
        .flat_map(|e| &mut e.changes)
        .filter(|c| REFERENCES.contains(&c.field.as_str()))
    {
        named(&mut c.before);
        named(&mut c.after);
    }
    Ok(())
}

/// Etichetta e riservatezza dei campi personalizzati, per chiave.
pub(crate) struct CustomLabel {
    key: String,
    label: String,
    masked: bool,
}

pub(crate) async fn custom_labels(locale: &str) -> laravel::Result<Vec<CustomLabel>> {
    // SQL: etichette tradotte dal jsonb con ripiego sull'italiano
    let rows: Vec<(String, String, bool)> = crate::sql::query(
        "select key, coalesce(label_i18n ->> $1, label_i18n ->> 'it', key), privacy_class <> 'common'
         from custom_field_def",
    )
    .bind(locale)
    .all()
    .await?;
    Ok(rows
        .into_iter()
        .map(|(key, label, masked)| CustomLabel { key, label, masked })
        .collect())
}

/// I campi cambiati, nell'ordine delle colonne; i campi personalizzati uno per uno.
pub(crate) fn changes(
    before: Option<Map<String, Value>>,
    after: Option<Map<String, Value>>,
    labels: &[CustomLabel],
) -> Vec<ActivityChange> {
    let before = before.unwrap_or_default();
    let after = after.unwrap_or_default();
    let fields: Vec<&String> = after.keys().chain(before.keys()).collect();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for field in fields {
        if !seen.insert(field) || NOISE.contains(&field.as_str()) {
            continue;
        }
        let (b, a) = (before.get(field), after.get(field));
        if field == "custom" {
            out.extend(custom_changes(b, a, labels));
            continue;
        }
        let empty = |v: Option<&Value>| v.is_none_or(Value::is_null);
        if empty(b) && empty(a) {
            continue;
        }
        let masked = MASKED.contains(&field.as_str());
        out.push(ActivityChange {
            field: field.clone(),
            label: None,
            before: if masked {
                None
            } else {
                b.filter(|v| !v.is_null()).cloned()
            },
            after: if masked {
                None
            } else {
                a.filter(|v| !v.is_null()).cloned()
            },
            masked,
        });
    }
    out
}

fn custom_changes(
    before: Option<&Value>,
    after: Option<&Value>,
    labels: &[CustomLabel],
) -> Vec<ActivityChange> {
    let none = Map::new();
    let b = before.and_then(Value::as_object).unwrap_or(&none);
    let a = after.and_then(Value::as_object).unwrap_or(&none);
    let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| b.get(*k) != a.get(*k))
        .map(|k| {
            let def = labels.iter().find(|l| &l.key == k);
            let masked = labels.iter().any(|l| &l.key == k && l.masked);
            ActivityChange {
                field: format!("custom.{k}"),
                label: Some(def.map_or_else(|| k.clone(), |d| d.label.clone())),
                before: if masked {
                    None
                } else {
                    b.get(k).filter(|v| !v.is_null()).cloned()
                },
                after: if masked {
                    None
                } else {
                    a.get(k).filter(|v| !v.is_null()).cloned()
                },
                masked,
            }
        })
        .collect()
}
