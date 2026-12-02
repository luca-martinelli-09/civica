//! Liste d'ingresso delle prenotazioni: una lista per ingresso di uno spazio o di un evento, e
//! una prenotazione (confermata o in attesa, di oggi) passa una volta sola per lista, con tutte le
//! sue persone. Il passaggio lo fa la segreteria (`payment.record` o `ticket.sell`) oppure un
//! volontario con un codice d'accesso a scadenza, salvato solo come hash, che apre quella lista e
//! nient'altro; la lista si scarica per lavorare senza rete e i passaggi si caricano dopo.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::create;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, SpacePolicy};
use crate::permissions::{PAYMENT_RECORD, TICKET_SELL, has};
use crate::support::time::{from_utc, to_utc};
use crate::tenancy::Tenant;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::SpaceInvalid(why.into())
}

/// Nome e iniziale del cognome di chi ha prenotato: quanto basta all'ingresso.
const HOLDER: &str = "(select p.first_name || coalesce(' ' || left(p.last_name, 1) || '.', '')
                       from person p where p.id = b.person_id)";

/// Le tariffe scelte, come «2 × Intero, 1 × Ridotto» (vuoto senza tariffario).
const DETAIL: &str =
    "coalesce((select string_agg((l ->> 'quantity') || ' × ' || (l ->> 'label'), ', ')
                                from jsonb_array_elements(b.rate_applied -> 'lines') l), '')";

/// La prenotazione entra oggi: confermata o in attesa, e del giorno.
const VALID: &str = "b.status in ('pending', 'confirmed')
    and (b.starts_at at time zone 'Europe/Rome')::date = (now() at time zone 'Europe/Rome')::date";

/// Il codice dal QR o scritto a mano: può essere anche il link della prenotazione, e conta
/// l'ultimo pezzo del percorso.
pub(crate) fn code_of(input: &str) -> String {
    input
        .trim()
        .split('?')
        .next()
        .unwrap_or_default()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_uppercase()
}

async fn may_scan(current: &CurrentAccount) -> Result<(), AppError> {
    if has(current.id, PAYMENT_RECORD).await? {
        return Ok(());
    }
    current.require(TICKET_SELL).await
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CheckinList {
    pub id: Uuid,
    pub space_id: Uuid,
    pub space_name: String,
    pub code: String,
    pub name: String,
    pub allow_offline: bool,
    /// Prenotazioni già passate oggi.
    pub passed: i64,
    /// Prenotazioni di oggi che possono passare.
    pub expected: i64,
    /// Passaggi doppi arrivati dai dispositivi senza rete.
    pub duplicates: i64,
}

const LISTS: &str = "select l.id, l.space_id, coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') as space_name,
            l.code, l.name, l.allow_offline,
            (select count(*) from checkin c join booking b on b.tenant_id = c.tenant_id and b.id = c.booking_id
             where c.checkin_list_id = l.id and c.conflict is null and VALID) as passed,
            (select count(*) from checkin c where c.checkin_list_id = l.id and c.conflict = 'duplicate') as duplicates,
            (select count(*) from booking b where b.space_id = l.space_id and VALID) as expected
     from checkin_list l join space s on s.tenant_id = l.tenant_id and s.id = l.space_id";

fn lists_sql() -> String {
    LISTS.replace("VALID", VALID)
}

/// Le liste d'ingresso dello spazio, con passati e attesi di oggi. Permesso `person.read`.
#[utoipa::path(get, path = "/spaces/{space}/checkin-lists", tag = "bookings", params(("space" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<CheckinList>)))]
pub async fn lists(
    current: CurrentAccount,
    Path(space): Path<Uuid>,
) -> Result<Json<Vec<CheckinList>>, AppError> {
    current.authorize(SpacePolicy::view_any, ()).await?;
    // SQL: passati e attesi di oggi, col giorno nell'ora locale (`at time zone`)
    let rows = crate::sql::query_built(&format!(
        "{} where l.space_id = $2 order by l.code",
        lists_sql()
    ))
    .bind(&current.tenant.default_locale)
    .bind(space)
    .all()
    .await?;
    Ok(Json(rows))
}

/// Tutte le liste d'ingresso degli spazi attivi, per la pagina dell'ingresso. Permesso
/// `person.read`.
#[utoipa::path(get, path = "/checkin-lists", tag = "bookings",
    security(("session" = [])), responses((status = 200, body = Vec<CheckinList>)))]
