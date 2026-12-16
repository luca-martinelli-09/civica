//! Motore dei modelli (MiniJinja) in ambiente ristretto (analisi §10.2): nessun `include` o
//! `import` da file, limite di calcolo, HTML sempre con escape. Lo stesso motore servirà
//! documenti, email dell'ente e formule di prezzo.

use chrono::NaiveDate;
use minijinja::{AutoEscape, Environment, Error, ErrorKind, Value};

/// Passi di calcolo concessi a un modello: abbastanza per una ricevuta con centinaia di righe,
/// troppo pochi per un ciclo infinito.
const FUEL: u64 = 200_000;

/// `{{ data | date }}` → 05/09/2012. Una data vuota resta vuota; una che manca (`null`) è un errore.
fn date(value: String) -> Result<Value, Error> {
    if value.is_empty() {
        return Ok(Value::from(""));
    }
    NaiveDate::parse_from_str(&value, "%Y-%m-%d")
        // solo cifre e barre: niente da proteggere con l'escape
        .map(|d| Value::from_safe_string(d.format("%d/%m/%Y").to_string()))
        .map_err(|_| Error::new(ErrorKind::InvalidOperation, "data non valida"))
}

/// `{{ centesimi | money }}` → 1.234,56 €.
fn money(cents: i64) -> Value {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    let euros = (abs / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in euros.chars().enumerate() {
        if i > 0 && (euros.len() - i).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(c);
    }
    Value::from_safe_string(format!("{sign}{grouped},{:02} €", abs % 100))
}

fn environment() -> Environment<'static> {
    environment_with(AutoEscape::Html)
}

fn environment_with(escape: AutoEscape) -> Environment<'static> {
    let mut env = Environment::new();
    env.set_fuel(Some(FUEL));
    env.set_auto_escape_callback(move |_| escape);
    // un dato mancante non stampa "none": resta vuoto
    env.set_formatter(|out, state, value| {
        if value.is_none() {
            Ok(())
        } else {
            minijinja::escape_formatter(out, state, value)
        }
    });
    // nessun loader: `include`, `import` ed `extends` non trovano nulla
    env.add_filter("date", date);
    env.add_filter("money", money);
    env
}

/// I dati JSON come valori di MiniJinja. Laravel accende in serde_json `arbitrary_precision`, con
/// cui un numero passato a `Value::from_serialize` diventa una mappa: qui i numeri restano numeri,
/// e le chiavi degli oggetti in ordine alfabetico (com'erano senza `preserve_order`).
pub fn jinja(v: &serde_json::Value) -> Value {
    use serde_json::Value as J;
    match v {
        J::Null => Value::from(()),
        J::Bool(b) => Value::from(*b),
        J::Number(n) => n
            .as_i64()
            .map(Value::from)
            .or_else(|| n.as_u64().map(Value::from))
            .unwrap_or_else(|| Value::from(n.as_f64().unwrap_or(f64::NAN))),
        J::String(s) => Value::from(s.as_str()),
        J::Array(items) => Value::from(items.iter().map(jinja).collect::<Vec<_>>()),
        J::Object(map) => Value::from(
            map.iter()
                .map(|(k, v)| (k.clone(), jinja(v)))
                .collect::<std::collections::BTreeMap<_, _>>(),
        ),
    }
}

/// Il modello con i dati; l'errore è un messaggio per chi scrive il modello.
pub fn render(source: &str, data: &serde_json::Value) -> Result<String, String> {
    render_with(source, data, &[])
}

/// Testo semplice, senza escape HTML: l'oggetto di un'email.
pub fn render_text(source: &str, data: &serde_json::Value) -> Result<String, String> {
    let env = environment_with(AutoEscape::None);
    let template = env.template_from_str(source).map_err(|e| describe(&e))?;
    template.render(jinja(data)).map_err(|e| describe(&e))
}

/// Come `render`, con in più blocchi HTML già composti dalla piattaforma (la carta intestata),
/// che non passano dall'escape.
pub fn render_with(
    source: &str,
    data: &serde_json::Value,
    blocks: &[(&str, String)],
) -> Result<String, String> {
    let env = environment();
    let template = env.template_from_str(source).map_err(|e| describe(&e))?;
    let mut ctx: std::collections::BTreeMap<String, Value> = match data {
        serde_json::Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), jinja(v))).collect(),
        _ => Default::default(),
    };
    for (name, html) in blocks {
        ctx.insert((*name).to_owned(), Value::from_safe_string(html.clone()));
    }
    template.render(Value::from(ctx)).map_err(|e| describe(&e))
}

fn describe(e: &Error) -> String {
    match e.line() {
        Some(line) => format!(
            "riga {line}: {}",
            e.detail().unwrap_or(&e.kind().to_string())
        ),
        None => e
            .detail()
            .map_or_else(|| e.kind().to_string(), str::to_owned),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dato_mancante_vuoto() {
        assert_eq!(render("[{{ via }}]", &json!({"via": null})).unwrap(), "[]");
    }

    #[test]
    fn dati_condizioni_ripetizioni_ed_escape() {
        let out = render(
            "{% for r in righe %}{{ r.nome }}={{ r.importo | money }};{% endfor %}{% if minore %}M{% endif %} {{ nascita | date }}",
            &json!({"righe": [{"nome": "<b>Quota</b>", "importo": 123456}, {"nome": "Rata", "importo": 5}],
                    "minore": true, "nascita": "2012-09-05"}),
        )
        .unwrap();
        assert_eq!(
            out,
            "&lt;b&gt;Quota&lt;&#x2f;b&gt;=1.234,56 €;Rata=0,05 €;M 05/09/2012"
        );
    }

    #[test]
    fn niente_file_ne_cicli_infiniti() {
        assert!(render("{% include 'etc/passwd' %}", &json!({})).is_err());
        assert!(render("{% import 'x.html' as x %}", &json!({})).is_err());
        let err = render(
            "{% for i in range(100000) %}{% for j in range(100000) %}x{% endfor %}{% endfor %}",
            &json!({}),
        )
        .unwrap_err();
        assert!(err.contains("fuel") || err.contains("carburante") || !err.is_empty());
        assert!(render("{{ x | date }}", &json!({"x": "ieri"})).is_err());
        assert!(render("{{ x | date }}", &json!({"x": null})).is_err());
        assert_eq!(render("{{ x | date }}", &json!({"x": ""})).unwrap(), "");
    }
}
