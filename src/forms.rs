//! Moduli di partecipazione di eventi e spazi prenotabili: l'ente sceglie per ogni evento o spazio
//! i campi in più (taglia, allergie, nome della squadra…), da compilare una volta per ordine o per
//! ogni partecipante, e se chiedere nome e cognome di ognuno. Le risposte restano sul biglietto o
//! sulla prenotazione, controllate e ripulite.

use std::collections::HashSet;

use chrono::NaiveDate;
use serde::Serialize;
use serde_json::{Map, Value, json};

const TYPES: [&str; 8] = [
    "text",
    "long_text",
    "number",
    "date",
    "boolean",
    "choice",
    "email",
    "phone",
];

/// Risposte per chiave del campo.
pub type Answers = Map<String, Value>;

#[laravel::input]
#[derive(Serialize, Clone, Default, utoipa::ToSchema)]
#[serde(default)]
pub struct ParticipationForm {
    /// Nome e cognome di ogni partecipante.
    pub attendees: bool,
    pub fields: Vec<FormField>,
}

#[laravel::input]
#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct FormField {
    pub key: String,
    pub label: String,
    /// `text`, `long_text`, `number`, `date`, `boolean`, `choice`, `email`, `phone`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Obbligatorio; un `boolean` obbligatorio va spuntato (es. il regolamento).
    #[serde(default)]
    pub required: bool,
    /// Le scelte di `choice`.
    #[serde(default)]
    pub options: Vec<String>,
    /// `order` (una volta) o `attendee` (per ogni partecipante: vuole `attendees`).
    #[serde(default = "order")]
    pub scope: String,
}

/// Nome sicuro per un file: minuscole, cifre e trattini.
pub fn file_slug(name: &str) -> String {
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    slug.split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn order() -> String {
    "order".into()
}

#[laravel::input]
#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct Attendee {
    pub first_name: String,
    pub last_name: String,
    /// Le risposte ai campi per partecipante.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub answers: Answers,
}

impl Attendee {
    pub fn name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }
}

impl ParticipationForm {
    /// Intestazioni e celle delle risposte per le esportazioni, nell'ordine dei campi.
    pub fn headers(&self, scope: &str) -> Vec<String> {
        self.fields
            .iter()
            .filter(|f| f.scope == scope)
            .map(|f| f.label.clone())
            .collect()
    }

    pub fn cells(&self, scope: &str, answers: &Value) -> Vec<crate::tabular::Cell> {
        use crate::tabular::Cell;
        self.fields
            .iter()
            .filter(|f| f.scope == scope)
            .map(|f| match answers.get(&f.key) {
                None | Some(Value::Null) => Cell::Empty,
                Some(Value::Bool(b)) => Cell::Text(if *b { "sì" } else { "no" }.into()),
                Some(Value::String(s)) if f.kind == "date" => {
                    NaiveDate::parse_from_str(s, "%Y-%m-%d")
                        .map_or(Cell::Text(s.clone()), Cell::Date)
                }
                Some(Value::String(s)) => Cell::Text(s.clone()),
                Some(v) => Cell::Text(v.to_string()),
            })
            .collect()
    }

    /// Il modulo è ben fatto: chiavi uniche, tipi noti, scelte per `choice`.
    pub fn check(&self) -> Result<(), String> {
        if self.fields.len() > 30 {
            return Err("al massimo 30 campi".into());
        }
        let mut keys = HashSet::new();
        for f in &self.fields {
            let key_ok = f.key.starts_with(|c: char| c.is_ascii_lowercase())
                && f.key
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if !key_ok || !keys.insert(f.key.as_str()) {
                return Err(format!("chiave del campo «{}»", f.key));
            }
            if f.label.trim().is_empty() || !TYPES.contains(&f.kind.as_str()) {
                return Err(format!("etichetta e tipo del campo «{}»", f.key));
            }
            let options: HashSet<&str> = f.options.iter().map(|o| o.trim()).collect();
            if f.kind == "choice"
                && (options.is_empty() || options.len() != f.options.len() || options.contains(""))
            {
                return Err(format!("scelte del campo «{}»", f.label));
            }
            match f.scope.as_str() {
                "order" => {}
                "attendee" if self.attendees => {}
                _ => {
                    return Err(format!(
                        "il campo «{}» per partecipante vuole nome e cognome di ognuno",
                        f.label
                    ));
                }
            }
        }
        Ok(())
    }

    /// Risposte dell'ordine e partecipanti controllati e ripuliti. Se il modulo chiede i
    /// partecipanti ne servono esattamente `count`, altrimenti quelli passati si ignorano.
    pub fn fill(
        &self,
        answers: &Answers,
        attendees: &[Attendee],
        count: usize,
    ) -> Result<(Answers, Vec<Attendee>), String> {
        let order = self.answers("order", answers)?;
        if !self.attendees {
            return Ok((order, vec![]));
        }
        if attendees.len() != count {
            return Err(format!("servono i dati di {count} partecipanti"));
        }
        let people = attendees
            .iter()
            .map(|a| {
                let (first, last) = (a.first_name.trim(), a.last_name.trim());
                if first.is_empty() || last.is_empty() {
                    return Err("nome e cognome di ogni partecipante".to_owned());
                }
                if first.chars().count() > 200 || last.chars().count() > 200 {
                    return Err("nome di un partecipante troppo lungo".to_owned());
                }
                Ok(Attendee {
                    first_name: first.into(),
                    last_name: last.into(),
                    answers: self.answers("attendee", &a.answers)?,
                })
            })
            .collect::<Result<_, _>>()?;
        Ok((order, people))
    }

