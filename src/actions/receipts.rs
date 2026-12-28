//! Ricevute (analisi M7): una per incasso, numerata senza buchi per entità e anno, composta dal
//! modello "ricevuta" con i dati di quel momento (chi emette, chi paga, per chi, le righe), che il
//! documento conserva: il PDF si rifà identico anche se l'anagrafica o il modello cambiano.

use crate::sql::Fetch as _;
use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::db::{self, col};
use laravel::model::create;

use crate::AppState;
use crate::actions::document_templates::{context_for, ensure_defaults};
use crate::error::AppError;
use crate::models;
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
        "paypal" => "PayPal",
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
    // SQL: join con la regola fiscale in vigore e le registrazioni richieste (`any` su un array)
    let rows: Vec<DeductionRow> = crate::sql::query(
        "select r.code, r.wording, r.min_age, r.max_age, p.first_name || ' ' || p.last_name, p.birth_date,
                sum(pa.amount_cents)::bigint
         from payment_allocation pa
         join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
         join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         join enrollment e on e.tenant_id = c.tenant_id and e.id = c.enrollment_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
                     -- la voce detraibile; il supplemento di una scelta (il prezzo del corso nelle
                     -- formule) vale se il listino dell'offerta ha una voce detraibile
                     and (exists (select 1 from offer_price op where op.tenant_id = c.tenant_id
                                  and op.id = c.offer_price_id and op.deductible)
                          or (c.offer_option_choice_id is not null
                              and exists (select 1 from offer_price op where op.tenant_id = o.tenant_id
                                          and op.offer_id = o.id and op.deductible)))
         join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
         join platform.tax_rule r on r.code = t.deduction_rule_code
                                 and r.valid_from <= $2 and (r.valid_to is null or r.valid_to >= $2)
         join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         where pa.payment_id = $1
           and exists (select 1 from legal_entity_registration g
                       where g.tenant_id = c.tenant_id and g.legal_entity_id = c.legal_entity_id
                         and r.requires_registration @> jsonb_build_array(g.registry)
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
    /// Numero come si stampa: «2026/0011», col prefisso dell'entità se ne ha uno («BSO-2026/0011»).
    pub number: String,
}

/// Emette la ricevuta di un incasso riuscito, nella transazione del chiamante (il contatore resta
/// bloccato fino al commit: nessun buco).
/// Descrizione, importo, natura, persona, trattamento fiscale della natura.
type LineRow = (String, i64, Option<String>, Uuid, Option<String>);
// la quarta colonna è il soggetto dell'addebito (party_id): persona o ente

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
pub(crate) async fn issue_replacing(
    tenant: &crate::tenancy::Tenant,
    payment: Uuid,
    origin: &str,
    replaces: Option<(Uuid, String)>,
) -> Result<Receipt, AppError> {
    let found = models::Payment::query()
        .filter(models::Payment::id.eq(payment))
        .filter(models::Payment::status.eq("succeeded"))
        // due emissioni insieme non fanno due ricevute: la seconda aspetta e trova la prima
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (entity, payer, method, total) = (
        found.legal_entity_id,
        found.payer_person_id.or(found.payer_organization_id),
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
                coalesce(rc.revenue_nature_code, c.revenue_nature_code), c.party_id, n.treatment
         from payment_allocation pa
         join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
         join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         left join revenue_category rc on rc.tenant_id = c.tenant_id and rc.id = c.revenue_category_id
         left join platform.revenue_nature n on n.code = coalesce(rc.revenue_nature_code, c.revenue_nature_code)
         where pa.payment_id = $1
         group by c.id, c.description, rc.revenue_nature_code, c.revenue_nature_code, c.party_id, c.created_at,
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
    let series = crate::actions::fiscal::receipt_series(entity).await?;
    // SQL: il numero successivo della serie da `next_document_number`, un upsert atomico
    let number: i32 = crate::sql::query("select next_document_number($1, 'receipt', $2, $3)")
        .bind(entity)
        .bind(&series)
        .bind(year)
        .scalar_one()
        .await?;
    let shown = crate::actions::fiscal::label(&series, year, number);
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
        series: &series,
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

/// PDF/A di un documento fiscale, ricomposto dai dati conservati: dal back-office o dal portale.
pub(crate) async fn document_pdf(state: &AppState, id: Uuid) -> Result<Response, AppError> {
    let (bytes, name) = document_file(state, id).await?;
    let mut res = bytes.into_response();
    let headers = res.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{name}\""))
            .map_err(|e| AppError::Internal(e.to_string()))?,
    );
    Ok(res)
}

/// Il PDF/A di un documento fiscale e il nome del file.
pub(crate) async fn document_file(
    state: &AppState,
    id: Uuid,
) -> Result<(Vec<u8>, String), AppError> {
    let (page, name) = document_page(id).await?;
    Ok((page.render(state.pdf_service.as_deref()).await?, name))
}

