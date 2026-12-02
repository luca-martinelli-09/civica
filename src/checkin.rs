//! Liste d'ingresso delle prenotazioni: una lista per ingresso di uno spazio o di un evento, e
//! una prenotazione (confermata o in attesa, di oggi) passa una volta sola per lista, con tutte le
//! sue persone. Il passaggio lo fa la segreteria (`payment.record` o `ticket.sell`) oppure un
//! volontario con un codice d'accesso a scadenza, salvato solo come hash, che apre quella lista e
//! nient'altro; la lista si scarica per lavorare senza rete e i passaggi si caricano dopo.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PAYMENT_RECORD, PERSON_READ, STRUCTURE_MANAGE, TICKET_SELL, has};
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

async fn may_scan(conn: &mut PgConnection, current: &CurrentAccount) -> Result<(), AppError> {
    if has(&mut *conn, current.id, PAYMENT_RECORD).await? {
        return Ok(());
    }
    current.require(conn, TICKET_SELL).await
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
#[utoipa::path(get, path = "/spaces/{id}/checkin-lists", tag = "bookings", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<CheckinList>)))]
pub async fn lists(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(space): Path<Uuid>,
) -> Result<Json<Vec<CheckinList>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{} where l.space_id = $2 order by l.code",
        lists_sql()
    ))
    .bind(&current.tenant.default_locale)
    .bind(space)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Tutte le liste d'ingresso degli spazi attivi, per la pagina dell'ingresso. Permesso
/// `person.read`.
#[utoipa::path(get, path = "/checkin-lists", tag = "bookings",
    security(("session" = [])), responses((status = 200, body = Vec<CheckinList>)))]
pub async fn all_lists(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<CheckinList>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{} where s.booking_status in ('published', 'hidden') order by 3, l.code",
        lists_sql()
    ))
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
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
#[utoipa::path(put, path = "/spaces/{id}/checkin-lists", tag = "bookings", params(("id" = Uuid, Path)),
    request_body = Vec<CheckinListInput>, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)")))]
pub async fn save_lists(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(space): Path<Uuid>,
    Json(input): Json<Vec<CheckinListInput>>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let codes: Vec<&str> = input.iter().map(|l| l.code.as_str()).collect();
    let used: Option<String> = sqlx::query_scalar(
        "select l.name from checkin_list l
         where l.space_id = $1 and l.code <> all($2) and exists (select 1 from checkin c where c.checkin_list_id = l.id)
         limit 1",
    )
    .bind(space)
    .bind(&codes)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(name) = used {
        return Err(invalid(format!("la lista {name} ha già dei passaggi")));
    }
    sqlx::query("delete from checkin_list where space_id = $1 and code <> all($2)")
        .bind(space)
        .bind(&codes)
        .execute(&mut *tx)
        .await?;
    for l in &input {
        sqlx::query(
            "insert into checkin_list (space_id, code, name, allow_offline) values ($1, $2, $3, $4)
             on conflict (tenant_id, space_id, code) do update
             set name = excluded.name, allow_offline = excluded.allow_offline",
        )
        .bind(space)
        .bind(&l.code)
        .bind(l.name.trim())
        .bind(l.allow_offline)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(db) if db.is_check_violation() => {
                invalid(format!("lista {}: codice e nome", l.code))
            }
            sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
            _ => e.into(),
        })?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CheckinAccess {
    pub id: Uuid,
    pub label: String,
    pub valid_from: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

/// Gli accessi temporanei di una lista. Permesso `structure.manage`.
#[utoipa::path(get, path = "/checkin-lists/{id}/accesses", tag = "bookings", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<CheckinAccess>)))]
pub async fn accesses(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(list): Path<Uuid>,
) -> Result<Json<Vec<CheckinAccess>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let rows = sqlx::query_as(
        "select id, label, valid_from, valid_until, revoked_at from checkin_access
         where checkin_list_id = $1 order by valid_from desc",
    )
    .bind(list)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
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
#[utoipa::path(post, path = "/checkin-lists/{id}/accesses", tag = "bookings", params(("id" = Uuid, Path)),
    request_body = AccessInput, security(("session" = [])),
    responses((status = 201, body = NewAccess), (status = 400, body = ErrorBody)))]
