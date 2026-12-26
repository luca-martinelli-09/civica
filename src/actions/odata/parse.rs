//! Lettura del testo OData: `insieme?$select=…&$filter=…&$search=…&$compute=…&$orderby=…&$top=…`.
//! Il sottoinsieme della specifica (OData 4.01, parte 2 «URL Conventions», ed estensione
//! «Data Aggregation» per `aggregate`) che serve alle esportazioni; il resto è un errore chiaro.
//! In più della specifica, l'intestazione di una colonna: `$select=birthDate as 'Nato il'`, e i nomi
//! fra apici per le colonne calcolate (`… as 'Da pagare'`).

use chrono::NaiveDate;
use serde::Serialize;

use crate::error::AppError;

/// Una richiesta letta, già controllata nella forma ma non ancora nei campi.
#[derive(Clone, Debug, Default, PartialEq, Serialize, utoipa::ToSchema)]
pub struct Query {
    /// Insieme di partenza (`persons`, `enrollments`…).
    pub entity: String,
    /// Le colonne, in ordine; anche quelle calcolate, col loro nome (se no vanno in fondo).
    pub select: Vec<Column>,
    /// Colonne calcolate, con il loro nome.
    #[schema(value_type = Vec<Object>)]
    pub compute: Vec<Computed>,
    #[schema(value_type = Option<Object>)]
    pub filter: Option<Expr>,
    /// Testo cercato nelle colonne scelte e nei campi principali dell'insieme.
    pub search: Option<String>,
    #[schema(value_type = Vec<Object>)]
    pub orderby: Vec<Order>,
    pub top: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, utoipa::ToSchema)]
