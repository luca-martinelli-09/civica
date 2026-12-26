//! MiniJinja con un tetto a memoria e calcolo, per i testi scritti dagli enti (modelli, formule,
//! regole). Il «carburante» di MiniJinja conta le istruzioni, non i byte: `x ~ x` ripetuto o
//! `indent(10000000000000)` chiedono memoria senza fine con poche istruzioni e fermano il processo,
//! che è di tutti gli enti. Qui le istruzioni che fanno crescere un valore passano da filtri che ne
//! scalano la misura da un totale; i filtri che non si possono misurare prima non ci sono.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use minijinja::machinery::{
    CodeGenerator, CompiledTemplate, Instruction, Instructions, TemplateConfig, Token, Vm,
    make_string_output, parse_expr, tokenize,
};
use minijinja::value::{Rest, ValueKind};
use minijinja::{AutoEscape, Environment, Error, ErrorKind, State, Value};

/// Byte (più `NODE` per ogni valore) che un calcolo può produrre e leggere in tutto.
const BUDGET: usize = 64 << 20;
/// Il peso di un valore in memoria, circa.
const NODE: usize = 16;
/// Elenchi dentro elenchi: oltre, la ricorsione di stampa e rilascio finirebbe lo stack.
const MAX_DEPTH: usize = 32;

/// I filtri di MiniJinja ammessi, col nome di quello misurato che ne prende il posto.
macro_rules! measured {
    ($($name:literal)*) => { &[$(($name, concat!("measured_", $name))),*] };
}
const FILTERS: &[(&str, &str)] = measured!(
    "safe" "escape" "e" "lower" "upper" "title" "capitalize" "replace" "length" "count" "dictsort"
    "items" "reverse" "trim" "join" "split" "lines" "default" "d" "round" "abs" "int" "float" "attr"
    "first" "last" "min" "max" "sort" "list" "string" "bool" "sum" "select" "reject" "selectattr"
    "rejectattr" "map" "groupby" "unique" "tojson" "urlencode"
);
/// Fra questi, quelli che non leggono dentro un elenco: contarlo tutto ogni volta consumerebbe il
/// totale su una tabella lunga.
const SHALLOW: &[&str] = &["length", "count", "default", "d", "attr", "bool"];
/// Quelli tolti: un numero scelto da chi scrive decide quanta memoria chiedono, o rimandano il
/// lavoro a dopo la misura.
const REMOVED: &[&str] = &[
    "indent", "batch", "slice", "chain", "zip", "pprint", "format",
];

fn too_big() -> Error {
    Error::new(ErrorKind::InvalidOperation, "il risultato è troppo grande")
}

#[derive(Clone)]
struct Budget(Arc<AtomicUsize>);

