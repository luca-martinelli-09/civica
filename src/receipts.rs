//! Ricevute (analisi M7): una per incasso, numerata senza buchi per entità e anno, composta dal
//! modello "ricevuta" con i dati di quel momento (chi emette, chi paga, per chi, le righe), che il
//! documento conserva: il PDF si rifà identico anche se l'anagrafica o il modello cambiano.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::document_templates::{context_for, ensure_defaults};
use crate::error::{AppError, ErrorBody};
use crate::pdf;
use crate::permissions::{PAYMENT_RECORD, PERSON_READ, REFUND_APPROVE};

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
async fn deductions(
    conn: &mut PgConnection,
    payment: Uuid,
    day: NaiveDate,
) -> Result<Vec<Value>, AppError> {
    let rows: Vec<DeductionRow> = sqlx::query_as(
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
    .bind(day)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(code, wording, min, max, name, birth, amount)| {
            // senza data di nascita l'età non si verifica: niente dicitura
            let age = crate::conditions::age_on(birth?, day);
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
pub(crate) async fn stamp_duty(
    conn: &mut PgConnection,
    entity: Uuid,
    untaxed: i64,
) -> Result<Value, AppError> {
    if untaxed <= STAMP_DUTY_THRESHOLD {
        return Ok(Value::Null);
    }
    let (mode, text): (String, Option<String>) =
        sqlx::query_as("select stamp_duty, stamp_duty_text from legal_entity where id = $1")
            .bind(entity)
            .fetch_one(&mut *conn)
            .await?;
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
    conn: &mut PgConnection,
    tenant: &crate::tenancy::Tenant,
    payment: Uuid,
    origin: &str,
) -> Result<Receipt, AppError> {
    issue_replacing(conn, tenant, payment, origin, None).await
}

/// La ricevuta in vigore di un incasso, per le join su `d`: non sostituita da una riemissione.
pub(crate) const CURRENT: &str = "not exists (select 1 from fiscal_document r
    where r.tenant_id = d.tenant_id and r.related_document_id = d.id and r.kind = 'receipt')";

/// Emette la ricevuta, o con `replaces` quella che sostituisce una ricevuta già stornata.
async fn issue_replacing(
    conn: &mut PgConnection,
    tenant: &crate::tenancy::Tenant,
    payment: Uuid,
    origin: &str,
    replaces: Option<(Uuid, String)>,
) -> Result<Receipt, AppError> {
    let (entity, payer, method, total, received_on): (
        Uuid,
        Option<Uuid>,
        String,
        i64,
        Option<NaiveDate>,
    ) = sqlx::query_as(
        "select legal_entity_id, payer_person_id, method, amount_cents, received_on
             from payment where id = $1 and status = 'succeeded'",
    )
    .bind(payment)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(AppError::NotFound)?;
    let issued_on = received_on.ok_or(AppError::NotFound)?;
    let already: bool = sqlx::query_scalar(
        "select exists (select 1 from fiscal_document where payment_id = $1 and kind = 'receipt')",
    )
    .bind(payment)
    .fetch_one(&mut *conn)
    .await?;
    if already && replaces.is_none() {
        return Err(AppError::ReceiptExists);
    }
    // righe: una per addebito coperto, con la natura dell'entrata, il suo trattamento e per chi è
    let lines: Vec<LineRow> = sqlx::query_as(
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
    .bind(payment)
    .fetch_all(&mut *conn)
    .await?;
    // beneficiario: la persona degli addebiti, se è una sola e non è chi paga (detrazioni dei figli)
    let mut people: Vec<Uuid> = lines.iter().map(|l| l.3).collect();
    people.dedup();
    let beneficiary: Option<Value> = match people.as_slice() {
        [one] if Some(*one) != payer => sqlx::query_scalar(
            "select jsonb_build_object('full_name', first_name || ' ' || last_name, 'tax_code', tax_code,
                    'birth_date', birth_date::text)
             from person where id = $1",
        )
        .bind(one)
        .fetch_optional(&mut *conn)
        .await?,
        _ => None,
    };

    ensure_defaults(conn).await?;
    let template = crate::layouts::latest(conn, "ricevuta").await?.id;
    let year = issued_on.year() as i16;
    let number: i32 = sqlx::query_scalar("select next_document_number($1, 'receipt', '', $2)")
        .bind(entity)
        .bind(year)
        .fetch_one(&mut *conn)
        .await?;
    let shown = format!("{year}/{number:04}");
    let code = Uuid::new_v4().simple().to_string()[..12].to_uppercase();
    let mut data = context_for(conn, tenant, "receipt", payer, Some(entity), &code).await?;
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
    data["deductions"] = json!(deductions(conn, payment, issued_on).await?);
    let untaxed: i64 = lines
        .iter()
        .filter(|l| l.4.as_deref() != Some("commercial"))
        .map(|l| l.1)
        .sum();
    data["stamp_duty"] = stamp_duty(conn, entity, untaxed).await?;
    add_verification(&mut data, origin, &code)?;
    // si emette solo ciò che si compone
    crate::layouts::render_latest(conn, "ricevuta", &data).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into fiscal_document (legal_entity_id, kind, year, number, issued_on, payment_id, issuer, recipient,
                                      beneficiary, lines, total_cents, document_template_id, data, verification_code,
                                      related_document_id)
         values ($1, 'receipt', $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) returning id",
    )
    .bind(entity)
    .bind(year)
    .bind(number)
    .bind(issued_on)
    .bind(payment)
    .bind(&data["org"])
    .bind(&data["person"])
    .bind(beneficiary)
    .bind(json!(items))
    .bind(total)
    .bind(template)
    .bind(&data)
    .bind(&code)
    .bind(replaces.map(|r| r.0))
    .fetch_one(&mut *conn)
    .await?;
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
#[utoipa::path(post, path = "/fiscal-documents/{id}/reissue", tag = "money", params(("id" = Uuid, Path)),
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
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    current.require(&mut tx, REFUND_APPROVE).await?;
    let (payment, shown, free): (Uuid, String, bool) = sqlx::query_as(&format!(
        "select d.payment_id, d.year || '/' || lpad(d.number::text, 4, '0'),
                {CURRENT} and not exists (select 1 from fiscal_document n
                                          where n.related_document_id = d.id and n.kind = 'credit_note')
         from fiscal_document d where d.id = $1 and d.kind = 'receipt' and d.payment_id is not null
         for update"
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    if !free {
        return Err(AppError::PaymentInvalid(
            "ricevuta già sostituita o stornata".into(),
        ));
    }
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    crate::fiscal::issue_credit_note(&mut tx, &origin, id, None, &r.reason).await?;
    let receipt = issue_replacing(
        &mut tx,
        &current.tenant,
        payment,
        &origin,
        Some((id, shown)),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(receipt)))
}

/// Emette la ricevuta di un incasso che non l'ha ancora. Permesso `payment.record`.
#[utoipa::path(post, path = "/payments/{id}/receipt", tag = "money", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 201, body = Receipt), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`receipt.exists`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(payment): Path<Uuid>,
) -> Result<(StatusCode, Json<Receipt>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let receipt = issue(&mut tx, &current.tenant, payment, &origin).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(receipt)))
}

