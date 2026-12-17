//! Da una richiesta letta all'SQL: nomi solo dal catalogo, valori solo come parametri (`$n`),
//! ognuno col suo tipo. I collegamenti uno-a-uno diventano `left join`, gli uno-a-molti
//! sottoquery correlate (`exists`, `count`, `sum`…).

use super::catalog::{Entity, Kind, OPEN, TODAY, entities, entity};
use super::dynamic::DynamicField;
use super::parse::{Column, Expr, Lit, Query};
use crate::error::AppError;

pub struct Compiled {
    pub sql: String,
    pub binds: Vec<String>,
    pub headers: Vec<String>,
    pub kinds: Vec<Kind>,
    /// Codici ed etichette delle colonne a elenco chiuso (vuoto per le altre).
    pub codes: Vec<Codes>,
    /// I permessi degli insiemi toccati.
    pub permissions: Vec<&'static str>,
}

pub type Codes = Vec<(String, String)>;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ty {
    K(Kind),
    Null,
    Days,
}

struct Scope {
    entity: &'static Entity,
    alias: String,
    var: Option<String>,
    joins: Vec<String>,
    /// Percorsi già uniti: (percorso, alias, insieme).
    joined: Vec<(Vec<String>, String, &'static Entity)>,
}

struct Ctx<'d> {
    /// I campi decisi dall'ente, già letti.
    dynamic: &'d [DynamicField],
    scopes: Vec<Scope>,
    /// Lo scope dei percorsi senza variabile.
    current: usize,
    binds: Vec<String>,
    next: usize,
    permissions: Vec<&'static str>,
}

fn bad<T>(why: impl Into<String>) -> Result<T, AppError> {
    Err(AppError::ExportInvalid(why.into()))
}

fn fill(sql: &str, t: &str, c: &str) -> String {
    sql.replace("{t}", t).replace("{c}", c)
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Text => "un testo fra apici",
        Kind::Number => "un numero",
        Kind::Money => "un importo in euro",
        Kind::Date => "una data (aaaa-mm-gg)",
        Kind::Bool => "true o false",
    }
}

fn numeric(k: Kind) -> bool {
    matches!(k, Kind::Number | Kind::Money)
}

fn same(a: Kind, b: Kind) -> bool {
    a == b || (numeric(a) && numeric(b))
}