pub async fn add_access(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(list): Path<Uuid>,
    Json(a): Json<AccessInput>,
) -> Result<(StatusCode, Json<NewAccess>), AppError> {
    if a.label.trim().is_empty() || a.valid_until <= Utc::now() {
        return Err(invalid("nome e scadenza futura"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    // 10 caratteri da 32 simboli: 50 bit, e il codice muore alla scadenza
    let code: String = {
        use rand::Rng;
        const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let mut rng = rand::thread_rng();
        (0..10)
            .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
            .collect()
    };
    let id: Uuid = sqlx::query_scalar(
        "insert into checkin_access (checkin_list_id, label, code_hash, valid_until, created_by_account_id)
         values ($1, $2, $3, $4, $5) returning id",
    )
    .bind(list)
    .bind(a.label.trim())
    .bind(access_hash(&code))
    .bind(a.valid_until)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(NewAccess { id, code })))
}

/// Revoca un codice d'accesso. Permesso `structure.manage`.
#[utoipa::path(post, path = "/checkin-accesses/{id}/revoke", tag = "bookings", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn revoke(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let done = sqlx::query(
        "update checkin_access set revoked_at = now() where id = $1 and revoked_at is null",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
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

async fn find(conn: &mut PgConnection, list: Uuid, code: &str) -> Result<Option<Found>, AppError> {
    type Row = (Uuid, Option<Uuid>, String, bool, String, i32, String, bool);
    let row: Option<Row> = sqlx::query_as(&format!(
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
    .bind(code_of(code))
    .fetch_optional(conn)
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
    conn: &mut PgConnection,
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
            sqlx::query_scalar("select id from booking_pass where booking_id = $1 order by seq")
                .bind(f.booking)
                .fetch_all(&mut *conn)
                .await?
        }
    };
    let mut recorded = 0;
    if passes.is_empty() {
        let first: Option<Uuid> = sqlx::query_scalar(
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
        .bind(device)
        .fetch_optional(&mut *conn)
        .await?;
        recorded += i64::from(first.is_some());
    }
    for pass in passes {
        let first: Option<Uuid> = sqlx::query_scalar(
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
        .bind(device)
        .fetch_optional(&mut *conn)
        .await?;
        recorded += i64::from(first.is_some());
    }
    if recorded > 0 {
        sqlx::query(
            "update booking set checked_in_at = coalesce(checked_in_at, now()) where id = $1",
        )
        .bind(f.booking)
        .execute(&mut *conn)
        .await?;
    }
    Ok(recorded)
}

/// Quante persone della prenotazione sono passate dalla lista.
async fn entered_count(
    conn: &mut PgConnection,
    list: Uuid,
    booking: Uuid,
) -> Result<i64, AppError> {
    Ok(sqlx::query_scalar(
        "select case when exists (select 1 from booking_pass p where p.booking_id = $2)
                     then (select count(*) from checkin c where c.checkin_list_id = $1 and c.booking_id = $2
                           and c.booking_pass_id is not null and c.conflict is null)
                     else (select coalesce(max(b.party_size), 0) from booking b
                           where b.id = $2 and exists (select 1 from checkin c where c.checkin_list_id = $1
                                                       and c.booking_id = $2 and c.conflict is null)) end",
    )
    .bind(list)
    .bind(booking)
    .fetch_one(conn)
    .await?)
}

/// Il passaggio di una prenotazione da una lista: dello spazio della lista, valida oggi, una
/// volta sola per persona. Il primo passaggio segna la prenotazione come entrata.
pub(crate) async fn scan(
    conn: &mut PgConnection,
    list: Uuid,
    code: &str,
    account: Option<Uuid>,
    access: Option<Uuid>,
) -> Result<ScanResult, AppError> {
    let Some(f) = find(&mut *conn, list, code).await? else {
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
    } else if admit(&mut *conn, list, &f, None, account, access, None).await? > 0 {
        "ok".into()
    } else {
        out.previous_at = sqlx::query_scalar(
            "select min(at) from checkin where checkin_list_id = $1 and booking_id = $2 and conflict is null
               and ($3::uuid is null or booking_pass_id = $3)",
        )
        .bind(list)
        .bind(f.booking)
        .bind(f.pass)
        .fetch_one(&mut *conn)
        .await?;
        "already".into()
    };
    if f.here {
        out.entered = Some(entered_count(&mut *conn, list, f.booking).await?);
    }
    Ok(out)
}

/// Passaggio dalla segreteria. Permesso `payment.record` o `ticket.sell`.
#[utoipa::path(post, path = "/checkin-lists/{id}/scan", tag = "bookings", params(("id" = Uuid, Path)),
    request_body = ScanInput, security(("session" = [])), responses((status = 200, body = ScanResult)))]
pub async fn scan_staff(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(list): Path<Uuid>,
    Json(s): Json<ScanInput>,
) -> Result<Json<ScanResult>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    may_scan(&mut tx, &current).await?;
    let out = scan(&mut tx, list, &s.code, Some(current.id), None).await?;
    tx.commit().await?;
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
    State(state): State<AppState>,
    tenant: Tenant,
    Json(v): Json<VolunteerScan>,
) -> Result<Json<VolunteerDesk>, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let a = open(&mut tx, &v.access_code, &tenant.default_locale, 0).await?;
    let scan = match v.code.as_deref().filter(|c| !c.trim().is_empty()) {
        Some(code) => Some(scan(&mut tx, a.list, code, None, Some(a.id)).await?),
        None => None,
    };
    let passed: i64 = sqlx::query_scalar(&format!(
        "select count(*) from checkin c join booking b on b.tenant_id = c.tenant_id and b.id = c.booking_id
         where c.checkin_list_id = $1 and c.conflict is null and {VALID}"
    ))
    .bind(a.list)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(VolunteerDesk {
        space_name: a.space_name,
        list_name: a.list_name,
        valid_until: a.valid_until,
        allow_offline: a.allow_offline,
        passed,
        scan,
    }))
}

