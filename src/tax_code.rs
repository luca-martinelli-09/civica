//! Codice fiscale delle persone fisiche (DM 23/12/1976): controllo del carattere finale,
//! omocodia, e lettura di data di nascita, sesso e codice del comune o paese di nascita.

use chrono::{Datelike, NaiveDate};

const MONTHS: &[u8; 12] = b"ABCDEHLMPRST";
/// Cifre sostituite in caso di omocodia, nell'ordine 0–9.
const OMOCODIA: &[u8; 10] = b"LMNPQRSTUV";
/// Posizioni numeriche (anno, giorno, numero del comune) che l'omocodia può sostituire.
const DIGIT_POSITIONS: [usize; 7] = [6, 7, 9, 10, 12, 13, 14];
const ODD: [u32; 36] = [
    1, 0, 5, 7, 9, 13, 15, 17, 19, 21, // 0–9
    1, 0, 5, 7, 9, 13, 15, 17, 19, 21, 2, 4, 18, 20, 11, 3, 6, 8, 12, 14, 16, 10, 22, 25, 24,
    23, // A–Z
];

#[derive(Debug, PartialEq, Eq)]
pub struct Decoded {
    pub birth_date: NaiveDate,
    /// `F` o `M`.
    pub sex: &'static str,
    /// Codice catastale del comune (es. `L781`) o del paese estero (`Z…`).
    pub place_code: String,
}

/// Maiuscolo e senza spazi: come si confronta e si salva.
pub fn normalize(code: &str) -> String {
    code.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase()
}

fn value(c: u8) -> u32 {
    if c.is_ascii_digit() {
        u32::from(c - b'0')
    } else {
        u32::from(c - b'A')
    }
}

fn check_char(first15: &[u8]) -> u8 {
    let sum: u32 = first15
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let idx = if c.is_ascii_digit() {
                (c - b'0') as usize
            } else {
                10 + (c - b'A') as usize
            };
            // posizioni dispari nella numerazione da 1
            if i % 2 == 0 { ODD[idx] } else { value(c) }
        })
        .sum();
    b'A' + (sum % 26) as u8
}

/// Le cifre sostituite dall'omocodia tornano cifre.
fn digit(c: u8) -> Option<u8> {
    if c.is_ascii_digit() {
        Some(c - b'0')
    } else {
        OMOCODIA.iter().position(|&o| o == c).map(|p| p as u8)
    }
}

/// Codice valido (forma e carattere di controllo) con i dati che contiene. `today` serve a
/// scegliere il secolo dell'anno di nascita.
pub fn decode(code: &str, today: NaiveDate) -> Option<Decoded> {
    let b = code.as_bytes();
    if b.len() != 16 || !b.iter().all(u8::is_ascii_alphanumeric) {
        return None;
    }
    let letters = [0, 1, 2, 3, 4, 5, 8, 11, 15];
    if letters.iter().any(|&i| !b[i].is_ascii_uppercase()) {
        return None;
    }
    let mut digits = [0u8; 7];
    for (slot, &i) in digits.iter_mut().zip(DIGIT_POSITIONS.iter()) {
        *slot = digit(b[i])?;
    }
    if check_char(&b[..15]) != b[15] {
        return None;
    }
    let yy = i32::from(digits[0]) * 10 + i32::from(digits[1]);
    let month = MONTHS.iter().position(|&m| m == b[8])? as u32 + 1;
    let mut day = u32::from(digits[2]) * 10 + u32::from(digits[3]);
    let sex = if day > 40 {
        day -= 40;
        "F"
    } else {
        "M"
    };
    let century = if 2000 + yy <= today.year() {
        2000
    } else {
        1900
    };
    let birth_date = NaiveDate::from_ymd_opt(century + yy, month, day)?;
    let place_code = format!("{}{}{}{}", b[11] as char, digits[4], digits[5], digits[6]);
    Some(Decoded {
        birth_date,
        sex,
        place_code,
    })
}

