//! L'ingresso dei volontari col codice d'accesso, senza account: la loro lista, i passaggi, la
//! lista da scaricare per lavorare senza rete e i passaggi fatti senza rete da caricare dopo.

use crate::http::Valid;
use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::model::create;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::actions::checkin::{ScanResult, admit, find, invalid, scan};
use crate::actions::data::public_checkin::{Access, OfflineBooking};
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
    let passed = crate::actions::data::public_checkin::passed(a.list).await?;
    Ok(Json(VolunteerDesk {
        space_name: a.space_name,
        list_name: a.list_name,
        valid_until: to_utc(a.valid_until),
        allow_offline: a.allow_offline,
        passed,
        scan,
    }))
}

/// L'accesso del volontario, se non è revocato ed è nel suo periodo (più `grace_hours` dopo la
/// scadenza, per caricare i passaggi fatti senza rete).
async fn open(code: &str, locale: &str, grace_hours: i32) -> Result<Access, AppError> {
    crate::actions::data::public_checkin::access(code, locale, grace_hours)
        .await?
        .ok_or(AppError::InvalidCredentials)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct VolunteerAccess {
    pub access_code: String,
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
    let rows = crate::actions::data::public_checkin::offline_bookings(a.list).await?;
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
    /// Un esito per scansione, nello stesso ordine: recorded, duplicate, seen o rejected.
    pub results: Vec<String>,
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
    if !a.allow_offline {
        return Err(invalid("questo ingresso non lavora senza rete").into());
    }
    let now = laravel::now().timestamp();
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
        results: Vec::with_capacity(s.scans.len()),
    };
    for scan in &s.scans {
        let found = if scan.at >= a.valid_from && scan.at < a.valid_until && scan.at <= now {
            find(a.list, &scan.code, Some(to_utc(scan.at))).await?
        } else {
            None
        };
        let Some(f) = found
            .filter(|f| f.here && f.today && ["pending", "confirmed"].contains(&f.status.as_str()))
        else {
            out.results.push("rejected".into());
            out.rejected += 1;
            continue;
        };
        let seen =
            crate::actions::data::public_checkin::seen(a.list, f.booking, f.pass, device, scan.at)
                .await?;
        if seen {
            out.results.push("seen".into());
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
            out.results.push("recorded".into());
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
            out.results.push("duplicate".into());
            out.duplicates += 1;
        }
    }
    Ok(Json(out))
}
