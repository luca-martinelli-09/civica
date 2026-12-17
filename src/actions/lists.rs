//! Il catalogo degli elenchi pronti (persone, soci, prima nota, detrazioni…). Un elenco è una
//! richiesta OData già scritta (`odata`): l'insieme di partenza, le colonne con la loro intestazione,
//! le condizioni fisse e l'ordine. I suoi filtri, la ricerca, l'ordine e le colonne scelte
//! diventano pezzi della stessa richiesta, che il costruttore apre e modifica.

use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::odata::catalog::{Dynamic, entity};
use crate::actions::odata::dynamic::{self, DynamicField};
use crate::error::AppError;
use crate::permissions::{INJURY_MANAGE, LEDGER_MANAGE, PAYMENT_RECORD, PERSON_READ};
use crate::support::time::to_naive;
use crate::tabular::Cell;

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
    /// Prima nota: filtri chiesti vuoti, coi nomi separati da virgola (`cash_account_id`,
    /// `tag_id`, `cost_center_id`, `method`, `party_id`, `category`).
    pub empty: Option<String>,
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
    /// Testo cercato in tutte le colonne scelte e nei campi principali dell'elenco.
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
    /// Nome del file, senza data.
    pub(crate) file: &'static str,
    /// Registro da conservare: il PDF esce in PDF/A-2b.
    pub(crate) archival: bool,
    /// L'insieme di partenza.
    root: &'static str,
    /// Le condizioni che ci sono sempre.
    keep: &'static [&'static str],
    /// Intestazione e percorso; con `=` davanti un'espressione, dove `{rows}` sono le righe
    /// collegate (`rows`) che passano i filtri.
    columns: &'static [(&'static str, &'static str)],
    order: &'static str,
    /// Il collegamento a più righe su cui cadono i filtri di ente e periodo, invece che sull'insieme.
    rows: &'static str,
    /// I campi decisi dall'ente, in fondo alle colonne.
    dynamic: Option<Dynamic>,
}

const BASE: List = List {
    code: "",
    label: "",
    permission: PERSON_READ,
    filters: &[],
    required: &[],
    file: "",
    archival: false,
    root: "",
    keep: &[],
    columns: &[],
    order: "",
    rows: "",
    dynamic: None,
};

