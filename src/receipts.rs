//! Ricevute (analisi M7): una per incasso, numerata senza buchi per entità e anno, composta dal
//! modello "ricevuta" con i dati di quel momento (chi emette, chi paga, per chi, le righe), che il
//! documento conserva: il PDF si rifà identico anche se l'anagrafica o il modello cambiano.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col};
use laravel::model::create;

use crate::AppState;
use crate::actions::document_templates::{context_for, ensure_defaults};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};
use crate::pdf;
use crate::support::time::{from_naive, to_naive};

/// Metodo di pagamento come si scrive sulla ricevuta, sempre in italiano.
/// Indirizzo e QR della verifica pubblica di un documento.
pub(crate) fn add_verification(data: &mut Value, origin: &str, code: &str) -> Result<(), AppError> {
    let verify_url = format!("{origin}/verifica/{code}");
    data["document"]["verify_url"] = json!(verify_url);
    data["document"]["qr_svg"] = json!(
        qrcode::QrCode::new(verify_url.as_bytes())
            .map_err(|e| AppError::Internal(e.to_string()))?
            .render::<qrcode::render::svg::Color>()
            .min_dimensions(90, 90)
            .build()
    );
    Ok(())
}

pub(crate) fn method_it(method: &str) -> &'static str {
    match method {
        "cash" => "contanti",
        "bank_transfer" => "bonifico",
        "pos" => "POS",
        "check" => "assegno",
        "card" => "carta",
        "sepa_debit" => "addebito SEPA",
        _ => "altro",
    }
}

/// Regola, dicitura, età minima e massima, beneficiario, nascita, importo.
type DeductionRow = (
    String,
    String,
    Option<i16>,
    Option<i16>,
    String,
    Option<NaiveDate>,
    i64,
);

/// Diciture delle detrazioni per le righe dell'incasso: voci di listino detraibili, regola del tipo
/// di offerta valida in quel giorno, beneficiario nell'età prevista, entità con la registrazione
/// richiesta in corso. Un addebito senza voce di listino (a mano) non conta.
async fn deductions(payment: Uuid, day: NaiveDate) -> Result<Vec<Value>, AppError> {
    // SQL: nove join con la regola fiscale in vigore e le registrazioni richieste (`any` su un array)
    let rows: Vec<DeductionRow> = crate::sql::query(
        "select r.code, r.wording, r.min_age, r.max_age, p.first_name || ' ' || p.last_name, p.birth_date,
                sum(pa.amount_cents)::bigint
         from payment_allocation pa
         join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
         join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         join offer_price op on op.tenant_id = c.tenant_id and op.id = c.offer_price_id and op.deductible
         join enrollment e on e.tenant_id = c.tenant_id and e.id = c.enrollment_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
         join platform.tax_rule r on r.code = t.deduction_rule_code
                                 and r.valid_from <= $2 and (r.valid_to is null or r.valid_to >= $2)
         join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         where pa.payment_id = $1
           and exists (select 1 from legal_entity_registration g
                       where g.tenant_id = c.tenant_id and g.legal_entity_id = c.legal_entity_id
                         and g.registry = any(r.requires_registration)
                         and (g.since is null or g.since <= $2) and (g.until is null or g.until >= $2))
         group by r.code, r.wording, r.min_age, r.max_age, p.id, p.first_name, p.last_name, p.birth_date",
    )
    .bind(payment)
    .bind(day).all()
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(code, wording, min, max, name, birth, amount)| {
            // senza data di nascita l'età non si verifica: niente dicitura
            let age = crate::actions::conditions::age_on(birth?, day);
            let ok =
                min.is_none_or(|m| age >= i64::from(m)) && max.is_none_or(|m| age <= i64::from(m));
            ok.then(|| {
                let text = wording
                    .replace("{beneficiary}", &name)
                    .replace("{birth_date}", &birth?.format("%d/%m/%Y").to_string());
                Some(json!({"rule": code, "wording": text, "amount": amount}))
            })
            .flatten()
        })
        .collect())
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Receipt {
    pub id: Uuid,
    /// Numero come si stampa: anno/progressivo.
    pub number: String,
}

/// Emette la ricevuta di un incasso riuscito, nella transazione del chiamante (il contatore resta
/// bloccato fino al commit: nessun buco).
/// Descrizione, importo, natura, persona, trattamento fiscale della natura.
type LineRow = (String, i64, Option<String>, Uuid, Option<String>);

/// Soglia oltre la quale una ricevuta per somme fuori campo IVA o esenti vuole il bollo da 2 €.
const STAMP_DUTY_THRESHOLD: i64 = 7747;
const STAMP_DUTY_CENTS: i64 = 200;