impl Budget {
    fn take(&self, bytes: usize) -> Result<(), Error> {
        self.0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(bytes)
            })
            .map(|_| ())
            .map_err(|_| too_big())
    }

    /// Scala la misura di un valore, con tutto quello che contiene.
    fn charge(&self, v: &Value, depth: usize) -> Result<(), Error> {
        if depth > MAX_DEPTH {
            return Err(too_big());
        }
        self.take(NODE + v.as_str().map_or(0, str::len))?;
        match v.kind() {
            ValueKind::Seq | ValueKind::Iterable => {
                for item in v.try_iter()? {
                    self.charge(&item, depth + 1)?;
                }
            }
            ValueKind::Map => {
                for key in v.try_iter()? {
                    self.charge(&key, depth + 1)?;
                    self.charge(&v.get_item(&key)?, depth + 1)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn all(&self, values: &[Value]) -> Result<(), Error> {
        values.iter().try_for_each(|v| self.charge(v, 0))
    }
}

fn is_list(v: &Value) -> bool {
    matches!(v.kind(), ValueKind::Seq | ValueKind::Iterable)
}

/// `a op b` con l'operatore di MiniJinja, che non è pubblico.
fn operator(expr: &'static str, a: Value, b: Value) -> Result<Value, Error> {
    Environment::empty()
        .compile_expression(expr)?
        .eval(minijinja::context! { a, b })
}

fn length_of(filter: &str, args: &[Value]) -> Option<usize> {
    let len = |i: usize| args.get(i).and_then(Value::as_str).map_or(0, str::len);
    match filter {
        // ogni carattere può diventare il testo nuovo
        "replace" => (len(0) + 1).checked_mul(len(2) + 1),
        "join" => args
            .first()
            .and_then(Value::len)
            .unwrap_or_else(|| {
                args.first()
                    .and_then(|v| v.try_iter().ok())
                    .map_or(0, Iterator::count)
            })
            .checked_mul(len(1) + 1),
        _ => Some(0),
    }
}

/// Quello che non si può misurare durante il calcolo, perché succede prima, compilando:
/// - le operazioni fra costanti (`'x' * 90000000`) si calcolano subito, senza passi né misure;
/// - `a ~ a ~ a…` e `elif` in fila sono chiamate ricorsive senza un tetto.
fn check_source(source: &str, expression: bool) -> Result<(), Error> {
    const MAX_TOKENS: usize = 2000;
    const MAX_ELIF: usize = 200;
    const MAX_CONSTANT: usize = 1 << 20;
    /// Un tratto di sole costanti: quanto è lungo e per quanto si può moltiplicare.
    #[derive(Default)]
    struct Run {
        size: usize,
        times: usize,
        grows: bool,
        unknown: bool,
    }
    let (mut run, mut tokens, mut elif) = (Run::default(), 0, 0);
    let end = |run: &mut Run| {
        let run = std::mem::take(run);
        let size = run.size.saturating_mul(run.times.max(1));
        if run.grows && run.size > 0 && (run.unknown || size > MAX_CONSTANT) {
            return Err(too_big());
        }
        Ok(())
    };
    for token in tokenize(source, expression, Default::default(), Default::default()) {
        // un errore di sintassi lo dice meglio la compilazione
        let Ok((token, _)) = token else { break };
        tokens += 1;
        match token {
            Token::VariableStart | Token::BlockStart | Token::TemplateData(_) => {
                tokens = 0;
                end(&mut run)?;
            }
            Token::Str(s) => run.size += s.len() + 1,
            Token::String(s) => run.size += s.len() + 1,
            Token::BracketOpen | Token::BraceOpen | Token::Comma => run.size += 1,
            Token::Int(n) => {
                let n = usize::try_from(n).unwrap_or(usize::MAX).saturating_add(1);
                run.times = run.times.max(1).saturating_mul(n);
            }
            Token::Mul => run.grows = true,
            Token::Int128(_)
            | Token::Float(_)
            | Token::Pow
            | Token::Div
            | Token::FloorDiv
            | Token::Mod => run.unknown = true,
            Token::Ident(word) => {
                elif += usize::from(word == "elif");
                let constant = [
                    "true", "True", "false", "False", "none", "None", "and", "or", "not", "in",
                ];
                if !constant.contains(&word) {
                    end(&mut run)?;
                }
            }
            Token::Dot | Token::Pipe | Token::Assign | Token::VariableEnd | Token::BlockEnd => {
                end(&mut run)?;
            }
            _ => {}
        }
        if tokens > MAX_TOKENS || elif > MAX_ELIF {
            return Err(too_big());
        }
    }
    end(&mut run)
}

/// L'ambiente con i tetti, da completare con le funzioni e i filtri di chi lo usa.
pub(crate) struct Sandbox {
    pub env: Environment<'static>,
    budget: Budget,
    fuel: u64,
}

impl Sandbox {
    pub(crate) fn new(fuel: u64) -> Self {
        let budget = Budget(Arc::new(AtomicUsize::new(BUDGET)));
        let mut env = Environment::new();
        env.set_fuel(Some(fuel));
        for name in REMOVED {
            env.remove_filter(name);
        }
        // `debug` mostra tutti i dati, anche quelli che chi scrive non può leggere; `dict` e
        // `namespace` costruiscono valori senza passare dalla misura
        for name in ["debug", "dict", "namespace"] {
            env.remove_global(name);
        }
        for (name, measured) in FILTERS {
            let b = budget.clone();
            env.add_filter(
                *measured,
                move |state: &State, args: Rest<Value>| -> Result<Value, Error> {
                    if SHALLOW.contains(name) {
                        b.take(NODE + args.first().and_then(Value::len).unwrap_or(0))?;
                    } else {
                        b.all(&args)?;
                    }
                    b.take(length_of(name, &args).ok_or_else(too_big)?)?;
                    // il rientro di `tojson` è un numero di spazi a scelta
                    if *name == "tojson" && args.len() > 1 {
                        return Err(Error::new(
                            ErrorKind::TooManyArguments,
                            "tojson non ha opzioni",
                        ));
                    }
                    state.apply_filter(name, &args)
                },
            );
        }
        let b = budget.clone();
        env.add_filter("measured_concat", move |left: Value, right: Value| {
            b.charge(&left, 0)?;
            b.charge(&right, 0)?;
            Ok::<_, Error>(Value::from(format!("{left}{right}")))
        });
        let b = budget.clone();
        env.add_filter("measured_add", move |left: Value, right: Value| {
            b.charge(&left, 0)?;
            b.charge(&right, 0)?;
            if is_list(&left) && is_list(&right) {
                return Ok(left.try_iter()?.chain(right.try_iter()?).collect());
            }
            operator("a + b", left, right)
        });
        let b = budget.clone();
        env.add_filter("measured_mul", move |left: Value, right: Value| {
            for (v, times) in [(&left, &right), (&right, &left)] {
                if is_list(v) {
                    return Err(Error::new(
                        ErrorKind::InvalidOperation,
                        "un elenco non si moltiplica",
                    ));
                }
                if let (Some(s), Some(n)) = (v.as_str(), times.as_usize()) {
                    b.take(s.len().checked_mul(n).ok_or_else(too_big)?)?;
                }
            }
            operator("a * b", left, right)
        });
        let b = budget.clone();
        env.add_filter(
            "measured_list_of",
            move |items: Rest<Value>| -> Result<Value, Error> {
                let list: Value = items.iter().cloned().collect();
                b.charge(&list, 0)?;
                Ok(list)
            },
        );
        let b = budget.clone();
        env.add_filter(
            "measured_map_of",
            move |items: Rest<Value>| -> Result<Value, Error> {
                let map: Value = items
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|[k, v]| (k.clone(), v.clone()))
                    .collect();
                b.charge(&map, 0)?;
                Ok(map)
            },
        );
        let mut sandbox = Self { env, budget, fuel };
        sandbox.formatter(minijinja::escape_formatter);
        sandbox
    }

    /// Come si scrive un valore nel testo, dopo averlo misurato.
    pub(crate) fn formatter(
        &mut self,
        write: impl Fn(&mut minijinja::Output, &State, &Value) -> Result<(), Error>
        + Send
        + Sync
        + 'static,
    ) {
        let b = self.budget.clone();
        self.env.set_formatter(move |out, state, value| {
            b.charge(value, 0)?;
            write(out, state, value)
        });
    }

    /// Il testo di un modello.
    pub(crate) fn render(
        mut self,
        source: &str,
        ctx: Value,
        escape: AutoEscape,
    ) -> Result<String, Error> {
        check_source(source, false)?;
        let config = TemplateConfig {
            syntax_config: Default::default(),
            ws_config: Default::default(),
            default_auto_escape: Arc::new(move |_| escape),
        };
        let mut compiled = CompiledTemplate::new("<modello>", source, &config)?;
        let mut raw = measure(&mut compiled.instructions, false);
        for block in compiled.blocks.values_mut() {
            raw = raw.max(measure(block, true));
        }
        // il testo fisso non passa dal formattatore: quello che si può ripetere limita i passi
        if let Some(steps) = (4 * BUDGET).checked_div(raw) {
            self.env.set_fuel(Some(self.fuel.min(steps as u64)));
        }
        let mut out = String::new();
        Vm::new(&self.env).eval(
            &compiled.instructions,
            ctx,
            &compiled.blocks,
            &mut make_string_output(&mut out),
            compiled.initial_auto_escape,
        )?;
        Ok(out)
    }

    /// L'espressione compilata, per i controlli di chi la salva.
    pub(crate) fn compile<'a>(
        &'a self,
        source: &'a str,
    ) -> Result<minijinja::Expression<'a, 'a>, Error> {
        check_source(source, true)?;
        self.env.compile_expression(source)
    }

    /// Il valore di un'espressione.
    pub(crate) fn eval(&self, source: &str, ctx: Value) -> Result<Value, Error> {
        // compilata prima così: gli errori di sintassi hanno la loro posizione
        self.compile(source)?;
        let ast = parse_expr(source)?;
        let mut code = CodeGenerator::new("<espressione>", source);
        code.compile_expr(&ast);
        let (mut instructions, _) = code.finish();
        measure(&mut instructions, false);
        let mut out = String::new();
        let blocks = BTreeMap::new();
        let (value, _) = Vm::new(&self.env).eval(
            &instructions,
            ctx,
            &blocks,
            &mut make_string_output(&mut out),
            AutoEscape::None,
        )?;
        Ok(value.unwrap_or_default())
    }
}

/// Mette i filtri misurati al posto delle istruzioni che fanno crescere un valore e dice quanto è
/// lungo il più lungo testo fisso che si può ripetere (in un ciclo, una macro o un blocco).
fn measure(code: &mut Instructions<'_>, repeated: bool) -> usize {
    /// Senza posto nella piccola cache dei filtri della macchina.
    const UNCACHED: u8 = u8::MAX;
    let mut spans = vec![];
    for at in 0..code.len() as u32 {
        match code.get(at) {
            Some(Instruction::Jump(to)) if *to <= at => spans.push((*to, at)),
            Some(Instruction::BuildMacro(_, body, _)) => spans.push((*body, at)),
            _ => {}
        }
    }
    let mut longest = 0;
    for at in 0..code.len() as u32 {
        let Some(instruction) = code.get_mut(at) else {
            break;
        };
        let new = match instruction {
            Instruction::EmitRaw(text) => {
                if repeated || spans.iter().any(|(from, to)| (*from..=*to).contains(&at)) {
                    longest = longest.max(text.len());
                }
                continue;
            }
            Instruction::StringConcat => {
                Instruction::ApplyFilter("measured_concat", Some(2), UNCACHED)
            }
            Instruction::Add => Instruction::ApplyFilter("measured_add", Some(2), UNCACHED),
            Instruction::Mul => Instruction::ApplyFilter("measured_mul", Some(2), UNCACHED),
            Instruction::BuildList(n) => match n.map(u16::try_from).transpose() {
                Ok(n) => Instruction::ApplyFilter("measured_list_of", n, UNCACHED),
                Err(_) => continue,
            },
            Instruction::BuildMap(n) => match u16::try_from(*n * 2) {
                Ok(n) => Instruction::ApplyFilter("measured_map_of", Some(n), UNCACHED),
                Err(_) => continue,
            },
            Instruction::ApplyFilter(name, args, _) => {
                match FILTERS.iter().find(|(plain, _)| plain == name) {
                    Some((_, measured)) => Instruction::ApplyFilter(measured, *args, UNCACHED),
                    None => continue,
                }
            }
            _ => continue,
        };
        *instruction = new;
    }
    longest
}

#[cfg(test)]
mod tests {
    use super::*;
    use minijinja::context;

    fn render(source: &str) -> Result<String, Error> {
        Sandbox::new(200_000).render(
            source,
            context! { nome => "Ada", righe => vec![1, 2, 3] },
            AutoEscape::Html,
        )
    }

    fn eval(source: &str) -> Result<Value, Error> {
        Sandbox::new(10_000).eval(source, context! { nome => "Ada", eta => 9 })
    }

    #[test]
    fn i_modelli_normali_funzionano() {
        for (source, expected) in [
            ("{{ 'Ciao ' ~ nome }}", "Ciao Ada"),
            ("{% set t = nome ~ '!' %}{{ t | upper }}", "ADA!"),
            ("{{ righe | join(', ') }}", "1, 2, 3"),
            ("{{ (righe + [4]) | length }}", "4"),
            ("{{ {'a': 1, 'b': 2}.b * 3 }}", "6"),
            ("{{ [1, righe | sum] | sum }}", "7"),
            (
                "{% macro r(x) %}<i>{{ x }}</i>{% endmacro %}{{ r('<') }}",
                "<i>&lt;</i>",
            ),
            (
                "{% for r in righe if r > 1 %}{{ loop.index }}{% endfor %}",
                "12",
            ),
            ("{{ '-' * 5 }}", "-----"),
            ("{{ nome | replace('a', 'o') }}", "Ado"),
            ("{{ righe | map('string') | join }}", "123"),
        ] {
            assert_eq!(render(source).unwrap(), expected, "{source}");
        }
        assert_eq!(render("a\n{{ 1 / 'x' }}").unwrap_err().line(), Some(2));
    }

    #[test]
    fn niente_memoria_senza_fine() {
        let doubled = |step: &str| format!("{{% set x = nome %}}{}", step.repeat(60));
        for source in [
            doubled("{% set x = x ~ x %}"),
            doubled("{% set x = x + x %}"),
            doubled("{% set x = [x, x] %}") + "{{ x }}",
            doubled("{% set x = {'a': x, 'b': x} %}") + "{{ x }}",
            doubled("{% set x %}{{ x }}{{ x }}{% endset %}"),
            doubled("{% set x = x | replace('A', x) %}"),
            format!("{{% set x = righe %}}{}", "{% set x = x + x %}".repeat(60)),
            "{% macro m(x, n) %}{% if n %}{{ m(x ~ x, n - 1) }}{% endif %}{% endmacro %}{{ m('aa', 60) }}".into(),
            "{{ '' | indent(10000000000000) }}".into(),
            "{{ 'a' * 90000000 }}".into(),
            "{{ righe * 10000000000000 }}".into(),
            "{{ righe | tojson(indent=10000000000000) }}".into(),
            "{{ '%1000000000d' | format(1) }}".into(),
            "{{ righe | batch(10000000000000, 'x') }}".into(),
            format!("{{% for i in range(60000) %}}{}{{% endfor %}}", "x".repeat(20_000)),
            format!(
                "{{% macro m() %}}{}{{% endmacro %}}{{% for i in range(60000) %}}{{{{ m() }}}}{{% endfor %}}",
                "x".repeat(20_000)
            ),
            format!("{{% set x = 1 %}}{}", "{% set x = [x] %}".repeat(2000)),
            "{{ 1 in [0] * 10000000000000 }}".into(),
            "{{ 'aaaaaaaaaaaaaaaa' * 9000 * 9000 }}".into(),
            "{{ 'a' * 10 ** 7 ~ nome }}".into(),
            format!("{{{{ nome{} }}}}", " ~ nome".repeat(100_000)),
            format!("{{% if 0 %}}{}{{% endif %}}", "{% elif 0 %}".repeat(100_000)),
        ] {
            assert!(render(&source).is_err(), "{}", &source[..source.len().min(120)]);
        }
    }

    #[test]
    fn espressioni() {
        assert_eq!(eval("eta * 2 + 1").unwrap(), Value::from(19));
        assert!(eval("nome == 'Ada' and 'x' in ['x']").unwrap().is_true());
        assert!(eval("''|indent(10000000000000)").is_err());
        assert!(eval("1 in [0] * 1000000000000000").is_err());
        assert!(eval("debug()").is_err());
        assert!(eval("eta +").is_err());
    }
}
