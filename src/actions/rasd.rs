//! Dati per il Registro delle attività sportive dilettantistiche (RASD): tesserati, attività e
//! collaboratori con le colonne che il portale chiede, e quando sono stati comunicati. Il portale
//! non importa file: le righe si copiano nelle sue maschere, o si passano all'ente affiliante.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;
use crate::sql::{Fetch as _, Jsonb};
use crate::tabular::{Cell, Table};

/// Tipi di attività del portale, con il nome nei file.
pub(crate) const ACTIVITY_KINDS: &[(&str, &str)] = &[
    ("sport", "Sportiva"),
    ("teaching", "Didattica"),
    ("training", "Formativa"),
];

/// Livelli del portale, con il nome nei file.
pub(crate) const LEVELS: &[(&str, &str)] = &[
    ("non_competitive", "Non agonistica"),
    ("provincial", "Provinciale"),
    ("regional", "Regionale"),
    ("national", "Nazionale"),
    ("international", "Internazionale"),
];

const CLASSIFICATIONS: &[(&str, &str)] = &[
    ("sport_work", "Lavoro sportivo"),
    ("volunteer", "Volontario"),
    ("occasional", "Prestazione occasionale"),
    ("employee", "Dipendente"),
    ("vat", "Partita IVA"),
];

/// Il nome di un codice nei file.
fn label(list: &[(&str, &str)], code: &str) -> String {
    list.iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| l)
        .to_owned()
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct RasdCard {
    pub id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub tax_code: Option<String>,
    pub birth_date: Option<NaiveDate>,
    /// L'organismo affiliante.
    pub body: String,
    pub card_type: Option<String>,
    pub card_number: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    pub notified_on: Option<NaiveDate>,
}