/// Bollo della ricevuta secondo la regola dell'entità, se la parte senza IVA supera la soglia:
/// modo, importo e dicitura. Un'esenzione senza dicitura non scrive niente.
pub(crate) async fn stamp_duty(entity: Uuid, untaxed: i64) -> Result<Value, AppError> {
    if untaxed <= STAMP_DUTY_THRESHOLD {
        return Ok(Value::Null);
    }
    let (mode, text): (String, Option<String>) = db::table("legal_entity")
        .select(["stamp_duty", "stamp_duty_text"])
        .filter(col("id").eq(entity))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let wording = match mode.as_str() {
        "physical" => {
            Some(text.unwrap_or_else(|| "Marca da bollo da 2,00 € applicata sull'originale".into()))
        }
        _ => text,
    };
    Ok(wording.map_or(Value::Null, |w| {
        json!({"mode": mode, "amount": if mode == "exempt" { 0 } else { STAMP_DUTY_CENTS }, "wording": w})
    }))
}

pub(crate) async fn issue(
    tenant: &crate::tenancy::Tenant,
    payment: Uuid,
    origin: &str,
) -> Result<Receipt, AppError> {
    issue_replacing(tenant, payment, origin, None).await
}

/// La ricevuta in vigore di un incasso, per le join su `d`: non sostituita da una riemissione.
pub(crate) const CURRENT: &str = "not exists (select 1 from fiscal_document r
    where r.tenant_id = d.tenant_id and r.related_document_id = d.id and r.kind = 'receipt')";

