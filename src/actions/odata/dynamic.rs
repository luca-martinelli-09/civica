//! I campi che decide l'ente: quelli personalizzati di persone, rapporti e soci (`custom/<chiave>`) e le
//! risposte ai moduli di prenotazione (`answers/<chiave>`). Si leggono dal database solo quando una
//! richiesta li nomina, con le regole di riservatezza di `custom_fields`; mai i dati particolari.

use uuid::Uuid;

use super::catalog::{Dynamic, Kind, LANG};
use super::compile::Codes;
use crate::actions::custom_fields::{self, FieldDef, FieldType, PrivacyClass};
use crate::error::AppError;
use crate::forms::ParticipationForm;
use crate::sql::{Fetch as _, Jsonb};

#[derive(Debug)]
pub struct DynamicField {
    pub of: Dynamic,
    /// `custom/<chiave>` o `answers/<chiave>`.
    pub name: String,
    pub label: String,
    pub kind: Kind,
    pub sql: String,
    pub values: Codes,
}

/// La chiave finisce nell'SQL: la forma la garantiscono già il vincolo della tabella e il controllo
/// del modulo, qui si ricontrolla.
fn safe(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_lowercase())
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Il valore `key` del jsonb `column`, letto come il tipo chiede (un valore d'altra forma è vuoto).
fn value(column: &str, key: &str, kind: Kind) -> String {
    let (json, text) = (
        format!("({{t}}.{column} -> '{key}')"),
        format!("({{t}}.{column} ->> '{key}')"),
    );
    match kind {
        Kind::Date => format!(
            "(case when {text} ~ '^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]$' then {text}::date end)"
        ),
        Kind::Bool => {
            format!("(case when jsonb_typeof{json} = 'boolean' then {text}::boolean end)")
        }
        Kind::Number | Kind::Money => {
            format!("(case when jsonb_typeof{json} = 'number' then {text}::numeric end)")
        }
        Kind::Text => text,
    }
}

/// Tutti i campi dell'ente che l'account può leggere.
pub async fn load(account: Uuid) -> Result<Vec<DynamicField>, AppError> {
    let locale: String = crate::sql::query_built(&format!("select {LANG}"))
        .scalar_one()
        .await?;
    // SQL: le voci di ogni elenco di scelte, nell'ordine dell'elenco, col nome tradotto
    let items: Vec<(Uuid, String, String)> = crate::sql::query(
        "select option_list_id, code, coalesce(label_i18n ->> $1, label_i18n ->> 'it', code)
         from option_item order by option_list_id, sort, code",
    )
    .bind(&locale)
    .all()
    .await?;
    let mut out = vec![];
    for (of, entity) in [
        (Dynamic::Person, "person"),
        (Dynamic::Relationship, "relationship"),
        (Dynamic::Membership, "membership"),
    ] {
        let all = custom_fields::defs_of(&locale, entity).await?;
        for f in custom_fields::readable(account, all).await? {
            // i campi spenti restano nell'elenco delle persone, non in quello dei rapporti
            let shown = f.active || of == Dynamic::Person;
            if shown && f.privacy_class != PrivacyClass::Special && safe(&f.key) {
                out.push(custom(of, f, &items));
            }
        }
    }
    let forms: Vec<Jsonb<ParticipationForm>> =
        crate::sql::query("select booking_form from space order by code")
            .scalar_all()
            .await?;
    for field in forms.iter().flat_map(|f| &f.0.fields) {
        let of = if field.scope == "attendee" {
            Dynamic::Attendee
        } else {
            Dynamic::Booking
        };
        let kind = match field.kind.as_str() {
            "date" => Kind::Date,
            "boolean" => Kind::Bool,
            _ => Kind::Text,
        };
        let name = format!("answers/{}", field.key);
        match out.iter_mut().find(|d| d.of == of && d.name == name) {
            // la stessa chiave in più spazi: se i tipi non concordano resta un testo
            Some(d) if d.kind != kind => {
                d.kind = Kind::Text;
                d.sql = value("answers", &field.key, Kind::Text);
            }
            Some(_) => {}
            None if safe(&field.key) => out.push(DynamicField {
                of,
                name,
                label: field.label.clone(),
                kind,
                sql: value("answers", &field.key, kind),
                values: vec![],
            }),
            None => {}
        }
    }
    Ok(out)
}

fn custom(of: Dynamic, f: FieldDef, items: &[(Uuid, String, String)]) -> DynamicField {
    let kind = match f.field_type {
        FieldType::Date => Kind::Date,
        FieldType::Boolean => Kind::Bool,
        FieldType::Number => Kind::Number,
        _ => Kind::Text,
    };
    let sql = match (f.field_type, f.option_list_id) {
        (FieldType::MultiChoice, Some(list)) => format!(
            "(select string_agg(coalesce((select coalesce(i.label_i18n ->> {LANG}, i.label_i18n ->> 'it') from option_item i
                where i.option_list_id = '{list}' and i.code = x.v), x.v), ', ' order by x.n)
              from jsonb_array_elements_text(case when jsonb_typeof({{t}}.custom -> '{key}') = 'array' then {{t}}.custom -> '{key}' else '[]' end) with ordinality x(v, n))",
            key = f.key
        ),
        _ => value("custom", &f.key, kind),
    };
    let values = match f.field_type {
        FieldType::Choice => items
            .iter()
            .filter(|i| Some(i.0) == f.option_list_id)
            .map(|(_, code, label)| (code.clone(), label.clone()))
            .collect(),
        _ => vec![],
    };
    DynamicField {
        of,
        name: format!("custom/{}", f.key),
        label: f.label,
        kind,
        sql,
        values,
    }
}