pub async fn all_lists(current: CurrentAccount) -> Result<Json<Vec<CheckinList>>, AppError> {
    current.authorize(SpacePolicy::view_any, ()).await?;
    // SQL: come sopra
    let rows = crate::sql::query_built(&format!(
        "{} where s.booking_status in ('published', 'hidden') order by 3, l.code",
        lists_sql()
    ))
    .bind(&current.tenant.default_locale)
    .all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CheckinListInput {
    pub code: String,
    pub name: String,
    #[serde(default = "yes")]
    pub allow_offline: bool,
}

fn yes() -> bool {
    true
}

/// Sostituisce le liste dello spazio, per codice: una lista con passaggi non si toglie. Permesso
/// `structure.manage`.
#[utoipa::path(put, path = "/spaces/{space}/checkin-lists", tag = "bookings", params(("space" = Uuid, Path)),
    request_body = Vec<CheckinListInput>, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)")))]
pub async fn save_lists(
    current: CurrentAccount,
    Path(space): Path<Uuid>,
    Json(input): Json<Vec<CheckinListInput>>,
) -> Result<StatusCode, AppError> {
    current.authorize(SpacePolicy::manage, ()).await?;
    let codes: Vec<&str> = input.iter().map(|l| l.code.as_str()).collect();
    let used: Option<String> = db::table("checkin_list as l")
        .filter(col("l.space_id").eq(space) & col("l.code").is_not_in(codes.clone()))
        .filter(db::exists(
            db::table("checkin as c").filter(col("c.checkin_list_id").eq(col("l.id"))),
        ))
        .value("l.name")
        .await?;
    if let Some(name) = used {
        return Err(invalid(format!("la lista {name} ha già dei passaggi")));
    }
    models::CheckinList::query()
        .filter(models::CheckinList::space_id.eq(space))
        .filter(models::CheckinList::code.is_not_in(codes.clone()))
        .delete()
        .await?;
    for l in &input {
        db::table("checkin_list")
            .upsert(
                values! {
                    space_id: space,
                    code: &l.code,
                    name: l.name.trim(),
                    allow_offline: l.allow_offline,
                },
                ["tenant_id", "space_id", "code"],
                ["name", "allow_offline"],
            )
            .await
            .map_err(|e| match crate::sql::db_error(&e) {
                Some(db) if db.is_check_violation() => {
                    invalid(format!("lista {}: codice e nome", l.code))
                }
                Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
                _ => e.into(),
            })?;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CheckinAccess {
    pub id: Uuid,
    pub label: String,
    pub valid_from: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

/// Gli accessi temporanei di una lista. Permesso `structure.manage`.
#[utoipa::path(get, path = "/checkin-lists/{checkin_list}/accesses", tag = "bookings", params(("checkin_list" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<CheckinAccess>)))]
pub async fn accesses(
    current: CurrentAccount,
    Path(list): Path<Uuid>,
) -> Result<Json<Vec<CheckinAccess>>, AppError> {
    current.authorize(SpacePolicy::manage, ()).await?;
    let rows = models::CheckinAccess::query()
        .filter(models::CheckinAccess::checkin_list_id.eq(list))
        .order_by(models::CheckinAccess::valid_from.desc())
        .get()
        .await?
        .into_iter()
        .map(|a| CheckinAccess {
            id: a.id,
            label: a.label,
            valid_from: to_utc(a.valid_from),
            valid_until: to_utc(a.valid_until),
            revoked_at: a.revoked_at.map(to_utc),
        })
        .collect();
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AccessInput {
    /// Chi lo usa (es. "Ingresso nord, Marco").
    pub label: String,
    pub valid_until: DateTime<Utc>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct NewAccess {
    pub id: Uuid,
    /// Mostrato una volta sola: si salva solo l'hash.
    pub code: String,
}

fn access_hash(code: &str) -> Vec<u8> {
    Sha256::digest(code.trim().to_uppercase().as_bytes()).to_vec()
}

/// Nuovo codice d'accesso per i volontari della lista. Permesso `structure.manage`.
#[utoipa::path(post, path = "/checkin-lists/{checkin_list}/accesses", tag = "bookings", params(("checkin_list" = Uuid, Path)),
    request_body = AccessInput, security(("session" = [])),
    responses((status = 201, body = NewAccess), (status = 400, body = ErrorBody)))]
pub async fn add_access(
    current: CurrentAccount,
    Path(list): Path<Uuid>,
    Json(a): Json<AccessInput>,
) -> Result<(StatusCode, Json<NewAccess>), AppError> {
    if a.label.trim().is_empty() || a.valid_until <= Utc::now() {
        return Err(invalid("nome e scadenza futura"));
    }
    current.authorize(SpacePolicy::manage, ()).await?;
    // 10 caratteri da 32 simboli: 50 bit, e il codice muore alla scadenza
    let code: String = {
        use rand::Rng;
        const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let mut rng = rand::thread_rng();
        (0..10)
            .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
            .collect()
    };
    let id = create!(models::CheckinAccess {
        checkin_list_id: list,
        label: a.label.trim(),
        code_hash: access_hash(&code),
        valid_until: from_utc(a.valid_until),
        created_by_account_id: current.id,
    })
    .await?
    .id;
    Ok((StatusCode::CREATED, Json(NewAccess { id, code })))
}

/// Revoca un codice d'accesso. Permesso `structure.manage`.
#[utoipa::path(post, path = "/checkin-accesses/{checkin_access}/revoke", tag = "bookings", params(("checkin_access" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn revoke(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.authorize(SpacePolicy::manage, ()).await?;
    let done = models::CheckinAccess::query()
        .filter(models::CheckinAccess::id.eq(id))
        .filter(models::CheckinAccess::revoked_at.is_null())
        .update_values(values! { revoked_at: db::raw!("now()") })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ScanResult {
    /// `ok`, `already` (già passata), `unknown`, `not_this_list` (di un altro spazio),
    /// `not_today`, `cancelled` (annullata, rifiutata o non confermata).
    pub result: String,
    pub holder: Option<String>,
    /// Quante persone entrano.
    pub people: Option<i32>,
    /// Le tariffe scelte («2 × Intero»).
    pub detail: Option<String>,
    /// Quante persone della prenotazione sono passate da questa lista, con i codici per persona.
    pub entered: Option<i64>,
    /// Quando era già passato.
    pub previous_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ScanInput {
    /// Il codice della prenotazione (dal QR o scritto a mano), o il suo link.
    pub code: String,
}

/// Il codice letto: della prenotazione o di una sua persona.
struct Found {
    booking: Uuid,
    pass: Option<Uuid>,
    status: String,
    today: bool,
    holder: String,
    people: i32,
    detail: String,
    here: bool,
}

async fn find(list: Uuid, code: &str) -> Result<Option<Found>, AppError> {
    type Row = (Uuid, Option<Uuid>, String, bool, String, i32, String, bool);
    // SQL: CTE con `union all` sui due indici dei codici e il giorno nell'ora locale
    let row: Option<Row> = crate::sql::query_built(&format!(
        "with hit as (
             -- codice della prenotazione o di una persona: due ricerche sugli indici dei codici
             (select b.id as booking, null::uuid as pass from booking b where b.code = $2
              union all
              select x.booking_id, x.id from booking_pass x where x.code = $2)
             limit 1
         )
         select b.id, x.id, b.status,
                (b.starts_at at time zone 'Europe/Rome')::date = (now() at time zone 'Europe/Rome')::date,
                coalesce(x.holder, {HOLDER}), case when x.id is null then b.party_size else 1 end, {DETAIL},
                b.space_id = l.space_id
         from hit h join booking b on b.id = h.booking
         left join booking_pass x on x.id = h.pass
         join checkin_list l on l.id = $1"
    ))
    .bind(list)
    .bind(code_of(code)).optional()
    .await?;
    Ok(row.map(
        |(booking, pass, status, today, holder, people, detail, here)| Found {
            booking,
            pass,
            status,
            today,
            holder,
            people,
            detail,
            here,
        },
    ))
}

/// Il passaggio di una prenotazione valida da una lista: col codice di una persona passa lei, col
/// codice della prenotazione passano tutti quelli non ancora passati (o la prenotazione intera,
/// senza codici per persona). Restituisce quanti passaggi nuovi ha registrato.
async fn admit(
    list: Uuid,
    f: &Found,
    at: Option<DateTime<Utc>>,
    account: Option<Uuid>,
    access: Option<Uuid>,
    device: Option<&str>,
) -> Result<i64, AppError> {
    let passes: Vec<Uuid> = match f.pass {
        Some(pass) => vec![pass],
        None => {
            models::BookingPass::query()
                .filter(models::BookingPass::booking_id.eq(f.booking))
                .order_by(models::BookingPass::seq)
                .pluck(models::BookingPass::id)
                .await?
        }
    };
    let mut recorded = 0;
    if passes.is_empty() {
        // SQL: `on conflict … do nothing returning` sull'indice parziale: passa una volta sola
        let first: Option<Uuid> = crate::sql::query(
            "insert into checkin (checkin_list_id, booking_id, at, by_account_id, checkin_access_id, device_id, synced_at)
             values ($1, $2, coalesce($3, now()), $4, $5, $6, case when $6 is null then null else now() end)
             on conflict (tenant_id, checkin_list_id, booking_id) where conflict is null and booking_pass_id is null
             do nothing returning id",
        )
        .bind(list)
        .bind(f.booking)
        .bind(at)
        .bind(account)
        .bind(access)
        .bind(device).scalar_optional()
        .await?;
        recorded += i64::from(first.is_some());
    }
    for pass in passes {
        // SQL: come sopra, sull'indice parziale dei codici per persona
        let first: Option<Uuid> = crate::sql::query(
            "insert into checkin (checkin_list_id, booking_id, booking_pass_id, at, by_account_id, checkin_access_id,
                                  device_id, synced_at)
             values ($1, $2, $3, coalesce($4, now()), $5, $6, $7, case when $7 is null then null else now() end)
             on conflict (tenant_id, checkin_list_id, booking_pass_id) where conflict is null and booking_pass_id is not null
             do nothing returning id",
        )
        .bind(list)
        .bind(f.booking)
        .bind(pass)
        .bind(at)
        .bind(account)
        .bind(access)
        .bind(device).scalar_optional()
        .await?;
        recorded += i64::from(first.is_some());
    }
    if recorded > 0 {
        models::Booking::query()
            .filter(models::Booking::id.eq(f.booking))
            .update_values(values! { checked_in_at: db::raw!("coalesce(checked_in_at, now())") })
            .await?;
    }
    Ok(recorded)
}

/// Quante persone della prenotazione sono passate dalla lista.
async fn entered_count(list: Uuid, booking: Uuid) -> Result<i64, AppError> {
    // SQL: `case` su due conteggi in sottoquery, in una sola lettura
    Ok(crate::sql::query(
        "select case when exists (select 1 from booking_pass p where p.booking_id = $2)
                     then (select count(*) from checkin c where c.checkin_list_id = $1 and c.booking_id = $2
                           and c.booking_pass_id is not null and c.conflict is null)
                     else (select coalesce(max(b.party_size), 0) from booking b
                           where b.id = $2 and exists (select 1 from checkin c where c.checkin_list_id = $1
                                                       and c.booking_id = $2 and c.conflict is null)) end",
    )
    .bind(list)
    .bind(booking).scalar_one()
    .await?)
}

/// Il passaggio di una prenotazione da una lista: dello spazio della lista, valida oggi, una
/// volta sola per persona. Il primo passaggio segna la prenotazione come entrata.
pub(crate) async fn scan(
    list: Uuid,
    code: &str,
    account: Option<Uuid>,
    access: Option<Uuid>,
) -> Result<ScanResult, AppError> {
    let Some(f) = find(list, code).await? else {
        return Ok(ScanResult {
            result: "unknown".into(),
            holder: None,
            people: None,
            detail: None,
            entered: None,
            previous_at: None,
        });
    };
    let mut out = ScanResult {
        result: String::new(),
        holder: Some(f.holder.clone()),
        people: Some(f.people),
        detail: Some(f.detail.clone()),
        entered: None,
        previous_at: None,
    };
    out.result = if !f.here {
        "not_this_list".into()
    } else if !["pending", "confirmed"].contains(&f.status.as_str()) {
        "cancelled".into()
    } else if !f.today {
        "not_today".into()
    } else if admit(list, &f, None, account, access, None).await? > 0 {
        "ok".into()
    } else {
        let first: Option<Timestamp> = db::table("checkin")
            .filter(col("checkin_list_id").eq(list) & col("booking_id").eq(f.booking))
            .filter(col("conflict").is_null())
            .filter(f.pass.map(|p| col("booking_pass_id").eq(p)))
            .min("at")
            .await?;
        out.previous_at = first.map(to_utc);
        "already".into()
    };
    if f.here {
        out.entered = Some(entered_count(list, f.booking).await?);
    }
    Ok(out)
}

/// Passaggio dalla segreteria. Permesso `payment.record` o `ticket.sell`.
#[utoipa::path(post, path = "/checkin-lists/{checkin_list}/scan", tag = "bookings", params(("checkin_list" = Uuid, Path)),
    request_body = ScanInput, security(("session" = [])), responses((status = 200, body = ScanResult)))]