/// La pagina di un documento fiscale, ricomposta dai dati conservati, e il nome del file.
pub(crate) async fn document_page(id: Uuid) -> Result<(pdf::Page, String), AppError> {
    // fatture e note di credito elettroniche: il modello interno, dai dati conservati
    let electronic = models::FiscalDocument::query()
        .filter(models::FiscalDocument::id.eq(id))
        .filter(
            models::FiscalDocument::kind.eq("invoice")
                | models::FiscalDocument::series.eq(crate::actions::invoices::CREDIT_NOTE_SERIES),
        )
        .first()
        .await?;
    if let Some(d) = electronic {
        let name = format!(
            "{}-{}-{:04}.pdf",
            if d.kind == "invoice" {
                "fattura"
            } else {
                "nota-di-credito"
            },
            d.year,
            d.number
        );
        let page = crate::actions::invoices::page(d.data.unwrap_or_default()).await?;
        return Ok((page, name));
    }
    // la nota di credito non ha un modello dell'ente: usa quello interno
    // la nota di credito e la ricevuta per erogazione liberale stanno sulla carta intestata
    // SQL: il modello del documento con le scelte predefinite (join e `case`)
    #[allow(clippy::type_complexity)]
    let (html, own_paper, parent, data, shown, created_at): (
        String,
        Option<String>,
        Option<String>,
        Value,
        String,
        chrono::DateTime<chrono::Utc>,
    ) = crate::sql::query(
        "select coalesce(t.html, case d.kind when 'donation_receipt' then $3 else $2 end),
                case when t.id is null then 'a4' else t.paper end,
                case when t.id is null then $4 else t.parent_code end,
                d.data, document_label(d.series, d.year, d.number), d.created_at at time zone 'UTC' from fiscal_document d
         left join document_template t on t.tenant_id = d.tenant_id and t.id = d.document_template_id
         where d.id = $1",
    )
    .bind(id)
    .bind(crate::actions::fiscal::CREDIT_NOTE_HTML)
    .bind(DONATION_HTML)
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
    let page = pdf::Page {
        html,
        paper,
        pdfa: true,
    };
    Ok((page, format!("ricevuta-{}.pdf", shown.replace('/', "-"))))
}

/// Modello interno della ricevuta per erogazione liberale.
pub const DONATION_HTML: &str = r#"<style>
  body { font-family: "DejaVu Sans", sans-serif; font-size: 10pt; color: #1f1d1a; }
  .number { text-align: right; } h1 { font-size: 15pt; margin: 18pt 0 4pt; } .muted { color: #6b655c; }
  .deduction { margin-top: 10pt; font-size: 9pt; } footer { margin-top: 28pt; font-size: 8pt; }
</style>
<div class="muted number">Ricevuta n. {{ receipt.number }} del {{ receipt.date | date }}</div>
<h1>Ricevuta per erogazione liberale</h1>
<p>Si dichiara di aver ricevuto da <strong>{{ person.full_name }}</strong>{% if person.tax_code %}, codice fiscale {{ person.tax_code }}{% endif %}, la somma di <strong>{{ receipt.total | money }}</strong> a titolo di erogazione liberale, senza alcuna controprestazione, con pagamento in {{ receipt.method }}.</p>
{% for d in deductions %}<p class="deduction">{{ d.wording }}</p>{% endfor %}
{% if stamp_duty %}<p class="deduction">{{ stamp_duty.wording }}</p>{% endif %}
<footer class="muted">{% if verify_qr %}<div style="width:22mm">{{ verify_qr }}</div>{% endif %}Codice di verifica {{ document.verification_code }}{% if document.verify_url %} · {{ document.verify_url }}{% endif %}</footer>"#;

/// Il numero che avrà il prossimo documento del tipo (`receipt`, `invoice`) e della serie nell'anno.
pub(crate) async fn next_number(
    entity: Uuid,
    kind: &str,
    series: &str,
    year: i16,
) -> Result<i32, AppError> {
    // SQL: l'ultimo numero del contatore, se c'è
    let last: Option<(i32,)> = crate::sql::query(
        "select last_number from document_counter
         where legal_entity_id = $1 and kind = $2 and series = $3 and year = $4",
    )
    .bind(entity)
    .bind(kind)
    .bind(series)
    .bind(year)
    .optional()
    .await?;
    Ok(last.map_or(0, |l| l.0) + 1)
}

/// Fa ripartire la serie dell'anno da `next`, per seguire una numerazione tenuta altrove; solo in
/// avanti, mai sotto l'ultimo numero emesso: `false` se sarebbe tornata indietro.
pub(crate) async fn start_at(
    entity: Uuid,
    kind: &str,
    series: &str,
    year: i16,
    next: i32,
) -> Result<bool, AppError> {
    if !(1..=999_999).contains(&next) {
        return Ok(false);
    }
    // SQL: upsert che sposta il contatore solo in avanti; nessuna riga = sarebbe tornato indietro
    let moved: Option<(i32,)> = crate::sql::query(
        "insert into document_counter (legal_entity_id, kind, series, year, last_number)
         values ($1, $2, $3, $4, $5)
         on conflict (tenant_id, legal_entity_id, kind, series, year)
             do update set last_number = excluded.last_number
             where document_counter.last_number <= excluded.last_number
         returning last_number",
    )
    .bind(entity)
    .bind(kind)
    .bind(series)
    .bind(year)
    .bind(next - 1)
    .optional()
    .await?;
    Ok(moved.is_some())
}
