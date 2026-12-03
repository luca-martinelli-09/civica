//! Le date dei modelli (`laravel::time`, jiff) e quelle del contratto dell'API (chrono, come le
//! descrive utoipa): si convertono al confine, così il contratto resta lo stesso.

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use laravel::time::Timestamp;
use laravel::time::civil::Date;

pub fn to_naive(date: Date) -> NaiveDate {
    NaiveDate::from_ymd_opt(
        date.year().into(),
        date.month().unsigned_abs().into(),
        date.day().unsigned_abs().into(),
    )
    .expect("una data valida resta valida")
}

pub fn from_naive(date: NaiveDate) -> Date {
    use chrono::Datelike;
    Date::new(
        i16::try_from(date.year()).expect("anno nei limiti"),
        i8::try_from(date.month()).expect("mese nei limiti"),
        i8::try_from(date.day()).expect("giorno nei limiti"),
    )
    .expect("una data valida resta valida")
}

/// Un'ora locale (senza fuso) di un input, nel contratto in chrono.
pub fn to_naive_datetime(at: laravel::time::civil::DateTime) -> NaiveDateTime {
    let time = NaiveTime::from_hms_nano_opt(
        at.hour().unsigned_abs().into(),
        at.minute().unsigned_abs().into(),
        at.second().unsigned_abs().into(),
        at.subsec_nanosecond().unsigned_abs(),
    )
    .expect("un'ora valida resta valida");
    to_naive(at.date()).and_time(time)
}

pub fn from_utc(at: DateTime<Utc>) -> Timestamp {
    Timestamp::new(at.timestamp(), at.timestamp_subsec_nanos().cast_signed())
        .expect("un istante valido resta valido")
}

pub fn to_utc(at: Timestamp) -> DateTime<Utc> {
    DateTime::from_timestamp(at.as_second(), at.subsec_nanosecond().unsigned_abs())
        .expect("un istante valido resta valido")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn andata_e_ritorno() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        assert_eq!(to_naive(from_naive(day)), day);
        let at = Timestamp::from_second(1_800_000_000).unwrap();
        assert_eq!(to_utc(at).timestamp(), 1_800_000_000);
        assert_eq!(from_utc(to_utc(at)), at);
        let local = laravel::time::civil::date(2026, 3, 29).at(2, 30, 15, 5);
        assert_eq!(
            to_naive_datetime(local),
            NaiveDate::from_ymd_opt(2026, 3, 29)
                .unwrap()
                .and_hms_nano_opt(2, 30, 15, 5)
                .unwrap()
        );
    }
}