impl Ctx<'_> {
    fn alias(&mut self) -> String {
        self.next += 1;
        format!("t{}", self.next)
    }

    fn bind(&mut self, value: String, cast: &str) -> String {
        self.binds.push(value);
        format!("${}::{cast}", self.binds.len())
    }

    fn uses(&mut self, e: &'static Entity) {
        if e.permission != OPEN && !self.permissions.contains(&e.permission) {
            self.permissions.push(e.permission);
        }
    }

    /// Segue i collegamenti uno-a-uno di `path` nello scope `s`: alias e insieme d'arrivo.
    fn walk(&mut self, s: usize, path: &[String]) -> Result<(String, &'static Entity), AppError> {
        let (mut alias, mut ent) = (self.scopes[s].alias.clone(), self.scopes[s].entity);
        for i in 0..path.len() {
            let seg = &path[i];
            let Some(nav) = ent.navs.iter().find(|n| n.name == seg) else {
                return bad(format!("{}: nessun collegamento «{seg}»", ent.name));
            };
            if nav.many {
                return bad(format!(
                    "{seg} ha più righe: usa {seg}/any(…), {seg}/$count o {seg}/aggregate(…)"
                ));
            }
            let target = entity(nav.target).expect("catalogo");
            self.uses(target);
            let key = path[..=i].to_vec();
            if let Some((_, a, _)) = self.scopes[s].joined.iter().find(|j| j.0 == key) {
                alias = a.clone();
            } else {
                let c = self.alias();
                self.scopes[s].joins.push(format!(
                    "left join {} {c} on {c}.tenant_id = {alias}.tenant_id and {}",
                    target.from(),
                    fill(nav.on, &alias, &c)
                ));
                self.scopes[s].joined.push((key, c.clone(), target));
                alias = c;
            }
            ent = target;
        }
        Ok((alias, ent))
    }

    /// Lo scope e il resto del percorso: la variabile di una lambda, o lo scope corrente.
    fn start<'p>(&self, path: &'p [String]) -> (usize, &'p [String]) {
        match self
            .scopes
            .iter()
            .rposition(|s| s.var.as_deref() == Some(&path[0]))
        {
            Some(i) => (i, &path[1..]),
            None => (self.current, path),
        }
    }

    fn field(&mut self, path: &[String]) -> Result<(String, Kind, String, Codes), AppError> {
        let (s, path) = self.start(path);
        // un campo deciso dall'ente ha due passi: `custom/taglia`
        let steps = match path {
            [.., group, _] if group == "custom" || group == "answers" => 2,
            _ => 1,
        };
        if path.len() < steps || path.is_empty() {
            return bad("la variabile della lambda vuole un campo, es. e/status");
        }
        let (navs, name) = path.split_at(path.len() - steps);
        let (alias, ent) = self.walk(s, navs)?;
        let last = &name.join("/");
        let found = match ent.fields.iter().find(|f| f.name == last) {
            Some(f) => Some((
                f.label.to_owned(),
                f.kind,
                f.sql,
                f.values
                    .iter()
                    .map(|(v, l)| ((*v).to_owned(), (*l).to_owned()))
                    .collect(),
            )),
            None => self
                .dynamic
                .iter()
                .find(|f| ent.dynamic == Some(f.of) && f.name == *last)
                .map(|f| (f.label.clone(), f.kind, f.sql.as_str(), f.values.clone()))
                // ogni insieme ha il suo `id`, anche dove il catalogo non lo elenca
                .or_else(|| {
                    (last == "id").then(|| {
                        (
                            "Identificativo".to_owned(),
                            Kind::Text,
                            "{t}.id::text",
                            vec![],
                        )
                    })
                }),
        };
        let Some((name, kind, sql, values)) = found else {
            if ent.navs.iter().any(|n| n.name == last) {
                return bad(format!(
                    "{last} è un collegamento: scegli un suo campo, es. {last}/…"
                ));
            }
            // i campi dal nome simile, per correggere senza riaprire il catalogo
            let needle = last.to_lowercase();
            let stem: String = needle.chars().take(3).collect();
            let similar: Vec<&str> = ent
                .fields
                .iter()
                .map(|f| f.name)
                .filter(|n| {
                    let n = n.to_lowercase();
                    n.contains(&needle) || needle.contains(&n) || n.starts_with(&stem)
                })
                .take(5)
                .collect();
            let hint = if similar.is_empty() {
                String::new()
            } else {
                format!("; simili: {}", similar.join(", "))
            };
            return Err(AppError::QueryFieldUnknown(format!(
                "{}: nessun campo «{last}»{hint}",
                ent.name
            )));
        };
        let mut label: Vec<&str> = vec![];
        let mut e = self.scopes[s].entity;
        for seg in navs {
            let nav = e
                .navs
                .iter()
                .find(|n| n.name == seg)
                .expect("percorso già seguito");
            label.push(nav.label);
            e = entity(nav.target).expect("catalogo");
        }
        label.push(&name);
        Ok((fill(sql, &alias, ""), kind, label.join(" · "), values))
    }

    /// Il collegamento uno-a-molti in fondo a `nav`: nuovo scope per la sottoquery, e la sua
    /// condizione di collegamento.
    fn child(&mut self, nav: &[String], var: Option<String>) -> Result<String, AppError> {
        let (s, path) = self.start(nav);
        let Some((last, ones)) = path.split_last() else {
            return bad("atteso un collegamento prima di any/all/$count/aggregate");
        };
        let (alias, ent) = self.walk(s, ones)?;
        let Some(link) = ent.navs.iter().find(|n| n.name == last && n.many) else {
            return bad(format!(
                "{}: nessun collegamento con più righe «{last}»",
                ent.name
            ));
        };
        let target = entity(link.target).expect("catalogo");
        self.uses(target);
        let c = self.alias();
        let on = format!(
            "{c}.tenant_id = {alias}.tenant_id and {} and {}",
            fill(link.on, &alias, &c),
            fill(target.keep, &c, "")
        );
        self.scopes.push(Scope {
            entity: target,
            alias: c,
            var,
            joins: vec![],
            joined: vec![],
        });
        Ok(on)
    }

    /// Chiude lo scope della sottoquery: `from … where …`.
    fn close(&mut self, on: String, cond: Option<String>) -> String {
        let s = self.scopes.pop().expect("scope aperto");
        format!(
            "from {} {} {} where {on}{}",
            s.entity.from(),
            s.alias,
            s.joins.join(" "),
            cond.map(|c| format!(" and ({c})")).unwrap_or_default()
        )
    }

    fn lit(&mut self, l: &Lit) -> (String, Ty) {
        match l {
            Lit::Null => ("null".into(), Ty::Null),
            Lit::Bool(b) => (self.bind(b.to_string(), "boolean"), Ty::K(Kind::Bool)),
            Lit::Number(n) => (self.bind(n.clone(), "numeric"), Ty::K(Kind::Number)),
            Lit::Text(t) => (self.bind(t.clone(), "text"), Ty::K(Kind::Text)),
            Lit::Date(d) => (self.bind(d.to_string(), "date"), Ty::K(Kind::Date)),
            Lit::Days(d) => (self.bind(d.to_string(), "int"), Ty::Days),
        }
    }

    fn bool(&mut self, e: &Expr) -> Result<String, AppError> {
        match self.expr(e)? {
            (sql, Ty::K(Kind::Bool)) => Ok(sql),
            _ => bad("qui serve una condizione (vera o falsa)"),
        }
    }

    fn kind(&mut self, e: &Expr) -> Result<(String, Kind), AppError> {
        match self.expr(e)? {
            (sql, Ty::K(k)) => Ok((sql, k)),
            _ => bad("qui serve un campo o un valore"),
        }
    }

    fn expr(&mut self, e: &Expr) -> Result<(String, Ty), AppError> {
        Ok(match e {
            Expr::Path { path } => {
                let (sql, kind, _, _) = self.field(path)?;
                (sql, Ty::K(kind))
            }
            Expr::Lit { value } => self.lit(value),
            Expr::Not { expr } => (
                format!("(not coalesce({}, false))", self.bool(expr)?),
                Ty::K(Kind::Bool),
            ),
            Expr::Bin { op, left, right } => self.bin(op, left, right)?,
            Expr::In { expr, values } => {
                let (sql, k) = self.kind(expr)?;
                let mut items = vec![];
                for v in values {
                    match self.lit(v) {
                        (s, Ty::K(vk)) if same(k, vk) => items.push(s),
                        _ => {
                            return bad(format!(
                                "in (…): ogni valore deve essere {}",
                                kind_name(k)
                            ));
                        }
                    }
                }
                (
                    format!("({sql} in ({}))", items.join(", ")),
                    Ty::K(Kind::Bool),
                )
            }
            Expr::Call { name, args } => self.call(name, args)?,
            Expr::Lambda {
                nav,
                all,
                var,
                body,
            } => {
                let on = self.child(nav, var.clone())?;
                let cond = match body {
                    Some(b) => Some(self.bool(b)?),
                    None => None,
                };
                if *all {
                    let cond = cond.expect("all ha sempre la condizione");
                    let from = self.close(on, Some(format!("not coalesce({cond}, false)")));
                    (format!("(not exists (select 1 {from}))"), Ty::K(Kind::Bool))
                } else {
                    let from = self.close(on, cond);
                    (format!("(exists (select 1 {from}))"), Ty::K(Kind::Bool))
                }
            }
            Expr::Aggregate {
                nav,
                filter,
                func,
                prop,
            } => {
                let on = self.child(nav, None)?;
                // dentro $filter(…) e aggregate(…) i campi sono quelli del collegamento
                let outer = self.current;
                self.current = self.scopes.len() - 1;
                let result = (|| {
                    let cond = match filter {
                        Some(f) => Some(self.bool(f)?),
                        None => None,
                    };
                    let value = match prop {
                        Some(p) => Some(self.field(p)?),
                        None => None,
                    };
                    Ok::<_, AppError>((cond, value))
                })();
                self.current = outer;
                let (cond, value) = match result {
                    Ok(r) => r,
                    Err(e) => {
                        self.scopes.pop();
                        return Err(e);
                    }
                };
                let (select, kind) = match (func.as_str(), value) {
                    ("count", _) => ("count(*)".to_owned(), Kind::Number),
                    ("countdistinct", Some((v, _, _, _))) => {
                        (format!("count(distinct {v})"), Kind::Number)
                    }
                    ("sum", Some((v, k, _, _))) if numeric(k) => {
                        (format!("coalesce(sum({v}), 0)"), k)
                    }
                    ("average", Some((v, k, _, _))) if numeric(k) => (format!("avg({v})"), k),
                    ("min" | "max", Some((v, k, _, _))) if k != Kind::Bool => {
                        (format!("{func}({v})"), k)
                    }
                    (f, _) => {
                        self.scopes.pop();
                        return bad(format!("aggregate: {f} non si applica a questo campo"));
                    }
                };
                let from = self.close(on, cond);
                (format!("(select {select} {from})"), Ty::K(kind))
            }
        })
    }

    fn bin(&mut self, op: &str, left: &Expr, right: &Expr) -> Result<(String, Ty), AppError> {
        if op == "and" || op == "or" {
            let (l, r) = (self.bool(left)?, self.bool(right)?);
            return Ok((format!("({l} {op} {r})"), Ty::K(Kind::Bool)));
        }
        let (l, lt) = self.expr(left)?;
        let (r, rt) = self.expr(right)?;
        if op == "add" || op == "sub" {
            let sign = if op == "add" { "+" } else { "-" };
            return match (lt, rt) {
                (Ty::K(Kind::Date), Ty::Days) => {
                    Ok((format!("({l} {sign} {r})"), Ty::K(Kind::Date)))
                }
                (Ty::K(a), Ty::K(b)) if numeric(a) && numeric(b) => {
                    Ok((format!("({l} {sign} {r})"), Ty::K(a)))
                }
                _ => bad(format!("{op}: numeri, oppure una data e duration'P…D'")),
            };
        }
        let sql_op = match op {
            "eq" => "is not distinct from",
            "ne" => "is distinct from",
            "gt" => ">",
            "ge" => ">=",
            "lt" => "<",
            _ => "<=",
        };
        match (lt, rt) {
            (Ty::K(a), Ty::K(b)) if same(a, b) => {}
            (Ty::K(_), Ty::Null) | (Ty::Null, Ty::K(_)) if op == "eq" || op == "ne" => {}
            (Ty::K(a), _) => return bad(format!("{op}: il valore deve essere {}", kind_name(a))),
            _ => return bad(format!("{op}: a sinistra serve un campo")),
        }
        Ok((format!("({l} {sql_op} {r})"), Ty::K(Kind::Bool)))
    }

    fn call(&mut self, name: &str, args: &[Expr]) -> Result<(String, Ty), AppError> {
        let mut a = vec![];
        for x in args {
            a.push(self.kind(x)?);
        }
        let text =
            |a: &[(String, Kind)], n: usize| a.len() == n && a.iter().all(|x| x.1 == Kind::Text);
        Ok(match name {
            "contains" if text(&a, 2) => (
                format!("(strpos({}, {}) > 0)", a[0].0, a[1].0),
                Ty::K(Kind::Bool),
            ),
            "startswith" if text(&a, 2) => (
                format!("starts_with({}, {})", a[0].0, a[1].0),
                Ty::K(Kind::Bool),
            ),
            "endswith" if text(&a, 2) => (
                format!("(right({0}, length({1})) = {1})", a[0].0, a[1].0),
                Ty::K(Kind::Bool),
            ),
            "tolower" | "toupper" if text(&a, 1) => (
                format!(
                    "{}({})",
                    if name == "tolower" { "lower" } else { "upper" },
                    a[0].0
                ),
                Ty::K(Kind::Text),
            ),
            "year" | "month" | "day" if a.len() == 1 && a[0].1 == Kind::Date => (
                format!("extract({name} from {})::int", a[0].0),
                Ty::K(Kind::Number),
            ),
            "now" if a.is_empty() => (TODAY.into(), Ty::K(Kind::Date)),
            "contains" | "startswith" | "endswith" | "tolower" | "toupper" | "year" | "month"
            | "day" | "now" => {
                return bad(format!("{name}: argomenti sbagliati"));
            }
            _ => return bad(format!("funzione sconosciuta: {name}")),
        })
    }
}

