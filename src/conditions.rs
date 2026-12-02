//! Grammatica unica delle condizioni (schema-dati §1.1): `all`/`any`/`not` e predicati
//! `{ field, op, value, params }` su un catalogo di campi per contesto. Lo stesso motore servirà
//! requisiti, regole di prezzo, controlli, filtri e segmenti; qui il contesto `person`.

use crate::sql::Fetch as _;
use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};
use laravel::db::{self, col, sqlx::AssertSqlSafe};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Number,
    Bool,
    Date,
    Text,
    /// Elenco di codici: si usa con `contains`, `exists`, `is_empty`.
    TextList,
}

/// Campo del catalogo: nome, tipo e parametro richiesto (es. `document_type`).
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct CatalogField {
    pub field: String,
    pub kind: Kind,
    pub param: Option<&'static str>,
    /// Nome dei campi che definisce l'ente (campi personalizzati, opzioni delle offerte).
    pub label: Option<String>,
}

/// Campi della persona disponibili oggi; i campi personalizzati normali si aggiungono come
/// `custom.<chiave>` (mai i dati particolari).
pub fn person_catalog(custom: &[(String, Kind)]) -> Vec<CatalogField> {
    let base = [
        ("person.age", Kind::Number, None),
        ("person.birth_year", Kind::Number, None),
        ("person.is_minor", Kind::Bool, None),
        ("person.birth_date", Kind::Date, None),
        ("person.city", Kind::Text, None),
        ("person.citizenship", Kind::Text, None),
        ("person.relationships", Kind::TextList, None),
        // socio in regola di almeno un'entità: lo stato del socio vale come socio
        ("person.is_member", Kind::Bool, None),
        // codici dei gruppi stabili di cui fa parte oggi
        ("person.standing_groups", Kind::TextList, None),
        // codici delle offerte e dei tipi di offerta a cui è iscritta (iscrizioni vive)
        ("person.enrolled_offers", Kind::TextList, None),
        ("person.enrolled_offer_types", Kind::TextList, None),
        (
            "person.has_valid_document",
            Kind::Bool,
            Some("document_type"),
        ),
    ];
    base.into_iter()
        .map(|(f, kind, param)| CatalogField {
            field: f.into(),
            kind,
            param,
            label: None,
        })
        .chain(custom.iter().map(|(key, kind)| CatalogField {
            field: format!("custom.{key}"),
            kind: *kind,
            param: None,
            label: None,
        }))
        .collect()
}

fn ops_for(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Number | Kind::Date => &[
            "eq", "ne", "lt", "lte", "gt", "gte", "between", "in", "not_in", "exists", "is_empty",
        ],
        Kind::Bool => &["eq", "ne", "exists", "is_empty"],
        Kind::Text => &["eq", "ne", "in", "not_in", "exists", "is_empty"],
        Kind::TextList => &["contains", "exists", "is_empty"],
    }
}

/// Un errore con il percorso nella condizione (`all.1.value`) e un codice stabile.
#[derive(Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
pub struct ConditionError {
    pub path: String,
    /// `shape`, `field_unknown`, `op_not_allowed`, `value_type`, `param_missing`, `param_unknown`.
    pub code: String,
}

fn err(path: &str, code: &str) -> ConditionError {
    ConditionError {
        path: path.into(),
        code: code.into(),
    }
}

fn scalar_ok(kind: Kind, v: &Value) -> bool {
    match kind {
        Kind::Number => v.is_number(),
        Kind::Bool => v.is_boolean(),
        Kind::Date => v
            .as_str()
            .is_some_and(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()),
        Kind::Text | Kind::TextList => v.is_string(),
    }
}

/// Controlla una condizione sul catalogo; `null` (sempre vera) è valida.
pub fn validate(cond: &Value, catalog: &[CatalogField]) -> Result<(), ConditionError> {
    check(cond, catalog, "")
}