pub(crate) const LISTS: &[List] = &[
    List {
        code: "people",
        label: "Persone",
        file: "persone",
        root: "persons",
        keep: &["archived eq false"],
        columns: &[
            ("Cognome", "lastName"),
            ("Nome", "firstName"),
            ("Codice fiscale", "taxCode"),
            ("Data di nascita", "birthDate"),
            ("Sesso", "sex"),
            ("Luogo di nascita", "birthPlace"),
            ("Cittadinanza", "citizenship"),
            ("Email", "email"),
            ("Telefono", "phone"),
            ("Indirizzo", "street"),
            ("CAP", "postalCode"),
            ("Comune", "city"),
            ("Provincia", "province"),
            ("Paese", "country"),
        ],
        order: "lastName,firstName",
        dynamic: Some(Dynamic::Person),
        ..BASE
    },
    List {
        code: "parties",
        label: "Anagrafica (persone e organizzazioni)",
        file: "anagrafica",
        root: "parties",
        keep: &["archived eq false"],
        columns: &[
            ("Tipo", "kind"),
            ("Nome", "name"),
            ("Codice fiscale", "taxCode"),
            ("Partita IVA", "vatNumber"),
            ("Email", "email"),
            ("Telefono", "phone"),
            ("Indirizzo", "address"),
            ("Nascita", "birthDate"),
            ("Socio", "member"),
            ("Inserito il", "createdOn"),
        ],
        order: "name",
        ..BASE
    },
    // soci persone ed enti: per un ente il nome sta in «Cognome»
    List {
        code: "members",
        label: "Soci attivi",
        filters: &["legal_entity"],
        file: "soci",
        root: "memberships",
        keep: &["active eq true", "inTrash eq false"],
        columns: &[
            ("Tipo", "holderKind"),
            ("Cognome", "holderLastName"),
            ("Nome", "person/firstName"),
            ("Codice fiscale", "holderTaxCode"),
            ("Partita IVA", "organization/vatNumber"),
            ("Nascita", "person/birthDate"),
            ("Comune", "person/city"),
            ("Email", "holderEmail"),
            ("Rappresentante", "representative"),
            ("Numero socio", "number"),
            ("Categoria", "category"),
            ("Ammesso il", "admittedOn"),
            ("Ente", "legalEntity/name"),
        ],
        order: "holderLastName,person/firstName",
        ..BASE
    },
    List {
        code: "members_book",
        label: "Libro soci",
        filters: &["legal_entity"],
        required: &["legal_entity"],
        file: "libro-soci",
        archival: true,
        root: "memberships",
        columns: &[
            ("N.", "number"),
            ("Cognome o ente", "holderLastName"),
            ("Nome", "person/firstName"),
            ("Codice fiscale", "holderFiscalId"),
            ("Nascita", "person/birthDate"),
            ("Ammissione", "admission"),
            ("Delibera", "admissionRef"),
            ("Categoria", "category"),
            ("Cessazione", "endedOn"),
            ("Causale", "endReason"),
            ("Rappresentante dell'ente", "representative"),
        ],
        order: "number",
        ..BASE
    },
    // chi ha il posto: attivi, in prova o sospesi, quelli che l'assicurazione copre
    List {
        code: "enrolled",
        label: "Iscritti",
        filters: &["section", "season"],
        file: "iscritti",
        root: "enrollments",
        keep: &["attending eq true", "person/inTrash eq false"],
        columns: &[
            ("Cognome", "person/lastName"),
            ("Nome", "person/firstName"),
            ("Codice fiscale", "person/taxCode"),
            ("Nascita", "person/birthDate"),
            ("Comune", "person/city"),
            ("Email", "person/email"),
            ("Attività", "offer/name"),
            ("Sezione", "offer/section/name"),
            ("Stagione", "offer/season/code"),
            ("Stato", "status"),
            ("Iscritto il", "enrolledOn"),
        ],
        order: "offer/section/name,offer/name,person/lastName,person/firstName",
        ..BASE
    },
    List {
        code: "cards",
        label: "Tessere per ente di affiliazione",
        filters: &["affiliation_body", "season"],
        required: &["affiliation_body"],
        file: "tessere",
        root: "cards",
        keep: &["person/inTrash eq false"],
        columns: &[
            ("Cognome", "person/lastName"),
            ("Nome", "person/firstName"),
            ("Codice fiscale", "person/taxCode"),
            ("Sesso", "person/sex"),
            ("Data di nascita", "person/birthDate"),
            ("Luogo di nascita", "person/birthPlace"),
            ("Cittadinanza", "person/citizenship"),
            ("Indirizzo", "person/street"),
            ("CAP", "person/postalCode"),
            ("Comune", "person/city"),
            ("Provincia", "person/province"),
            ("Email", "person/email"),
            ("Numero tessera", "number"),
            ("Tipo tessera", "type"),
            ("Dal", "validFrom"),
            ("Al", "validTo"),
        ],
        order: "person/lastName,person/firstName",
        ..BASE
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
        file: "prima-nota",
        root: "movements",
        columns: &[
            ("Data", "day"),
            ("Conto", "account"),
            ("Metodo", "method"),
            ("Entrate", "inflow"),
            ("Uscite", "outflow"),
            ("Giroconto", "transfer"),
            ("Controparte", "counterpart"),
            ("Descrizione", "description"),
            ("Natura dell'entrata", "nature"),
            ("Sezione", "sections"),
            ("Centro di costo", "costCenterName"),
            ("Tag", "tagNames"),
            ("Voce modello D", "reportLines"),
            ("Origine", "source"),
        ],
        order: "day",
        ..BASE
    },
    List {
        code: "deductions",
        label: "Detrazioni",
        filters: &["year", "legal_entity"],
        file: "detrazioni",
        root: "taxDeductions",
        columns: &[
            ("Pagante", "payer"),
            ("Codice fiscale pagante", "payerTaxCode"),
            ("Beneficiario", "beneficiary"),
            ("Codice fiscale beneficiario", "beneficiaryTaxCode"),
            ("Detrazione", "rule"),
            ("Riferimento", "legalRef"),
            ("Pagato", "paid"),
            ("Detraibile", "deductible"),
            ("Ricevute", "receipts"),
        ],
        order: "payer,beneficiary,ruleCode",
        ..BASE
    },
    List {
        code: "section_revenue",
        label: "Incassi per sezione",
        permission: PAYMENT_RECORD,
        filters: &["legal_entity", "period"],
        required: &["legal_entity", "period"],
        file: "incassi-per-sezione",
        root: "revenueSections",
        columns: &[
            ("Sezione", "name"),
            ("Codice", "code"),
            ("Incassato", "={rows}/aggregate(amount with sum)"),
        ],
        order: "noSection desc,code",
        rows: "revenues",
        ..BASE
    },
    List {
        code: "fiscal_documents",
        label: "Ricevute e fatture",
        permission: PAYMENT_RECORD,
        filters: &["legal_entity", "period"],
        required: &["period"],
        file: "documenti-fiscali",
        root: "fiscalDocuments",
        columns: &[
            ("Entità", "legalEntity/name"),
            ("Tipo", "kind"),
            ("Serie", "series"),
            ("Numero", "number"),
            ("Data", "issuedOn"),
            ("Intestatario", "recipient"),
            ("Codice fiscale", "taxCode"),
            ("Partita IVA", "vatNumber"),
            ("Descrizione", "description"),
            ("Pagamento", "method"),
            ("Imponibile", "taxable"),
            ("IVA", "vat"),
            ("Totale", "total"),
            ("Riferito a", "relatedTo"),
        ],
        order: "legalEntity/name,year,kind,series,progressive",
        ..BASE
    },
    List {
        code: "fiscal_series",
        label: "Serie di ricevute e fatture",
        permission: PAYMENT_RECORD,
        filters: &["legal_entity", "period"],
        required: &["period"],
        file: "serie-documenti-fiscali",
        root: "fiscalSeries",
        columns: &[
            ("Entità", "legalEntity/name"),
            ("Tipo", "kind"),
            ("Serie", "series"),
            ("Anno", "year"),
            ("Dal numero", "={rows}/aggregate(progressive with min)"),
            ("Al numero", "={rows}/aggregate(progressive with max)"),
            ("Documenti", "={rows}/$count"),
            ("Totale", "={rows}/aggregate(total with sum)"),
            ("Primo numero dell'anno", "startsAt"),
            ("Numeri mancanti", "missing"),
            ("Date non in ordine", "outOfOrder"),
        ],
        order: "legalEntity/name,year,kind,series",
        rows: "documents",
        ..BASE
    },
    List {
        code: "relationships",
        label: "Rapporti",
        filters: &[
            "relationship_type",
            "section",
            "period",
            "volunteer_engagements",
        ],
        file: "rapporti",
        root: "relationships",
        keep: &["person/inTrash eq false"],
        columns: &[
            ("Cognome", "person/lastName"),
            ("Nome", "person/firstName"),
            ("Codice fiscale", "person/taxCode"),
            ("Nascita", "person/birthDate"),
            ("Residenza", "person/residence"),
            ("Rapporto", "kind"),
            ("Sezione", "sectionName"),
            ("Dal", "validFrom"),
            ("Al", "validTo"),
            ("Note", "note"),
        ],
        order: "person/lastName,person/firstName,validFrom",
        dynamic: Some(Dynamic::Relationship),
        ..BASE
    },
    List {
        code: "bookings",
        label: "Prenotazioni",
        permission: PAYMENT_RECORD,
        filters: &["space", "period"],
        required: &["space", "period"],
        file: "prenotazioni",
        root: "bookings",
        keep: &["standing eq true"],
        columns: &[
            ("Data", "date"),
            ("Inizio", "startTime"),
            ("Fine", "endTime"),
            ("Chi prenota", "personName"),
            ("Persone", "partySize"),
            ("Tariffe", "rates"),
            ("Stato", "status"),
            ("Importo", "amount"),
        ],
        order: "date,startTime",
        ..BASE
    },
    List {
        code: "rasd_cards",
        label: "RASD: tesserati",
        filters: &["season", "notified"],
        file: "rasd-tesserati",
        root: "cards",
        keep: &["person/inTrash eq false"],
        columns: &[
            ("Codice fiscale", "person/taxCode"),
            ("Cognome", "person/lastName"),
            ("Nome", "person/firstName"),
            ("Data di nascita", "person/birthDate"),
            ("Organismo", "affiliationBody/name"),
            ("Tipo tessera", "type"),
            ("Codice tessera", "number"),
            ("Data emissione", "validFrom"),
            ("Data scadenza", "validTo"),
            ("Comunicato il", "rasdNotifiedOn"),
        ],
        order: "person/lastName,person/firstName,validFrom desc",
        ..BASE
    },
    // senza i dati sportivi non è un'attività da comunicare
    List {
        code: "rasd_activities",
        label: "RASD: attività",
        filters: &["season", "notified"],
        file: "rasd-attivita",
        root: "offers",
        keep: &["rasd eq true", "status ne 'draft'"],
        columns: &[
            ("Organismo", "rasdBody"),
            ("Tipo attività", "rasdKind"),
            ("Denominazione", "name"),
            ("Livello", "rasdLevel"),
            ("Data inizio", "periodFrom"),
            ("Data fine", "periodTo"),
            ("Discipline", "rasdDisciplines"),
            ("Società organizzatrice", "section/legalEntity/name"),
            ("Luogo", "rasdPlace"),
            ("Numero partecipanti", "participants"),
            ("Comunicato il", "rasdNotifiedOn"),
        ],
        order: "periodFrom desc,name",
        ..BASE
    },
    List {
        code: "rasd_workers",
        label: "RASD: collaboratori",
        filters: &["season", "notified"],
        file: "rasd-collaboratori",
        root: "engagements",
        keep: &["person/inTrash eq false"],
        columns: &[
            ("Codice fiscale", "person/taxCode"),
            ("Cognome", "person/lastName"),
            ("Nome", "person/firstName"),
            ("Inquadramento", "classification"),
            ("Mansione", "role"),
            ("Sezione", "sectionName"),
            ("Data inizio", "validFrom"),
            ("Data fine", "validTo"),
            ("Compenso", "ratePer"),
            ("Importo", "rateAmount"),
            ("Comunicato il", "rasdNotifiedOn"),
        ],
        order: "person/lastName,person/firstName,validFrom desc",
        ..BASE
    },
    List {
        code: "injuries",
        label: "Registro infortuni",
        permission: INJURY_MANAGE,
        filters: &["period"],
        file: "registro-infortuni",
        root: "injuries",
        columns: &[
            ("Data", "occurredOn"),
            ("Ora", "occurredTime"),
            ("Persona", "personName"),
            ("Attività", "activity"),
            ("Luogo", "place"),
            ("Descrizione", "description"),
            ("Polizza", "policy"),
            ("Denuncia", "claimStatus"),
            ("Numero pratica", "claimNumber"),
            ("Denunciato il", "claimedOn"),
            ("Note", "note"),
        ],
        order: "occurredOn desc,occurredTime desc",
        ..BASE
    },
];

