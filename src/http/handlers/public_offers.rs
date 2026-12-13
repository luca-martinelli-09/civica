//! Le attività aperte alle iscrizioni online per le pagine pubbliche e i siti dell'ente, anche
//! come calendario iCal. Nessun accesso.

use axum::response::{IntoResponse, Response};
use laravel::http::Json;

use crate::actions::portal::{PortalOffer, open_offers};

/// Attività aperte alle iscrizioni online, per le pagine pubbliche e i siti dell'ente. Nessun
/// accesso.
#[utoipa::path(get, path = "/public/offers", tag = "public",
    responses((status = 200, body = Vec<PortalOffer>)))]
pub async fn index(tenant: crate::tenancy::Tenant) -> laravel::Result<Json<Vec<PortalOffer>>> {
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
pub async fn calendar(tenant: crate::tenancy::Tenant) -> laravel::Result<Response> {
    let offers = open_offers(&tenant.default_locale).await?;
    let mut ics = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//gestionale//attivita//IT\r\nX-WR-CALNAME:{}\r\n",
        ical_text(&tenant.name)
    );
    let stamp = crate::support::time::now_utc().format("%Y%m%dT%H%M%SZ");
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