#[schema(as = QueryColumn)]
pub struct Column {
    /// Percorso del campo (`lastName`, `offer/section/name`) o nome di una colonna calcolata.
    pub path: Vec<String>,
    /// L'intestazione scelta; senza, quella del catalogo.
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Computed {
    pub expr: Expr,
    pub alias: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Order {
    pub expr: Expr,
    pub desc: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Expr {
    Path {
        path: Vec<String>,
    },
    Lit {
        value: Lit,
    },
    Not {
        expr: Box<Expr>,
    },
    /// `eq ne gt ge lt le and or add sub`.
    Bin {
        op: String,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    In {
        expr: Box<Expr>,
        values: Vec<Lit>,
    },
    /// `contains`, `startswith`, `endswith`, `tolower`, `toupper`, `year`, `month`, `day`, `now`.
    Call {
        name: String,
        args: Vec<Expr>,
    },
    /// `nav/any(x: …)`, `nav/all(x: …)`, `nav/any()`.
    Lambda {
        nav: Vec<String>,
        all: bool,
        var: Option<String>,
        body: Option<Box<Expr>>,
    },
    /// `nav[/$filter(…)]/$count` o `nav[/$filter(…)]/aggregate(prop with sum)`.
    Aggregate {
        nav: Vec<String>,
        filter: Option<Box<Expr>>,
        func: String,
        prop: Option<Vec<String>>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case", tag = "type", content = "value")]
pub enum Lit {
    Null,
    Bool(bool),
    /// Numero com'è scritto (anche decimale).
    Number(String),
    Text(String),
    Date(NaiveDate),
    /// `duration'P30D'`: solo giorni.
    Days(i64),
}

fn err(option: &str, at: usize, why: impl std::fmt::Display) -> AppError {
    AppError::ExportInvalid(format!("{option}, carattere {}: {why}", at + 1))
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ident(String),
    Str(String),
    Num(String),
    Date(NaiveDate),
    Days(i64),
    Sym(char),
}

fn tokens(option: &str, s: &str) -> Result<Vec<(Tok, usize)>, AppError> {
    let c: Vec<char> = s.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < c.len() {
        let start = i;
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if "()/,:".contains(ch) {
            out.push((Tok::Sym(ch), start));
            i += 1;
        } else if ch == '\'' {
            let mut text = String::new();
            i += 1;
            loop {
                match c.get(i) {
                    None => return Err(err(option, start, "testo senza l'apice di chiusura")),
                    Some('\'') if c.get(i + 1) == Some(&'\'') => {
                        text.push('\'');
                        i += 2;
                    }
                    Some('\'') => {
                        i += 1;
                        break;
                    }
                    Some(&x) => {
                        text.push(x);
                        i += 1;
                    }
                }
            }
            out.push((Tok::Str(text), start));
        } else if ch.is_ascii_digit()
            || (ch == '-' && c.get(i + 1).is_some_and(char::is_ascii_digit))
        {
            i += 1;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' || c[i] == '-') {
                i += 1;
            }
            let word: String = c[start..i].iter().collect();
            if word.len() == 10 && word.as_bytes()[4] == b'-' {
                let d = NaiveDate::parse_from_str(&word, "%Y-%m-%d")
                    .map_err(|_| err(option, start, format!("data non valida: {word}")))?;
                out.push((Tok::Date(d), start));
            } else if word[1..].contains('-') || word.parse::<f64>().is_err() {
                return Err(err(option, start, format!("numero non valido: {word}")));
            } else {
                out.push((Tok::Num(word), start));
            }
        } else if ch.is_alphabetic() || ch == '_' || ch == '$' {
            i += 1;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            let word: String = c[start..i].iter().collect();
            // letterale con tipo: duration'P30D'
            if word == "duration" && c.get(i) == Some(&'\'') {
                let end = c[i + 1..]
                    .iter()
                    .position(|&x| x == '\'')
                    .ok_or_else(|| err(option, start, "durata senza l'apice di chiusura"))?;
                let text: String = c[i + 1..i + 1 + end].iter().collect();
                let days = text
                    .strip_prefix('P')
                    .and_then(|t| t.strip_suffix('D'))
                    .and_then(|n| n.parse::<i64>().ok())
                    .ok_or_else(|| err(option, start, "durata in giorni, come duration'P30D'"))?;
                out.push((Tok::Days(days), start));
                i += end + 2;
            } else {
                out.push((Tok::Ident(word), start));
            }
        } else {
            return Err(err(option, start, format!("carattere inatteso «{ch}»")));
        }
    }
    Ok(out)
}

struct P<'a> {
    option: &'a str,
    toks: Vec<(Tok, usize)>,
    at: usize,
    end: usize,
    depth: usize,
}

/// Espressioni una dentro l'altra, operatori in fila e colonne al massimo: ognuno è una chiamata
/// ricorsiva o una colonna di tutte le righe, e un testo senza tetto fermerebbe il server.
const MAX_NESTING: usize = 30;
const MAX_OPERATORS: usize = 300;
const MAX_COLUMNS: usize = 150;

const COMPARE: [&str; 6] = ["eq", "ne", "gt", "ge", "lt", "le"];

impl P<'_> {
    fn new<'a>(option: &'a str, s: &str) -> Result<P<'a>, AppError> {
        let toks = tokens(option, s)?;
        let operator = |t: &Tok| matches!(t, Tok::Ident(w) if ["and", "or", "add", "sub"].contains(&w.as_str()));
        if let Some((_, at)) = toks.iter().filter(|t| operator(&t.0)).nth(MAX_OPERATORS) {
            return Err(err(option, *at, "troppe condizioni"));
        }
        Ok(P {
            option,
            toks,
            at: 0,
            end: s.chars().count(),
            depth: 0,
        })
    }
    fn pos(&self) -> usize {
        self.toks.get(self.at).map_or(self.end, |t| t.1)
    }
    fn fail<T>(&self, why: impl std::fmt::Display) -> Result<T, AppError> {
        Err(err(self.option, self.pos(), why))
    }
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at).map(|t| &t.0)
    }
    fn word(&self) -> Option<&str> {
        match self.peek() {
            Some(Tok::Ident(w)) => Some(w),
            _ => None,
        }
    }
    fn eat_sym(&mut self, s: char) -> bool {
        if self.peek() == Some(&Tok::Sym(s)) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, s: char) -> Result<(), AppError> {
        if self.eat_sym(s) {
            Ok(())
        } else {
            self.fail(format!("atteso «{s}»"))
        }
    }
    fn eat_word(&mut self, w: &str) -> bool {
        if self.word() == Some(w) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn ident(&mut self) -> Result<String, AppError> {
        match self.word() {
            Some(w) if !w.starts_with('$') => {
                let w = w.to_owned();
                self.at += 1;
                Ok(w)
            }
            _ => self.fail("atteso un nome di campo"),
        }
    }
    fn done(&self) -> Result<(), AppError> {
        if self.at < self.toks.len() {
            self.fail("testo in più")
        } else {
            Ok(())
        }
    }

    /// Un'espressione dentro un'altra (parentesi, argomenti, lambda, `not`): si contano, perché
    /// ognuna occupa lo stack qui e nella compilazione.
    fn or(&mut self) -> Result<Expr, AppError> {
        self.nested(Self::or_list)
    }
    fn nested(&mut self, part: fn(&mut Self) -> Result<Expr, AppError>) -> Result<Expr, AppError> {
        if self.depth >= MAX_NESTING {
            return self.fail("troppe espressioni una dentro l'altra");
        }
        self.depth += 1;
        let out = part(self);
        self.depth -= 1;
        out
    }
    fn or_list(&mut self) -> Result<Expr, AppError> {
        let mut left = self.and()?;
        while self.eat_word("or") {
            let right = self.and()?;
            left = bin("or", left, right);
        }
        Ok(left)
    }
    fn and(&mut self) -> Result<Expr, AppError> {
        let mut left = self.unary()?;
        while self.eat_word("and") {
            let right = self.unary()?;
            left = bin("and", left, right);
        }
        Ok(left)
    }
    fn unary(&mut self) -> Result<Expr, AppError> {
        if self.eat_word("not") {
            return Ok(Expr::Not {
                expr: Box::new(self.nested(Self::unary)?),
            });
        }
        self.compare()
    }
    fn compare(&mut self) -> Result<Expr, AppError> {
        let left = self.additive()?;
        if let Some(op) = self
            .word()
            .filter(|w| COMPARE.contains(w))
            .map(str::to_owned)
        {
            self.at += 1;
            let right = self.additive()?;
            return Ok(bin(&op, left, right));
        }
        if self.eat_word("in") {
            self.expect('(')?;
            let mut values = vec![];
            loop {
                values.push(self.literal()?);
                if !self.eat_sym(',') {
                    break;
                }
            }
            self.expect(')')?;
            return Ok(Expr::In {
                expr: Box::new(left),
                values,
            });
        }
        Ok(left)
    }
    fn additive(&mut self) -> Result<Expr, AppError> {
        let mut left = self.primary()?;
        while let Some(op) = self
            .word()
            .filter(|w| ["add", "sub"].contains(w))
            .map(str::to_owned)
        {
            self.at += 1;
            let right = self.primary()?;
            left = bin(&op, left, right);
        }
        Ok(left)
    }
    fn literal(&mut self) -> Result<Lit, AppError> {
        let lit = match self.peek().cloned() {
            Some(Tok::Str(s)) => Lit::Text(s),
            Some(Tok::Num(n)) => Lit::Number(n),
            Some(Tok::Date(d)) => Lit::Date(d),
            Some(Tok::Days(d)) => Lit::Days(d),
            Some(Tok::Ident(w)) if w == "true" || w == "false" => Lit::Bool(w == "true"),
            Some(Tok::Ident(w)) if w == "null" => Lit::Null,
            _ => return self.fail("atteso un valore"),
        };
        self.at += 1;
        Ok(lit)
    }
    fn primary(&mut self) -> Result<Expr, AppError> {
        if self.eat_sym('(') {
            let e = self.or()?;
            self.expect(')')?;
            return Ok(e);
        }
        match self.peek() {
            Some(Tok::Ident(w)) if !["true", "false", "null"].contains(&w.as_str()) => {}
            _ => {
                return Ok(Expr::Lit {
                    value: self.literal()?,
                });
            }
        }
        let first = self.ident()?;
        if self.eat_sym('(') {
            let mut args = vec![];
            if !self.eat_sym(')') {
                loop {
                    args.push(self.or()?);
                    if !self.eat_sym(',') {
                        break;
                    }
                }
                self.expect(')')?;
            }
            return Ok(Expr::Call { name: first, args });
        }
        self.path_rest(vec![first])
    }
    /// Il seguito di un percorso: altri segmenti, `any`/`all`, `$filter(…)`, `$count`, `aggregate(…)`.
    fn path_rest(&mut self, mut path: Vec<String>) -> Result<Expr, AppError> {
        let mut filter = None;
        while self.eat_sym('/') {
            match self.word() {
                Some("any") | Some("all")
                    if self.toks.get(self.at + 1).map(|t| &t.0) == Some(&Tok::Sym('(')) =>
                {
                    let all = self.word() == Some("all");
                    self.at += 2;
                    if filter.is_some() {
                        return self
                            .fail("$filter e any/all insieme: metti la condizione nella lambda");
                    }
                    if self.eat_sym(')') {
                        if all {
                            return self.fail("all vuole una condizione");
                        }
                        return Ok(Expr::Lambda {
                            nav: path,
                            all,
                            var: None,
                            body: None,
                        });
                    }
                    let var = self.ident()?;
                    self.expect(':')?;
                    let body = self.or()?;
                    self.expect(')')?;
                    return Ok(Expr::Lambda {
                        nav: path,
                        all,
                        var: Some(var),
                        body: Some(Box::new(body)),
                    });
                }
                Some("$filter") => {
                    self.at += 1;
                    self.expect('(')?;
                    filter = Some(Box::new(self.or()?));
                    self.expect(')')?;
                }
                Some("$count") => {
                    self.at += 1;
                    return Ok(Expr::Aggregate {
                        nav: path,
                        filter,
                        func: "count".into(),
                        prop: None,
                    });
                }
                Some("aggregate") => {
                    self.at += 1;
                    self.expect('(')?;
                    let mut prop = vec![self.ident()?];
                    while self.eat_sym('/') {
                        prop.push(self.ident()?);
                    }
                    if !self.eat_word("with") {
                        return self.fail("atteso «with»");
                    }
                    let func = self.ident()?;
                    if !["sum", "min", "max", "average", "countdistinct"].contains(&func.as_str()) {
                        return self.fail("funzioni: sum, min, max, average, countdistinct");
                    }
                    // `as alias` dentro aggregate: il nome lo dà già $compute
                    if self.eat_word("as") {
                        self.ident()?;
                    }
                    self.expect(')')?;
                    return Ok(Expr::Aggregate {
                        nav: path,
                        filter,
                        func,
                        prop: Some(prop),
                    });
                }
                _ if filter.is_some() => {
                    return self.fail("dopo $filter(…) atteso $count o aggregate(…)");
                }
                _ => path.push(self.ident()?),
            }
        }
        if filter.is_some() {
            return self.fail("dopo $filter(…) atteso $count o aggregate(…)");
        }
        Ok(Expr::Path { path })
    }
    /// Un nome di colonna: un identificatore, o un testo qualunque fra apici.
    fn name(&mut self) -> Result<String, AppError> {
        match self.peek().cloned() {
            Some(Tok::Str(s)) if !s.trim().is_empty() => {
                self.at += 1;
                Ok(s)
            }
            _ => self.ident(),
        }
    }
    fn column(&mut self) -> Result<Column, AppError> {
        let path = match self.peek() {
            Some(Tok::Str(_)) => vec![self.name()?],
            _ => self.path()?,
        };
        let name = if self.eat_word("as") {
            Some(self.name()?)
        } else {
            None
        };
        Ok(Column { path, name })
    }
    fn path(&mut self) -> Result<Vec<String>, AppError> {
        let mut path = vec![self.ident()?];
        while self.eat_sym('/') {
            path.push(self.ident()?);
        }
        Ok(path)
    }
}