/// Le origini e le direzioni dei movimenti ammesse nei filtri.
const DIRECTIONS: &[&str] = &["in", "out", "transfer"];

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

/// Un elenco con i filtri scelti: la richiesta OData e tutte le intestazioni fra cui scegliere.
pub(crate) struct Request {
    pub q: String,
    pub headers: Vec<String>,
}

/// La richiesta di un elenco per l'account (i campi personalizzati sono quelli che può leggere).
pub(crate) async fn request(
    list: &List,
    account: Uuid,
    p: &ListParams,
) -> Result<Request, AppError> {
    for r in list.required {
        let missing = match *r {
            "legal_entity" => p.legal_entity_id.is_none(),
            "affiliation_body" => p.affiliation_body_id.is_none(),
            "space" => p.space_id.is_none(),
            "period" => p.from.is_none() || p.to.is_none(),
            _ => false,
        };
        if missing {
            return Err(invalid(format!("filtro obbligatorio: {r}")));
        }
    }
    let fields = match (list.dynamic, p.space_id) {
        (Some(_), _) => dynamic::load(account).await?,
        _ => vec![],
    };
    let form = match p.space_id {
        Some(space) if list.code == "bookings" => Some(booking_form(space).await?),
        _ => None,
    };
    compose(
        list,
        &fields,
        form.as_ref(),
        p,
        crate::tenancy::today().await?,
    )
}

