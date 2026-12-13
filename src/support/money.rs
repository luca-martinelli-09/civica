//! Percentuali e importi esatti: aliquote e percentuali in `Decimal`, importi in centesimi
//! interi, arrotondati al centesimo con la metà lontano dallo zero (come prima con `f64::round`).

use laravel::numeric::Decimal;
use serde::Serializer;
use serde_json::Value;

/// `cents * percent / 100`, arrotondato al centesimo.
pub fn percent_of(cents: i64, percent: &Decimal) -> i64 {
    round_cents(&(Decimal::from(cents) * percent / Decimal::from(100)))
}

/// Un decimale arrotondato all'intero, la metà lontano dallo zero.
pub fn round_cents(value: &Decimal) -> i64 {
    let half = Decimal::from(1) / Decimal::from(2);
    let even = value.round(0);
    let away = if (value - &even).abs() == half {
        if value < &Decimal::from(0) {
            &even - Decimal::from(1)
        } else {
            &even + Decimal::from(1)
        }
    } else {
        even
    };
    away.to_i64().unwrap_or(0)
}

/// Un numero di un jsonb (regole, politiche) come decimale, dal testo che lo scrive.
pub fn decimal(value: &Value) -> Option<Decimal> {
    value.as_number()?.to_string().parse().ok()
}

/// Un decimale scritto come numero JSON, come prima l'`f64`: il contratto non cambia.
pub fn as_number<S: Serializer>(value: &Decimal, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_f64(value.to_f64().unwrap_or_default())
}

/// Centesimi in euro con la virgola (`12,50`).
pub fn euros_it(cents: i64) -> String {
    format!(
        "{}{},{:02}",
        if cents < 0 { "-" } else { "" },
        cents.abs() / 100,
        cents.abs() % 100
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentuali_al_centesimo() {
        let p = |s: &str| s.parse::<Decimal>().unwrap();
        assert_eq!(percent_of(3000, &p("22")), 660);
        assert_eq!(percent_of(250, &p("10")), 25);
        // 0,5 centesimi: lontano dallo zero, anche in negativo
        assert_eq!(percent_of(5, &p("10")), 1);
        assert_eq!(percent_of(-5, &p("10")), -1);
        assert_eq!(percent_of(1001, &p("12.5")), 125);
        assert_eq!(decimal(&serde_json::json!(0.1)), Some(p("0.1")));
        assert_eq!(euros_it(-1205), "-12,05");
    }
}
