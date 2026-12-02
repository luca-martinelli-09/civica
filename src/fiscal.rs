//! Note di credito e riepilogo annuo per la dichiarazione (analisi M7). Una ricevuta emessa non
//! cambia: si storna, per intero o in parte e anche più volte fino al totale, con note di credito
//! numerate senza buchi, collegate, che portano il motivo. Il riepilogo di chi paga somma, per anno,
//! beneficiario e detrazione, quanto resta delle ricevute dopo gli storni, con la parte detraibile
//! entro il tetto della regola.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use chrono::Datelike;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col};
use laravel::model::create;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};
use crate::permissions::PERSON_WRITE;
use crate::support::time::from_naive;
use crate::tabular::{Cell, FileFormat, Table};

/// Modello interno della nota di credito: non è un modello dell'ente, il documento è sempre questo.
pub const CREDIT_NOTE_HTML: &str = r#"<style>
  body { font-family: "DejaVu Sans", sans-serif; font-size: 10pt; color: #1f1d1a; }
  .number { text-align: right; } h1 { font-size: 15pt; margin: 18pt 0 4pt; } .muted { color: #6b655c; }
  table { width: 100%; border-collapse: collapse; margin-top: 14pt; }
  th { text-align: left; border-bottom: 1pt solid #1f1d1a; padding: 4pt; }
  td { padding: 4pt; border-bottom: 0.5pt solid #e5e0d8; } .amount { text-align: right; white-space: nowrap; }
  tfoot td { font-weight: bold; border-bottom: none; } footer { margin-top: 28pt; font-size: 8pt; }
</style>
<div class="muted number">Nota di credito n. {{ credit_note.number }} del {{ credit_note.date | date }}</div>
<h1>Nota di credito</h1>
<p>A storno della ricevuta n. {{ credit_note.receipt_number }} del {{ receipt.date | date }} intestata a <strong>{{ person.full_name }}</strong>{% if beneficiary %}, per {{ beneficiary.full_name }}{% endif %}.</p>
<p>Motivo: {{ credit_note.reason }}</p>
<table>
  <thead><tr><th>Descrizione</th><th class="amount">Importo stornato</th></tr></thead>
  <tbody>{% for item in credit_note.items | default(receipt.items) %}<tr><td>{{ item.description }}</td><td class="amount">{{ item.amount | money }}</td></tr>{% endfor %}</tbody>
  <tfoot><tr><td>Totale stornato</td><td class="amount">{{ credit_note.total | default(receipt.total) | money }}</td></tr></tfoot>
</table>
<footer class="muted">{% if verify_qr %}<div style="width:22mm">{{ verify_qr }}</div>{% endif %}Codice di verifica {{ document.verification_code }}{% if document.verify_url %} · {{ document.verify_url }}{% endif %}</footer>"#;

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreditNoteInput {
    pub reason: String,
    /// Importo da stornare; senza, tutto quanto non è ancora stornato.
    #[serde(default)]
    pub amount_cents: Option<i64>,
}

#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct CreditNote {
    pub id: Uuid,
    pub number: String,
}

/// Storna una ricevuta, per intero o in parte, con una nota di credito. Il denaro non si muove qui:
/// il rimborso o il credito si registrano a parte. Permesso `refund.approve`.
#[utoipa::path(post, path = "/fiscal-documents/{fiscal_document}/credit-note", tag = "money", params(("fiscal_document" = Uuid, Path)),
    request_body = CreditNoteInput, security(("session" = [])),
    responses((status = 201, body = CreditNote), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`payment.invalid`: importo oltre il resto"),
              (status = 409, body = ErrorBody, description = "`receipt.exists`: già stornata del tutto")))]
pub async fn credit_note(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(c): Json<CreditNoteInput>,
) -> Result<(StatusCode, Json<CreditNote>), AppError> {
    current.authorize(PaymentPolicy::refund, ()).await?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let note = issue_credit_note(&origin, id, c.amount_cents, &c.reason).await?;
    Ok((StatusCode::CREATED, Json(note)))
}

/// Nota di credito per `amount` (senza: tutto quanto resta) di una ricevuta, collegata.
pub(crate) async fn issue_credit_note(
    origin: &str,
    id: Uuid,
    amount: Option<i64>,
    reason: &str,
) -> Result<CreditNote, AppError> {
    let reason = reason.trim();
    if reason.is_empty() {
        return Err(AppError::PaymentInvalid("motivo dello storno".into()));
    }
    let receipt = models::FiscalDocument::query()
        .filter(models::FiscalDocument::id.eq(id))
        .filter(models::FiscalDocument::kind.is_in(["receipt", "donation_receipt"]))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (entity, payment, year, number, total) = (
        receipt.legal_entity_id,
        receipt.payment_id,
        receipt.year,
        receipt.number,
        receipt.total_cents,
    );
    let data = receipt.data.unwrap_or(Value::Null);
    // le note di credito hanno il totale negativo
    let reversed = -db::table("fiscal_document")
        .filter(col("related_document_id").eq(id) & col("kind").eq("credit_note"))
        .sum::<i64>("total_cents")
        .await?
        .unwrap_or(0);
    let left = total - reversed;
    if left <= 0 {
        return Err(AppError::ReceiptExists);
    }
    let amount = amount.unwrap_or(left);
    if amount <= 0 || amount > left {
        return Err(AppError::PaymentInvalid("importo dello storno".into()));
    }
    let today = crate::tenancy::today().await?;
    let note_year = today.year() as i16;
    // SQL: il numero successivo della serie da `next_document_number`, un upsert atomico
    let note_number: i32 =
        crate::sql::query("select next_document_number($1, 'credit_note', '', $2)")
            .bind(entity)
            .bind(note_year)
            .scalar_one()
            .await?;
    let shown = format!("{note_year}/{note_number:04}");
    let code = Uuid::new_v4().simple().to_string()[..12].to_uppercase();
    let verify_url = format!("{origin}/verifica/{code}");
    let mut note = data.clone();
    // lo storno di tutta la ricevuta ne riprende le righe; uno parziale è una riga sola
    let items = if amount == total {
        note["receipt"]["items"].clone()
    } else {
        json!([{"description": "Storno parziale della ricevuta", "amount": amount}])
    };
    note["credit_note"] = json!({"number": shown, "date": today.to_string(), "reason": reason,
                                 "receipt_number": format!("{year}/{number:04}"),
                                 "items": items, "total": amount});
    note["document"] = json!({
        "verification_code": code,
        "verify_url": verify_url,
        "qr_svg": qrcode::QrCode::new(verify_url.as_bytes())
            .map_err(|e| AppError::Internal(e.to_string()))?
            .render::<qrcode::render::svg::Color>()
            .min_dimensions(90, 90)
            .build(),
    });
    crate::layouts::on_letterhead(CREDIT_NOTE_HTML, &note, None).await?;
    let note_id = create!(models::FiscalDocument {
        legal_entity_id: entity,
        kind: "credit_note",
        year: note_year,
        number: note_number,
        issued_on: from_naive(today),
        payment_id: payment,
        related_document_id: id,
        issuer: &note["org"],
        recipient: &note["person"],
        beneficiary: Some(note["beneficiary"].clone()).filter(|b| !b.is_null()),
        lines: &note["credit_note"]["items"],
        total_cents: -amount,
        data: &note,
        verification_code: &code,
    })
    .await?
    .id;
    Ok(CreditNote {
        id: note_id,
        number: shown,
    })
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct SummaryQuery {
    /// Anno delle ricevute (predefinito: l'anno scorso, quello della dichiarazione).
    pub year: Option<i16>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct DeductionSummary {
    pub rule: String,
    pub rule_name: String,
    pub legal_ref: String,
    /// Chi paga, come scritto sulle ricevute.
    pub payer: String,
    pub payer_tax_code: Option<String>,
    pub beneficiary: String,
    pub beneficiary_tax_code: Option<String>,
    /// Pagato con le ricevute, tolti gli storni.
    pub paid_cents: i64,
    pub cap_cents: Option<i64>,
    /// Pagato entro il tetto della regola.
    pub deductible_cents: i64,
    pub receipts: Vec<String>,
}

/// Detrazioni delle ricevute di un anno per pagante, beneficiario e regola, con `filter` su `d`
/// (ricevuta) e `p` (incasso) e il suo valore in `$1`.
pub(crate) async fn summary(
    filter: &'static str,
    value: Option<Uuid>,
    year: i16,
    locale: &str,
) -> Result<Vec<DeductionSummary>, AppError> {
    // SQL: `lateral` sugli storni e sulle detrazioni del jsonb (`jsonb_to_recordset`), `array_agg`
    let rows: Vec<SummaryRow> = crate::sql::query_built(&format!(
        "select x.rule, coalesce(r.name_i18n ->> $3, r.name_i18n ->> 'it') as rule_name, r.legal_ref,
                d.data -> 'person' ->> 'full_name' as payer, d.data -> 'person' ->> 'tax_code' as payer_tax_code,
                coalesce(d.data -> 'beneficiary' ->> 'full_name', d.data -> 'person' ->> 'full_name') as beneficiary,
                coalesce(d.data -> 'beneficiary' ->> 'tax_code', d.data -> 'person' ->> 'tax_code') as beneficiary_tax_code,
                -- ogni detrazione scende in proporzione a quanto della ricevuta è stornato
                round(sum(x.amount::numeric * k.kept / d.total_cents))::bigint as paid_cents, r.cap_cents,
                array_agg(distinct d.year || '/' || lpad(d.number::text, 4, '0')) as receipts
         from fiscal_document d
         join payment p on p.tenant_id = d.tenant_id and p.id = d.payment_id
         cross join lateral (select d.total_cents + coalesce(sum(n.total_cents), 0) as kept from fiscal_document n
                             where n.related_document_id = d.id and n.kind = 'credit_note') k
         cross join lateral jsonb_to_recordset(coalesce(d.data -> 'deductions', '[]')) as x(rule text, amount bigint)
         join platform.tax_rule r on r.code = x.rule
         where d.kind in ('receipt', 'donation_receipt') and d.year = $2 and k.kept > 0 and {filter}
         group by x.rule, r.name_i18n, r.legal_ref, r.cap_cents, p.payer_person_id, 4, 5, 6, 7
         order by 4, 6, x.rule"
    ))
    .bind(value)
    .bind(year)
    .bind(locale).all()
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| DeductionSummary {
            // shortcut: il tetto vale per le ricevute di questo ente, non per quelle di altri
            deductible_cents: r.cap_cents.map_or(r.paid_cents, |c| r.paid_cents.min(c)),
            rule: r.rule,
            rule_name: r.rule_name,
            legal_ref: r.legal_ref,
            payer: r.payer.unwrap_or_default(),
            payer_tax_code: r.payer_tax_code,
            beneficiary: r.beneficiary.unwrap_or_default(),
            beneficiary_tax_code: r.beneficiary_tax_code,
            paid_cents: r.paid_cents,
            cap_cents: r.cap_cents,
            receipts: r.receipts,
        })
        .collect())
}

fn year_or_last(year: Option<i16>) -> i16 {
    year.unwrap_or_else(|| crate::tenancy::today_offline().year() as i16 - 1)
}

/// Riepilogo delle detrazioni di chi paga, per anno: per i 730. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/tax-summary", tag = "money", params(("person" = Uuid, Path), SummaryQuery),
    security(("session" = [])), responses((status = 200, body = Vec<DeductionSummary>)))]