/// Una colonna della richiesta.
struct Col {
    sql: String,
    kind: Kind,
    header: String,
    codes: Codes,
}

/// Una cella come la legge chi guarda (date all'italiana, importi con la virgola, etichette al
/// posto dei codici), per `$search`.
fn shown(ctx: &mut Ctx, sql: &str, kind: Kind, codes: &Codes) -> String {
    match kind {
        Kind::Date => format!("to_char({sql}, 'DD/MM/YYYY')"),
        Kind::Money => format!("replace(round({sql}, 2)::text, '.', ',')"),
        Kind::Bool => format!("case when {sql} then 'sì' when not {sql} then 'no' end"),
        Kind::Number => format!("({sql})::text"),
        Kind::Text if codes.is_empty() => format!("({sql})"),
        Kind::Text => {
            let mut whens = String::new();
            for (code, label) in codes {
                let (code, label) = (
                    ctx.bind(code.clone(), "text"),
                    ctx.bind(label.clone(), "text"),
                );
                whens.push_str(&format!(" when {code} then {label}"));
            }
            format!("(case {sql}{whens} else {sql} end)")
        }
    }
}

/// L'SQL della richiesta, con al più `limit` righe dopo le prime `offset` e il totale in fondo a
/// ogni riga. `dynamic` sono i campi decisi dall'ente che la richiesta può nominare.
pub fn compile(
    q: &Query,
    dynamic: &[DynamicField],
    limit: u32,
    offset: u32,
) -> Result<Compiled, AppError> {
    let Some(root) = entity(&q.entity).filter(|e| e.root) else {
        let names: Vec<&str> = entities().filter(|e| e.root).map(|e| e.name).collect();
        return bad(format!(
            "insieme sconosciuto: {} (si parte da {})",
            q.entity,
            names.join(", ")
        ));
    };
    let mut ctx = Ctx {
        dynamic,
        scopes: vec![Scope {
            entity: root,
            alias: "t0".into(),
            var: None,
            joins: vec![],
            joined: vec![],
        }],
        current: 0,
        binds: vec![],
        next: 0,
        permissions: vec![],
    };
    ctx.uses(root);
    let select: Vec<Column> = if q.select.is_empty() {
        let own = root.fields.iter().filter(|f| f.name != "id");
        own.map(|f| Column {
            path: vec![f.name.to_owned()],
            name: None,
        })
        .collect()
    } else {
        q.select.clone()
    };
    // una colonna calcolata sta dove `$select` la nomina, se no in fondo
    let computed = |path: &[String]| match path {
        [name] => q.compute.iter().position(|c| c.alias == *name),
        _ => None,
    };
    let mut cols: Vec<Col> = vec![];
    for c in &select {
        let (sql, kind, label, codes) = match computed(&c.path) {
            Some(i) => {
                let (sql, kind) = ctx.kind(&q.compute[i].expr)?;
                (sql, kind, q.compute[i].alias.clone(), vec![])
            }
            None => ctx.field(&c.path)?,
        };
        cols.push(Col {
            sql,
            kind,
            header: c.name.clone().unwrap_or(label),
            codes,
        });
    }
    for c in &q.compute {
        if select.iter().any(|s| s.path == [c.alias.as_str()]) {
            continue;
        }
        let (sql, kind) = ctx.kind(&c.expr)?;
        cols.push(Col {
            sql,
            kind,
            header: c.alias.clone(),
            codes: vec![],
        });
    }
    let mut filter = match &q.filter {
        Some(f) => format!(" and ({})", ctx.bool(f)?),
        None => String::new(),
    };
    if let Some(text) = &q.search {
        let mut cells = vec![];
        for c in &cols {
            cells.push(shown(&mut ctx, &c.sql, c.kind, &c.codes));
        }
        for path in root.search {
            let path: Vec<String> = path.split('/').map(str::to_owned).collect();
            let (sql, kind, _, codes) = ctx.field(&path)?;
            cells.push(shown(&mut ctx, &sql, kind, &codes));
        }
        let text = ctx.bind(text.trim().to_owned(), "text");
        filter.push_str(&format!(
            " and strpos(lower(concat_ws(chr(10), {})), lower({text})) > 0",
            cells.join(", ")
        ));
    }
    let mut order = vec![];
    for o in &q.orderby {
        // si ordina anche per il nome di una colonna calcolata
        let named = match &o.expr {
            Expr::Path { path } => computed(path),
            Expr::Lit {
                value: Lit::Text(name),
            } => computed(std::slice::from_ref(name)),
            _ => None,
        };
        let sql = match (named, &o.expr) {
            (Some(i), _) => ctx.kind(&q.compute[i].expr)?.0,
            (None, Expr::Path { path }) => {
                let (sql, _, _, codes) = ctx.field(path)?;
                // un elenco chiuso si ordina come è scritto nel catalogo, non per codice
                if codes.is_empty() {
                    sql
                } else {
                    let mut items = vec![];
                    for (code, _) in &codes {
                        items.push(ctx.bind(code.clone(), "text"));
                    }
                    format!("array_position(array[{}], {sql})", items.join(", "))
                }
            }
            (None, e) => ctx.kind(e)?.0,
        };
        order.push(format!(
            "{sql} {} nulls last",
            if o.desc { "desc" } else { "asc" }
        ));
    }
    order.push("t0.id".into());
    let limit = q.top.map_or(limit, |t| t.saturating_sub(offset).min(limit));
    let scope = ctx.scopes.pop().expect("scope principale");
    let sql = format!(
        "select {}, count(*) over () as total from {} t0 {} where {}{filter} order by {} limit {limit} offset {offset}",
        cols.iter()
            .enumerate()
            .map(|(i, c)| format!("({})::text as c{i}", c.sql))
            .collect::<Vec<_>>()
            .join(", "),
        root.from(),
        scope.joins.join(" "),
        fill(root.keep, "t0", ""),
        order.join(", "),
    );
    Ok(Compiled {
        sql,
        binds: ctx.binds,
        headers: cols.iter().map(|c| c.header.clone()).collect(),
        kinds: cols.iter().map(|c| c.kind).collect(),
        codes: cols.into_iter().map(|c| c.codes).collect(),
        permissions: ctx.permissions,
    })
}

