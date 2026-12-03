//! Importi dell'estratto conto come li scrive la banca.

/// Importo scritto dalla banca: `1.234,56`, `-12,00`, `1234.56`, `1.500`, con o senza `€`. Il
/// separatore dei decimali è l'ultimo `,` o `.` con una o due cifre dopo; gli altri sono migliaia.
pub fn parse_amount(text: &str) -> Option<i64> {
    let t: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '€')
        .collect();
    let (negative, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t.strip_prefix('+').unwrap_or(&t)),
    };
    let decimal = t
        .rfind([',', '.'])
        .filter(|&i| (1..=2).contains(&(t.len() - i - 1)));
    let (whole, fraction) = decimal.map_or((t, ""), |i| (&t[..i], &t[i + 1..]));
    let whole: String = whole.chars().filter(|c| !matches!(c, '.' | ',')).collect();
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if (whole.is_empty() && fraction.is_empty()) || !digits(&whole) || !digits(fraction) {
        return None;
    }
    let euros: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let cents: i64 = format!("{fraction:0<2}").parse().ok()?;
    let value = euros.checked_mul(100)?.checked_add(cents)?;
    Some(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importi_della_banca() {
        assert_eq!(parse_amount("1.234,56"), Some(123_456));
        assert_eq!(parse_amount("-12,00 €"), Some(-1_200));
        assert_eq!(parse_amount("1234.5"), Some(123_450));
        assert_eq!(parse_amount("1,234.56"), Some(123_456));
        assert_eq!(
            parse_amount("1.500"),
            Some(150_000),
            "migliaia senza decimali"
        );
        assert_eq!(parse_amount("1.234.567"), Some(123_456_700));
        assert_eq!(parse_amount("12,5"), Some(1_250));
        assert_eq!(parse_amount("SALDO"), None);
        assert_eq!(parse_amount(""), None);
    }
}
