//! Le query di `http::handlers::portal_memberships`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use super::memberships::{PaidPeriod, paid_periods};
use crate::sql::Fetch as _;

/// Un rapporto da socio visto dal portale. Motivi e delibere restano alla segreteria.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalMembership {
    pub id: Uuid,
    pub entity_name: String,
    pub member_number: i32,
    pub type_name: Option<String>,
    /// Lo stato di oggi.
    pub status_label: Option<String>,
    /// Lo stato di oggi rende valida la tessera.
    pub valid: bool,
    pub admitted_on: Option<NaiveDate>,
    pub admitted_year: Option<i16>,
    pub ended_on: Option<NaiveDate>,
    /// Fine dell'ultimo periodo coperto dalla quota.
    pub covered_until: Option<NaiveDate>,
    /// Le quote, dalla più recente.
    pub fees: Vec<PortalFee>,
    /// Gli stati nel tempo, dal più recente.
    pub statuses: Vec<PortalStatus>,
}

/// La quota di un periodo.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalFee {
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    /// `paid`, `due` (un addebito ancora da pagare), `included` (compresa in un corso), `exempt`,
    /// `recorded` (periodo coperto senza un importo: importato o registrato a mano).
    pub status: String,
    pub amount_cents: Option<i64>,
    pub paid_cents: i64,
    pub paid_on: Option<NaiveDate>,
    /// Il corso che comprende la quota.
    pub offer_name: Option<String>,
}

impl From<PaidPeriod> for PortalFee {
    fn from(p: PaidPeriod) -> Self {
        let status = match p.fee_status.as_str() {
            "paid" if p.charge_id.is_none() => "included",
            "due" if p.charge_id.is_none() => "recorded",
            other => other,
        };
        Self {
            status: status.into(),
            starts_on: p.starts_on,
            ends_on: p.ends_on,
            amount_cents: p.amount_cents,
            paid_cents: p.paid_cents,
            paid_on: p.paid_on,
            offer_name: p.enrollment_offer_name,
        }
    }
}

/// Uno stato del socio, dal giorno in cui è cominciato all'ultimo.
#[derive(Serialize, Debug, PartialEq, utoipa::ToSchema)]
pub struct PortalStatus {
    pub label: String,
    /// Con questo stato la tessera è valida.
    pub valid: bool,
    /// Assente se lo storico comincia dopo.
    pub from: Option<NaiveDate>,
    /// Assente = ancora in corso.
    pub to: Option<NaiveDate>,
}

/// Un cambio: giorno, stato di prima e di dopo, ognuno con «tessera valida».
#[derive(sqlx::FromRow)]
struct Change {
    day: NaiveDate,
    from_label: Option<String>,
    from_valid: bool,
    to_label: Option<String>,
    to_valid: bool,
}

/// Dai cambi, in ordine di tempo, agli stati coi loro giorni, dal più recente. Uno stato superato
/// lo stesso giorno (una correzione, un ricalcolo) non si mostra.
fn statuses(changes: Vec<Change>, ended_on: Option<NaiveDate>) -> Vec<PortalStatus> {
    let mut out: Vec<PortalStatus> = vec![];
    for (i, c) in changes.into_iter().enumerate() {
        if let (0, Some(label)) = (i, c.from_label) {
            out.push(PortalStatus {
                label,
                valid: c.from_valid,
                from: None,
                to: None,
            });
        }
        out.pop_if(|last| last.to.is_none() && last.from == Some(c.day));
        // lo stato di prima finisce il giorno prima, o ricomincia se oggi si torna a quello
        if let Some(last) = out.last_mut() {
            let yesterday = c.day.pred_opt();
            let touches = last.to.is_none() || last.to == yesterday;
            if touches && c.to_label.as_ref() == Some(&last.label) {
                last.to = None;
                continue;
            }
            last.to = last.to.or(yesterday);
        }
        if let Some(label) = c.to_label {
            out.push(PortalStatus {
                label,
                valid: c.to_valid,
                from: Some(c.day),
                to: None,
            });
        }
    }
    if let (Some(last), Some(end)) = (out.last_mut(), ended_on)
        && last.to.is_none()
        && last.from.is_none_or(|from| from < end)
    {
        last.to = Some(end);
    }
    out.reverse();
    out
}

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    entity_name: String,
    member_number: i32,
    type_name: Option<String>,
    status_label: Option<String>,
    valid: bool,
    admitted_on: Option<NaiveDate>,
    admitted_year: Option<i16>,
    ended_on: Option<NaiveDate>,
    covered_until: Option<NaiveDate>,
}

/// La regola di uno stato, prima quella del tipo di tessera.
fn rule(alias: &str, code: &str) -> String {
    format!(
        "left join lateral (select coalesce(r.label_i18n ->> $1, r.label_i18n ->> 'it') as label, r.card_valid
                            from membership_status_rule r
                            where r.tenant_id = m.tenant_id and r.legal_entity_id = m.legal_entity_id and r.code = {code}
                              and (r.membership_type_id is null or r.membership_type_id = m.membership_type_id)
                            order by r.membership_type_id is null limit 1) {alias} on true"
    )
}

