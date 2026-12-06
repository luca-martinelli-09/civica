//! Festività e chiusure dell'ente: un periodo con un nome. Le lezioni del calendario e delle
//! assegnazioni che ci cadono diventano «Festività» (lo stato `holiday` del tipo di offerta) finché
//! nessuno le registra in altro modo; togliendo la festività tornano da registrare.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::error::AppError;
use crate::sql::Fetch as _;

pub(crate) const HOLIDAY: &str = "holiday";

/// Segna «Festività» le lezioni da registrare che cadono in una festività (tutte, o di un'offerta).
/// Solo dove il tipo di offerta ha lo stato `holiday`; le lezioni fuori calendario no: sono volute.
pub(crate) async fn apply(offer: Option<Uuid>) -> Result<u64, AppError> {
    // SQL: update con join su offerta e tipo, data nel fuso e contenimento jsonb
    let done = crate::sql::query(
        "update occurrence o set state = $1, holiday_id = h.id
         from holiday h, offer f left join offer_type t on t.tenant_id = f.tenant_id and t.id = f.offer_type_id
         where f.tenant_id = o.tenant_id and f.id = o.offer_id and ($2::uuid is null or o.offer_id = $2)
           and o.state is null and o.recorded_at is null and o.active and o.origin <> 'extra'
           and ((o.starts_at at time zone 'UTC') at time zone 'Europe/Rome')::date between h.starts_on and h.ends_on
           and (t.occurrence_states is null or t.occurrence_states @> jsonb_build_array(jsonb_build_object('code', $1::text)))",
    )
    .bind(HOLIDAY)
    .bind(offer).exec()
    .await?;
    Ok(done)
}

/// Pasqua (calendario gregoriano, algoritmo di Meeus/Jones/Butcher).
pub(crate) fn easter(year: i32) -> NaiveDate {
    let (a, b, c) = (year % 19, year / 100, year % 100);
    let (d, e) = (b / 4, b % 4);
    let g = (8 * b + 13) / 25;
    let h = (19 * a + b - d - g + 15) % 30;
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 19 * l) / 433;
    let month = (h + l - 7 * m + 90) / 25;
    let day = (h + l - 7 * m + 33 * month + 19) % 32;
    NaiveDate::from_ymd_opt(year, month as u32, day as u32).expect("data di Pasqua")
}

/// Le festività nazionali italiane di un anno.
pub(crate) fn national(year: i32) -> Vec<(NaiveDate, &'static str)> {
    let d = |m, g| NaiveDate::from_ymd_opt(year, m, g).expect("data fissa");
    let pasqua = easter(year);
    vec![
        (d(1, 1), "Capodanno"),
        (d(1, 6), "Epifania"),
        (pasqua, "Pasqua"),
        (
            pasqua.succ_opt().expect("giorno dopo"),
            "Lunedì dell'Angelo",
        ),
        (d(4, 25), "Festa della Liberazione"),
        (d(5, 1), "Festa del lavoro"),
        (d(6, 2), "Festa della Repubblica"),
        (d(8, 15), "Ferragosto"),
        (d(11, 1), "Ognissanti"),
        (d(12, 8), "Immacolata Concezione"),
        (d(12, 25), "Natale"),
        (d(12, 26), "Santo Stefano"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    #[test]
    fn pasqua_e_festivita() {
        assert_eq!(easter(2026), NaiveDate::from_ymd_opt(2026, 4, 5).unwrap());
        assert_eq!(easter(2027), NaiveDate::from_ymd_opt(2027, 3, 28).unwrap());
        assert_eq!(easter(2025), NaiveDate::from_ymd_opt(2025, 4, 20).unwrap());
        let days = national(2027);
        assert_eq!(days.len(), 12);
        assert!(days.contains(&(
            NaiveDate::from_ymd_opt(2027, 3, 29).unwrap(),
            "Lunedì dell'Angelo"
        )));
        assert!(days.iter().all(|(d, _)| d.year() == 2027));
    }
}