#[cfg(test)]
mod tests {
    use super::super::parse::parse;
    use super::*;

    fn sql(text: &str) -> Result<Compiled, AppError> {
        compile(&parse(text).unwrap(), &[], 100, 0)
    }

    fn detail(r: Result<Compiled, AppError>) -> String {
        match r {
            Err(AppError::ExportInvalid(d) | AppError::QueryFieldUnknown(d)) => d,
            Err(other) => format!("{other:?}"),
            Ok(_) => "ok".into(),
        }
    }

    #[test]
    fn valori_solo_come_parametri() {
        let c = sql("persons?$select=lastName&$filter=lastName eq 'x''; drop table person; --'")
            .unwrap();
        assert!(!c.sql.contains("drop"));
        assert_eq!(c.binds, ["x'; drop table person; --"]);
    }

    #[test]
    fn collegamenti_uniti_una_volta_e_sottoquery() {
        let c = sql(
            "enrollments?$select=person/lastName,offer/name,offer/section/name&$filter=person/age lt 18 and offer/season/code eq '2026/27'",
        )
        .unwrap();
        assert_eq!(c.sql.matches("left join person").count(), 1);
        assert_eq!(c.sql.matches("left join offer").count(), 1);
        assert_eq!(
            c.headers,
            [
                "Persona · Cognome",
                "Attività · Nome",
                "Attività · Sezione · Nome"
            ]
        );
        let c = sql(
            "persons?$select=lastName&$compute=installments/$filter(status eq 'overdue')/aggregate(open with sum) as due&$filter=enrollments/any(e: e/offer/section/code eq 'banda' and lastName ne null)&$orderby=due desc",
        )
        .unwrap();
        assert!(c.sql.contains("coalesce(sum("));
        assert!(c.sql.contains("exists (select 1 from enrollment"));
        assert_eq!(c.kinds, [Kind::Text, Kind::Money]);
        assert_eq!(
            c.permissions,
            [
                crate::permissions::PERSON_READ,
                crate::permissions::PAYMENT_RECORD
            ]
        );
    }

