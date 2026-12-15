//! Il catalogo degli elenchi da scaricare (persone, soci, prima nota, detrazioni…), ognuno con i
//! suoi filtri. Ogni elenco si costruisce come lo costruiva la sua pagina, poi qui si cerca un testo
//! in tutte le colonne, si ordina per una colonna e si tengono le colonne scelte, nell'ordine
//! scelto. Le colonne si riconoscono dall'intestazione. Lo usano le esportazioni dalla pagina degli
//! elenchi e quelle salvate (`exports`).

use std::cmp::Ordering;

use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::permissions::{INJURY_MANAGE, LEDGER_MANAGE, PAYMENT_RECORD, PERSON_READ};
use crate::support::time::to_naive;
use crate::tabular::{Cell, Table};

/// I filtri di tutti gli elenchi: ognuno usa i suoi (`ListInfo.filters`).
#[laravel::query]
#[derive(Serialize, Default, Clone, utoipa::IntoParams, utoipa::ToSchema)]
#[into_params(parameter_in = Query)]
pub struct ListParams {
    pub legal_entity_id: Option<Uuid>,
    pub section_id: Option<Uuid>,
    pub season_id: Option<Uuid>,
    pub space_id: Option<Uuid>,
    pub affiliation_body_id: Option<Uuid>,
    pub cash_account_id: Option<Uuid>,
    pub tag_id: Option<Uuid>,
    pub cost_center_id: Option<Uuid>,
    /// Tipo di movimento della prima nota (`payment`, `expense`…).
    pub source: Option<String>,
    /// Prima nota: `in` entrate, `out` uscite, `transfer` giroconti.
    pub direction: Option<String>,
    /// Prima nota: metodo di pagamento (`cash`, `pos`…).
    pub method: Option<String>,
    /// Prima nota: i movimenti di questo soggetto.
    pub party_id: Option<Uuid>,
    /// Prima nota: gli incassi di addebiti con questa voce d'entrata (`RevenueCategory.code`).
    pub category: Option<String>,
    /// Prima nota: importo minimo in centesimi (valore assoluto).
    pub amount_min: Option<i64>,
    /// Prima nota: importo massimo in centesimi (valore assoluto).
    pub amount_max: Option<i64>,
    /// Prima nota: abbinati (o no) a una riga dell'estratto conto.
    pub matched: Option<bool>,
    /// Prima nota: incassi con (o senza) ricevuta o fattura.
    pub has_document: Option<bool>,
    #[param(value_type = Option<NaiveDate>)]
    #[schema(value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    #[param(value_type = Option<NaiveDate>)]
    #[schema(value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
    pub year: Option<i32>,
    pub relationship_type_id: Option<Uuid>,
    /// Rapporti: aggiunge gli incarichi dello staff classificati da volontario.
    pub volunteer_engagements: Option<bool>,
    /// RASD: solo le righe già comunicate (sì) o ancora da comunicare (no).
    pub notified: Option<bool>,
    /// Testo cercato in tutte le colonne (nella prima nota, anche come nella sua pagina).
    pub q: Option<String>,
    /// Intestazioni delle colonne da tenere, in ordine, separate da `|`; vuoto = tutte.
    pub columns: Option<String>,
    /// Intestazione della colonna per l'ordine; `-` davanti per l'ordine inverso. Nella prima nota
    /// anche l'ordine della sua pagina (`date`, `subject`, `description`, `account`, `amount`).
    pub sort: Option<String>,
}

/// Un elenco del catalogo.
pub(crate) struct List {
    pub(crate) code: &'static str,
    pub(crate) label: &'static str,
    pub(crate) permission: &'static str,
    /// `legal_entity`, `section`, `season`, `event`, `space`, `affiliation_body`, `cash_account`,
    /// `tag`, `cost_center`, `source`, `period` (dal–al), `year`, `relationship_type`,
    /// `volunteer_engagements` (sì/no); per la prima nota anche `direction`, `method`, `party`,
    /// `category`, `amount` (min–max), `matched` e `has_document` (sì/no);
    /// per il RASD `notified` (sì/no).
    pub(crate) filters: &'static [&'static str],
    pub(crate) required: &'static [&'static str],
}