/// Emette la ricevuta, o con `replaces` quella che sostituisce una ricevuta già stornata.
async fn issue_replacing(
    tenant: &crate::tenancy::Tenant,
    payment: Uuid,
    origin: &str,
    replaces: Option<(Uuid, String)>,
) -> Result<Receipt, AppError> {
    let found = models::Payment::query()
        .filter(models::Payment::id.eq(payment))
        .filter(models::Payment::status.eq("succeeded"))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (entity, payer, method, total) = (
        found.legal_entity_id,
        found.payer_person_id,
        found.method,
        found.amount_cents,
    );
    let issued_on = found.received_on.map(to_naive).ok_or(AppError::NotFound)?;
    let already = models::FiscalDocument::query()
        .filter(models::FiscalDocument::payment_id.eq(payment))
        .filter(models::FiscalDocument::kind.eq("receipt"))
        .exists()
        .await?;
    if already && replaces.is_none() {
        return Err(AppError::ReceiptExists);
    }
    // righe: una per addebito coperto, con la natura dell'entrata, il suo trattamento e per chi è
    // SQL: somme per addebito con la natura dalla voce o dal catalogo (join e `group by`)
    let lines: Vec<LineRow> = crate::sql::query(
        "select c.description, sum(pa.amount_cents)::bigint,
                coalesce(rc.revenue_nature_code, c.revenue_nature_code), c.person_id, n.treatment
         from payment_allocation pa
         join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
         join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         left join revenue_category rc on rc.tenant_id = c.tenant_id and rc.id = c.revenue_category_id
         left join platform.revenue_nature n on n.code = coalesce(rc.revenue_nature_code, c.revenue_nature_code)
         where pa.payment_id = $1
         group by c.id, c.description, rc.revenue_nature_code, c.revenue_nature_code, c.person_id, c.created_at,
                  n.treatment
         order by c.created_at",
    )
    .bind(payment).all()
    .await?;
    // beneficiario: la persona degli addebiti, se è una sola e non è chi paga (detrazioni dei figli)
    let mut people: Vec<Uuid> = lines.iter().map(|l| l.3).collect();
    people.dedup();
    let beneficiary: Option<Value> = match people.as_slice() {
        [one] if Some(*one) != payer => models::Person::find(*one).await?.map(|p| {
            json!({"full_name": format!("{} {}", p.first_name, p.last_name), "tax_code": p.tax_code,
                   "birth_date": p.birth_date.map(|d| to_naive(d).to_string())})
        }),
        _ => None,
    };

    ensure_defaults().await?;
    let template = crate::layouts::latest("ricevuta").await?.id;
    let year = issued_on.year() as i16;
    // SQL: il numero successivo della serie da `next_document_number`, un upsert atomico
    let number: i32 = crate::sql::query("select next_document_number($1, 'receipt', '', $2)")
        .bind(entity)
        .bind(year)
        .scalar_one()
        .await?;
    let shown = format!("{year}/{number:04}");
    let code = Uuid::new_v4().simple().to_string()[..12].to_uppercase();
    let mut data = context_for(tenant, "receipt", payer, Some(entity), &code).await?;
    let items: Vec<Value> = lines
        .iter()
        .map(|(description, amount, nature, _, _)| {
            json!({"description": description, "amount": amount, "revenue_nature": nature})
        })
        .collect();
    data["receipt"] = json!({"number": shown, "date": issued_on.to_string(), "method": method_it(&method),
                             "items": items, "total": total,
                             "replaces": replaces.as_ref().map(|r| r.1.clone())});
    data["beneficiary"] = beneficiary.clone().unwrap_or(Value::Null);
    data["deductions"] = json!(deductions(payment, issued_on).await?);
    let untaxed: i64 = lines
        .iter()
        .filter(|l| l.4.as_deref() != Some("commercial"))
        .map(|l| l.1)
        .sum();
    data["stamp_duty"] = stamp_duty(entity, untaxed).await?;
    add_verification(&mut data, origin, &code)?;
    // si emette solo ciò che si compone
    crate::layouts::render_latest("ricevuta", &data).await?;
    let lines = json!(items);
    let id = create!(models::FiscalDocument {
        legal_entity_id: entity,
        kind: "receipt",
        year,
        number,
        issued_on: from_naive(issued_on),
        payment_id: payment,
        issuer: &data["org"],
        recipient: &data["person"],
        beneficiary,
        lines,
        total_cents: total,
        document_template_id: template,
        data: &data,
        verification_code: &code,
        related_document_id: replaces.map(|r| r.0),
    })
    .await?
    .id;
    Ok(Receipt { id, number: shown })
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
pub struct ReissueInput {
    /// Motivo, scritto sulla nota di credito della ricevuta sostituita.
    pub reason: String,
}

/// Riemette una ricevuta ricalcolata (righe, detrazioni, beneficiario) con i dati di oggi: la
/// storna per intero con una nota di credito e ne emette una nuova per lo stesso incasso, che dice
/// quale sostituisce. Solo una ricevuta in vigore e non già stornata, nemmeno in parte. Permessi
/// `payment.record` e `refund.approve`.
#[utoipa::path(post, path = "/fiscal-documents/{fiscal_document}/reissue", tag = "money", params(("fiscal_document" = Uuid, Path)),
    request_body = ReissueInput, security(("session" = [])),
    responses((status = 201, body = Receipt), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`payment.invalid`: già sostituita o stornata")))]
pub async fn reissue(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(r): Json<ReissueInput>,
) -> Result<(StatusCode, Json<Receipt>), AppError> {
    current.authorize(PaymentPolicy::record, ()).await?;
    current.authorize(PaymentPolicy::refund, ()).await?;
    // SQL: lucchetto sulla ricevuta in vigore e non stornata, in una sola lettura
    let (payment, shown, free): (Uuid, String, bool) = crate::sql::query_built(&format!(
        "select d.payment_id, d.year || '/' || lpad(d.number::text, 4, '0'),
                {CURRENT} and not exists (select 1 from fiscal_document n
                                          where n.related_document_id = d.id and n.kind = 'credit_note')
         from fiscal_document d where d.id = $1 and d.kind = 'receipt' and d.payment_id is not null
         for update"
    ))
    .bind(id).optional()
    .await?
    .ok_or(AppError::NotFound)?;
    if !free {
        return Err(AppError::PaymentInvalid(
            "ricevuta già sostituita o stornata".into(),
        ));
    }
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    crate::fiscal::issue_credit_note(&origin, id, None, &r.reason).await?;
    let receipt = issue_replacing(&current.tenant, payment, &origin, Some((id, shown))).await?;
    Ok((StatusCode::CREATED, Json(receipt)))
}

/// Emette la ricevuta di un incasso che non l'ha ancora. Permesso `payment.record`.
#[utoipa::path(post, path = "/payments/{payment}/receipt", tag = "money", params(("payment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 201, body = Receipt), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`receipt.exists`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(payment): Path<Uuid>,
) -> Result<(StatusCode, Json<Receipt>), AppError> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let receipt = issue(&current.tenant, payment, &origin).await?;
    Ok((StatusCode::CREATED, Json(receipt)))
}