    #[test]
    fn colonne_calcolate_al_loro_posto_e_ricerca() {
        let c = sql("fiscalSeries?$select=kind,'Dal numero',year as Esercizio&$compute=documents/aggregate(progressive with min) as 'Dal numero'&$search='2026'&$orderby='Dal numero' desc,kind").unwrap();
        assert_eq!(c.headers, ["Tipo", "Dal numero", "Esercizio"]);
        assert!(c.sql.contains("strpos(lower(concat_ws("));
        assert!(
            c.sql.contains("array_position(array["),
            "i tipi nell'ordine del catalogo"
        );
        assert_eq!(
            c.permissions,
            [crate::permissions::PAYMENT_RECORD],
            "la struttura dell'ente non chiede altro"
        );
    }

    /// Ogni insieme si compila da solo, con tutti i suoi campi e i collegamenti a una riga.
    #[test]
    fn ogni_insieme_si_compila() {
        for e in entities().filter(|e| e.root) {
            let mut paths: Vec<String> = e.fields.iter().map(|f| f.name.to_owned()).collect();
            for n in e.navs.iter().filter(|n| !n.many) {
                let target = entity(n.target).unwrap();
                paths.extend(
                    target
                        .fields
                        .iter()
                        .map(|f| format!("{}/{}", n.name, f.name)),
                );
            }
            let text = format!("{}?$select={}&$search='x'", e.name, paths.join(","));
            assert_eq!(detail(sql(&text)), "ok", "{}", e.name);
        }
    }

    #[test]
    fn errori_comprensibili() {
        assert!(detail(sql("persone")).contains("insieme sconosciuto"));
        assert!(
            detail(sql("charges")).contains("insieme sconosciuto"),
            "solo dai collegamenti"
        );
        assert!(detail(sql("persons?$select=enrollments/status")).contains("any"));
        assert!(detail(sql("persons?$select=nome")).contains("nessun campo «nome»"));
        assert!(
            detail(sql("memberships?$select=admitted")).contains("simili: admittedOn"),
            "i campi dal nome simile"
        );
        assert!(detail(sql("persons?$filter=age eq 'dieci'")).contains("un numero"));
        assert!(detail(sql("persons?$filter=birthDate gt '2020-01-01'")).contains("data"));
        assert!(detail(sql("persons?$filter=lastName")).contains("condizione"));
        assert!(detail(sql("enrollments?$select=offer")).contains("collegamento"));
        assert!(
            detail(sql(
                "persons?$compute=payments/aggregate(method with sum) as x"
            ))
            .contains("sum")
        );
    }
}