/// PDF/A di un documento fiscale, ricomposto dalla sua versione del modello e dai suoi dati.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/fiscal-documents/{id}/pdf", tag = "money", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF/A", content_type = "application/pdf"),
              (status = 404, body = ErrorBody), (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn pdf(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    document_pdf(&state, tx, id).await
}

/// PDF/A di un documento fiscale, ricomposto dai dati conservati: dal back-office o dal portale.
pub(crate) async fn document_pdf(
    state: &AppState,
    mut tx: sqlx::Transaction<'static, sqlx::Postgres>,
    id: Uuid,
) -> Result<Response, AppError> {
    // la nota di credito non ha un modello dell'ente: usa quello interno
    // la nota di credito e la ricevuta per erogazione liberale stanno sulla carta intestata
    #[allow(clippy::type_complexity)]
    let (html, own_paper, parent, data, year, number, created_at): (
        String,
        Option<String>,
        Option<String>,
        Value,
        i16,
        i32,
        chrono::DateTime<chrono::Utc>,
    ) = sqlx::query_as(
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
    .bind(crate::layouts::LETTERHEAD)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let source = crate::layouts::Layout {
        code: "",
        html: &html,
        paper: own_paper.as_deref(),
        parent: parent.as_deref(),
    };
    let (html, paper) = crate::layouts::compose(&mut tx, source, &data, Some(created_at)).await?;
    tx.commit().await?;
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
    State(state): State<AppState>,
    tenant: crate::tenancy::Tenant,
    Path(code): Path<String>,
) -> Result<Json<Verification>, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let found: Option<(String, String, NaiveDate, String, Option<i64>)> = sqlx::query_as(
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
    .bind(code.trim().to_uppercase())
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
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
pub async fn tax_rules(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<TaxRule>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, legal_ref, requires_registration
         from platform.tax_rule
         where valid_from <= current_date and (valid_to is null or valid_to >= current_date) order by code",
    )
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}
