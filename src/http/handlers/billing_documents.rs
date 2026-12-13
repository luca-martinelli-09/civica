//! Fatture (con le note di credito elettroniche), bozze e preventivi in un solo elenco a pagine,
//! per la pagina «Fatture e preventivi»: filtri, ordine e conteggio dall'API. Gli elenchi interi
//! (`/invoices`, `/invoice-drafts`, `/estimates`) restano per chi li usa.

use crate::http::Query;
use crate::sql::Fetch as _;
use chrono::{DateTime, NaiveDate, Utc};
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::invoices::{CREDIT_NOTE_SERIES, InvoiceLine};
use crate::actions::ledger::one_of;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PaymentPolicy;
use crate::pagination::PageQuery;
use crate::support::time::to_naive;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct BillingDocumentRow {
    pub id: Uuid,
    /// `invoice`, `credit_note` (nota di credito elettronica), `draft` (fattura in bozza) o `estimate`.
    pub kind: String,
    pub legal_entity_id: Uuid,
    /// Vuoto per le bozze.
    pub number: Option<String>,
    /// Vuota per le bozze.
    pub issued_on: Option<NaiveDate>,
    /// Il destinatario in anagrafica; vuoto per le fatture di prima dell'anagrafica unica.
    pub party_id: Option<Uuid>,
    pub party_name: Option<String>,
    /// Negativo per le note di credito.
    pub total_cents: i64,
    /// `issued` per fatture e note, `draft` per le bozze, per i preventivi `open`, `accepted`,
    /// `rejected`, `invoiced`.
    pub status: String,
    #[sqlx(json)]
    pub lines: Vec<InvoiceLine>,
    /// Del preventivo.
    pub valid_until: Option<NaiveDate>,
    /// Del preventivo.
    pub notes: Option<String>,
    /// Della bozza.
    pub tax_regime: Option<String>,
    /// Per una nota di credito: il numero della fattura che storna.
    pub related_number: Option<String>,
    /// Per una fattura: quanto ne è già stornato con note di credito.
    pub credited_cents: i64,
    /// Per un preventivo: il numero della fattura che ne è nata.
    pub invoice_number: Option<String>,
    /// L'ultimo invio per email: quando e a chi.
    pub emailed_at: Option<DateTime<Utc>>,
    pub emailed_to: Option<String>,
}

/// Un destinatario dei documenti, per il filtro.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct BillingRecipient {
    pub id: Uuid,
    pub name: String,
}

/// Una pagina dei documenti, con la somma e i destinatari.
#[derive(Serialize, utoipa::ToSchema)]
pub struct BillingDocumentPage {
    pub items: Vec<BillingDocumentRow>,
    /// Documenti in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Somma degli importi di tutti i filtrati (le note di credito tolgono).
    pub total_cents: i64,
    /// I destinatari di tutti i documenti, per nome: le scelte del filtro.
    pub recipients: Vec<BillingRecipient>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct BillingDocumentQuery {
    /// `invoice`, `credit_note`, `draft`, `estimate`.
    #[param(nullable)]
    pub kind: Option<String>,
    /// `issued`, `draft`, `open`, `accepted`, `rejected`, `invoiced`.
    #[param(nullable)]
    pub status: Option<String>,
    /// Solo i documenti di questo destinatario.
    #[param(nullable)]
    pub party_id: Option<Uuid>,
    /// Emessi dal giorno, compreso (le bozze, senza data, restano fuori).
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Emessi fino al giorno, compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
    /// Importo minimo in centesimi (valore assoluto).
    #[param(nullable)]
    pub amount_min: Option<i64>,
    /// Importo massimo in centesimi (valore assoluto).
    #[param(nullable)]
    pub amount_max: Option<i64>,
    /// Inviati (o no) per email.
    #[param(nullable)]
    pub emailed: Option<bool>,
    /// Cerca in numero e destinatario (ogni parola).
    #[param(nullable)]
    pub q: Option<String>,
    /// `date` (predefinito `-date`), `number`, `recipient`, `amount` (in valore assoluto); `-`
    /// davanti per l'ordine inverso.
    #[param(nullable)]
    pub sort: Option<String>,
}

/// Tutti i documenti, con le stesse colonne: fatture e note di credito elettroniche (non quelle
/// delle ricevute), bozze, preventivi.
const DOCUMENTS: &str = "with docs as (
    select d.id, case d.kind when 'invoice' then 'invoice' else 'credit_note' end as kind, d.legal_entity_id,
           case d.kind when 'invoice' then '' else 'NC' end || d.year || '/' || lpad(d.number::text, greatest(4, length(d.number::text)), '0') as number,
           d.issued_on, d.recipient_party_id as party_id, coalesce(p.display_name, d.recipient ->> 'name') as party_name,
           case d.kind when 'invoice' then abs(d.total_cents) else -abs(d.total_cents) end::bigint as total_cents,
           'issued' as status, d.lines, null::date as valid_until, null::text as notes, null::text as tax_regime,
           (select r.year || '/' || lpad(r.number::text, greatest(4, length(r.number::text)), '0') from fiscal_document r where r.id = d.related_document_id) as related_number,
           coalesce((select -sum(n.total_cents) from fiscal_document n
                     where n.related_document_id = d.id and n.kind = 'credit_note'), 0)::bigint as credited_cents,
           null::text as invoice_number, m.sent_at at time zone 'UTC' as emailed_at, m.recipient as emailed_to
    from fiscal_document d
    left join party p on p.id = d.recipient_party_id
    left join lateral (select e.sent_at, e.recipient from document_email e where e.fiscal_document_id = d.id
                       order by e.sent_at desc limit 1) m on true
    where d.kind = 'invoice' or (d.kind = 'credit_note' and d.series = $1)
    union all
    select x.id, 'draft', x.legal_entity_id, null, null, coalesce(x.person_id, x.organization_id), s.display_name,
           x.total_cents::bigint, 'draft', x.lines, null, null, x.tax_regime, null, 0, null, null, null
    from invoice_draft x
    left join party s on s.id = coalesce(x.person_id, x.organization_id)
    union all
    select x.id, 'estimate', x.legal_entity_id, 'P' || x.year || '/' || lpad(x.number::text, greatest(4, length(x.number::text)), '0'), x.issued_on,
           x.party_id, s.display_name, x.total_cents::bigint, x.status, x.lines, x.valid_until, x.notes, null, null, 0,
           (select d.year || '/' || lpad(d.number::text, greatest(4, length(d.number::text)), '0') from fiscal_document d where d.id = x.invoice_id),
           m.sent_at at time zone 'UTC', m.recipient
    from estimate x
    left join party s on s.id = x.party_id
    left join lateral (select e.sent_at, e.recipient from document_email e where e.estimate_id = x.id
                       order by e.sent_at desc limit 1) m on true
)";