pub async fn tax_summary(
    current: CurrentAccount,
    Path(payer): Path<Uuid>,
    Query(q): Query<SummaryQuery>,
) -> Result<Json<Vec<DeductionSummary>>, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = summary(
        "p.payer_person_id = $1",
        Some(payer),
        year_or_last(q.year),
        &current.tenant.default_locale,
    )
    .await?;
    Ok(Json(rows))
}

/// Il modello del riepilogo in PDF.
pub(crate) const TAX_TEMPLATE: &str = "riepilogo-730";

/// I dati del riepilogo per il modello `riepilogo-730`: `tax.year`, `tax.rows`, `tax.total`.
/// Senza spese detraibili nell'anno non c'è niente da emettere.
pub(crate) async fn tax_document_data(
    payer: Uuid,
    year: i16,
    locale: &str,
) -> Result<Value, AppError> {
    let rows = summary("p.payer_person_id = $1", Some(payer), year, locale).await?;
    if rows.is_empty() {
        return Err(AppError::RequestInvalid(format!(
            "nessuna spesa detraibile nel {year}"
        )));
    }
    let total: i64 = rows.iter().map(|r| r.deductible_cents).sum();
    let rows: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({"beneficiary": r.beneficiary, "beneficiary_tax_code": r.beneficiary_tax_code,
                   "rule_name": r.rule_name, "legal_ref": r.legal_ref, "receipts": r.receipts.join(", "),
                   "paid": r.paid_cents, "cap": r.cap_cents, "deductible": r.deductible_cents})
        })
        .collect();
    Ok(json!({"tax": {"year": year, "rows": rows, "total": total}}))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TaxDocumentInput {
    pub year: i16,
}

