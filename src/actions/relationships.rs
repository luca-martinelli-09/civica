//! Rapporti con l'ente fuori dalle richieste: l'esportazione dei rapporti (anche registro dei
//! volontari), che la prepara anche il worker.

use chrono::NaiveDate;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::custom_fields::{self, PrivacyClass};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::sql::Fetch as _;
use crate::tabular::{Cell, Table};

/// L'entità dei campi personalizzati dei rapporti.
pub(crate) const ENTITY: &str = "relationship";
/// Il nome nella lingua `$1` dal jsonb `name_i18n`.
pub(crate) const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";

/// I filtri dell'esportazione dei rapporti.
pub(crate) struct RelationshipFilter {
    pub type_id: Option<Uuid>,
    pub section_id: Option<Uuid>,
    /// Il periodo: i rapporti in corso almeno un giorno; senza, quelli in corso oggi.
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    /// Aggiunge gli incarichi dello staff classificati da volontario.
    pub volunteer_engagements: bool,
}

/// L'elenco dei rapporti con i dati della persona e i campi personalizzati dei rapporti che
/// l'account legge (senza account, quando lo prepara il worker: solo quelli comuni). È anche il
/// registro dei volontari: basta scegliere il tipo di rapporto.
pub(crate) async fn relationships_table(
    current: Option<&CurrentAccount>,
    locale: &str,
    f: &RelationshipFilter,
) -> Result<Table, AppError> {
    let all = custom_fields::defs_of(locale, ENTITY).await?;
    let fields: Vec<custom_fields::FieldDef> = match current {
        Some(current) => custom_fields::readable(current, all).await?,
        None => all
            .into_iter()
            .filter(|d| d.privacy_class == PrivacyClass::Common)
            .collect(),
    }
    .into_iter()
    .filter(|d| d.active && d.privacy_class != PrivacyClass::Special)
    .collect();
    let today = crate::tenancy::today().await?;
    // SQL: union dei rapporti con gli incarichi da volontario, nomi dal jsonb i18n
    let rows: Vec<RelationshipRow> = crate::sql::query_built(&format!(
        "select p.last_name, p.first_name, p.tax_code, p.birth_date,
                nullif(concat_ws(' ', p.street, p.postal_code, p.city, p.province), '') as residence,
                x.kind, x.section, x.valid_from, x.valid_to, x.note, x.custom
         from (select r.person_id,
                      (select {NAME} from relationship_type t where t.tenant_id = r.tenant_id and t.id = r.relationship_type_id) as kind,
                      (select {NAME} from section s where s.tenant_id = r.tenant_id and s.id = r.section_id) as section,
                      r.valid_from, r.valid_to, r.note, r.custom
               from person_relationship r
               where ($2::uuid is null or r.relationship_type_id = $2) and ($3::uuid is null or r.section_id = $3)
                 and r.valid_from <= $5 and (r.valid_to is null or r.valid_to >= $4)
               union all
               select g.person_id, 'Incarico da volontario', null, g.valid_from, g.valid_to, null, '{{}}'::jsonb
               from engagement g
               where $6 and g.classification = 'volunteer' and g.valid_from <= $5 and (g.valid_to is null or g.valid_to >= $4)) x
         join person p on p.tenant_id = app_tenant() and p.id = x.person_id
         where p.deleted_at is null
         order by p.last_name, p.first_name, x.valid_from"
    ))
    .bind(locale)
    .bind(f.type_id)
    .bind(f.section_id)
    .bind(f.from.unwrap_or(today))
    .bind(f.to.unwrap_or(today))
    .bind(f.volunteer_engagements).all()
    .await?;
    let labels = crate::actions::person_io::option_labels(locale).await?;
    let headers = [
        "Cognome",
        "Nome",
        "Codice fiscale",
        "Nascita",
        "Residenza",
        "Rapporto",
        "Sezione",
        "Dal",
        "Al",
        "Note",
    ]
    .map(String::from)
    .into_iter()
    .chain(fields.iter().map(|d| d.label.clone()))
    .collect();
    let rows = rows
        .into_iter()
        .map(|r| {
            let base = [
                Cell::Text(r.last_name),
                Cell::Text(r.first_name),
                r.tax_code.into(),
                r.birth_date.into(),
                r.residence.into(),
                r.kind.into(),
                r.section.into(),
                Cell::Date(r.valid_from),
                r.valid_to.into(),
                r.note.into(),
            ];
            let custom = fields.iter().map(|d| {
                crate::actions::person_io::custom_cell(
                    locale,
                    &labels,
                    d,
                    &r.custom[d.key.as_str()],
                )
            });
            base.into_iter().chain(custom).collect()
        })
        .collect();
    Ok(Table {
        name: format!("rapporti-{today}"),
        headers,
        rows,
        archival: false,
    })
}

#[derive(sqlx::FromRow)]
struct RelationshipRow {
    last_name: String,
    first_name: String,
    tax_code: Option<String>,
    birth_date: Option<NaiveDate>,
    residence: Option<String>,
    kind: Option<String>,
    section: Option<String>,
    valid_from: NaiveDate,
    valid_to: Option<NaiveDate>,
    note: Option<String>,
    custom: Value,
}
