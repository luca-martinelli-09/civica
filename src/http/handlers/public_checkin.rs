//! L'ingresso dei volontari col codice d'accesso, senza account: la loro lista, i passaggi, la
//! lista da scaricare per lavorare senza rete e i passaggi fatti senza rete da caricare dopo.

use crate::sql::Fetch as _;
use chrono::{DateTime, Utc};
use laravel::db::{self, col};
use laravel::http::Json;
use laravel::model::create;
use laravel::prelude::Valid;
use laravel::time::Timestamp;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::checkin::{
    DETAIL, HOLDER, ScanResult, VALID, access_hash, admit, find, invalid, scan,
};
use crate::error::{AppError, ErrorBody};
use crate::models;
use crate::support::time::to_utc;
use crate::tenancy::Tenant;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
pub async fn store(
    tenant: Tenant,
    Valid(v): Valid<VolunteerScan>,
) -> laravel::Result<Json<VolunteerDesk>> {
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
pub async fn bookings(
    tenant: Tenant,
    Valid(v): Valid<VolunteerAccess>,
) -> laravel::Result<Json<Vec<OfflineBooking>>> {
    let a = open(&v.access_code, &tenant.default_locale, 0).await?;
    if !a.allow_offline {
        return Err(invalid("questo ingresso non lavora senza rete").into());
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

#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct OfflineScan {
    pub code: String,
    #[schema(value_type = DateTime<Utc>)]
    pub at: Timestamp,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
pub async fn sync(tenant: Tenant, Valid(s): Valid<SyncInput>) -> laravel::Result<Json<SyncResult>> {
    let device = s.device_id.trim();
    if device.is_empty() || device.len() > 64 || s.scans.len() > 5000 {
        return Err(invalid("dispositivo e fino a 5000 passaggi").into());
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
            .filter(col("device_id").eq(device) & col("at").eq(scan.at))
            .exists()
            .await?;
        if seen {
            continue;
        }
        let recorded = admit(
            a.list,
            &f,
            Some(to_utc(scan.at)),
            None,
            Some(a.id),
            Some(device),
        )
        .await?;
        if recorded > 0 {
            out.recorded += 1;
        } else {
            create!(models::Checkin {
                checkin_list_id: a.list,
                booking_id: f.booking,
                booking_pass_id: f.pass,
                at: scan.at,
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