/// L'ordine da `?sort=`, sempre chiuso dall'`id` per pagine stabili; uno che non c'è è `None`.
/// Le bozze, senza data, stanno in cima ai più recenti.
fn ordering(sort: Option<&str>) -> Option<&'static str> {
    Some(match sort.filter(|s| !s.is_empty()).unwrap_or("-date") {
        "date" => "x.issued_on, x.number, x.id",
        "-date" => "x.issued_on desc, x.number desc, x.id",
        "number" => "x.number nulls first, x.id",
        "-number" => "x.number desc nulls last, x.id",
        "recipient" => "lower(x.party_name) nulls last, x.issued_on desc, x.id",
        "-recipient" => "lower(x.party_name) desc nulls last, x.issued_on desc, x.id",
        "amount" => "abs(x.total_cents), x.issued_on desc, x.id",
        "-amount" => "abs(x.total_cents) desc, x.issued_on desc, x.id",
        _ => return None,
    })
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: BillingDocumentRow,
    total: i64,
    sum_cents: i64,
}

/// Fatture, note di credito elettroniche, bozze e preventivi a pagine, coi filtri e l'ordine delle
/// colonne. Permesso `person.read`.
#[utoipa::path(get, path = "/billing-documents", tag = "money", params(BillingDocumentQuery, PageQuery),
    security(("session" = [])),
    responses((status = 200, body = BillingDocumentPage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro o un ordine che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<BillingDocumentQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<BillingDocumentPage>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    one_of(
        q.kind.as_deref(),
        &["invoice", "credit_note", "draft", "estimate"],
    )?;
    one_of(
        q.status.as_deref(),
        &[
            "issued", "draft", "open", "accepted", "rejected", "invoiced",
        ],
    )?;
    let order = ordering(q.sort.as_deref()).ok_or_else(|| {
        laravel::abort_with(laravel::http::StatusCode::BAD_REQUEST, "request.invalid")
    })?;
    let text = |v: &Option<String>| v.as_deref().filter(|s| !s.is_empty()).map(str::to_owned);
    // SQL: unione delle tre tabelle, contata e sommata con una finestra, ordinata da un elenco fisso
    let (rows, (total, total_cents)) = page
        .fetch(
            |limit, offset| {
                crate::sql::query_built(&format!(
                    "{DOCUMENTS}
         select x.*, count(*) over () as total, (sum(x.total_cents) over ())::bigint as sum_cents
         from docs x
         where ($2::text is null or x.kind = $2)
           and ($3::text is null or x.status = $3)
           and ($4::uuid is null or x.party_id = $4)
           and ($5::date is null or x.issued_on >= $5)
           and ($6::date is null or x.issued_on <= $6)
           and ($7::bigint is null or abs(x.total_cents) >= $7)
           and ($8::bigint is null or abs(x.total_cents) <= $8)
           and ($9::bool is null or $9 = (x.emailed_at is not null))
           and concat_ws(' ', x.number, x.party_name) ilike all($10::text[])
         order by {order}
         limit $11 offset $12"
                ))
                .bind(CREDIT_NOTE_SERIES)
                .bind(text(&q.kind))
                .bind(text(&q.status))
                .bind(q.party_id)
                .bind(q.from.map(to_naive))
                .bind(q.to.map(to_naive))
                .bind(q.amount_min)
                .bind(q.amount_max)
                .bind(q.emailed)
                .bind(crate::actions::persons::search_words(q.q.as_deref()))
                .bind(limit)
                .bind(offset)
            },
            |r: &Counted| (r.total, r.sum_cents),
        )
        .await?;
    // SQL: i destinatari distinti di tutti i documenti, per nome
    let recipients: Vec<BillingRecipient> = crate::sql::query_built(&format!(
        "{DOCUMENTS}
         select r.id, r.name from (select distinct on (party_id) party_id as id, party_name as name from docs
                                   where party_id is not null and party_name is not null order by party_id) r
         order by lower(r.name), r.id"
    ))
    .bind(CREDIT_NOTE_SERIES)
    .all()
    .await?;
    Ok(Json(BillingDocumentPage {
        items: rows.into_iter().map(|r| r.row).collect(),
        total,
        page: page.page(),
        per_page: page.per_page(),
        total_cents,
        recipients,
    }))
}

/// Un documento collegato: la nota che storna una fattura, la fattura stornata, il preventivo da
/// cui è nata una fattura o la fattura nata da un preventivo.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct DocumentRef {
    /// `invoice`, `credit_note` o `estimate`.
    pub kind: String,
    pub id: Uuid,
    pub number: String,
}