pub(crate) const LISTS: &[List] = &[
    List {
        code: "people",
        label: "Persone",
        permission: PERSON_READ,
        filters: &[],
        required: &[],
    },
    List {
        code: "parties",
        label: "Anagrafica (persone e organizzazioni)",
        permission: PERSON_READ,
        filters: &[],
        required: &[],
    },
    List {
        code: "members",
        label: "Soci attivi",
        permission: PERSON_READ,
        filters: &["legal_entity"],
        required: &[],
    },
    List {
        code: "members_book",
        label: "Libro soci",
        permission: PERSON_READ,
        filters: &["legal_entity"],
        required: &["legal_entity"],
    },
    List {
        code: "enrolled",
        label: "Iscritti",
        permission: PERSON_READ,
        filters: &["section", "season"],
        required: &[],
    },
    List {
        code: "cards",
        label: "Tessere per ente di affiliazione",
        permission: PERSON_READ,
        filters: &["affiliation_body", "season"],
        required: &["affiliation_body"],
    },
    List {
        code: "movements",
        label: "Prima nota",
        permission: LEDGER_MANAGE,
        filters: &[
            "period",
            "legal_entity",
            "cash_account",
            "tag",
            "cost_center",
            "source",
            "direction",
            "method",
            "party",
            "category",
            "amount",
            "matched",
            "has_document",
        ],
        required: &[],
    },
    List {
        code: "deductions",
        label: "Detrazioni",
        permission: PERSON_READ,
        filters: &["year", "legal_entity"],
        required: &[],
    },
    List {
        code: "section_revenue",
        label: "Incassi per sezione",
        permission: PAYMENT_RECORD,
        filters: &["legal_entity", "period"],
        required: &["legal_entity", "period"],
    },
    List {
        code: "fiscal_documents",
        label: "Ricevute e fatture",
        permission: PAYMENT_RECORD,
        filters: &["legal_entity", "period"],
        required: &["period"],
    },
    List {
        code: "fiscal_series",
        label: "Serie di ricevute e fatture",
        permission: PAYMENT_RECORD,
        filters: &["legal_entity", "period"],
        required: &["period"],
    },
    List {
        code: "relationships",
        label: "Rapporti",
        permission: PERSON_READ,
        filters: &[
            "relationship_type",
            "section",
            "period",
            "volunteer_engagements",
        ],
        required: &[],
    },
    List {
        code: "bookings",
        label: "Prenotazioni",
        permission: PAYMENT_RECORD,
        filters: &["space", "period"],
        required: &["space", "period"],
    },
    List {
        code: "rasd_cards",
        label: "RASD: tesserati",
        permission: PERSON_READ,
        filters: &["season", "notified"],
        required: &[],
    },
    List {
        code: "rasd_activities",
        label: "RASD: attività",
        permission: PERSON_READ,
        filters: &["season", "notified"],
        required: &[],
    },
    List {
        code: "rasd_workers",
        label: "RASD: collaboratori",
        permission: PERSON_READ,
        filters: &["season", "notified"],
        required: &[],
    },
    List {
        code: "injuries",
        label: "Registro infortuni",
        permission: INJURY_MANAGE,
        filters: &["period"],
        required: &[],
    },
];

fn invalid(why: impl Into<String>) -> AppError {
    AppError::ExportInvalid(why.into())
}

/// L'elenco del catalogo con quel codice.
pub(crate) fn info(code: &str) -> Result<&'static List, AppError> {
    LISTS
        .iter()
        .find(|l| l.code == code)
        .ok_or_else(|| invalid("elenco"))
}