/// Ciò che il portale chiede di un'attività e l'offerta non ha.
#[laravel::input]
#[validate(anyone)]
#[derive(Clone, Default, Serialize, utoipa::ToSchema)]
pub struct RasdActivityData {
    /// `sport`, `teaching`, `training`.
    #[serde(default)]
    pub kind: String,
    /// `non_competitive`, `provincial`, `regional`, `national`, `international`.
    #[serde(default)]
    pub level: String,
    /// Le discipline, come nell'elenco del portale.
    #[serde(default)]
    #[validate(max_length(500))]
    pub disciplines: String,
    /// L'organismo affiliante.
    #[serde(default)]
    #[validate(max_length(200))]
    pub body: String,
    /// Comune e provincia.
    #[serde(default)]
    #[validate(max_length(200))]
    pub place: String,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct RasdActivity {
    pub id: Uuid,
    pub name: String,
    pub section_name: String,
    /// La società organizzatrice.
    pub legal_entity_name: String,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
    pub participants: i64,
    /// Assente finché non si completa: un'attività non sportiva non va comunicata.
    #[schema(value_type = Option<RasdActivityData>)]
    pub data: Option<Jsonb<RasdActivityData>>,
    pub notified_on: Option<NaiveDate>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct RasdWorker {
    pub id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub tax_code: Option<String>,
    /// `volunteer`, `sport_work`, `occasional`, `employee`, `vat`.
    pub classification: String,
    pub role: String,
    pub section_name: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    /// Il compenso: `{"kind": "hourly|per_lesson|flat", "amount_cents": 2500}`.
    #[schema(value_type = Option<Object>)]
    pub rate: Option<serde_json::Value>,
    pub notified_on: Option<NaiveDate>,
}

/// Quali righe: della stagione (chi non ne ha una vale per le date), e solo quelle (non) comunicate.
#[derive(Clone, Copy, Default)]
pub(crate) struct RasdFilter {
    pub season_id: Option<Uuid>,
    pub notified: Option<bool>,
}

/// Le tessere degli enti di affiliazione, per cognome.
pub(crate) async fn cards(f: RasdFilter) -> laravel::Result<Vec<RasdCard>> {
    // SQL: anagrafica e organismo in join, filtri facoltativi, il contratto in chrono
    crate::sql::query(
        "select c.id, c.person_id, p.first_name, p.last_name, p.tax_code, p.birth_date, b.name as body,
                c.card_type, c.card_number, c.valid_from, c.valid_to, c.rasd_notified_on as notified_on
         from card c join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         join affiliation_body b on b.tenant_id = c.tenant_id and b.id = c.affiliation_body_id
         left join season se on se.id = $1
         where p.deleted_at is null
           and ($1::uuid is null or c.season_id = $1
                or (c.season_id is null and c.valid_from <= se.ends_on and c.valid_to >= se.starts_on))
           and ($2::boolean is null or (c.rasd_notified_on is not null) = $2)
         order by lower(p.last_name), lower(p.first_name), c.valid_from desc",
    )
    .bind(f.season_id)
    .bind(f.notified)
    .all()
    .await
}

/// Le attività pubblicate o chiuse, con i partecipanti di ogni stato tranne chi non ha mai avuto il
/// posto.
pub(crate) async fn activities(locale: &str, f: RasdFilter) -> laravel::Result<Vec<RasdActivity>> {
    // SQL: conteggio degli iscritti per attività, nomi tradotti, filtri facoltativi
    crate::sql::query(
        "select o.id, coalesce(o.name_i18n ->> $1, o.name_i18n ->> 'it') as name,
                coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') as section_name, l.name as legal_entity_name,
                coalesce(o.starts_on, se.starts_on) as starts_on, coalesce(o.ends_on, se.ends_on) as ends_on,
                (select count(distinct e.person_id) from enrollment e where e.offer_id = o.id and e.activated_at is not null) as participants,
                o.rasd_activity as data, o.rasd_notified_on as notified_on
         from offer o join section s on s.tenant_id = o.tenant_id and s.id = o.section_id
         join legal_entity l on l.tenant_id = s.tenant_id and l.id = s.legal_entity_id
         left join season se on se.tenant_id = o.tenant_id and se.id = o.season_id
         where o.deleted_at is null and o.status <> 'draft'
           and ($2::uuid is null or o.season_id = $2
                or exists (select 1 from season f where f.id = $2 and o.season_id is null
                           and coalesce(o.starts_on, f.starts_on) <= f.ends_on
                           and coalesce(o.ends_on, f.ends_on) >= f.starts_on))
           and ($3::boolean is null or (o.rasd_notified_on is not null) = $3)
         order by starts_on desc nulls last, name",
    )
    .bind(locale)
    .bind(f.season_id)
    .bind(f.notified)
    .all()
    .await
}

/// Gli incarichi dello staff (quelli in corso nella stagione, se si sceglie), per cognome.
pub(crate) async fn workers(locale: &str, f: RasdFilter) -> laravel::Result<Vec<RasdWorker>> {
    // SQL: gli incarichi coi nomi (`ENGAGEMENTS`) e l'anagrafica, filtri facoltativi
    crate::sql::query_built(&format!(
        "select x.id, x.person_id, p.first_name, p.last_name, p.tax_code, x.classification, x.role_label as role,
                x.section_name, x.valid_from, x.valid_to, x.rate, g.rasd_notified_on as notified_on
         from ({}) x join person p on p.id = x.person_id join engagement g on g.id = x.id
         left join season se on se.id = $2
         where p.deleted_at is null
           and ($2::uuid is null or (x.valid_from <= se.ends_on and (x.valid_to is null or x.valid_to >= se.starts_on)))
           and ($3::boolean is null or (g.rasd_notified_on is not null) = $3)
         order by lower(p.last_name), lower(p.first_name), x.valid_from desc",
        crate::actions::staff::ENGAGEMENTS
    ))
    .bind(locale)
    .bind(f.season_id)
    .bind(f.notified)
    .all()
    .await
}

/// Le cose che si comunicano, con la loro tabella.
#[derive(Clone, Copy, Deserialize, Serialize, laravel::prelude::Enum, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RasdKind {
    Cards,
    Activities,
    Workers,
}

impl RasdKind {
    fn table(self) -> &'static str {
        match self {
            Self::Cards => "card",
            Self::Activities => "offer",
            Self::Workers => "engagement",
        }
    }
}

/// Segna (o, senza data, toglie) la comunicazione di queste righe.
pub(crate) async fn notify(
    kind: RasdKind,
    ids: &[Uuid],
    on: Option<NaiveDate>,
) -> laravel::Result<()> {
    // SQL: la tabella viene da un elenco fisso, gli id da un array
    crate::sql::query_built(&format!(
        "update {} set rasd_notified_on = $2 where id = any($1)",
        kind.table()
    ))
    .bind(ids.to_vec())
    .bind(on)
    .exec()
    .await?;
    Ok(())
}