/// I rapporti da socio della persona, prima quelli in corso, con quote e stati.
pub async fn list(locale: &str, person: Uuid) -> laravel::Result<Vec<PortalMembership>> {
    // SQL: stato dalla regola con una `lateral`, copertura da una sottoquery
    let rows: Vec<Row> = crate::sql::query_built(&format!(
        "select m.id, e.name as entity_name, m.member_number,
                coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name, r.label as status_label,
                (m.ended_on is null and coalesce(r.card_valid, false)) as valid,
                m.admitted_on, m.admitted_year, m.ended_on,
                (select max(ends_on) from membership_period x where x.tenant_id = m.tenant_id and x.membership_id = m.id) as covered_until
         from membership m
         join legal_entity e on e.tenant_id = m.tenant_id and e.id = m.legal_entity_id
         left join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
         {}
         where m.person_id = $2
         order by m.ended_on desc nulls first, e.name, m.member_number",
        rule("r", "m.status_code")
    ))
    .bind(locale)
    .bind(person)
    .all()
    .await?;
    let mut out = vec![];
    for m in rows {
        // SQL: il giorno italiano del cambio e le due regole con una `lateral`
        let changes: Vec<Change> = crate::sql::query_built(&format!(
            "select ((c.changed_at at time zone 'UTC') at time zone 'Europe/Rome')::date as day,
                    coalesce(f.label, c.from_code) as from_label, coalesce(f.card_valid, false) as from_valid,
                    coalesce(t.label, c.to_code) as to_label, coalesce(t.card_valid, false) as to_valid
             from membership_status_change c
             join membership m on m.tenant_id = c.tenant_id and m.id = c.membership_id
             {} {}
             where c.membership_id = $2 order by c.changed_at, c.id",
            rule("f", "c.from_code"),
            rule("t", "c.to_code")
        ))
        .bind(locale)
        .bind(m.id)
        .all()
        .await?;
        let fees = paid_periods(m.id, locale).await?;
        out.push(PortalMembership {
            statuses: statuses(changes, m.ended_on),
            fees: fees.into_iter().map(PortalFee::from).collect(),
            id: m.id,
            entity_name: m.entity_name,
            member_number: m.member_number,
            type_name: m.type_name,
            status_label: m.status_label,
            valid: m.valid,
            admitted_on: m.admitted_on,
            admitted_year: m.admitted_year,
            ended_on: m.ended_on,
            covered_until: m.covered_until,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn change(day: &str, from: Option<&str>, to: Option<&str>) -> Change {
        Change {
            day: d(day),
            from_label: from.map(Into::into),
            from_valid: false,
            to_label: to.map(Into::into),
            to_valid: false,
        }
    }

    /// (stato, dal, al)
    fn shown(changes: Vec<Change>, ended: Option<&str>) -> Vec<(String, String, String)> {
        let day = |x: Option<NaiveDate>| x.map_or("-".into(), |x| x.to_string());
        statuses(changes, ended.map(d))
            .into_iter()
            .map(|s| (s.label, day(s.from), day(s.to)))
            .collect()
    }

    fn row(label: &str, from: &str, to: &str) -> (String, String, String) {
        (label.into(), from.into(), to.into())
    }

    #[test]
    fn gli_stati_coi_loro_giorni() {
        let seen = shown(
            vec![
                change("2025-01-10", None, Some("Nuovo")),
                // superato lo stesso giorno
                change("2025-02-01", Some("Nuovo"), Some("Scaduto")),
                change("2025-02-01", Some("Scaduto"), Some("In regola")),
                change("2026-04-01", Some("In regola"), Some("Moroso")),
            ],
            None,
        );
        assert_eq!(
            seen,
            [
                row("Moroso", "2026-04-01", "-"),
                row("In regola", "2025-02-01", "2026-03-31"),
                row("Nuovo", "2025-01-10", "2025-01-31"),
            ]
        );
    }

    #[test]
    fn storico_cominciato_dopo_andata_e_ritorno_e_fine() {
        let seen = shown(
            vec![
                change("2026-01-01", Some("In regola"), Some("Moroso")),
                // andata e ritorno nello stesso giorno: resta moroso, senza interruzioni
                change("2026-02-01", Some("Moroso"), Some("In regola")),
                change("2026-02-01", Some("In regola"), Some("Moroso")),
            ],
            Some("2026-06-30"),
        );
        assert_eq!(
            seen,
            [
                row("Moroso", "2026-01-01", "2026-06-30"),
                row("In regola", "-", "2025-12-31"),
            ]
        );
    }

    #[test]
    fn senza_stato_non_e_una_riga() {
        let seen = shown(
            vec![
                change("2026-01-01", None, Some("Nuovo")),
                change("2026-03-01", Some("Nuovo"), None),
                change("2026-05-01", None, Some("In regola")),
            ],
            None,
        );
        assert_eq!(
            seen,
            [
                row("In regola", "2026-05-01", "-"),
                row("Nuovo", "2026-01-01", "2026-02-28"),
            ]
        );
    }
}