/// L'elenco costruito con i suoi filtri, senza ricerca, ordine e scelta delle colonne. `current`
/// manca quando lo prepara il worker: allora le persone escono senza campi personalizzati.
pub(crate) async fn build(
    current: Option<&CurrentAccount>,
    locale: &str,
    code: &str,
    p: &ListParams,
) -> Result<Table, AppError> {
    let list = info(code)?;
    // l'elenco dice al web quali filtri chiedere; ogni lista li ricontrolla anche dove li usa
    let required = |r: &str| invalid(format!("filtro obbligatorio: {r}"));
    for r in list.required {
        let missing = match *r {
            "legal_entity" => p.legal_entity_id.is_none(),
            "affiliation_body" => p.affiliation_body_id.is_none(),
            "space" => p.space_id.is_none(),
            "period" => p.from.is_none() || p.to.is_none(),
            _ => false,
        };
        if missing {
            return Err(required(r));
        }
    }
    let last_year = crate::tenancy::today().await?.year() - 1;
    let (from, to) = (p.from.map(to_naive), p.to.map(to_naive));
    match code {
        "people" => {
            crate::actions::person_io::people_table(current, locale, Some("*"), None, None).await
        }
        "parties" => parties_table().await,
        "members" | "enrolled" => scoped(code, p).await,
        "members_book" => {
            crate::actions::memberships::members_book_table(
                locale,
                p.legal_entity_id.ok_or_else(|| required("legal_entity"))?,
                None,
            )
            .await
        }
        "cards" => {
            crate::actions::affiliations::cards_table(
                locale,
                p.affiliation_body_id
                    .ok_or_else(|| required("affiliation_body"))?,
                p.season_id,
            )
            .await
        }
        "movements" => {
            let q = crate::actions::ledger::MovementQuery {
                from: p.from,
                to: p.to,
                legal_entity_id: p.legal_entity_id,
                cash_account_id: p.cash_account_id,
                tag_id: p.tag_id,
                cost_center_id: p.cost_center_id,
                source: p.source.clone(),
                direction: p.direction.clone(),
                method: p.method.clone(),
                party_id: p.party_id,
                category: p.category.clone(),
                amount_min: p.amount_min,
                amount_max: p.amount_max,
                matched: p.matched,
                has_document: p.has_document,
                q: p.q.clone(),
                // l'ordine della pagina della prima nota; un'intestazione la ordina `shape`
                sort: p.sort.clone().filter(|s| {
                    !crate::actions::ledger::MOVEMENT_HEADERS.contains(&s.trim_start_matches('-'))
                }),
                ..Default::default()
            };
            crate::actions::ledger::movements_table(locale, &q).await
        }
        "deductions" => {
            crate::actions::fiscal::tax_summary_table(
                locale,
                p.year.unwrap_or(last_year),
                p.legal_entity_id,
            )
            .await
        }
        "section_revenue" => {
            crate::actions::section_revenue::revenue_table(
                locale,
                p.legal_entity_id.ok_or_else(|| required("legal_entity"))?,
                from.ok_or_else(|| required("period"))?,
                to.ok_or_else(|| required("period"))?,
            )
            .await
        }
        "fiscal_documents" | "fiscal_series" => {
            let from = from.ok_or_else(|| required("period"))?;
            let to = to.ok_or_else(|| required("period"))?;
            if code == "fiscal_series" {
                crate::actions::fiscal_register::series_table(p.legal_entity_id, from, to).await
            } else {
                crate::actions::fiscal_register::documents_table(p.legal_entity_id, from, to).await
            }
        }
        "relationships" => {
            let f = crate::actions::relationships::RelationshipFilter {
                type_id: p.relationship_type_id,
                section_id: p.section_id,
                from,
                to,
                volunteer_engagements: p.volunteer_engagements.unwrap_or(false),
            };
            crate::actions::relationships::relationships_table(current, locale, &f).await
        }
        "bookings" => {
            // il periodo va dall'inizio del primo giorno alla fine dell'ultimo, ora italiana
            let rome = |day: NaiveDate| {
                day.and_time(chrono::NaiveTime::MIN)
                    .and_local_timezone(chrono_tz::Europe::Rome)
                    .earliest()
                    .map(|t| t.to_utc())
                    .ok_or_else(|| invalid("periodo"))
            };
            let to = to
                .ok_or_else(|| required("period"))?
                .succ_opt()
                .ok_or_else(|| invalid("periodo"))?;
            crate::actions::bookings::bookings_table(
                locale,
                p.space_id.ok_or_else(|| required("space"))?,
                rome(from.ok_or_else(|| required("period"))?)?,
                rome(to)?,
            )
            .await
        }
        "rasd_cards" | "rasd_activities" | "rasd_workers" => {
            use crate::actions::rasd::{RasdFilter, RasdKind};
            let kind = match code {
                "rasd_cards" => RasdKind::Cards,
                "rasd_activities" => RasdKind::Activities,
                _ => RasdKind::Workers,
            };
            let filter = RasdFilter {
                season_id: p.season_id,
                notified: p.notified,
            };
            crate::actions::rasd::table(locale, kind, filter).await
        }
        "injuries" => crate::actions::injuries::injuries_table(locale, from, to).await,
        _ => Err(invalid("elenco")),
    }
}

