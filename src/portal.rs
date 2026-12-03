//! Portale delle famiglie e dei soci (analisi F5): chi accede vede sé stesso e i minori di cui è
//! tutore con "può vedere", con iscrizioni, rate, incassi e ricevute; paga online le rate di chi
//! può pagare e scarica i documenti e il riepilogo per il 730. Nessun permesso del back-office: il
//! confine è la famiglia, e ciò che sta fuori risponde come se non esistesse.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Datelike, Utc};
use laravel::db::{self, col, values};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PortalPerson {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    /// `self` (chi accede) o `ward` (un minore di cui è tutore).
    pub relation: String,
    /// Può pagarne le rate.
    pub can_pay: bool,
    /// Può iscriverlo alle attività.
    pub can_enroll: bool,
}

/// Chi accede e i minori di cui è tutore con "può vedere", a oggi.
pub(crate) async fn family(me: Uuid) -> Result<Vec<PortalPerson>, AppError> {
    // SQL: la persona e i suoi minori in un `union all`, con le tutele valide oggi
    Ok(crate::sql::query(
        "select p.id, p.first_name, p.last_name, 'self' as relation, true as can_pay, true as can_enroll
         from person p where p.id = $1
         union all
         select w.id, w.first_name, w.last_name, 'ward', g.can_pay, g.can_enroll
         from guardianship g join person w on w.tenant_id = g.tenant_id and w.id = g.ward_id
         where g.guardian_id = $1 and g.can_view and w.deleted_at is null
           and g.valid_from <= current_date and (g.valid_to is null or g.valid_to >= current_date)",
    )
    .bind(me).all()
    .await?)
}

pub(crate) async fn visible(me: Uuid, person: Uuid) -> Result<PortalPerson, AppError> {
    family(me)
        .await?
        .into_iter()
        .find(|p| p.id == person)
        .ok_or(AppError::NotFound)
}