fn check(cond: &Value, catalog: &[CatalogField], path: &str) -> Result<(), ConditionError> {
    let at = |k: &str| {
        if path.is_empty() {
            k.to_owned()
        } else {
            format!("{path}.{k}")
        }
    };
    let Value::Object(map) = cond else {
        return if cond.is_null() && path.is_empty() {
            Ok(())
        } else {
            Err(err(path, "shape"))
        };
    };
    if let Some(list) = map.get("all").or_else(|| map.get("any")) {
        let key = if map.contains_key("all") {
            "all"
        } else {
            "any"
        };
        let Value::Array(items) = list else {
            return Err(err(&at(key), "shape"));
        };
        if map.len() != 1 || items.is_empty() {
            return Err(err(&at(key), "shape"));
        }
        for (i, item) in items.iter().enumerate() {
            check(item, catalog, &at(&format!("{key}.{i}")))?;
        }
        return Ok(());
    }
    if let Some(inner) = map.get("not") {
        if map.len() != 1 {
            return Err(err(&at("not"), "shape"));
        }
        return check(inner, catalog, &at("not"));
    }
    let field = map
        .get("field")
        .and_then(Value::as_str)
        .ok_or_else(|| err(&at("field"), "shape"))?;
    let def = catalog
        .iter()
        .find(|f| f.field == field)
        .ok_or_else(|| err(&at("field"), "field_unknown"))?;
    let op = map
        .get("op")
        .and_then(Value::as_str)
        .ok_or_else(|| err(&at("op"), "shape"))?;
    if !ops_for(def.kind).contains(&op) {
        return Err(err(&at("op"), "op_not_allowed"));
    }
    if let Some(param) = def.param
        && !map
            .get("params")
            .and_then(|p| p.get(param))
            .is_some_and(Value::is_string)
    {
        return Err(err(&at("params"), "param_missing"));
    }
    let value = map.get("value").unwrap_or(&Value::Null);
    let ok = match op {
        "exists" | "is_empty" => true,
        "between" => value
            .as_array()
            .is_some_and(|a| a.len() == 2 && a.iter().all(|v| scalar_ok(def.kind, v))),
        "in" | "not_in" => value
            .as_array()
            .is_some_and(|a| !a.is_empty() && a.iter().all(|v| scalar_ok(def.kind, v))),
        _ => scalar_ok(def.kind, value),
    };
    if ok {
        Ok(())
    } else {
        Err(err(&at("value"), "value_type"))
    }
}

/// Sostituisce ogni valore `{ "param": "<nome>" }` con il parametro omonimo (es. quelli di un
/// controllo di coerenza): la condizione resta la stessa, i numeri si cambiano a parte.
pub fn bind_params(cond: &Value, params: &Value) -> Result<Value, ConditionError> {
    bind(cond, params, "")
}

fn bind(v: &Value, params: &Value, path: &str) -> Result<Value, ConditionError> {
    let at = |k: &str| {
        if path.is_empty() {
            k.to_owned()
        } else {
            format!("{path}.{k}")
        }
    };
    match v {
        Value::Object(map) if map.len() == 1 && map.get("param").is_some_and(Value::is_string) => {
            let name = map["param"].as_str().unwrap_or_default();
            params
                .get(name)
                .cloned()
                .ok_or_else(|| err(path, "param_unknown"))
        }
        Value::Object(map) => map
            .iter()
            .map(|(k, v)| Ok((k.clone(), bind(v, params, &at(k))?)))
            .collect::<Result<serde_json::Map<_, _>, _>>()
            .map(Value::Object),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(i, v)| bind(v, params, &at(&i.to_string())))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        other => Ok(other.clone()),
    }
}

/// Fatti di un caso concreto: valore di ogni campo (con il parametro, `campo:param`).
pub type Facts = HashMap<String, Value>;

fn fact_key(map: &serde_json::Map<String, Value>, field: &str) -> String {
    match map
        .get("params")
        .and_then(Value::as_object)
        .and_then(|p| p.values().next())
        .and_then(Value::as_str)
    {
        Some(param) => format!("{field}:{param}"),
        None => field.to_owned(),
    }
}

fn cmp(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64()?.partial_cmp(&y.as_f64()?),
        // date ISO: l'ordine delle stringhe è quello delle date
        (Value::String(x), Value::String(y)) => Some(x.cmp(y)),
        _ => None,
    }
}

