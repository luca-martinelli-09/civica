//! Regole d'iscrizione scritte: un'espressione MiniJinja, isolata e a passi limitati come le formule
//! di prezzo, vera quando la regola è rispettata. Per i casi che le regole comuni delle opzioni non
//! coprono: vede la persona (`person.*`, `custom.*`), le scelte dell'iscrizione (`choices`) e ha
//! funzioni per i casi frequenti:
//! - `chosen("laboratorio")`: le etichette scelte in un'opzione;
//! - `count("laboratorio", "Danza")`: quante volte (senza etichetta: quante scelte nell'opzione);
//! - `consecutive("laboratorio", "Danza")`: il tratto più lungo di scelte madri di fila;
//! - `enrolled_in("corso-base")`: iscritta a un'altra offerta.
//!
//! Esempio: `count("laboratorio", "Danza") == 0 or consecutive("laboratorio", "Danza") >= 2`.

use std::sync::Arc;

use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::conditions::{CatalogField, Facts, Kind};
use crate::actions::offers::OfferOption;

const FUEL: u64 = 20_000;

/// Una scelta dell'iscrizione, come la vede la regola.
#[derive(Clone, Serialize)]
pub struct Picked {
    pub option: String,
    pub code: String,
    pub label: String,
    /// Etichetta e posizione (da 0) della scelta madre, per le opzioni ripetute.
    pub parent: Option<String>,
    pub position: Option<usize>,
}

/// Le scelte fatte, con l'opzione e la posizione della scelta madre.
pub fn picked(options: &[OfferOption], chosen: &[Uuid]) -> Vec<Picked> {
    let mut out = vec![];
    for o in options {
        let parent = o
            .per_choice_of
            .as_ref()
            .and_then(|p| options.iter().find(|x| &x.code == p));
        for c in o
            .choices
            .iter()
            .filter(|c| c.id.is_some_and(|id| chosen.contains(&id)))
        {
            let mother = c.parent.as_deref().and_then(|code| {
                parent.and_then(|p| {
                    p.choices
                        .iter()
                        .position(|x| x.code == code)
                        .map(|i| (p.choices[i].label.clone(), i))
                })
            });
            out.push(Picked {
                option: o.code.clone(),
                code: c.code.clone(),
                label: c.label.clone(),
                parent: mother.as_ref().map(|(l, _)| l.clone()),
                position: mother.map(|(_, i)| i),
            });
        }
    }
    out
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn env(choices: Arc<Vec<Picked>>, enrolled: Arc<Vec<String>>) -> minijinja::Environment<'static> {
    let mut env = minijinja::Environment::new();
    env.set_fuel(Some(FUEL));
    let c = choices.clone();
    env.add_function("chosen", move |option: String| -> Vec<String> {
        c.iter()
            .filter(|p| p.option == option)
            .map(|p| p.label.clone())
            .collect()
    });
    let c = choices.clone();
    env.add_function(
        "count",
        move |option: String, label: Option<String>| -> usize {
            c.iter()
                .filter(|p| p.option == option)
                .filter(|p| label.as_deref().is_none_or(|l| same(&p.label, l)))
                .count()
        },
    );
    let c = choices;
    env.add_function(
        "consecutive",
        move |option: String, label: String| -> usize {
            let mut at: Vec<usize> = c
                .iter()
                .filter(|p| p.option == option && same(&p.label, &label))
                .filter_map(|p| p.position)
                .collect();
            at.sort_unstable();
            at.dedup();
            let (mut best, mut run) = (0, 0);
            for (i, p) in at.iter().enumerate() {
                run = if i > 0 && at[i - 1] + 1 == *p {
                    run + 1
                } else {
                    1
                };
                best = best.max(run);
            }
            best
        },
    );
    env.add_function("enrolled_in", move |code: String| -> bool {
        enrolled.iter().any(|e| e == &code)
    });
    env
}

/// Variabili della regola: i fatti come oggetti annidati e le scelte.
fn context(facts: &Facts, choices: &[Picked]) -> Value {
    let mut ctx = crate::actions::price_rules::nested(facts);
    ctx.insert("choices".into(), json!(choices));
    Value::Object(ctx)
}