pub async fn scan_staff(
    current: CurrentAccount,
    Path(list): Path<Uuid>,
    Json(s): Json<ScanInput>,
) -> Result<Json<ScanResult>, AppError> {
    may_scan(&current).await?;
    let out = scan(list, &s.code, Some(current.id), None).await?;
    Ok(Json(out))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct VolunteerScan {
    /// Il codice d'accesso del volontario.
    pub access_code: String,
    /// Il codice della prenotazione; assente = solo verifica dell'accesso.
    pub code: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct VolunteerDesk {
    pub space_name: String,
    pub list_name: String,
    pub valid_until: DateTime<Utc>,
    /// La lista lavora anche senza rete.
    pub allow_offline: bool,
    pub passed: i64,
    pub scan: Option<ScanResult>,
}

/// Ingresso del volontario col codice d'accesso, senza account: vede lo spazio, la sua lista,
/// quanti sono passati e l'esito della prenotazione, nient'altro.
#[utoipa::path(post, path = "/public/checkin", tag = "bookings", request_body = VolunteerScan,
    responses((status = 200, body = VolunteerDesk), (status = 401, body = ErrorBody, description = "codice scaduto, revocato o sbagliato")))]
pub async fn volunteer(
    tenant: Tenant,
    Json(v): Json<VolunteerScan>,
) -> Result<Json<VolunteerDesk>, AppError> {
    let a = open(&v.access_code, &tenant.default_locale, 0).await?;
    let scan = match v.code.as_deref().filter(|c| !c.trim().is_empty()) {
        Some(code) => Some(scan(a.list, code, None, Some(a.id)).await?),
        None => None,
    };
    // SQL: il giorno della prenotazione nell'ora locale (`at time zone`)
    let passed: i64 = crate::sql::query_built(&format!(
        "select count(*) from checkin c join booking b on b.tenant_id = c.tenant_id and b.id = c.booking_id
         where c.checkin_list_id = $1 and c.conflict is null and {VALID}"
    ))
    .bind(a.list).scalar_one()
    .await?;
    Ok(Json(VolunteerDesk {
        space_name: a.space_name,
        list_name: a.list_name,
        valid_until: to_utc(a.valid_until),
        allow_offline: a.allow_offline,
        passed,
        scan,
    }))
}