/// Emette il riepilogo per il 730 di chi paga come documento, dal modello `riepilogo-730`, con
/// il QR della verifica: resta fra i documenti emessi della persona. Permesso `person.write`.
#[utoipa::path(post, path = "/persons/{person}/tax-summary/document", tag = "money", params(("person" = Uuid, Path)),
    request_body = TaxDocumentInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved),
              (status = 400, body = ErrorBody, description = "`request.invalid`: niente da riepilogare")))]
pub async fn tax_document(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(payer): Path<Uuid>,
    Json(t): Json<TaxDocumentInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    current.require(PERSON_WRITE).await?;
    let extra = tax_document_data(payer, t.year, &current.tenant.default_locale).await?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let id = crate::actions::document_templates::issue_verifiable(
        &current,
        TAX_TEMPLATE,
        payer,
        extra,
        &origin,
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct EntitySummaryQuery {
    /// Anno delle ricevute (predefinito: l'anno scorso).
    pub year: Option<i16>,
    /// Entità che ha emesso le ricevute; senza, tutte.
    pub legal_entity_id: Option<Uuid>,
    /// `csv` (predefinito), `xlsx` o `pdf`; solo per l'esportazione.
    #[param(inline)]
    pub format: Option<FileFormat>,
}

/// Filtro di `summary` per entità; senza, tutte.
const BY_ENTITY: &str = "($1::uuid is null or d.legal_entity_id = $1)";

async fn entity_summary(
    _state: &AppState,
    current: &CurrentAccount,
    q: &EntitySummaryQuery,
) -> Result<Vec<DeductionSummary>, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = summary(
        BY_ENTITY,
        q.legal_entity_id,
        year_or_last(q.year),
        &current.tenant.default_locale,
    )
    .await?;
    Ok(rows)
}

/// Detrazioni dell'anno di tutti i paganti: per chi prepara i 730 o la comunicazione all'Agenzia.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/fiscal/tax-summary", tag = "money", params(EntitySummaryQuery),
    security(("session" = [])), responses((status = 200, body = Vec<DeductionSummary>)))]