/// Le righe di un documento e i documenti collegati.
#[derive(Serialize, utoipa::ToSchema)]
pub struct BillingDocumentLines {
    pub lines: Vec<InvoiceLine>,
    pub references: Vec<DocumentRef>,
}

/// Righe e collegamenti di una fattura o nota di credito elettronica (`fiscal_document`), di una
/// bozza (`invoice_draft`) o di un preventivo (`estimate`). Permesso `person.read`.
#[utoipa::path(get, path = "/billing-documents/{kind}/{id}/lines", tag = "money",
    params(("kind" = String, Path, description = "`fiscal_document`, `invoice_draft` o `estimate`"), ("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = BillingDocumentLines), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn lines(
    current: CurrentAccount,
    Params((kind, id)): Params<(String, Uuid)>,
) -> laravel::Result<Json<BillingDocumentLines>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let sql = match kind.as_str() {
        "fiscal_document" => {
            "select lines from fiscal_document where id = $1 and (kind = 'invoice' or (kind = 'credit_note' and series = $2))"
        }
        "invoice_draft" => "select lines from invoice_draft where id = $1",
        "estimate" => "select lines from estimate where id = $1",
        _ => return Err(AppError::NotFound.into()),
    };
    // SQL: una delle query fisse qui sopra, scelta dal tipo
    let query = crate::sql::query_built(sql).bind(id);
    let query = if kind == "fiscal_document" {
        query.bind(CREDIT_NOTE_SERIES)
    } else {
        query
    };
    let lines: sqlx::types::Json<Vec<InvoiceLine>> =
        query.scalar_optional().await?.ok_or(AppError::NotFound)?;
    // SQL: i collegamenti nei due versi, con i numeri come nell'elenco
    let references: Vec<DocumentRef> = crate::sql::query(
        "select 'credit_note' as kind, n.id, 'NC' || n.year || '/' || lpad(n.number::text, greatest(4, length(n.number::text)), '0') as number
         from fiscal_document n
         where $2 = 'fiscal_document' and n.related_document_id = $1 and n.kind = 'credit_note' and n.series = $3
         union all
         select 'invoice', r.id, r.year || '/' || lpad(r.number::text, greatest(4, length(r.number::text)), '0')
         from fiscal_document d join fiscal_document r on r.id = d.related_document_id
         where $2 = 'fiscal_document' and d.id = $1 and d.kind = 'credit_note' and r.kind = 'invoice'
         union all
         select 'estimate', e.id, 'P' || e.year || '/' || lpad(e.number::text, greatest(4, length(e.number::text)), '0')
         from estimate e where $2 = 'fiscal_document' and e.invoice_id = $1
         union all
         select 'invoice', d.id, d.year || '/' || lpad(d.number::text, greatest(4, length(d.number::text)), '0')
         from estimate e join fiscal_document d on d.id = e.invoice_id where $2 = 'estimate' and e.id = $1
         order by 3",
    )
    .bind(id)
    .bind(&kind)
    .bind(CREDIT_NOTE_SERIES)
    .all()
    .await?;
    Ok(Json(BillingDocumentLines {
        lines: lines.0,
        references,
    }))
}