/// PDF/A di un documento fiscale, ricomposto dalla sua versione del modello e dai suoi dati.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/fiscal-documents/{fiscal_document}/pdf", tag = "money", params(("fiscal_document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF/A", content_type = "application/pdf"),
              (status = 404, body = ErrorBody), (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn pdf(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    document_pdf(&state, id).await
}

/// PDF/A di un documento fiscale, ricomposto dai dati conservati: dal back-office o dal portale.
pub(crate) async fn document_pdf(state: &AppState, id: Uuid) -> Result<Response, AppError> {
    // la nota di credito non ha un modello dell'ente: usa quello interno
    // la nota di credito e la ricevuta per erogazione liberale stanno sulla carta intestata
    // SQL: il modello del documento con le scelte predefinite (join e `case`)
    #[allow(clippy::type_complexity)]
    let (html, own_paper, parent, data, year, number, created_at): (
        String,
        Option<String>,
        Option<String>,
        Value,
        i16,
        i32,
        chrono::DateTime<chrono::Utc>,
    ) = crate::sql::query(
        "select coalesce(t.html, case d.kind when 'donation_receipt' then $3 else $2 end),
                case when t.id is null then 'a4' else t.paper end,
                case when t.id is null then $4 else t.parent_code end,
                d.data, d.year, d.number, d.created_at from fiscal_document d
         left join document_template t on t.tenant_id = d.tenant_id and t.id = d.document_template_id
         where d.id = $1",
    )
    .bind(id)
    .bind(crate::fiscal::CREDIT_NOTE_HTML)
    .bind(crate::donations::DONATION_HTML)
    .bind(crate::layouts::LETTERHEAD).optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let source = crate::layouts::Layout {
        code: "",
        html: &html,
        paper: own_paper.as_deref(),
        parent: parent.as_deref(),
    };
    let (html, paper) = crate::layouts::compose(source, &data, Some(created_at)).await?;
    let bytes = pdf::render(state.pdf_service.as_deref(), html, paper, true).await?;
    let mut res = bytes.into_response();
    let headers = res.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!(
            "attachment; filename=\"ricevuta-{year}-{number:04}.pdf\""
        ))
        .map_err(|e| AppError::Internal(e.to_string()))?,
    );
    Ok(res)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Verification {
    /// `receipt`, `credit_note` o `document`.
    pub kind: String,
    pub title: String,
    pub issued_on: NaiveDate,
    pub issuer: String,
    /// Importo, per le ricevute.
    pub total_cents: Option<i64>,
}

/// Verifica pubblica di un documento dal suo codice (il QR stampato): dice chi l'ha emesso, quando
/// e per quanto, senza dati delle persone. Nessun accesso richiesto.
#[utoipa::path(get, path = "/public/documents/{code}", tag = "public", params(("code" = String, Path)),
    responses((status = 200, body = Verification), (status = 404, body = ErrorBody)))]
pub async fn verify(
    _tenant: crate::tenancy::Tenant,
    Path(code): Path<String>,
) -> Result<Json<Verification>, AppError> {
    // SQL: `union all` di documenti fiscali e documenti emessi
    let found: Option<(String, String, NaiveDate, String, Option<i64>)> = crate::sql::query(
        "select d.kind, case d.kind when 'credit_note' then 'Nota di credito n. '
                                    when 'donation_receipt' then 'Ricevuta di erogazione liberale n. '
                                    else 'Ricevuta n. ' end
                    || d.year || '/' || lpad(d.number::text, 4, '0'), d.issued_on,
                coalesce(d.issuer ->> 'name', ''), d.total_cents
         from fiscal_document d where d.verification_code = $1
         union all
         select 'document', t.name, (d.issued_at at time zone 'Europe/Rome')::date,
                coalesce(d.data -> 'org' ->> 'name', ''), null
         from issued_document d join document_template t on t.tenant_id = d.tenant_id and t.id = d.document_template_id
         where d.verification_code = $1",
    )
    .bind(code.trim().to_uppercase()).optional()
    .await?;
    let (kind, title, issued_on, issuer, total_cents) = found.ok_or(AppError::NotFound)?;
    Ok(Json(Verification {
        kind,
        title,
        issued_on,
        issuer,
        total_cents,
    }))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TaxRule {
    pub code: String,
    pub name: String,
    pub legal_ref: String,
    pub requires_registration: Vec<String>,
}

/// Detrazioni del catalogo della piattaforma in vigore oggi. Permesso `person.read`.
#[utoipa::path(get, path = "/tax-rules", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<TaxRule>)))]
pub async fn tax_rules(current: CurrentAccount) -> Result<Json<Vec<TaxRule>>, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    // SQL: colonna `requires_registration text[]` del catalogo
    let rows = crate::sql::query(
        "select code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, legal_ref, requires_registration
         from platform.tax_rule
         where valid_from <= current_date and (valid_to is null or valid_to >= current_date) order by code",
    )
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}