/// Colonne di soci attivi e iscritti: codice, intestazione, data o testo.
type Column = (&'static str, &'static str, bool);

// soci persone ed enti: per un ente il nome sta in «Cognome» (le esportazioni salvate scelgono le
// colonne per intestazione), più partita IVA e rappresentante
const MEMBER_COLUMNS: &[Column] = &[
    ("kind", "Tipo", false),
    ("last_name", "Cognome", false),
    ("first_name", "Nome", false),
    ("tax_code", "Codice fiscale", false),
    ("vat_number", "Partita IVA", false),
    ("birth_date", "Nascita", true),
    ("city", "Comune", false),
    ("email", "Email", false),
    ("representative", "Rappresentante", false),
    ("member_number", "Numero socio", false),
    ("category", "Categoria", false),
    ("admitted_on", "Ammesso il", true),
    ("entity", "Ente", false),
];

const ENROLLED_COLUMNS: &[Column] = &[
    ("last_name", "Cognome", false),
    ("first_name", "Nome", false),
    ("tax_code", "Codice fiscale", false),
    ("birth_date", "Nascita", true),
    ("city", "Comune", false),
    ("email", "Email", false),
    ("offer", "Attività", false),
    ("section", "Sezione", false),
    ("season", "Stagione", false),
    ("status", "Stato", false),
    ("enrolled_on", "Iscritto il", true),
];

const PERSON: &str = "p.last_name, p.first_name, p.tax_code, p.birth_date, p.city, p.email";