#[derive(db::FromRow)]
struct Access {
    id: Uuid,
    list: Uuid,
    valid_until: Timestamp,
    list_name: String,
    space_name: String,
    allow_offline: bool,
}

/// L'accesso del volontario, se non è revocato ed è nel suo periodo (più `grace_hours` dopo la
/// scadenza, per caricare i passaggi fatti senza rete).
async fn open(code: &str, locale: &str, grace_hours: i32) -> Result<Access, AppError> {
    db::table("checkin_access as a")
        .join(
            "checkin_list as l",
            col("l.tenant_id").eq(col("a.tenant_id")) & col("l.id").eq(col("a.checkin_list_id")),
        )
        .join(
            "space as s",
            col("s.tenant_id").eq(col("l.tenant_id")) & col("s.id").eq(col("l.space_id")),
        )
        .select(["a.id", "l.id as list", "a.valid_until", "l.name as list_name"])
        .add_select(["l.allow_offline"])
        .add_select([db::raw!(
            "coalesce(s.name_i18n ->> {locale}, s.name_i18n ->> 'it')"
        )
        .alias("space_name")])
        .filter(col("a.code_hash").eq(access_hash(code)) & col("a.revoked_at").is_null())
        // l'ora del database, come per le altre scadenze
        .filter(db::raw!(
            "now() >= a.valid_from and now() < a.valid_until + make_interval(hours => {grace_hours}::int)"
        ))
        .first()
        .await?
        .ok_or(AppError::InvalidCredentials)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct VolunteerAccess {
    pub access_code: String,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OfflineBooking {
    pub code: String,
    pub holder: String,
    pub people: i32,
    pub detail: String,
    /// Già passata da questa lista.
    pub passed: bool,
}

/// Le prenotazioni di oggi della lista, per controllare senza rete: codice, iniziali, persone e
/// tariffe. Solo per le liste che lo permettono.
#[utoipa::path(post, path = "/public/checkin/bookings", tag = "bookings", request_body = VolunteerAccess,
    responses((status = 200, body = Vec<OfflineBooking>), (status = 400, body = ErrorBody), (status = 401, body = ErrorBody)))]