/// La famiglia di chi accede. Basta l'accesso.
#[utoipa::path(get, path = "/portal/family", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<PortalPerson>)))]
pub async fn family_of_me(current: CurrentAccount) -> Result<Json<Vec<PortalPerson>>, AppError> {
    let people = family(current.person_id).await?;
    Ok(Json(people))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PortalEnrollment {
    pub id: Uuid,
    pub offer_name: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub choices: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalDetail {
    pub person: PortalPerson,
    pub enrollments: Vec<PortalEnrollment>,
    pub charges: Vec<crate::actions::charges::Charge>,
    pub payments: Vec<crate::actions::payments::PersonPayment>,
}

/// Iscrizioni, rate e incassi di una persona della famiglia. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = PortalDetail), (status = 404, body = ErrorBody)))]
pub async fn person(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<PortalDetail>, AppError> {
    let locale = &current.tenant.default_locale;
    let person = visible(current.person_id, id).await?;
    // SQL: le scelte in un `array_agg` ordinato, date chrono del contratto
    let enrollments = crate::sql::query(
        "select e.id, coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as offer_name, e.status, e.created_at,
                coalesce((select array_agg(coalesce(c.label_i18n ->> $2, c.label_i18n ->> 'it') order by c.sort)
                          from enrollment_option x
                          join offer_option_choice c on c.tenant_id = x.tenant_id and c.id = x.offer_option_choice_id
                          where x.enrollment_id = e.id and x.removed_at is null), '{}') as choices
         from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         where e.person_id = $1 order by e.created_at desc",
    )
    .bind(id)
    .bind(locale).all()
    .await?;
    let charges = crate::actions::charges::list(id, locale).await?;
    let payments = crate::actions::payments::list(id).await?;
    Ok(Json(PortalDetail {
        person,
        enrollments,
        charges,
        payments,
    }))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct YearQuery {
    /// Predefinito l'anno scorso, quello della dichiarazione.
    pub year: Option<i16>,
}

/// Il registro di una persona della famiglia: lezioni, presenze, argomenti e compiti.
#[utoipa::path(get, path = "/portal/people/{person}/register", tag = "portal",
    params(("person" = Uuid, Path), crate::actions::register::PeriodQuery), security(("session" = [])),
    responses((status = 200, body = Vec<crate::actions::register::FamilyLesson>), (status = 404, body = ErrorBody)))]
pub async fn register(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Query(q): Query<crate::actions::register::PeriodQuery>,
) -> Result<Json<Vec<crate::actions::register::FamilyLesson>>, AppError> {
    visible(current.person_id, id).await?;
    let lessons = crate::actions::register::lessons_of(
        &current.tenant.default_locale,
        id,
        crate::support::time::to_utc(q.from),
        crate::support::time::to_utc(q.to),
    )
    .await?;
    Ok(Json(lessons))
}

/// Avviso d'assenza per una lezione futura della persona; la regola del registro decide se dà
/// diritto al recupero.
#[utoipa::path(post, path = "/portal/people/{person}/absences", tag = "portal", params(("person" = Uuid, Path)),
    request_body = crate::actions::recoveries::AbsenceInput, security(("session" = [])),
    responses((status = 200, body = crate::actions::recoveries::AbsenceNoticed),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn absence(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(a): Json<crate::actions::recoveries::AbsenceInput>,
) -> Result<Json<crate::actions::recoveries::AbsenceNoticed>, AppError> {
    visible(current.person_id, id).await?;
    let noticed = crate::actions::recoveries::notify(current.id, id, &a).await?;
    Ok(Json(noticed))
}

/// I recuperi ancora da fare della persona, separati per origine e con la scadenza.
#[utoipa::path(get, path = "/portal/people/{person}/recoveries", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<crate::actions::recoveries::OpenRecovery>), (status = 404, body = ErrorBody)))]
pub async fn recoveries(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<crate::actions::recoveries::OpenRecovery>>, AppError> {
    visible(current.person_id, id).await?;
    let open = crate::actions::recoveries::open_of(&current.tenant.default_locale, id).await?;
    Ok(Json(open))
}

/// Riepilogo per il 730 di chi accede, come pagante. Basta l'accesso.
#[utoipa::path(get, path = "/portal/tax-summary", tag = "portal", params(YearQuery), security(("session" = [])),
    responses((status = 200, body = Vec<crate::actions::fiscal::DeductionSummary>)))]
pub async fn tax_summary(
    current: CurrentAccount,
    Query(q): Query<YearQuery>,
) -> Result<Json<Vec<crate::actions::fiscal::DeductionSummary>>, AppError> {
    let year = q
        .year
        .unwrap_or_else(|| crate::tenancy::today_offline().year() as i16 - 1);
    let rows = crate::actions::fiscal::summary(
        "p.payer_person_id = $1",
        Some(current.person_id),
        year,
        &current.tenant.default_locale,
    )
    .await?;
    Ok(Json(rows))
}

/// PDF di una ricevuta o nota di credito della famiglia: pagata da chi accede o su rate della sua
/// famiglia. Basta l'accesso.
#[utoipa::path(get, path = "/portal/documents/{document}/pdf", tag = "portal", params(("document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF/A", content_type = "application/pdf"), (status = 404, body = ErrorBody)))]
pub async fn document(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let people: Vec<Uuid> = family(current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    // SQL: chi ha pagato o di chi sono gli addebiti, con `exists` annidati e l'array della famiglia
    let ours: bool = crate::sql::query(
        "select exists (
             select 1 from fiscal_document d join payment p on p.tenant_id = d.tenant_id and p.id = d.payment_id
             where d.id = $1 and (p.payer_person_id = any($2)
                   or exists (select 1 from payment_allocation pa
                              join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
                              join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
                              where pa.payment_id = p.id and c.person_id = any($2))))",
    )
    .bind(id)
    .bind(&people).scalar_one()
    .await?;
    if !ours {
        return Err(AppError::NotFound);
    }
    crate::actions::receipts::document_pdf(&state, id).await
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PortalPay {
    pub installment_ids: Vec<Uuid>,
}

/// "Paga ora": pagamento online delle rate scelte, di chi accede o dei minori di cui può pagare.
/// Basta l'accesso.
#[utoipa::path(post, path = "/portal/pay", tag = "portal", request_body = PortalPay, security(("session" = [])),
    responses((status = 201, body = crate::actions::providers::Checkout), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn pay(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Json(p): Json<PortalPay>,
) -> Result<(StatusCode, Json<crate::actions::providers::Checkout>), AppError> {
    let payable: Vec<Uuid> = family(current.person_id)
        .await?
        .into_iter()
        .filter(|p| p.can_pay)
        .map(|p| p.id)
        .collect();
    let mine = db::table("installment as i")
        .join(
            "charge as c",
            col("c.tenant_id").eq(col("i.tenant_id")) & col("c.id").eq(col("i.charge_id")),
        )
        .filter(col("i.id").is_in(&p.installment_ids) & col("c.person_id").is_in(&payable))
        .count()
        .await?;
    if mine as usize != p.installment_ids.len() {
        return Err(AppError::NotFound);
    }
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let checkout = crate::actions::providers::start(
        &state,
        current.tenant.id,
        Some(current.id),
        current.person_id,
        &p.installment_ids,
        "auto",
        &origin,
        crate::actions::stripe::longest_expiry(),
    )
    .await?;
    Ok((StatusCode::CREATED, Json(checkout)))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PortalCard {
    pub entity_name: String,
    pub member_number: i32,
    pub type_name: Option<String>,
    pub status_label: Option<String>,
    /// Lo stato del socio rende valida la tessera.
    pub valid: bool,
    pub covered_until: Option<chrono::NaiveDate>,
    pub code: String,
    #[sqlx(skip)]
    pub verify_url: String,
    /// QR della verifica, in SVG.
    #[sqlx(skip)]
    pub qr_svg: String,
}

/// Validità della tessera: stato con l'effetto "tessera valida" e rapporto non cessato.
const CARD_SELECT: &str = "select e.name as entity_name, m.member_number,
        coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name,
        coalesce(r.label_i18n ->> $1, r.label_i18n ->> 'it') as status_label,
        (m.ended_on is null and coalesce(r.card_valid, false)) as valid,
        (select max(ends_on) from membership_period x where x.tenant_id = m.tenant_id and x.membership_id = m.id) as covered_until,
        m.card_code as code
     from membership m
     join legal_entity e on e.tenant_id = m.tenant_id and e.id = m.legal_entity_id
     left join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
     left join lateral (select * from membership_status_rule r
                        where r.tenant_id = m.tenant_id and r.legal_entity_id = m.legal_entity_id and r.code = m.status_code
                          and (r.membership_type_id is null or r.membership_type_id = m.membership_type_id)
                        order by r.membership_type_id is null limit 1) r on true";

/// Tessere di una persona della famiglia, con il QR per la verifica allo sportello. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/cards", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PortalCard>), (status = 404, body = ErrorBody)))]
pub async fn cards(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<PortalCard>>, AppError> {
    visible(current.person_id, id).await?;
    // il codice nasce alla prima richiesta della tessera
    db::table("membership")
        .filter(col("person_id").eq(id) & col("ended_on").is_null() & col("card_code").is_null())
        .update(values! {
            card_code: db::raw!("upper(substr(md5(gen_random_uuid()::text), 1, 16))"),
        })
        .await?;
    // SQL: la tessera con entità, stato e copertura da più tabelle (`CARD_SELECT`)
    let mut rows: Vec<PortalCard> = crate::sql::query_built(&format!(
        "{CARD_SELECT} where m.person_id = $2 and m.ended_on is null order by e.name"
    ))
    .bind(&current.tenant.default_locale)
    .bind(id)
    .all()
    .await?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    for card in &mut rows {
        card.verify_url = format!("{origin}/tessera/{}", card.code);
        card.qr_svg = qrcode::QrCode::new(card.verify_url.as_bytes())
            .map_err(|e| AppError::Internal(e.to_string()))?
            .render::<qrcode::render::svg::Color>()
            .min_dimensions(180, 180)
            .build();
    }
    Ok(Json(rows))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CardCheck {
    pub entity_name: String,
    /// Nome e iniziale del cognome: basta a riconoscere chi la mostra.
    pub holder: String,
    pub member_number: i32,
    pub status_label: Option<String>,
    pub valid: bool,
    pub covered_until: Option<chrono::NaiveDate>,
}

/// Verifica pubblica di una tessera dal QR: vale oggi o no. Nessun accesso.
#[utoipa::path(get, path = "/public/cards/{code}", tag = "public", params(("code" = String, Path)),
    responses((status = 200, body = CardCheck), (status = 404, body = ErrorBody)))]
pub async fn check_card(
    tenant: crate::tenancy::Tenant,
    Path(code): Path<String>,
) -> Result<Json<CardCheck>, AppError> {
    // SQL: come sopra (`CARD_SELECT`)
    let card: Option<PortalCard> =
        crate::sql::query_built(&format!("{CARD_SELECT} where m.card_code = $2"))
            .bind(&tenant.default_locale)
            .bind(code.to_uppercase())
            .optional()
            .await?;
    let card = card.ok_or(AppError::NotFound)?;
    let holder: String = db::table("membership as m")
        .join(
            "person as p",
            col("p.tenant_id").eq(col("m.tenant_id")) & col("p.id").eq(col("m.person_id")),
        )
        .select([db::raw!("p.first_name || ' ' || left(p.last_name, 1) || '.'").alias("holder")])
        .filter(col("m.card_code").eq(code.to_uppercase()))
        .sole()
        .await?;
    Ok(Json(CardCheck {
        entity_name: card.entity_name,
        holder,
        member_number: card.member_number,
        status_label: card.status_label,
        valid: card.valid,
        covered_until: card.covered_until,
    }))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalOffer {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub starts_on: Option<chrono::NaiveDate>,
    pub ends_on: Option<chrono::NaiveDate>,
    /// Voci obbligatorie senza categoria: il prezzo di partenza, prima di scelte e sconti.
    pub base_cents: i64,
    pub options: Vec<crate::actions::offers::OfferOption>,
}

/// Offerta, nome, descrizione, inizio, fine, prezzo di partenza.
type OfferRow = (
    Uuid,
    String,
    Option<String>,
    Option<chrono::NaiveDate>,
    Option<chrono::NaiveDate>,
    i64,
);

/// Offerte a cui ci si iscrive online oggi: pubblicate e con una finestra aperta (o senza
/// finestre). Basta l'accesso.
#[utoipa::path(get, path = "/portal/offers", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<PortalOffer>)))]
pub async fn offers(current: CurrentAccount) -> Result<Json<Vec<PortalOffer>>, AppError> {
    let out = open_offers(&current.tenant.default_locale).await?;
    Ok(Json(out))
}

/// Offerte aperte alle iscrizioni online, con le opzioni: per il portale, le pagine pubbliche e i
/// feed. Le finestre con una condizione sulla persona si controllano all'iscrizione.
pub(crate) async fn open_offers(locale: &str) -> Result<Vec<PortalOffer>, AppError> {
    // SQL: finestre d'iscrizione nel jsonb, prezzo di partenza da sottoquery
    let rows: Vec<OfferRow> =
        crate::sql::query(
            "select o.id, coalesce(o.name_i18n ->> $1, o.name_i18n ->> 'it'),
                    coalesce(o.description_i18n ->> $1, o.description_i18n ->> 'it'), o.starts_on, o.ends_on,
                    coalesce((select sum(amount_cents) from offer_price p
                              where p.offer_id = o.id and p.mandatory and p.participant_category is null), 0)::bigint
             from offer o
             where o.status = 'published' and o.deleted_at is null
               and not exists (select 1 from season s where s.id = o.season_id and s.status = 'closed')
               -- shortcut: gli add-on si comprano con l'iscrizione principale, che dal portale arriva dopo
               and not exists (select 1 from offer_addon a where a.addon_offer_id = o.id)
               and (jsonb_array_length(o.enrollment_windows) = 0
                    or exists (select 1 from jsonb_array_elements(o.enrollment_windows) w
                               where (w ->> 'from')::timestamptz <= now() and now() <= (w ->> 'to')::timestamptz))
             order by 2",
        )
        .bind(locale).all()
        .await?;
    let mut out = vec![];
    for (id, name, description, starts_on, ends_on, base_cents) in rows {
        let options = crate::actions::offers::options_of(locale, id).await?;
        out.push(PortalOffer {
            id,
            name,
            description,
            starts_on,
            ends_on,
            base_cents,
            options,
        });
    }
    Ok(out)
}

/// Attività aperte alle iscrizioni online, per le pagine pubbliche e i siti dell'ente. Nessun
/// accesso.
#[utoipa::path(get, path = "/public/offers", tag = "public",
    responses((status = 200, body = Vec<PortalOffer>)))]
pub async fn public_offers(
    tenant: crate::tenancy::Tenant,
) -> Result<Json<Vec<PortalOffer>>, AppError> {
    let out = open_offers(&tenant.default_locale).await?;
    Ok(Json(out))
}

/// Testo iCal: virgole, punti e virgola e a capo si proteggono.
fn ical_text(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

/// Le attività aperte come calendario iCal (un evento di giornata intera dall'inizio alla fine),
/// da aggiungere al calendario o al sito. Nessun accesso.
#[utoipa::path(get, path = "/public/offers.ics", tag = "public",
    responses((status = 200, description = "Calendario", content_type = "text/calendar")))]
pub async fn public_calendar(tenant: crate::tenancy::Tenant) -> Result<Response, AppError> {
    let offers = open_offers(&tenant.default_locale).await?;
    let mut ics = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//gestionale//attivita//IT\r\nX-WR-CALNAME:{}\r\n",
        ical_text(&tenant.name)
    );
    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ");
    for o in offers.iter().filter(|o| o.starts_on.is_some()) {
        let start = o.starts_on.unwrap_or_default();
        // DTEND di giornata intera è esclusivo: il giorno dopo la fine
        let end = o.ends_on.unwrap_or(start).succ_opt().unwrap_or(start);
        ics.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:{}@{}\r\nDTSTAMP:{stamp}\r\nDTSTART;VALUE=DATE:{}\r\nDTEND;VALUE=DATE:{}\r\nSUMMARY:{}\r\n{}END:VEVENT\r\n",
            o.id,
            tenant.slug,
            start.format("%Y%m%d"),
            end.format("%Y%m%d"),
            ical_text(&o.name),
            o.description
                .as_deref()
                .map_or(String::new(), |d| format!("DESCRIPTION:{}\r\n", ical_text(d)))
        ));
    }
    ics.push_str("END:VCALENDAR\r\n");
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "text/calendar; charset=utf-8",
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "inline; filename=\"attivita.ics\"",
            ),
        ],
        ics,
    )
        .into_response())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PortalEnroll {
    pub person_id: Uuid,
    pub offer_id: Uuid,
    #[serde(default)]
    pub choices: Vec<Uuid>,
    /// Risposte alle informative dell'entità: privacy e regolamento vanno accettati.
    #[serde(default)]
    pub consents: Vec<PortalConsent>,
    /// Il genitore dichiara che l'altro è d'accordo (quando la regola delle firme lo chiede).
    #[serde(default)]
    pub declaration: bool,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PortalConsent {
    pub notice_id: Uuid,
    pub granted: bool,
}

/// Informative pubblicate dell'entità di un'offerta, nella lingua dell'ente.
async fn offer_notices(
    offer: Uuid,
    locale: &str,
) -> Result<Vec<crate::actions::consents::Notice>, AppError> {
    // SQL: l'entità dell'offerta da una sottoquery, date chrono del contratto
    Ok(crate::sql::query(
        "select n.id, n.legal_entity_id, n.kind, n.version, n.locale, n.title, n.body, n.self_consent_age,
                n.guardian_signature_rule, n.published_at, n.retired_at
         from notice n
         where n.published_at is not null and n.retired_at is null and n.locale = $2
           and n.legal_entity_id = (select s.legal_entity_id from offer o
                                    join section s on s.tenant_id = o.tenant_id and s.id = o.section_id where o.id = $1)
         order by n.kind",
    )
    .bind(offer)
    .bind(locale).all()
    .await?)
}

/// Informative da leggere per iscriversi a un'offerta: privacy e regolamento da accettare, le
/// altre (immagini, comunicazioni) a scelta. Basta l'accesso.
#[utoipa::path(get, path = "/portal/offers/{offer}/notices", tag = "portal", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<crate::actions::consents::Notice>)))]
pub async fn notices(
    current: CurrentAccount,
    Path(offer): Path<Uuid>,
) -> Result<Json<Vec<crate::actions::consents::Notice>>, AppError> {
    let rows = offer_notices(offer, &current.tenant.default_locale).await?;
    Ok(Json(rows))
}

/// Informative che vanno accettate per iscriversi.
const REQUIRED_NOTICES: [&str; 2] = ["privacy", "regulation"];

/// Iscrive online sé o un figlio che si può iscrivere; per un figlio firma chi accede. Stessa
/// logica dello sportello, con le finestre d'iscrizione. Basta l'accesso.
#[utoipa::path(post, path = "/portal/enroll", tag = "portal", request_body = PortalEnroll, security(("session" = [])),
    responses((status = 201, body = crate::actions::enrollments::EnrollOutcome), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`enrollment.choices_invalid`, `enrollment.requirement_failed`, `enrollment.window_closed`"),
              (status = 409, body = ErrorBody, description = "`enrollment.already_enrolled`, `offer.full`, `offer.closed`")))]