/// La regola è rispettata? Un errore di calcolo vale come regola non rispettata, col motivo.
pub fn passes(script: &str, facts: &Facts, choices: &[Picked]) -> Result<bool, String> {
    let enrolled: Vec<String> = facts
        .get("person.enrolled_offers")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    let env = env(Arc::new(choices.to_vec()), Arc::new(enrolled));
    env.compile_expression(script)
        .and_then(|e| e.eval(crate::templates::jinja(&context(facts, choices))))
        .map(|v| v.is_true())
        .map_err(|e| e.to_string())
}

/// Una regola si compila, usa solo `choices` e i campi del catalogo e si calcola su valori
/// d'esempio.
pub fn check(script: &str, catalog: &[CatalogField]) -> Result<(), String> {
    if script.trim().is_empty() || script.len() > 2000 {
        return Err("regola vuota o troppo lunga".into());
    }
    let env = env(Arc::new(vec![]), Arc::new(vec![]));
    let expr = env
        .compile_expression(script)
        .map_err(|e| format!("regola: {e}"))?;
    let unknown: Vec<String> = expr
        .undeclared_variables(true)
        .into_iter()
        .filter(|v| v != "choices" && !v.starts_with("choices."))
        .filter(|v| !catalog.iter().any(|f| &f.field == v))
        .filter(|v| !env.globals().any(|(name, _)| name == v))
        .collect();
    if !unknown.is_empty() {
        return Err(format!("regola: campi sconosciuti {}", unknown.join(", ")));
    }
    let sample: Facts = catalog
        .iter()
        .map(|f| {
            let v = match f.kind {
                Kind::Number => json!(1),
                Kind::Bool => json!(false),
                Kind::Date => json!("2026-01-01"),
                Kind::Text => json!(""),
                Kind::TextList => json!([]),
            };
            (f.field.clone(), v)
        })
        .collect();
    passes(script, &sample, &[])
        .map(|_| ())
        .map_err(|e| format!("regola: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lab(label: &str, position: usize) -> Picked {
        Picked {
            option: "laboratorio".into(),
            code: format!("s{position}-{label}"),
            label: label.into(),
            parent: Some(format!("Settimana {position}")),
            position: Some(position),
        }
    }

    #[test]
    fn danza_almeno_due_settimane_di_fila() {
        let rule =
            r#"count("laboratorio", "Danza") == 0 or consecutive("laboratorio", "danza") >= 2"#;
        let facts = Facts::new();
        assert_eq!(passes(rule, &facts, &[lab("Cucina", 0)]), Ok(true));
        assert_eq!(
            passes(rule, &facts, &[lab("Danza", 0), lab("Danza", 1)]),
            Ok(true)
        );
        assert_eq!(
            passes(rule, &facts, &[lab("Danza", 0), lab("Danza", 2)]),
            Ok(false)
        );
    }

    #[test]
    fn persona_iscrizioni_e_scelte() {
        let mut facts = Facts::new();
        facts.insert("person.age".into(), json!(9));
        facts.insert("person.enrolled_offers".into(), json!(["corso-base"]));
        let rule = r#"person.age >= 8 and enrolled_in("corso-base") and "Cucina" in chosen("laboratorio")"#;
        assert_eq!(passes(rule, &facts, &[lab("Cucina", 0)]), Ok(true));
        assert_eq!(passes(rule, &facts, &[lab("Teatro", 0)]), Ok(false));
        assert!(passes("1 +", &facts, &[]).is_err());
    }

    #[test]
    fn solo_campi_noti() {
        let catalog = crate::actions::conditions::person_catalog(&[]);
        assert!(check(r#"person.age > 6 and count("laboratorio") <= 3"#, &catalog).is_ok());
        assert!(
            check("person.colore == 1", &catalog)
                .unwrap_err()
                .contains("person.colore")
        );
        assert!(check("", &catalog).is_err());
    }
}