/// Valuta una condizione già validata sui fatti di un caso. Un campo senza valore rende falso
/// ogni confronto (vale solo `is_empty`).
pub fn evaluate(cond: &Value, facts: &Facts) -> bool {
    use std::cmp::Ordering::*;
    let Value::Object(map) = cond else {
        return true;
    };
    if let Some(Value::Array(items)) = map.get("all") {
        return items.iter().all(|c| evaluate(c, facts));
    }
    if let Some(Value::Array(items)) = map.get("any") {
        return items.iter().any(|c| evaluate(c, facts));
    }
    if let Some(inner) = map.get("not") {
        return !evaluate(inner, facts);
    }
    let field = map.get("field").and_then(Value::as_str).unwrap_or_default();
    let actual = facts.get(&fact_key(map, field)).unwrap_or(&Value::Null);
    let value = map.get("value").unwrap_or(&Value::Null);
    let empty = actual.is_null()
        || actual.as_array().is_some_and(Vec::is_empty)
        || actual.as_str() == Some("");
    match map.get("op").and_then(Value::as_str).unwrap_or_default() {
        "exists" => !empty,
        "is_empty" => empty,
        _ if actual.is_null() => false,
        "eq" => actual == value,
        "ne" => actual != value,
        "lt" => cmp(actual, value) == Some(Less),
        "lte" => matches!(cmp(actual, value), Some(Less | Equal)),
        "gt" => cmp(actual, value) == Some(Greater),
        "gte" => matches!(cmp(actual, value), Some(Greater | Equal)),
        // una condizione importata può essere malformata: senza i due estremi non vale
        "between" => match value.as_array().map(Vec::as_slice) {
            Some([low, high]) => {
                matches!(cmp(actual, low), Some(Greater | Equal))
                    && matches!(cmp(actual, high), Some(Less | Equal))
            }
            _ => false,
        },
        "in" => value.as_array().is_some_and(|l| l.contains(actual)),
        "not_in" => value.as_array().is_some_and(|l| !l.contains(actual)),
        "contains" => actual.as_array().is_some_and(|l| l.contains(value)),
        _ => false,
    }
}

/// Età compiuta in un giorno.
pub fn age_on(birth: NaiveDate, day: NaiveDate) -> i64 {
    let years = i64::from(day.year() - birth.year());
    if (day.month(), day.day()) < (birth.month(), birth.day()) {
        years - 1
    } else {
        years
    }
}