pub async fn enroll(
    current: CurrentAccount,
    Json(e): Json<PortalEnroll>,
) -> Result<(StatusCode, Json<crate::actions::enrollments::EnrollOutcome>), AppError> {
    let person = visible(current.person_id, e.person_id).await?;
    if !person.can_enroll {
        return Err(AppError::NotFound);
    }
    let ward = person.relation == "ward";
    let notices = offer_notices(e.offer_id, &current.tenant.default_locale).await?;
    for n in notices
        .iter()
        .filter(|n| REQUIRED_NOTICES.contains(&n.kind.as_str()))
    {
        if !e.consents.iter().any(|c| c.notice_id == n.id && c.granted) {
            return Err(AppError::ChoicesInvalid(format!(
                "serve l'accettazione di «{}»",
                n.title
            )));
        }
    }
    let signatures = if ward {
        vec![crate::actions::enrollments::SignatureInput {
            guardian_id: current.person_id,
            declaration: e.declaration,
        }]
    } else {
        vec![]
    };
    let outcome = crate::actions::enrollments::enroll(
        &current,
        e.offer_id,
        &crate::actions::enrollments::EnrollInput {
            person_id: e.person_id,
            choices: e.choices,
            participant_category: None,
            channel: "online".into(),
            signatures,
            parent_enrollment_id: None,
            transferred_from: None,
            promo_code: None,
        },
    )
    .await?;
    // le risposte alle informative, date online da chi accede (il genitore, per un figlio)
    for c in &e.consents {
        if !notices.iter().any(|n| n.id == c.notice_id) {
            return Err(AppError::NotFound);
        }
        crate::actions::consents::record_act(
            e.person_id,
            &crate::actions::consents::ConsentInput {
                notice_id: c.notice_id,
                granted: c.granted,
                given_by_person_id: ward.then_some(current.person_id),
                declaration: e.declaration,
            },
            "online",
            Some(current.id),
        )
        .await?;
    }
    Ok((StatusCode::CREATED, Json(outcome)))
}