/// La richiesta di partenza di ogni elenco, senza filtri scelti: il periodo obbligatorio è l'anno in
/// corso, le detrazioni sono dell'anno scorso.
pub(crate) fn ready(
    list: &List,
    fields: &[DynamicField],
    today: NaiveDate,
) -> Result<String, AppError> {
    let day =
        |m, d| NaiveDate::from_ymd_opt(today.year(), m, d).map(crate::support::time::from_naive);
    let p = if list.required.contains(&"period") {
        ListParams {
            from: day(1, 1),
            to: day(12, 31),
            ..Default::default()
        }
    } else {
        ListParams::default()
    };
    Ok(compose(list, fields, None, &p, today)?.q)
}

async fn booking_form(space: Uuid) -> Result<crate::forms::ParticipationForm, AppError> {
    let space = crate::models::Space::find(space)
        .await?
        .ok_or(AppError::NotFound)?;
    serde_json::from_value(space.booking_form).map_err(|e| AppError::Internal(e.to_string()))
}

/// Un testo fra apici.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Una colonna dell'elenco: intestazione, espressione, e se è calcolata.
struct Column {
    header: String,
    expr: String,
    computed: bool,
}

fn compose(
    list: &List,
    fields: &[DynamicField],
    form: Option<&crate::forms::ParticipationForm>,
    p: &ListParams,
    today: NaiveDate,
) -> Result<Request, AppError> {
    // con i partecipanti, una riga per partecipante: la prenotazione sta nel collegamento
    let attendees = form.is_some_and(|f| f.attendees);
    let (root, up) = if attendees {
        ("bookingParticipants", "booking/")
    } else {
        (list.root, "")
    };
    let (mut filter, linked) = conditions(list, p, today)?;
    let rows = if linked.is_empty() {
        list.rows.to_owned()
    } else {
        format!("{}/$filter({})", list.rows, linked.join(" and "))
    };
    if !list.rows.is_empty() {
        let any: Vec<String> = linked.iter().map(|c| format!("x/{c}")).collect();
        filter.push(if any.is_empty() {
            format!("{}/any()", list.rows)
        } else {
            format!("{}/any(x: {})", list.rows, any.join(" and "))
        });
    }
    let mut columns: Vec<Column> = list
        .columns
        .iter()
        .map(|(header, path)| Column {
            header: (*header).to_owned(),
            expr: match path.strip_prefix('=') {
                Some(e) => e.replace("{rows}", &rows),
                None => format!("{up}{path}"),
            },
            computed: path.starts_with('='),
        })
        .collect();
    let mut add = |header: &str, expr: String| {
        columns.push(Column {
            header: header.to_owned(),
            expr,
            computed: false,
        });
    };
    for f in fields.iter().filter(|f| list.dynamic == Some(f.of)) {
        add(&f.label, f.name.clone());
    }
    if let Some(form) = form {
        for (scope, up) in [("order", up), ("attendee", "")] {
            if scope == "attendee" {
                if !attendees {
                    break;
                }
                add("Partecipante", "name".into());
            }
            for f in form.fields.iter().filter(|f| f.scope == scope) {
                add(&f.label, format!("{up}answers/{}", f.key));
            }
        }
    }
    let chosen: Vec<&Column> = p
        .columns
        .as_deref()
        .unwrap_or_default()
        .split('|')
        .filter_map(|c| columns.iter().find(|h| h.header == c.trim()))
        .collect();
    let chosen = if chosen.is_empty() {
        columns.iter().collect()
    } else {
        chosen
    };
    let select: Vec<String> = chosen
        .iter()
        .map(|c| {
            let own = |e: &'static crate::actions::odata::catalog::Entity| {
                e.fields
                    .iter()
                    .any(|f| f.name == c.expr && f.label == c.header)
            };
            if c.computed {
                quoted(&c.header)
            } else if entity(root).is_some_and(own) {
                c.expr.clone()
            } else {
                format!("{} as {}", c.expr, quoted(&c.header))
            }
        })
        .collect();
    let compute: Vec<String> = chosen
        .iter()
        .filter(|c| c.computed)
        .map(|c| format!("{} as {}", c.expr, quoted(&c.header)))
        .collect();
    let mut order: Vec<String> = list.order.split(',').map(|o| format!("{up}{o}")).collect();
    if let Some(sort) = p.sort.as_deref().filter(|s| !s.is_empty()) {
        let (desc, key) = match sort.strip_prefix('-') {
            Some(k) => (" desc", k),
            None => ("", sort),
        };
        let expr = match (columns.iter().find(|c| c.header == key), list.code, key) {
            (Some(c), _, _) if c.computed && chosen.iter().any(|k| k.header == c.header) => {
                quoted(&c.header)
            }
            (Some(c), _, _) => c.expr.clone(),
            // l'ordine della pagina della prima nota; l'importo in valore assoluto, come il filtro
            (None, "movements", "date") => "day".into(),
            (None, "movements", "subject") => "counterpart".into(),
            (None, "movements", "description") => "description".into(),
            (None, "movements", "account") => "account".into(),
            (None, "movements", "amount") => "absoluteAmount".into(),
            _ => return Err(invalid(format!("ordine: {key}"))),
        };
        order.retain(|o| o.trim_end_matches(" desc") != expr);
        order.insert(0, format!("{expr}{desc}"));
    }
    let mut q = format!("{root}?$select={}", select.join(","));
    if !compute.is_empty() {
        q.push_str(&format!("&$compute={}", compute.join(",")));
    }
    if !filter.is_empty() {
        let filter: Vec<String> = filter
            .into_iter()
            .map(|f| if attendees { format!("{up}{f}") } else { f })
            .collect();
        q.push_str(&format!("&$filter={}", filter.join(" and ")));
    }
    if let Some(text) = p.q.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        q.push_str(&format!("&$search={}", quoted(text)));
    }
    q.push_str(&format!("&$orderby={}", order.join(",")));
    Ok(Request {
        q,
        headers: columns.into_iter().map(|c| c.header).collect(),
    })
}