/// Scrive i dati del portale di un'attività; falso se l'attività non c'è.
pub(crate) async fn save_activity(
    offer: Uuid,
    data: Option<&RasdActivityData>,
) -> laravel::Result<bool> {
    // SQL: `rasd_activity` è un jsonb che il modello non ha
    let id: Option<Uuid> = crate::sql::query(
        "update offer set rasd_activity = $2 where id = $1 and deleted_at is null returning id",
    )
    .bind(offer)
    .bind(data.map(|d| serde_json::json!(d)))
    .scalar_optional()
    .await?;
    Ok(id.is_some())
}

/// La tabella da scaricare: `rasd_cards`, `rasd_activities` o `rasd_workers`.
pub(crate) async fn table(locale: &str, kind: RasdKind, f: RasdFilter) -> Result<Table, AppError> {
    let (name, headers, rows): (&str, &[&str], Vec<Vec<Cell>>) = match kind {
        RasdKind::Cards => (
            "tesserati",
            &[
                "Codice fiscale",
                "Cognome",
                "Nome",
                "Data di nascita",
                "Organismo",
                "Tipo tessera",
                "Codice tessera",
                "Data emissione",
                "Data scadenza",
                "Comunicato il",
            ],
            cards(f)
                .await?
                .into_iter()
                .map(|r| {
                    vec![
                        r.tax_code.into(),
                        Cell::Text(r.last_name),
                        Cell::Text(r.first_name),
                        r.birth_date.into(),
                        Cell::Text(r.body),
                        r.card_type.into(),
                        r.card_number.into(),
                        Cell::Date(r.valid_from),
                        Cell::Date(r.valid_to),
                        r.notified_on.into(),
                    ]
                })
                .collect(),
        ),
        RasdKind::Activities => (
            "attivita",
            &[
                "Organismo",
                "Tipo attività",
                "Denominazione",
                "Livello",
                "Data inizio",
                "Data fine",
                "Discipline",
                "Società organizzatrice",
                "Luogo",
                "Numero partecipanti",
                "Comunicato il",
            ],
            activities(locale, f)
                .await?
                .into_iter()
                // senza i dati sportivi non è un'attività da comunicare
                .filter_map(|r| r.data.as_ref().map(|d| d.0.clone()).map(|d| (r, d)))
                .map(|(r, d)| {
                    vec![
                        Cell::Text(d.body),
                        Cell::Text(label(ACTIVITY_KINDS, &d.kind)),
                        Cell::Text(r.name),
                        Cell::Text(label(LEVELS, &d.level)),
                        r.starts_on.into(),
                        r.ends_on.into(),
                        Cell::Text(d.disciplines),
                        Cell::Text(r.legal_entity_name),
                        Cell::Text(d.place),
                        Cell::Text(r.participants.to_string()),
                        r.notified_on.into(),
                    ]
                })
                .collect(),
        ),
        RasdKind::Workers => (
            "collaboratori",
            &[
                "Codice fiscale",
                "Cognome",
                "Nome",
                "Inquadramento",
                "Mansione",
                "Sezione",
                "Data inizio",
                "Data fine",
                "Compenso",
                "Importo",
                "Comunicato il",
            ],
            workers(locale, f)
                .await?
                .into_iter()
                .map(|r| {
                    let rate = r.rate.unwrap_or_default();
                    let per = match rate["kind"].as_str() {
                        Some("hourly") => Cell::Text("a ora".into()),
                        Some("per_lesson") => Cell::Text("a lezione".into()),
                        Some("flat") => Cell::Text("forfettario".into()),
                        _ => Cell::Empty,
                    };
                    vec![
                        r.tax_code.into(),
                        Cell::Text(r.last_name),
                        Cell::Text(r.first_name),
                        Cell::Text(label(CLASSIFICATIONS, &r.classification)),
                        Cell::Text(r.role),
                        Cell::Text(r.section_name),
                        Cell::Date(r.valid_from),
                        r.valid_to.into(),
                        per,
                        rate["amount_cents"]
                            .as_i64()
                            .map_or(Cell::Empty, Cell::Money),
                        r.notified_on.into(),
                    ]
                })
                .collect(),
        ),
    };
    Ok(Table {
        name: format!("rasd-{name}-{}", crate::tenancy::today_offline()),
        headers: headers.iter().map(|h| (*h).to_owned()).collect(),
        rows,
        archival: false,
    })
}