    fn answers(&self, scope: &str, given: &Answers) -> Result<Answers, String> {
        let mut out = Map::new();
        for f in self.fields.iter().filter(|f| f.scope == scope) {
            match answer(f, given.get(&f.key))? {
                Some(v) => {
                    out.insert(f.key.clone(), v);
                }
                None if f.required => return Err(format!("«{}» è obbligatorio", f.label)),
                None => {}
            }
        }
        Ok(out)
    }
}

/// Il valore ripulito; `None` se manca o è vuoto.
fn answer(f: &FormField, v: Option<&Value>) -> Result<Option<Value>, String> {
    let wrong = || Err(format!("valore di «{}»", f.label));
    let text = match v {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => return Ok(None),
        Some(Value::String(s)) => Some(s.trim()),
        Some(_) => None,
    };
    match (f.kind.as_str(), v, text) {
        ("boolean", Some(Value::Bool(b)), _) => Ok(b.then_some(json!(true))),
        ("number", Some(Value::Number(n)), _) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => Ok(Some(json!(i))),
            (_, Some(x)) if x.is_finite() => Ok(Some(json!(x))),
            _ => wrong(),
        },
        ("number", _, Some(t)) => match t.replace(',', ".").parse::<f64>() {
            Ok(n) if n.is_finite() => Ok(Some(json!(n))),
            _ => wrong(),
        },
        ("text" | "long_text", _, Some(t)) if t.chars().count() <= 2000 => Ok(Some(json!(t))),
        ("date", _, Some(t)) if NaiveDate::parse_from_str(t, "%Y-%m-%d").is_ok() => {
            Ok(Some(json!(t)))
        }
        ("choice", _, Some(t)) if f.options.iter().any(|o| o.trim() == t) => Ok(Some(json!(t))),
        ("email", _, Some(t)) if crate::actions::persons::valid_email(t) => {
            Ok(Some(json!(t.to_lowercase())))
        }
        ("phone", _, Some(t)) => crate::actions::persons::normalize_phone(t)
            .map(|p| Some(json!(p)))
            .ok_or_else(|| format!("valore di «{}»", f.label)),
        _ => wrong(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> ParticipationForm {
        serde_json::from_value(json!({"attendees": true, "fields": [
            {"key": "squadra", "label": "Squadra", "type": "text", "required": true},
            {"key": "taglia", "label": "Taglia", "type": "choice", "options": ["S", "M"], "scope": "attendee"},
            {"key": "nato", "label": "Nato il", "type": "date", "scope": "attendee", "required": true},
            {"key": "regole", "label": "Regolamento", "type": "boolean", "required": true},
        ]}))
        .unwrap()
    }

    fn who(first: &str, answers: Value) -> Attendee {
        Attendee {
            first_name: format!(" {first} "),
            last_name: "Rossi".into(),
            answers: answers.as_object().unwrap().clone(),
        }
    }

    #[test]
    fn modulo_ben_fatto() {
        assert!(form().check().is_ok());
        let mut f = form();
        f.attendees = false;
        assert!(
            f.check().is_err(),
            "campo per partecipante senza partecipanti"
        );
        let mut f = form();
        f.fields[1].options = vec![];
        assert!(f.check().is_err(), "scelta senza opzioni");
        let mut f = form();
        f.fields[1].key = "squadra".into();
        assert!(f.check().is_err(), "chiave ripetuta");
    }

    #[test]
    fn risposte_controllate() {
        let f = form();
        let order = json!({"squadra": " Leoni ", "regole": true, "altro": 1});
        let order = order.as_object().unwrap();
        let people = [
            who("Anna", json!({"taglia": "M", "nato": "2010-05-01"})),
            who("Bea", json!({"nato": "2011-01-02", "taglia": ""})),
        ];
        let (o, a) = f.fill(order, &people, 2).unwrap();
        assert_eq!(json!(o), json!({"squadra": "Leoni", "regole": true}));
        assert_eq!(a[0].first_name, "Anna");
        assert_eq!(json!(a[1].answers), json!({"nato": "2011-01-02"}));
        // numero di partecipanti, obbligatori, scelte e date
        assert!(f.fill(order, &people, 3).is_err());
        assert!(
            f.fill(
                &json!({"squadra": "x"}).as_object().unwrap().clone(),
                &people,
                2
            )
            .is_err()
        );
        let bad = [who("Anna", json!({"taglia": "XL", "nato": "2010-05-01"}))];
        assert!(f.fill(order, &bad, 1).is_err());
        let bad = [who("Anna", json!({"nato": "01/05/2010"}))];
        assert!(f.fill(order, &bad, 1).is_err());
        // senza partecipanti quelli passati non contano
        let none = ParticipationForm::default();
        assert!(none.fill(&Map::new(), &people, 7).unwrap().1.is_empty());
    }
}