/// Le condizioni dell'elenco e dei filtri scelti: sull'insieme, e sulle righe collegate (`rows`).
fn conditions(
    list: &List,
    p: &ListParams,
    today: NaiveDate,
) -> Result<(Vec<String>, Vec<String>), AppError> {
    let mut own: Vec<String> = list.keep.iter().map(|k| (*k).to_owned()).collect();
    let mut linked = vec![];
    let (from, to) = (p.from.map(to_naive), p.to.map(to_naive));
    // dal giorno e al giorno, sul campo dato
    let period = |field: &str| {
        let from = from.map(|d| format!("{field} ge {d}"));
        from.into_iter()
            .chain(to.map(|d| format!("{field} le {d}")))
    };
    let is = |path: &str, id: Uuid| format!("{path}/id eq '{id}'");
    if let Some(id) = p
        .legal_entity_id
        .filter(|_| list.filters.contains(&"legal_entity"))
    {
        let on = if list.rows == "revenues" {
            &mut linked
        } else {
            &mut own
        };
        on.push(is("legalEntity", id));
    }
    match list.code {
        "enrolled" => {
            own.extend(p.section_id.map(|id| is("offer/section", id)));
            own.extend(p.season_id.map(|id| is("offer/season", id)));
        }
        "cards" => {
            own.extend(p.affiliation_body_id.map(|id| is("affiliationBody", id)));
            own.extend(p.season_id.map(|id| is("season", id)));
        }
        "movements" => {
            crate::actions::ledger::one_of(p.direction.as_deref(), DIRECTIONS)?;
            crate::actions::ledger::one_of(p.source.as_deref(), crate::actions::ledger::SOURCES)?;
            let code = |path: &str, v: &Option<String>| {
                v.as_deref()
                    .filter(|v| !v.is_empty())
                    .map(|v| format!("{path} eq {}", quoted(v)))
            };
            let cents = |c: i64| format!("{}.{:02}", c / 100, c % 100);
            own.extend(period("day"));
            own.extend(p.cash_account_id.map(|id| is("cashAccount", id)));
            own.extend(p.tag_id.map(|id| format!("tags/any(x: x/id eq '{id}')")));
            own.extend(p.cost_center_id.map(|id| is("costCenter", id)));
            own.extend(code("source", &p.source));
            own.extend(code("direction", &p.direction));
            own.extend(code("method", &p.method));
            own.extend(p.party_id.map(|id| format!("partyId eq '{id}'")));
            own.extend(code("x/code", &p.category).map(|c| format!("categories/any(x: {c})")));
            // il filtro è in valore assoluto: un minimo negativo non toglie nulla
            let amount = |op: &str, c: i64| format!("absoluteAmount {op} {}", cents(c.max(0)));
            own.extend(p.amount_min.map(|c| amount("ge", c)));
            own.extend(p.amount_max.map(|c| amount("le", c)));
            own.extend(p.matched.map(|b| format!("matched eq {b}")));
            own.extend(p.has_document.map(|b| format!("hasDocument eq {b}")));
            let empty = crate::pagination::empty_filters(
                p.empty.as_deref(),
                crate::actions::ledger::EMPTY_FILTERS,
            )?;
            own.extend(empty.iter().map(|name| {
                match name.as_str() {
                    "cash_account_id" => "cashAccount/id eq null",
                    "tag_id" => "not tags/any()",
                    "cost_center_id" => "costCenter/id eq null",
                    "method" => "method eq null",
                    "party_id" => "partyId eq null",
                    _ => "not categories/any()",
                }
                .to_owned()
            }));
        }
        "deductions" => {
            own.push(format!("year eq {}", p.year.unwrap_or(today.year() - 1)));
            // il tetto di una detrazione vale su tutti gli enti insieme
            let scope = if p.legal_entity_id.is_some() {
                "entity"
            } else {
                "all"
            };
            own.push(format!("scope eq '{scope}'"));
        }
        "section_revenue" => linked.extend(period("receivedOn")),
        "fiscal_documents" => own.extend(period("issuedOn")),
        "fiscal_series" => linked.extend(period("issuedOn")),
        "relationships" => {
            let staff = p.volunteer_engagements.unwrap_or(false);
            let mut kind: Vec<String> = vec![];
            kind.extend(p.relationship_type_id.map(|id| is("type", id)));
            kind.extend(p.section_id.map(|id| is("section", id)));
            match (staff, kind.is_empty()) {
                (false, _) => {
                    own.extend(kind);
                    own.push("volunteerEngagement eq false".into());
                }
                (true, true) => {}
                // tipo e sezione riguardano i rapporti: gli incarichi da volontario restano tutti
                (true, false) => own.push(format!(
                    "({} or volunteerEngagement eq true)",
                    kind.join(" and ")
                )),
            }
            if from.is_none() && to.is_none() {
                own.push("active eq true".into());
            } else {
                own.push(format!("validFrom le {}", to.unwrap_or(today)));
                own.push(format!("not (validTo lt {})", from.unwrap_or(today)));
            }
        }
        "bookings" => {
            own.extend(p.space_id.map(|id| is("space", id)));
            own.extend(to.map(|d| format!("date le {d}")));
            own.extend(from.map(|d| format!("lastDate ge {d}")));
        }
        "rasd_cards" | "rasd_activities" | "rasd_workers" => {
            own.extend(
                p.season_id
                    .map(|id| format!("seasonsCovered/any(x: x/id eq '{id}')")),
            );
            own.extend(p.notified.map(|b| format!("rasdNotified eq {b}")));
        }
        "injuries" => own.extend(period("occurredOn")),
        _ => {}
    }
    Ok((own, linked))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::odata::{compile, parse};

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn params() -> ListParams {
        let id = Some(Uuid::nil());
        let date = |t| Some(crate::support::time::from_naive(day(t)));
        ListParams {
            legal_entity_id: id,
            section_id: id,
            season_id: id,
            space_id: id,
            affiliation_body_id: id,
            cash_account_id: id,
            tag_id: id,
            cost_center_id: id,
            source: Some("payment".into()),
            direction: Some("in".into()),
            method: Some("cash".into()),
            party_id: id,
            category: Some("quote".into()),
            amount_min: Some(1005),
            amount_max: Some(200000),
            matched: Some(true),
            has_document: Some(false),
            empty: Some(crate::actions::ledger::EMPTY_FILTERS.join(",")),
            from: date("2026-01-01"),
            to: date("2026-06-30"),
            year: Some(2025),
            relationship_type_id: id,
            volunteer_engagements: Some(true),
            notified: Some(false),
            q: Some("l'Aquila".into()),
            ..Default::default()
        }
    }

    /// Ogni elenco, appena aperto e con tutti i suoi filtri, è una richiesta che si compila, coi
    /// permessi che dichiara e le sue intestazioni; ogni colonna si può scegliere e ordinare.
    #[test]
    fn ogni_elenco_e_una_richiesta() {
        let today = day("2026-12-16");
        for l in LISTS {
            let headers: Vec<&str> = l.columns.iter().map(|c| c.0).collect();
            let check = |q: &str| {
                let c = compile::compile(&parse(q).expect(q), &[], 1, 0)
                    .unwrap_or_else(|e| panic!("{}: {e}\n{q}", l.code));
                assert!(
                    c.permissions.contains(&l.permission),
                    "{}: {:?}",
                    l.code,
                    c.permissions
                );
                c
            };
            let c = check(&ready(l, &[], today).unwrap());
            assert_eq!(c.headers, headers, "{}", l.code);
            assert_eq!(
                c.permissions,
                [l.permission],
                "{}: un permesso solo",
                l.code
            );
            let full = compose(l, &[], None, &params(), today).unwrap();
            assert_eq!(check(&full.q).headers, headers, "{}", l.code);
            for h in &headers {
                let p = ListParams {
                    columns: Some((*h).into()),
                    sort: Some(format!("-{h}")),
                    ..params()
                };
                let one = compose(l, &[], None, &p, today).unwrap();
                assert_eq!(check(&one.q).headers, [*h], "{}", l.code);
            }
        }
    }

    #[test]
    fn richieste_che_si_leggono() {
        let today = day("2026-12-16");
        let of = |code: &str, p: &ListParams| compose(info(code).unwrap(), &[], None, p, today);
        let q = |code, p: ListParams| of(code, &p).unwrap().q;
        assert_eq!(
            q(
                "people",
                ListParams {
                    columns: Some("Email|Nome".into()),
                    sort: Some("-Email".into()),
                    ..Default::default()
                }
            ),
            "persons?$select=email,firstName&$filter=archived eq false&$orderby=email desc,lastName,firstName"
        );
        assert_eq!(
            ready(info("section_revenue").unwrap(), &[], today).unwrap(),
            "revenueSections?$select=name,code,'Incassato'&$compute=revenues/$filter(receivedOn ge 2026-01-01 and receivedOn le 2026-12-31)/aggregate(amount with sum) as 'Incassato'&$filter=revenues/any(x: x/receivedOn ge 2026-01-01 and x/receivedOn le 2026-12-31)&$orderby=noSection desc,code"
        );
        let wrong = ListParams {
            sort: Some("bogus".into()),
            ..Default::default()
        };
        assert!(of("people", &wrong).is_err());
    }

    /// Con i partecipanti, una riga per partecipante e le risposte di tutti e due i tipi.
    #[test]
    fn prenotazioni_coi_partecipanti() {
        let field = |key: &str, label: &str, scope: &str| serde_json::json!({"key": key, "label": label, "type": "text", "scope": scope});
        let form = serde_json::from_value(serde_json::json!({
            "attendees": true, "fields": [field("gruppo", "Gruppo", "order"), field("taglia", "Taglia", "attendee")]
        }))
        .unwrap();
        let r = compose(
            info("bookings").unwrap(),
            &[],
            Some(&form),
            &params(),
            day("2026-12-16"),
        )
        .unwrap();
        assert_eq!(r.headers[8..], ["Gruppo", "Partecipante", "Taglia"]);
        assert!(
            r.q.starts_with("bookingParticipants?$select=booking/date as 'Data'"),
            "{}",
            r.q
        );
        assert!(
            r.q.contains("booking/answers/gruppo as 'Gruppo',name,answers/taglia as 'Taglia'"),
            "{}",
            r.q
        );
        assert!(
            r.q.contains("$filter=booking/standing eq true and booking/space/id eq"),
            "{}",
            r.q
        );
    }
}