/// Soci attivi (per ente) e iscritti con il posto (per sezione e stagione): attivi, in prova o
/// sospesi, quelli che l'assicurazione copre.
async fn scoped(code: &str, p: &ListParams) -> Result<Table, AppError> {
    let (columns, sql) = if code == "members" {
        (
            MEMBER_COLUMNS,
                "select case when m.organization_id is null then 'Persona' else 'Ente' end as kind,
                        coalesce(p.last_name, o.name) as last_name, p.first_name,
                        coalesce(p.tax_code, o.tax_code) as tax_code, o.vat_number, p.birth_date, p.city,
                        coalesce(p.email, o.email) as email,
                        nullif(concat_ws(' ', r.first_name, r.last_name), '') as representative,
                        m.member_number::text as member_number, m.category, m.admitted_on, e.name as entity
                 from membership m
                 left join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
                 left join organization o on o.tenant_id = m.tenant_id and o.id = m.organization_id
                 left join person r on r.tenant_id = m.tenant_id and r.id = m.representative_person_id
                 join legal_entity e on e.tenant_id = m.tenant_id and e.id = m.legal_entity_id
                 where m.ended_on is null and (m.person_id is null or p.deleted_at is null)
                   and (m.organization_id is null or o.deleted_at is null)
                   and ($1::uuid is null or m.legal_entity_id = $1) and $2::uuid is null
                 order by coalesce(p.last_name, o.name), p.first_name"
                .to_owned(),
        )
    } else {
        (
            ENROLLED_COLUMNS,
            format!(
                "select {PERSON}, coalesce(f.name_i18n ->> 'it', f.code) as offer,
                        coalesce(s.name_i18n ->> 'it', s.code) as section, se.code as season, en.status,
                        ((en.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date as enrolled_on
                 from enrollment en
                 join person p on p.tenant_id = en.tenant_id and p.id = en.person_id
                 join offer f on f.tenant_id = en.tenant_id and f.id = en.offer_id
                 join section s on s.tenant_id = f.tenant_id and s.id = f.section_id
                 left join season se on se.tenant_id = f.tenant_id and se.id = f.season_id
                 where en.status = any($3) and p.deleted_at is null
                   and ($1::uuid is null or f.section_id = $1) and ($2::uuid is null or f.season_id = $2)
                 order by section, offer, p.last_name, p.first_name"
            ),
        )
    };
    let (first, second) = if code == "members" {
        (p.legal_entity_id, None)
    } else {
        (p.section_id, p.season_id)
    };
    // SQL: colonne scelte per elenco, lette per nome (anche le date del contratto)
    let mut query = crate::sql::query_built(&sql).bind(first).bind(second);
    if code != "members" {
        query = query.bind(crate::models::Enrollment::ATTENDING.to_vec());
    }
    let rows = query.select().await?;
    Ok(Table {
        name: if code == "members" {
            "soci".into()
        } else {
            "iscritti".into()
        },
        headers: columns.iter().map(|(_, h, _)| (*h).to_owned()).collect(),
        rows: rows.iter().map(|r| cells(columns, r)).collect(),
        archival: false,
    })
}

const PARTY_COLUMNS: &[Column] = &[
    ("kind", "Tipo", false),
    ("name", "Nome", false),
    ("tax_code", "Codice fiscale", false),
    ("vat_number", "Partita IVA", false),
    ("email", "Email", false),
    ("phone", "Telefono", false),
    ("address", "Indirizzo", false),
    ("birth_date", "Nascita", true),
    ("member", "Socio", false),
    ("created_on", "Inserito il", true),
];

/// L'anagrafica unica: persone e organizzazioni dell'ente, archiviate escluse, con i dati comuni
/// del soggetto e quelli propri della persona o dell'organizzazione. Le persone fuori dalla
/// portata dell'operatore le nasconde la RLS.
async fn parties_table() -> Result<Table, AppError> {
    // SQL: il soggetto con persona e organizzazione accanto, e se è socio (rapporto aperto)
    let rows = crate::sql::query(
        "select case s.kind when 'person' then 'Persona' else 'Organizzazione' end as kind,
                s.display_name as name, s.tax_code, o.vat_number, s.email, s.phone,
                coalesce(o.address, nullif(concat_ws(', ', p.street, nullif(concat_ws(' ', p.postal_code, p.city), '')), '')) as address,
                p.birth_date,
                case when exists (select 1 from membership m where m.party_id = s.id and m.ended_on is null)
                     then 'sì' else 'no' end as member,
                ((s.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date as created_on
         from party s
         left join person p on p.tenant_id = s.tenant_id and p.id = s.id
         left join organization o on o.tenant_id = s.tenant_id and o.id = s.id
         where s.deleted_at is null and s.archived_at is null
         order by s.display_name, s.id",
    )
    .select()
    .await?;
    Ok(Table {
        name: "anagrafica".into(),
        headers: PARTY_COLUMNS
            .iter()
            .map(|(_, h, _)| (*h).to_owned())
            .collect(),
        rows: rows.iter().map(|r| cells(PARTY_COLUMNS, r)).collect(),
        archival: false,
    })
}

fn cells(columns: &[Column], r: &sqlx::postgres::PgRow) -> Vec<Cell> {
    columns
        .iter()
        .map(|(k, _, date)| {
            if *date {
                r.try_get::<Option<NaiveDate>, _>(*k)
                    .ok()
                    .flatten()
                    .map_or(Cell::Empty, Cell::Date)
            } else {
                r.try_get::<Option<String>, _>(*k).ok().flatten().into()
            }
        })
        .collect()
}

/// Il testo di una cella, come lo legge chi guarda: date all'italiana, importi in euro.
pub fn text(cell: &Cell) -> String {
    match cell {
        Cell::Empty => String::new(),
        Cell::Text(t) => t.clone(),
        Cell::Date(d) => d.format("%d/%m/%Y").to_string(),
        Cell::Money(c) => {
            let sign = if *c < 0 { "-" } else { "" };
            format!("{sign}{},{:02}", c.abs() / 100, c.abs() % 100)
        }
    }
}

/// Un numero scritto all'italiana (`1.234,50`), per ordinare gli importi scritti come testo.
fn number(text: &str) -> Option<f64> {
    let t = text.trim().trim_end_matches('€').trim();
    if t.is_empty()
        || !t
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'))
    {
        return None;
    }
    t.replace('.', "").replace(',', ".").parse().ok()
}

/// Ordine fra due celle della stessa colonna; le vuote vanno sempre in fondo.
fn compare(a: &Cell, b: &Cell, desc: bool) -> Ordering {
    let order = match (a, b) {
        (Cell::Empty, Cell::Empty) => return Ordering::Equal,
        (Cell::Empty, _) => return Ordering::Greater,
        (_, Cell::Empty) => return Ordering::Less,
        (Cell::Date(x), Cell::Date(y)) => x.cmp(y),
        (Cell::Money(x), Cell::Money(y)) => x.cmp(y),
        (x, y) => {
            let (x, y) = (text(x), text(y));
            match (number(&x), number(&y)) {
                (Some(m), Some(n)) => m.partial_cmp(&n).unwrap_or(Ordering::Equal),
                _ => x.to_lowercase().cmp(&y.to_lowercase()),
            }
        }
    };
    if desc { order.reverse() } else { order }
}

/// Ricerca, ordine e colonne scelte applicati all'elenco costruito.
pub(crate) fn shape(mut t: Table, p: &ListParams) -> Table {
    if let Some(q) =
        p.q.as_deref()
            .map(|q| q.trim().to_lowercase())
            .filter(|q| !q.is_empty())
    {
        t.rows
            .retain(|r| r.iter().any(|c| text(c).to_lowercase().contains(&q)));
    }
    if let Some(sort) = p.sort.as_deref().filter(|s| !s.is_empty()) {
        let (desc, header) = match sort.strip_prefix('-') {
            Some(h) => (true, h),
            None => (false, sort),
        };
        if let Some(i) = t.headers.iter().position(|h| h == header) {
            t.rows.sort_by(|a, b| {
                compare(
                    a.get(i).unwrap_or(&Cell::Empty),
                    b.get(i).unwrap_or(&Cell::Empty),
                    desc,
                )
            });
        }
    }
    let chosen: Vec<usize> = p
        .columns
        .as_deref()
        .unwrap_or_default()
        .split('|')
        .filter_map(|c| t.headers.iter().position(|h| h == c.trim()))
        .collect();
    if !chosen.is_empty() {
        t.headers = chosen.iter().map(|&i| t.headers[i].clone()).collect();
        t.rows = t
            .rows
            .into_iter()
            .map(|r| {
                chosen
                    .iter()
                    .map(|&i| r.get(i).cloned().unwrap_or(Cell::Empty))
                    .collect()
            })
            .collect();
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        Table {
            name: "prova".into(),
            headers: vec!["Nome".into(), "Importo".into(), "Data".into()],
            rows: vec![
                vec![
                    Cell::Text("bea".into()),
                    Cell::Text("1.200,00".into()),
                    Cell::Empty,
                ],
                vec![
                    Cell::Text("Ada".into()),
                    Cell::Text("90,50".into()),
                    Cell::Date(NaiveDate::from_ymd_opt(2026, 3, 1).unwrap()),
                ],
                vec![
                    Cell::Text("Carlo".into()),
                    Cell::Empty,
                    Cell::Date(NaiveDate::from_ymd_opt(2025, 3, 1).unwrap()),
                ],
            ],
            archival: false,
        }
    }

    fn params(q: &str, sort: &str, columns: &str) -> ListParams {
        ListParams {
            q: Some(q.into()),
            sort: Some(sort.into()),
            columns: Some(columns.into()),
            ..Default::default()
        }
    }

    #[test]
    fn importi_scritti_come_testo_in_ordine_di_valore() {
        let t = shape(table(), &params("", "-Importo", "Nome"));
        let names: Vec<String> = t.rows.iter().map(|r| text(&r[0])).collect();
        assert_eq!(names, ["bea", "Ada", "Carlo"], "le vuote in fondo");
        assert_eq!(t.headers, ["Nome"]);
    }

    #[test]
    fn date_in_ordine_e_ricerca_in_tutte_le_colonne() {
        let t = shape(table(), &params("", "Data", "Data|Nome|sconosciuta"));
        assert_eq!(t.headers, ["Data", "Nome"]);
        assert_eq!(text(&t.rows[0][1]), "Carlo");
        let found = shape(table(), &params("01/03/2026", "", ""));
        assert_eq!(found.rows.len(), 1);
        assert_eq!(found.headers.len(), 3, "senza scelta restano tutte");
    }
}
