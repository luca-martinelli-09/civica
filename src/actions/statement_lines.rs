//! Le voci del rendiconto per cassa degli ETS (modello D, DM 5 marzo 2020) e da quale voce passa
//! ogni movimento: quella del suo tag, altrimenti quella proposta dalla natura dell'entrata o dal
//! tipo di movimento. Le proposte sono un punto di partenza, decide l'ente [S].

use serde::Serialize;

/// Una voce del modello.
#[derive(Serialize, Debug, PartialEq, utoipa::ToSchema)]
pub struct ReportLine {
    /// `in` o `out`, la sezione e il numero: `in.A4`.
    pub code: &'static str,
    /// `A`–`E`, `I` investimenti e finanziamenti, `T` imposte.
    pub section: &'static str,
    /// `in` entrate, `out` uscite.
    pub side: &'static str,
    /// Il nome della voce nel modello, col suo numero.
    pub label: &'static str,
}

const fn line(
    code: &'static str,
    section: &'static str,
    side: &'static str,
    label: &'static str,
) -> ReportLine {
    ReportLine {
        code,
        section,
        side,
        label,
    }
}

pub const LINES: &[ReportLine] = &[
    line(
        "out.A1",
        "A",
        "out",
        "1) Materie prime, sussidiarie, di consumo e di merci",
    ),
    line("out.A2", "A", "out", "2) Servizi"),
    line("out.A3", "A", "out", "3) Godimento beni di terzi"),
    line("out.A4", "A", "out", "4) Personale"),
    line("out.A5", "A", "out", "5) Uscite diverse di gestione"),
    line(
        "in.A1",
        "A",
        "in",
        "1) Entrate da quote associative e apporti dei fondatori",
    ),
    line(
        "in.A2",
        "A",
        "in",
        "2) Entrate dagli associati per attività mutuali",
    ),
    line(
        "in.A3",
        "A",
        "in",
        "3) Entrate per prestazioni e cessioni ad associati e fondatori",
    ),
    line("in.A4", "A", "in", "4) Erogazioni liberali"),
    line("in.A5", "A", "in", "5) Entrate del 5 per mille"),
    line("in.A6", "A", "in", "6) Contributi da soggetti privati"),
    line(
        "in.A7",
        "A",
        "in",
        "7) Entrate per prestazioni e cessioni a terzi",
    ),
    line("in.A8", "A", "in", "8) Contributi da enti pubblici"),
    line(
        "in.A9",
        "A",
        "in",
        "9) Entrate da contratti con enti pubblici",
    ),
    line("in.A10", "A", "in", "10) Altre entrate"),
    line(
        "out.B1",
        "B",
        "out",
        "1) Materie prime, sussidiarie, di consumo e di merci",
    ),
    line("out.B2", "B", "out", "2) Servizi"),
    line("out.B3", "B", "out", "3) Godimento beni di terzi"),
    line("out.B4", "B", "out", "4) Personale"),
    line("out.B5", "B", "out", "5) Uscite diverse di gestione"),
    line(
        "in.B1",
        "B",
        "in",
        "1) Entrate per prestazioni e cessioni ad associati e fondatori",
    ),
    line("in.B2", "B", "in", "2) Contributi da soggetti privati"),
    line(
        "in.B3",
        "B",
        "in",
        "3) Entrate per prestazioni e cessioni a terzi",
    ),
    line("in.B4", "B", "in", "4) Contributi da enti pubblici"),
    line(
        "in.B5",
        "B",
        "in",
        "5) Entrate da contratti con enti pubblici",
    ),
    line("in.B6", "B", "in", "6) Altre entrate"),
    line(
        "out.C1",
        "C",
        "out",
        "1) Uscite per raccolte fondi abituali",
    ),
    line(
        "out.C2",
        "C",
        "out",
        "2) Uscite per raccolte fondi occasionali",
    ),
    line("out.C3", "C", "out", "3) Altre uscite"),
    line("in.C1", "C", "in", "1) Entrate da raccolte fondi abituali"),
    line(
        "in.C2",
        "C",
        "in",
        "2) Entrate da raccolte fondi occasionali",
    ),
    line("in.C3", "C", "in", "3) Altre entrate"),
    line("out.D1", "D", "out", "1) Su rapporti bancari"),
    line("out.D2", "D", "out", "2) Su investimenti finanziari"),
    line("out.D3", "D", "out", "3) Su patrimonio edilizio"),
    line("out.D4", "D", "out", "4) Su altri beni patrimoniali"),
    line("out.D5", "D", "out", "5) Altre uscite"),
    line("in.D1", "D", "in", "1) Da rapporti bancari"),
    line("in.D2", "D", "in", "2) Da altri investimenti finanziari"),
    line("in.D3", "D", "in", "3) Da patrimonio edilizio"),
    line("in.D4", "D", "in", "4) Da altri beni patrimoniali"),
    line("in.D5", "D", "in", "5) Altre entrate"),
    line(
        "out.E1",
        "E",
        "out",
        "1) Materie prime, sussidiarie, di consumo e di merci",
    ),
    line("out.E2", "E", "out", "2) Servizi"),
    line("out.E3", "E", "out", "3) Godimento beni di terzi"),
    line("out.E4", "E", "out", "4) Personale"),
    line("out.E5", "E", "out", "5) Altre uscite"),
    line("in.E1", "E", "in", "1) Entrate da distacco del personale"),
    line("in.E2", "E", "in", "2) Altre entrate di supporto generale"),
    line("out.T1", "T", "out", "Imposte"),
    line(
        "out.I1",
        "I",
        "out",
        "1) Investimenti in immobilizzazioni inerenti alle attività di interesse generale",
    ),
    line(
        "out.I2",
        "I",
        "out",
        "2) Investimenti in immobilizzazioni inerenti alle attività diverse",
    ),
    line(
        "out.I3",
        "I",
        "out",
        "3) Investimenti in attività finanziarie e patrimoniali",
    ),
    line(
        "out.I4",
        "I",
        "out",
        "4) Rimborso di finanziamenti per quota capitale e di prestiti",
    ),
    line(
        "in.I1",
        "I",
        "in",
        "1) Disinvestimenti di immobilizzazioni inerenti alle attività di interesse generale",
    ),
    line(
        "in.I2",
        "I",
        "in",
        "2) Disinvestimenti di immobilizzazioni inerenti alle attività diverse",
    ),
    line(
        "in.I3",
        "I",
        "in",
        "3) Disinvestimenti di attività finanziarie e patrimoniali",
    ),
    line(
        "in.I4",
        "I",
        "in",
        "4) Ricevimento di finanziamenti e di prestiti",
    ),
    line(
        "out.T2",
        "T",
        "out",
        "Imposte su investimenti e disinvestimenti",
    ),
];