#[derive(sqlx::FromRow)]
struct Access {
    id: Uuid,
    list: Uuid,
    valid_until: DateTime<Utc>,
    list_name: String,
    space_name: String,
    allow_offline: bool,
}

/// L'accesso del volontario, se non è revocato ed è nel suo periodo (più `grace_hours` dopo la
/// scadenza, per caricare i passaggi fatti senza rete).
async fn open(
    conn: &mut PgConnection,
    code: &str,
    locale: &str,
    grace_hours: i32,
) -> Result<Access, AppError> {
    sqlx::query_as(
        "select a.id, l.id as list, a.valid_until, l.name as list_name, l.allow_offline,
                coalesce(s.name_i18n ->> $2, s.name_i18n ->> 'it') as space_name
         from checkin_access a
         join checkin_list l on l.tenant_id = a.tenant_id and l.id = a.checkin_list_id
         join space s on s.tenant_id = l.tenant_id and s.id = l.space_id
         where a.code_hash = $1 and a.revoked_at is null and now() >= a.valid_from
           and now() < a.valid_until + make_interval(hours => $3)",
    )
    .bind(access_hash(code))
    .bind(locale)
    .bind(grace_hours)
    .fetch_optional(conn)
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
    State(state): State<AppState>,
    tenant: Tenant,
    Json(v): Json<VolunteerAccess>,
) -> Result<Json<Vec<OfflineBooking>>, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let a = open(&mut tx, &v.access_code, &tenant.default_locale, 0).await?;
    if !a.allow_offline {
        return Err(invalid("questo ingresso non lavora senza rete"));
    }
    let rows = sqlx::query_as(&format!(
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
    .bind(a.list)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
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
pub async fn sync(
    State(state): State<AppState>,
    tenant: Tenant,
    Json(s): Json<SyncInput>,
) -> Result<Json<SyncResult>, AppError> {
    let device = s.device_id.trim();
    if device.is_empty() || device.len() > 64 || s.scans.len() > 5000 {
        return Err(invalid("dispositivo e fino a 5000 passaggi"));
    }
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let a = open(&mut tx, &s.access_code, &tenant.default_locale, 24).await?;
    // una coda alla volta per lista: due invii della stessa coda non diventano un doppio
    sqlx::query("select 1 from checkin_list where id = $1 for update")
        .bind(a.list)
        .execute(&mut *tx)
        .await?;
    let mut out = SyncResult {
        recorded: 0,
        duplicates: 0,
        rejected: 0,
    };
    for scan in &s.scans {
        let found = find(&mut tx, a.list, &scan.code).await?;
        let Some(f) = found
            .filter(|f| f.here && f.today && ["pending", "confirmed"].contains(&f.status.as_str()))
        else {
            out.rejected += 1;
            continue;
        };
        let seen: bool = sqlx::query_scalar(
            "select exists (select 1 from checkin where checkin_list_id = $1 and booking_id = $2
                            and ($5::uuid is null or booking_pass_id = $5) and device_id = $3 and at = $4)",
        )
        .bind(a.list)
        .bind(f.booking)
        .bind(device)
        .bind(scan.at)
        .bind(f.pass)
        .fetch_one(&mut *tx)
        .await?;
        if seen {
            continue;
        }
        let recorded = admit(
            &mut tx,
            a.list,
            &f,
            Some(scan.at),
            None,
            Some(a.id),
            Some(device),
        )
        .await?;
        if recorded > 0 {
            out.recorded += 1;
        } else {
            sqlx::query(
                "insert into checkin (checkin_list_id, booking_id, booking_pass_id, at, checkin_access_id, device_id,
                                      synced_at, conflict)
                 values ($1, $2, $3, $4, $5, $6, now(), 'duplicate')",
            )
            .bind(a.list)
            .bind(f.booking)
            .bind(f.pass)
            .bind(scan.at)
            .bind(a.id)
            .bind(device)
            .execute(&mut *tx)
            .await?;
            out.duplicates += 1;
        }
    }
    tx.commit().await?;
    Ok(Json(out))
}