fn bin(op: &str, left: Expr, right: Expr) -> Expr {
    Expr::Bin {
        op: op.into(),
        left: Box::new(left),
        right: Box::new(right),
    }
}

/// Le opzioni separate da `&`, fuori dai testi fra apici.
fn options(s: &str) -> Vec<&str> {
    let (mut out, mut start, mut quoted) = (vec![], 0, false);
    for (i, ch) in s.char_indices() {
        match ch {
            '\'' => quoted = !quoted,
            '&' if !quoted => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

/// Massimo di righe di un'esportazione.
pub const MAX_ROWS: u32 = 50_000;

/// Legge il testo di una richiesta.
pub fn parse(text: &str) -> Result<Query, AppError> {
    let text = text.trim().trim_start_matches('/');
    let (entity, rest) = text.split_once('?').unwrap_or((text, ""));
    let entity = entity.trim();
    if entity.is_empty() || !entity.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(AppError::ExportInvalid(
            "la richiesta comincia con l'insieme, es. persons?$select=lastName".into(),
        ));
    }
    let mut q = Query {
        entity: entity.into(),
        ..Default::default()
    };
    let mut seen = vec![];
    for opt in options(rest)
        .into_iter()
        .map(str::trim)
        .filter(|o| !o.is_empty())
    {
        let (name, value) = opt.split_once('=').unwrap_or((opt, ""));
        let name = name.trim();
        if seen.contains(&name) {
            return Err(AppError::ExportInvalid(format!("{name} ripetuto")));
        }
        seen.push(name);
        let mut p = P::new(name, value)?;
        match name {
            "$select" => loop {
                q.select.push(p.column()?);
                if !p.eat_sym(',') {
                    break;
                }
            },
            "$compute" => loop {
                let expr = p.or()?;
                if !p.eat_word("as") {
                    return p.fail("atteso «as nome»");
                }
                let alias = p.name()?;
                q.compute.push(Computed { expr, alias });
                if !p.eat_sym(',') {
                    break;
                }
            },
            "$filter" => q.filter = Some(p.or()?),
            "$search" => match p.peek().cloned() {
                Some(Tok::Str(s)) => {
                    q.search = Some(s).filter(|s| !s.trim().is_empty());
                    p.at += 1;
                }
                _ => return p.fail("atteso un testo fra apici"),
            },
            "$orderby" => loop {
                let expr = p.or()?;
                let desc = p.eat_word("desc");
                if !desc {
                    p.eat_word("asc");
                }
                q.orderby.push(Order { expr, desc });
                if !p.eat_sym(',') {
                    break;
                }
            },
            "$top" => match p.peek() {
                Some(Tok::Num(n)) => {
                    let n = n.parse::<u32>().ok().filter(|n| (1..=MAX_ROWS).contains(n));
                    q.top = Some(n.ok_or_else(|| {
                        AppError::ExportInvalid(format!("$top: da 1 a {MAX_ROWS}"))
                    })?);
                    p.at += 1;
                }
                _ => return p.fail("atteso un numero"),
            },
            // il totale c'è sempre
            "$count" => {
                if !(p.eat_word("true") || p.eat_word("false")) {
                    return p.fail("atteso true o false");
                }
            }
            _ => {
                return Err(AppError::ExportInvalid(format!(
                    "opzione non supportata: {name} (si usano $select, $filter, $search, $compute, $orderby, $top, $count)"
                )));
            }
        }
        p.done()?;
    }
    if q.select.len() + q.compute.len() > MAX_COLUMNS {
        return Err(AppError::ExportInvalid(format!(
            "al massimo {MAX_COLUMNS} colonne"
        )));
    }
    Ok(q)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detail(e: AppError) -> String {
        match e {
            AppError::ExportInvalid(d) => d,
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn richiesta_completa() {
        let q = parse(
            "persons?$select=lastName,offer/section/name&$filter=age lt 18 and enrollments/any(e: e/offer/season/code eq '2026/27') and not payments/any(p: p/receivedOn ge now() sub duration'P30D')\n&$compute=installments/$filter(status eq 'overdue')/aggregate(open with sum as due) as due, enrollments/$count as courses&$orderby=lastName desc, firstName&$top=500",
        )
        .unwrap();
        assert_eq!(q.entity, "persons");
        assert_eq!(q.select[1].path, ["offer", "section", "name"]);
        assert_eq!(q.compute[1].alias, "courses");
        assert!(
            matches!(&q.compute[0].expr, Expr::Aggregate { func, filter: Some(_), .. } if func == "sum")
        );
        assert!(q.orderby[0].desc && !q.orderby[1].desc);
        assert_eq!(q.top, Some(500));
        let Some(Expr::Bin { op, .. }) = &q.filter else {
            panic!()
        };
        assert_eq!(op, "and");
    }

    #[test]
    fn richieste_senza_fine_rifiutate() {
        let filter = |f: String| parse(&format!("persons?$filter={f}"));
        for f in [
            "(".repeat(50_000),
            "not ".repeat(50_000) + "active",
            "f(".repeat(50_000),
            "a/any(x: ".repeat(50_000),
            "a/$filter(".repeat(50_000),
            vec!["age lt 1"; 50_000].join(" or "),
        ] {
            assert!(filter(f).is_err());
        }
        assert!(filter(format!("{}age lt 1{}", "(".repeat(20), ")".repeat(20))).is_ok());
        assert!(filter(vec!["age lt 1"; 200].join(" or ")).is_ok());
        assert!(parse(&format!("persons?$select={}", vec!["id"; 1000].join(","))).is_err());
    }

    #[test]
    fn testi_con_apici_e_e_commerciale() {
        let q = parse("persons?$filter=lastName eq 'D''Angelo & figli'").unwrap();
        let Some(Expr::Bin { right, .. }) = q.filter else {
            panic!()
        };
        assert_eq!(
            *right,
            Expr::Lit {
                value: Lit::Text("D'Angelo & figli".into())
            }
        );
    }

    #[test]
    fn intestazioni_scelte_e_ricerca() {
        let q = parse("persons?$select=birthDate as 'Nato il','N. rate'&$compute=installments/$count as 'N. rate'&$search='l''Aquila & c.'").unwrap();
        assert_eq!(q.select[0].name.as_deref(), Some("Nato il"));
        assert_eq!(q.select[1].path, ["N. rate"]);
        assert_eq!(q.compute[0].alias, "N. rate");
        assert_eq!(q.search.as_deref(), Some("l'Aquila & c."));
        assert!(detail(parse("persons?$search=rossi").unwrap_err()).contains("apici"));
    }

    #[test]
    fn errori_con_la_posizione() {
        assert_eq!(
            detail(parse("persons?$filter=age lt").unwrap_err()),
            "$filter, carattere 7: atteso un valore"
        );
        assert!(detail(parse("persons?$expand=x").unwrap_err()).contains("$expand"));
        assert!(detail(parse("persons?$filter=name eq 'x").unwrap_err()).contains("apice"));
        assert!(detail(parse("persons?$top=0").unwrap_err()).contains("$top"));
        assert!(detail(parse("?$top=1").unwrap_err()).contains("insieme"));
        assert!(
            detail(parse("persons?$filter=birthDate eq 2026-13-01").unwrap_err()).contains("data")
        );
    }
}