/// La voce scritta su un tag: il codice (`in.A4`), o il testo libero di prima («C1 Raccolte fondi
/// abituali»), che vale per le entrate e per le uscite secondo il movimento.
pub fn parse(text: &str, incoming: bool) -> Option<&'static ReportLine> {
    let word = text.split_whitespace().next()?;
    let code = if word.starts_with("in.") || word.starts_with("out.") {
        word.to_owned()
    } else {
        format!(
            "{}.{}",
            if incoming { "in" } else { "out" },
            word.to_uppercase()
        )
    };
    LINES.iter().find(|l| l.code == code)
}

/// La voce proposta per la natura di un'entrata; i depositi cauzionali non sono un'entrata.
fn of_nature(nature: &str) -> Option<&'static ReportLine> {
    let code = match nature {
        "membership_fee" => "in.A1",
        "specific_consideration" => "in.A3",
        "donation" => "in.A4",
        "five_per_thousand" => "in.A5",
        "public_contribution" => "in.A8",
        "reimbursement" => "in.A10",
        "other_activities" => "in.B3",
        "fundraising" => "in.C2",
        _ => return None,
    };
    parse(code, true)
}

/// Da dove viene la voce di un movimento.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, utoipa::ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum LineOrigin {
    /// Dai tag.
    Tag,
    /// Proposta dal gestionale: natura dell'entrata, raccolta fondi, tipo di movimento.
    Proposed,
    /// Nessuna voce.
    Missing,
    /// I tag dicono voci diverse.
    Conflict,
}