pub async fn entity_tax_summary(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<EntitySummaryQuery>,
) -> Result<Json<Vec<DeductionSummary>>, AppError> {
    Ok(Json(entity_summary(&state, &current, &q).await?))
}

/// La tabella delle detrazioni dell'anno, senza permessi né transazione.
pub(crate) async fn tax_summary_table(
    locale: &str,
    year: i32,
    legal_entity_id: Option<Uuid>,
) -> Result<Table, AppError> {
    let year = i16::try_from(year).map_err(|_| AppError::DatesInvalid)?;
    let rows = summary(BY_ENTITY, legal_entity_id, year, locale).await?;
    let euros = |c: i64| Cell::Text(format!("{},{:02}", c / 100, c % 100));
    let text = |v: Option<String>| v.map_or(Cell::Empty, Cell::Text);
    Ok(Table {
        name: format!("detrazioni-{year}"),
        headers: [
            "Pagante",
            "Codice fiscale pagante",
            "Beneficiario",
            "Codice fiscale beneficiario",
            "Detrazione",
            "Riferimento",
            "Pagato",
            "Detraibile",
            "Ricevute",
        ]
        .map(String::from)
        .to_vec(),
        rows: rows
            .into_iter()
            .map(|r| {
                vec![
                    Cell::Text(r.payer),
                    text(r.payer_tax_code),
                    Cell::Text(r.beneficiary),
                    text(r.beneficiary_tax_code),
                    Cell::Text(r.rule_name),
                    Cell::Text(r.legal_ref),
                    euros(r.paid_cents),
                    euros(r.deductible_cents),
                    Cell::Text(r.receipts.join(", ")),
                ]
            })
            .collect(),
        archival: false,
    })
}

/// Le stesse detrazioni come file, una riga per pagante, beneficiario e detrazione. Permesso `person.read`.
#[utoipa::path(get, path = "/fiscal/tax-summary/export", tag = "money", params(EntitySummaryQuery),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream")))]
pub async fn export_tax_summary(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<EntitySummaryQuery>,
) -> Result<Response, AppError> {
    let year = year_or_last(q.year);
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let table = tax_summary_table(
        &current.tenant.default_locale,
        year.into(),
        q.legal_entity_id,
    )
    .await?;
    table
        .download(
            q.format.unwrap_or(FileFormat::Csv),
            state.pdf_service.as_deref(),
            &format!("Detrazioni {year}"),
        )
        .await
}

#[derive(sqlx::FromRow)]
struct SummaryRow {
    rule: String,
    rule_name: String,
    legal_ref: String,
    payer: Option<String>,
    payer_tax_code: Option<String>,
    beneficiary: Option<String>,
    beneficiary_tax_code: Option<String>,
    paid_cents: i64,
    cap_cents: Option<i64>,
    receipts: Vec<String>,
}