pub async fn offline_bookings(
    tenant: Tenant,
    Json(v): Json<VolunteerAccess>,
) -> Result<Json<Vec<OfflineBooking>>, AppError> {
    let a = open(&v.access_code, &tenant.default_locale, 0).await?;
    if !a.allow_offline {
        return Err(invalid("questo ingresso non lavora senza rete"));
    }
    // SQL: `union all` di prenotazioni e codici per persona, col giorno nell'ora locale
    let rows = crate::sql::query_built(&format!(
        "select b.code, {HOLDER} as holder, b.party_size as people, {DETAIL} as detail,
                exists (select 1 from checkin c where c.checkin_list_id = l.id and c.booking_id = b.id
                        and c.conflict is null) as passed
         from checkin_list l join booking b on b.tenant_id = l.tenant_id and b.space_id = l.space_id
         where l.id = $1 and b.code is not null and {VALID}
         union all
         select x.code, x.holder, 1, {DETAIL},
                exists (select 1 from checkin c where c.checkin_list_id = l.id and c.booking_pass_id = x.id
                        and c.conflict is null)
         from checkin_list l join booking b on b.tenant_id = l.tenant_id and b.space_id = l.space_id
         join booking_pass x on x.tenant_id = b.tenant_id and x.booking_id = b.id
         where l.id = $1 and {VALID}
         order by 1"
    ))
    .bind(a.list).all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct OfflineScan {
    pub code: String,
    pub at: DateTime<Utc>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SyncInput {
    pub access_code: String,
    /// Il dispositivo che ha registrato i passaggi.
    pub device_id: String,
    pub scans: Vec<OfflineScan>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SyncResult {
    pub recorded: i64,
    /// Prenotazioni già passate da un altro dispositivo: restano come conflitto da guardare.
    pub duplicates: i64,
    /// Codici che non passano da questa lista (sconosciuti, annullati, di un altro spazio o giorno).
    pub rejected: i64,
}

/// Carica i passaggi fatti senza rete. Il primo che arriva vale; una prenotazione già passata resta
/// come passaggio `duplicate`, mai cancellato. Rimandare lo stesso passaggio dallo stesso
/// dispositivo non cambia nulla. Vale fino a 24 ore dopo la scadenza dell'accesso.
#[utoipa::path(post, path = "/public/checkin/sync", tag = "bookings", request_body = SyncInput,
    responses((status = 200, body = SyncResult), (status = 401, body = ErrorBody)))]
pub async fn sync(tenant: Tenant, Json(s): Json<SyncInput>) -> Result<Json<SyncResult>, AppError> {
    let device = s.device_id.trim();
    if device.is_empty() || device.len() > 64 || s.scans.len() > 5000 {
        return Err(invalid("dispositivo e fino a 5000 passaggi"));
    }
    let a = open(&s.access_code, &tenant.default_locale, 24).await?;
    // una coda alla volta per lista: due invii della stessa coda non diventano un doppio
    models::CheckinList::query()
        .filter(models::CheckinList::id.eq(a.list))
        .lock_for_update()
        .first()
        .await?;
    let mut out = SyncResult {
        recorded: 0,
        duplicates: 0,
        rejected: 0,
    };
    for scan in &s.scans {
        let found = find(a.list, &scan.code).await?;
        let Some(f) = found
            .filter(|f| f.here && f.today && ["pending", "confirmed"].contains(&f.status.as_str()))
        else {
            out.rejected += 1;
            continue;
        };
        let seen = db::table("checkin")
            .filter(col("checkin_list_id").eq(a.list) & col("booking_id").eq(f.booking))
            .filter(f.pass.map(|p| col("booking_pass_id").eq(p)))
            .filter(col("device_id").eq(device) & col("at").eq(from_utc(scan.at)))
            .exists()
            .await?;
        if seen {
            continue;
        }
        let recorded = admit(a.list, &f, Some(scan.at), None, Some(a.id), Some(device)).await?;
        if recorded > 0 {
            out.recorded += 1;
        } else {
            create!(models::Checkin {
                checkin_list_id: a.list,
                booking_id: f.booking,
                booking_pass_id: f.pass,
                at: from_utc(scan.at),
                checkin_access_id: a.id,
                device_id: device,
                synced_at: laravel::now().timestamp(),
                conflict: "duplicate",
            })
            .await?;
            out.duplicates += 1;
        }
    }
    Ok(Json(out))
}