/// La tessera in PDF dal modello "tessera" dell'ente (formato CR80, per la stampa su PVC), con il
/// QR della verifica. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/cards/{code}/pdf", tag = "portal",
    params(("person" = Uuid, Path), ("code" = String, Path)), security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"), (status = 404, body = ErrorBody),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn card_pdf(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path((id, code)): Path<(Uuid, String)>,
) -> Result<Response, AppError> {
    visible(current.person_id, id).await?;
    let (number, category, until, entity): (i32, String, Option<laravel::time::civil::Date>, Uuid) =
        db::table("membership as m")
            .select((
                "m.member_number",
                "m.category",
                db::raw!(
                    "(select max(ends_on) from membership_period x
                      where x.tenant_id = m.tenant_id and x.membership_id = m.id)"
                )
                .alias("until"),
                "m.legal_entity_id",
            ))
            .filter(
                col("m.person_id").eq(id)
                    & col("m.card_code").eq(&code)
                    & col("m.ended_on").is_null(),
            )
            .first()
            .await?
            .ok_or(AppError::NotFound)?;
    let until = until.map(crate::support::time::to_naive);
    crate::actions::document_templates::ensure_defaults().await?;
    let mut data = crate::actions::document_templates::context_for(
        &current.tenant,
        "membership_card",
        Some(id),
        Some(entity),
        &code,
    )
    .await?;
    data["membership"] = serde_json::json!({
        "number": number,
        "year": until.map_or_else(|| crate::tenancy::today_offline().year(), |u| u.year()),
        "category": category,
        "valid_until": until.map(|u| u.to_string()),
    });
    let verify_url = format!(
        "{}/tessera/{code}",
        crate::recovery::origin(&headers, state.secure_cookies)
    );
    data["document"]["verify_url"] = serde_json::json!(verify_url);
    data["document"]["qr_svg"] = serde_json::json!(
        qrcode::QrCode::new(verify_url.as_bytes())
            .map_err(|e| AppError::Internal(e.to_string()))?
            .render::<qrcode::render::svg::Color>()
            .min_dimensions(90, 90)
            .build()
    );
    let (page, paper) = crate::layouts::render_latest("tessera", &data).await?;
    let bytes = crate::pdf::render(state.pdf_service.as_deref(), page, paper, false).await?;
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/pdf".to_owned(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"tessera-{number}.pdf\""),
            ),
        ],
        bytes,
    )
        .into_response())
}

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct PortalDocumentType {
    pub id: Uuid,
    pub name: String,
    pub has_expiry: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalDocuments {
    pub documents: Vec<crate::actions::documents::PersonDocument>,
    /// Tipi che la famiglia può registrare.
    pub types: Vec<PortalDocumentType>,
}

/// Documenti a scadenza di una persona della famiglia (certificato medico…), col semaforo.
/// Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/documents", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = PortalDocuments), (status = 404, body = ErrorBody)))]
pub async fn documents(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<PortalDocuments>, AppError> {
    let locale = &current.tenant.default_locale;
    visible(current.person_id, id).await?;
    let documents = crate::actions::documents::list(id, locale).await?;
    let types = db::table("document_type")
        .select((
            "id",
            crate::models::name_in(locale).alias("name"),
            "has_expiry",
        ))
        .filter(col("active").eq(true))
        .order_by(crate::models::name_in(locale))
        .get()
        .await?;
    Ok(Json(PortalDocuments { documents, types }))
}

/// La famiglia registra un documento (es. il nuovo certificato medico): resta da verificare per
/// la segreteria. Basta l'accesso.
#[utoipa::path(post, path = "/portal/people/{person}/documents", tag = "portal", params(("person" = Uuid, Path)),
    request_body = crate::actions::documents::DocumentInput, security(("session" = [])),
    responses((status = 201, body = crate::actions::documents::DocumentSaved), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`document.expiry_required`, `structure.dates_invalid`")))]
pub async fn add_document(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(d): Json<crate::actions::documents::DocumentInput>,
) -> Result<(StatusCode, Json<crate::actions::documents::DocumentSaved>), AppError> {
    visible(current.person_id, id).await?;
    let saved = crate::actions::documents::insert(id, &d, current.id).await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::actions::documents::DocumentSaved { id: saved }),
    ))
}