/// Lettere maiuscole senza accenti; il resto (spazi, apostrofi) si ignora.
fn letters(text: &str) -> Vec<char> {
    text.chars()
        .flat_map(char::to_uppercase)
        .map(|c| match c {
            'À' | 'Á' | 'Â' | 'Ä' => 'A',
            'È' | 'É' | 'Ê' | 'Ë' => 'E',
            'Ì' | 'Í' | 'Î' | 'Ï' => 'I',
            'Ò' | 'Ó' | 'Ô' | 'Ö' => 'O',
            'Ù' | 'Ú' | 'Û' | 'Ü' => 'U',
            c => c,
        })
        .filter(char::is_ascii_uppercase)
        .collect()
}

fn part(text: &str, is_first_name: bool) -> String {
    let l = letters(text);
    let (cons, vow): (Vec<char>, Vec<char>) = l.iter().partition(|c| !"AEIOU".contains(**c));
    let cons = if is_first_name && cons.len() >= 4 {
        vec![cons[0], cons[2], cons[3]]
    } else {
        cons
    };
    cons.into_iter()
        .chain(vow)
        .chain(std::iter::repeat('X'))
        .take(3)
        .collect()
}

/// Codice fiscale calcolato da nome, cognome, data e luogo di nascita (codice catastale). In caso
/// di omocodia l'Agenzia delle Entrate assegna un codice diverso: quello vero va scritto a mano.
pub fn compute(
    first_name: &str,
    last_name: &str,
    birth: NaiveDate,
    sex_f: bool,
    place_code: &str,
) -> String {
    let day = birth.day() + if sex_f { 40 } else { 0 };
    let first15 = format!(
        "{}{}{:02}{}{:02}{}",
        part(last_name, false),
        part(first_name, true),
        birth.year() % 100,
        MONTHS[birth.month0() as usize] as char,
        day,
        place_code.to_uppercase()
    );
    let check = check_char(first15.as_bytes()) as char;
    format!("{first15}{check}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 1).unwrap()
    }

    #[test]
    fn codici_validi() {
        // Mario Rossi, nato a Roma (H501) il 9/4/1985
        let d = decode("RSSMRA85D09H501A", today()).unwrap();
        assert_eq!(d.birth_date, NaiveDate::from_ymd_opt(1985, 4, 9).unwrap());
        assert_eq!((d.sex, d.place_code.as_str()), ("M", "H501"));
        // donna: giorno + 40; nata nel 2012
        let d = decode("BNCLRA12P45L781R", today()).unwrap();
        assert_eq!(d.birth_date, NaiveDate::from_ymd_opt(2012, 9, 5).unwrap());
        assert_eq!((d.sex, d.place_code.as_str()), ("F", "L781"));
    }

    #[test]
    fn calcolo() {
        let d = NaiveDate::from_ymd_opt(1985, 4, 9).unwrap();
        assert_eq!(
            compute("Mario", "Rossi", d, false, "H501"),
            "RSSMRA85D09H501A"
        );
        let d = NaiveDate::from_ymd_opt(2012, 9, 5).unwrap();
        assert_eq!(
            compute("Laura", "Bianchi", d, true, "L781"),
            "BNCLRA12P45L781R"
        );
        // nome con 4 o più consonanti: prima, terza e quarta; cognomi corti completati con X
        assert_eq!(part("Gianfranco", true), "GFR");
        assert_eq!(part("Fo", false), "FOX");
        assert_eq!(part("D'Àlò", false), "DLA");
    }

    #[test]
    fn omocodia() {
        // RSSMRA85D09H501A con l'ultima cifra del comune sostituita (1 → M) e il controllo ricalcolato
        let d = decode("RSSMRA85D09H50MS", today()).unwrap();
        assert_eq!(d.place_code, "H501");
    }

    #[test]
    fn codici_non_validi() {
        assert_eq!(
            decode("RSSMRA85D09H501B", today()),
            None,
            "controllo sbagliato"
        );
        assert_eq!(decode("RSSMRA85D09H501", today()), None, "troppo corto");
        assert_eq!(
            decode("RSSMRA85Z09H501A", today()),
            None,
            "mese inesistente"
        );
        assert_eq!(
            decode("rssmra85d09h501a", today()),
            None,
            "va normalizzato prima"
        );
        assert!(decode(&normalize(" rssmra85d09h501a "), today()).is_some());
    }
}