/// Un pezzo di movimento con la sua voce.
pub type Share = (Option<&'static ReportLine>, LineOrigin, i64);

/// Le voci di un movimento e quanto va in ognuna. Un incasso di più nature si divide secondo le rate
/// pagate; un rimborso toglie dalla voce dell'incasso.
pub fn shares(
    source: &str,
    amount: i64,
    tags: &[String],
    cost_center_kind: Option<&str>,
    natures: &[(String, i64)],
) -> Vec<Share> {
    let incoming = amount > 0 || source == "refund";
    let mut tagged: Vec<&'static ReportLine> =
        tags.iter().filter_map(|t| parse(t, incoming)).collect();
    tagged.sort_by_key(|l| l.code);
    tagged.dedup();
    match tagged[..] {
        [one] => return vec![(Some(one), LineOrigin::Tag, amount)],
        [_, _, ..] => return vec![(None, LineOrigin::Conflict, amount)],
        [] => {}
    }
    let proposed = |line: Option<&'static ReportLine>, cents: i64| {
        let origin = if line.is_some() {
            LineOrigin::Proposed
        } else {
            LineOrigin::Missing
        };
        (line, origin, cents)
    };
    if cost_center_kind == Some("fundraising") {
        return vec![proposed(parse("C2", incoming), amount)];
    }
    match source {
        "payment" => {
            let mut out: Vec<Share> = natures
                .iter()
                .map(|(nature, cents)| proposed(of_nature(nature), *cents))
                .collect();
            let rest = amount - natures.iter().map(|(_, c)| c).sum::<i64>();
            if rest != 0 {
                out.push(proposed(None, rest));
            }
            out
        }
        "refund" => {
            let first = natures.first().and_then(|(n, _)| of_nature(n));
            let same = natures.iter().all(|(n, _)| of_nature(n) == first);
            vec![proposed(first.filter(|_| same), amount)]
        }
        "payment_fee" => vec![proposed(parse("out.A2", false), amount)],
        "compensation" => vec![proposed(parse("out.A4", false), amount)],
        "expense_claim" => vec![proposed(parse("out.A5", false), amount)],
        _ => vec![proposed(None, amount)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(s: &[Share]) -> Vec<(Option<&str>, i64)> {
        s.iter().map(|(l, _, c)| (l.map(|l| l.code), *c)).collect()
    }

    #[test]
    fn voce_dal_tag_anche_nel_testo_di_prima() {
        let old = ["C1 Raccolte fondi abituali".to_owned()];
        assert_eq!(
            codes(&shares("expense", -50, &old, None, &[])),
            [(Some("out.C1"), -50)]
        );
        assert_eq!(
            codes(&shares("payment", 50, &old, None, &[])),
            [(Some("in.C1"), 50)]
        );
        // il rimborso toglie dalle entrate
        assert_eq!(
            codes(&shares("refund", -10, &old, None, &[])),
            [(Some("in.C1"), -10)]
        );
        let two = ["in.A4".to_owned(), "in.A6".to_owned()];
        assert_eq!(
            shares("payment", 50, &two, None, &[])[0].1,
            LineOrigin::Conflict
        );
        assert!(parse("voce mia", true).is_none());
    }

    #[test]
    fn incasso_diviso_per_natura() {
        let natures = [
            ("membership_fee".to_owned(), 3000),
            ("donation".to_owned(), 1000),
        ];
        assert_eq!(
            codes(&shares("payment", 4500, &[], None, &natures)),
            [(Some("in.A1"), 3000), (Some("in.A4"), 1000), (None, 500)]
        );
        // di quale quota è il rimborso non si sa
        assert_eq!(
            codes(&shares("refund", -500, &[], None, &natures)),
            [(None, -500)]
        );
        assert_eq!(
            codes(&shares("expense", -500, &[], Some("fundraising"), &[])),
            [(Some("out.C2"), -500)]
        );
    }
}