/// JSON Schema della grammatica per un catalogo: lo usano l'editor e i validatori esterni.
pub fn json_schema(catalog: &[CatalogField]) -> Value {
    let fields: Vec<&str> = catalog.iter().map(|f| f.field.as_str()).collect();
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "condition.schema.json",
        "$ref": "#/$defs/condition",
        "$defs": {
            "condition": {
                "oneOf": [
                    { "type": "null" },
                    { "type": "object", "required": ["all"], "additionalProperties": false,
                      "properties": { "all": { "type": "array", "minItems": 1, "items": { "$ref": "#/$defs/condition" } } } },
                    { "type": "object", "required": ["any"], "additionalProperties": false,
                      "properties": { "any": { "type": "array", "minItems": 1, "items": { "$ref": "#/$defs/condition" } } } },
                    { "type": "object", "required": ["not"], "additionalProperties": false,
                      "properties": { "not": { "$ref": "#/$defs/condition" } } },
                    { "$ref": "#/$defs/predicate" }
                ]
            },
            "predicate": {
                "type": "object", "required": ["field", "op"], "additionalProperties": false,
                "properties": {
                    "field": { "enum": fields },
                    "op": { "enum": ["eq", "ne", "lt", "lte", "gt", "gte", "between", "in", "not_in", "contains", "exists", "is_empty"] },
                    "value": {},
                    "params": { "type": "object", "additionalProperties": { "type": "string" } }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Vec<CatalogField> {
        person_catalog(&[("isee_band".into(), Kind::Text)])
    }

    #[test]
    fn parametri_sostituiti() {
        let cond = json!({"all": [{"field": "person.age", "op": "lt", "value": {"param": "eta"}}]});
        let bound = bind_params(&cond, &json!({"eta": 18})).unwrap();
        assert_eq!(bound["all"][0]["value"], 18);
        let missing = bind_params(&cond, &json!({})).unwrap_err();
        assert_eq!(
            (missing.path.as_str(), missing.code.as_str()),
            ("all.0.value", "param_unknown")
        );
    }

    #[test]
    fn validazione() {
        let c = catalog();
        assert_eq!(validate(&Value::Null, &c), Ok(()));
        assert_eq!(
            validate(
                &json!({"all": [{"field": "person.age", "op": "gte", "value": 18}]}),
                &c
            ),
            Ok(())
        );
        assert_eq!(
            validate(
                &json!({"field": "person.eta", "op": "gte", "value": 18}),
                &c
            )
            .unwrap_err()
            .code,
            "field_unknown"
        );
        assert_eq!(
            validate(
                &json!({"field": "person.is_minor", "op": "gt", "value": true}),
                &c
            )
            .unwrap_err()
            .code,
            "op_not_allowed"
        );
        assert_eq!(
            validate(
                &json!({"field": "person.age", "op": "gte", "value": "18"}),
                &c
            )
            .unwrap_err()
            .code,
            "value_type"
        );
        assert_eq!(
            validate(
                &json!({"field": "person.has_valid_document", "op": "eq", "value": true}),
                &c
            )
            .unwrap_err()
            .code,
            "param_missing"
        );
        let e = validate(&json!({"any": [{"field": "person.age", "op": "gte", "value": 1}, {"field": "x", "op": "eq", "value": 1}]}), &c).unwrap_err();
        assert_eq!(
            (e.path.as_str(), e.code.as_str()),
            ("any.1.field", "field_unknown")
        );
        assert_eq!(validate(&json!({"all": []}), &c).unwrap_err().code, "shape");
        assert_eq!(
            validate(
                &json!({"field": "custom.isee_band", "op": "in", "value": ["a", "b"]}),
                &c
            ),
            Ok(())
        );
    }

    #[test]
    fn valutazione() {
        let facts: Facts = [
            ("person.age".to_owned(), json!(15)),
            ("person.is_minor".to_owned(), json!(true)),
            ("person.birth_date".to_owned(), json!("2011-03-10")),
            ("person.relationships".to_owned(), json!(["animatore"])),
            (
                "person.has_valid_document:certificato-medico".to_owned(),
                json!(true),
            ),
        ]
        .into();
        let yes = |c: Value| assert!(evaluate(&c, &facts), "{c}");
        let no = |c: Value| assert!(!evaluate(&c, &facts), "{c}");
        yes(json!({"field": "person.age", "op": "between", "value": [14, 17]}));
        no(json!({"field": "person.age", "op": "between", "value": [14]}));
        no(json!({"field": "person.age", "op": "gte", "value": 18}));
        yes(json!({"not": {"field": "person.age", "op": "gte", "value": 18}}));
        yes(json!({"field": "person.birth_date", "op": "lt", "value": "2012-01-01"}));
        yes(json!({"field": "person.relationships", "op": "contains", "value": "animatore"}));
        yes(
            json!({"field": "person.has_valid_document", "op": "eq", "value": true, "params": {"document_type": "certificato-medico"}}),
        );
        no(
            json!({"field": "person.has_valid_document", "op": "eq", "value": true, "params": {"document_type": "casellario"}}),
        );
        yes(
            json!({"any": [{"field": "person.age", "op": "gte", "value": 18}, {"field": "person.is_minor", "op": "eq", "value": true}]}),
        );
        yes(json!({"field": "custom.isee_band", "op": "is_empty"}));
        no(json!({"field": "custom.isee_band", "op": "ne", "value": "a"}));
        assert!(
            evaluate(&Value::Null, &facts),
            "senza condizioni è sempre vera"
        );
    }

    #[test]
    fn eta() {
        let d = |y, m, g| NaiveDate::from_ymd_opt(y, m, g).unwrap();
        assert_eq!(age_on(d(2011, 3, 10), d(2026, 3, 9)), 14);
        assert_eq!(age_on(d(2011, 3, 10), d(2026, 3, 10)), 15);
    }
}

// ───────────────────────── API: catalogo e prova su una persona ─────────────────────────

use axum::Json;
use uuid::Uuid;

use crate::actions::custom_fields::{FieldType, PrivacyClass, defs};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::PERSON_READ;

/// Catalogo della persona con i campi personalizzati normali dell'ente.
pub(crate) async fn catalog(locale: &str) -> Result<Vec<CatalogField>, AppError> {
    let defs: Vec<_> = defs(locale)
        .await?
        .into_iter()
        .filter(|f| f.active && f.privacy_class == PrivacyClass::Common)
        .collect();
    let custom: Vec<(String, Kind)> = defs
        .iter()
        .map(|f| {
            let kind = match f.field_type {
                FieldType::Number => Kind::Number,
                FieldType::Date => Kind::Date,
                FieldType::Boolean => Kind::Bool,
                FieldType::MultiChoice => Kind::TextList,
                FieldType::Text | FieldType::LongText | FieldType::Choice => Kind::Text,
            };
            (f.key.clone(), kind)
        })
        .collect();
    let mut fields = person_catalog(&custom);
    for field in &mut fields {
        if let Some(key) = field.field.strip_prefix("custom.") {
            field.label = defs.iter().find(|d| d.key == key).map(|d| d.label.clone());
        }
    }
    Ok(fields)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Catalog {
    pub fields: Vec<CatalogField>,
    /// JSON Schema della grammatica con i campi di questo ente.
    #[schema(value_type = Object)]
    pub schema: Value,
}

/// Campi che le condizioni sulla persona possono usare, con il JSON Schema. Permesso `person.read`.
#[utoipa::path(get, path = "/conditions/person", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Catalog)))]
pub async fn person_catalog_api(current: CurrentAccount) -> Result<Json<Catalog>, AppError> {
    current.require(PERSON_READ).await?;
    let fields = catalog(&current.tenant.default_locale).await?;
    let schema = json_schema(&fields);
    Ok(Json(Catalog { fields, schema }))
}

/// Fatti di una persona per le condizioni, a un giorno (di solito oggi o l'inizio dell'offerta).
pub async fn person_facts(person: Uuid, day: NaiveDate) -> Result<Facts, AppError> {
    let p = crate::models::Person::query()
        .filter(crate::models::Person::id.eq(person))
        .filter(crate::models::Person::deleted_at.is_null())
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (birth, city, citizenship, custom) = (
        p.birth_date.map(crate::support::time::to_naive),
        p.city,
        p.citizenship,
        p.custom,
    );
    let on = crate::support::time::from_naive(day);
    let mut facts = Facts::new();
    if let Some(birth) = birth {
        let age = age_on(birth, day);
        facts.insert("person.age".into(), json!(age));
        facts.insert("person.birth_year".into(), json!(birth.year()));
        facts.insert("person.is_minor".into(), json!(age < 18));
        facts.insert("person.birth_date".into(), json!(birth.to_string()));
    }
    facts.insert("person.city".into(), json!(city));
    facts.insert("person.citizenship".into(), json!(citizenship));
    let relationships: Vec<String> = db::table("person_relationship as r")
        .join(
            "relationship_type as t",
            col("t.tenant_id").eq(col("r.tenant_id"))
                & col("t.id").eq(col("r.relationship_type_id")),
        )
        .select(["t.code"])
        .distinct()
        .filter(col("r.person_id").eq(person) & col("r.valid_from").le(on))
        .filter(col("r.valid_to").is_null() | col("r.valid_to").ge(on))
        .get()
        .await?;
    facts.insert("person.relationships".into(), json!(relationships));
    let is_member = db::table("membership as m")
        .join(
            "membership_status_rule as r",
            col("r.tenant_id").eq(col("m.tenant_id"))
                & col("r.legal_entity_id").eq(col("m.legal_entity_id"))
                & col("r.code").eq(col("m.status_code"))
                & (col("r.membership_type_id").is_null()
                    | col("r.membership_type_id").eq(col("m.membership_type_id"))),
        )
        .filter(col("m.person_id").eq(person) & col("m.ended_on").is_null())
        .filter(col("r.counts_as_member").eq(true))
        .exists()
        .await?;
    facts.insert("person.is_member".into(), json!(is_member));
    let groups: Vec<String> = db::table("standing_group_membership as m")
        .join(
            "standing_group as g",
            col("g.tenant_id").eq(col("m.tenant_id")) & col("g.id").eq(col("m.standing_group_id")),
        )
        .select(["g.code"])
        .filter(col("m.person_id").eq(person) & col("m.valid_from").le(on))
        .filter(col("m.valid_to").is_null() | col("m.valid_to").ge(on))
        .get()
        .await?;
    facts.insert("person.standing_groups".into(), json!(groups));
    let enrolled: Vec<(String, String)> = db::table("enrollment as e")
        .join(
            "offer as o",
            col("o.tenant_id").eq(col("e.tenant_id")) & col("o.id").eq(col("e.offer_id")),
        )
        .join(
            "offer_type as t",
            col("t.tenant_id").eq(col("o.tenant_id")) & col("t.id").eq(col("o.offer_type_id")),
        )
        .select(["o.code", "t.code"])
        .distinct()
        .filter(col("e.person_id").eq(person))
        // `ALIVE` è un elenco fisso del codice
        .filter(db::raw!(AssertSqlSafe(format!(
            "e.status in {}",
            crate::offers::ALIVE
        ))))
        .get()
        .await?;
    let (offers, types): (Vec<String>, Vec<String>) = enrolled.into_iter().unzip();
    facts.insert("person.enrolled_offers".into(), json!(offers));
    let mut types = types;
    types.sort();
    types.dedup();
    facts.insert("person.enrolled_offer_types".into(), json!(types));
    // documento valido = l'ultimo del tipo non è scaduto quel giorno (e, se serve, è verificato)
    // SQL: `bool_or` per tipo di documento sul left join
    let documents: Vec<(String, bool)> = crate::sql::query(
        "select t.code, coalesce(bool_or(d.id is not null and (d.expires_on is null or d.expires_on >= $2)
                                         and (not t.needs_verification or d.status = 'verified')), false)
         from document_type t
         left join person_document d on d.tenant_id = t.tenant_id and d.document_type_id = t.id and d.person_id = $1
         group by t.code",
    )
    .bind(person)
    .bind(day).all()
    .await?;
    for (code, valid) in documents {
        facts.insert(format!("person.has_valid_document:{code}"), json!(valid));
    }
    if let Value::Object(map) = custom {
        for (k, v) in map {
            facts.insert(format!("custom.{k}"), v);
        }
    }
    Ok(facts)
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
pub struct ConditionCheck {
    #[schema(value_type = Object)]
    pub condition: Value,
    /// Facoltativa: se c'è, la condizione si prova su questa persona (oggi).
    pub person_id: Option<Uuid>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ConditionResult {
    /// Primo errore della condizione; assente = valida.
    pub error: Option<ConditionError>,
    /// Esito sulla persona indicata.
    pub result: Option<bool>,
    /// Valori usati per l'esito, per capire perché.
    #[schema(value_type = Object)]
    pub facts: Value,
}

/// Valida una condizione sulla persona e, se c'è una persona, ne mostra l'esito: l'anteprima
/// che l'editor delle regole mostra prima di salvare. Permesso `person.read`.
#[utoipa::path(post, path = "/conditions/person/check", tag = "structure", request_body = ConditionCheck,
    security(("session" = [])),
    responses((status = 200, body = ConditionResult), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn check_person(
    current: CurrentAccount,
    Json(req): Json<ConditionCheck>,
) -> Result<Json<ConditionResult>, AppError> {
    current.require(PERSON_READ).await?;
    let fields = catalog(&current.tenant.default_locale).await?;
    let error = validate(&req.condition, &fields).err();
    let (result, facts) = match (req.person_id, &error) {
        (Some(person), None) => {
            let today = crate::tenancy::today().await?;
            let facts = person_facts(person, today).await?;
            (Some(evaluate(&req.condition, &facts)), json!(facts))
        }
        _ => (None, json!({})),
    };
    Ok(Json(ConditionResult {
        error,
        result,
        facts,
    }))
}
