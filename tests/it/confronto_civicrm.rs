//! Confronto con il CiviCRM della banda (piano F3): con le regole della banda (anno solare,
//! passaggio al 1° ottobre, tolleranza di 5 mesi) lo stato di ogni socio deve coincidere con
//! quello di CiviCRM. I dati veri non stanno nel repository: il test legge il file indicato da
//! `CONFRONTO_CIVICRM`, l'estrazione in sola lettura delle tessere (solo id e date, niente nomi):
//!
//! ```sh
//! source ~/.claude/skills/civicrm-aps/scripts/civi.sh banda
//! api Membership get '{"select":["id","contact_id","join_date","start_date","end_date","status_id:name","is_override"],"limit":0}' > tessere.json
//! api MembershipStatus get '{"select":["name","start_event","start_event_adjust_unit","start_event_adjust_interval","end_event","end_event_adjust_unit","end_event_adjust_interval","is_admin","weight","is_active"],"orderBy":{"weight":"ASC"}}' > stati.json
//! CONFRONTO_CIVICRM=tessere.json CONFRONTO_CIVICRM_STATI=stati.json cargo test confronto_civicrm -- --ignored --nocapture
//! ```
//!
//! Oltre allo stato di oggi, con le regole di stato di CiviCRM (`stati.json`) il test rifà il
//! calcolo di CiviCRM nei giorni di confine di ogni socio (fine dei 3 mesi da nuovo, fine del
//! periodo, fine della tolleranza) e lo confronta col nostro negli stessi giorni.
//!
//! In CiviCRM i cessati sono tessere "Expired" forzate a mano con la data di cessazione: qui
//! diventano rapporti chiusi, e il confronto controlla che non contino come soci. Le domande
//! ("Richiesta") restano domande e non si confrontano.

use std::collections::{BTreeMap, BTreeSet};

use crate::common::{login, send, setup};
use app::membership::recompute;
use app::tenancy::begin;
use chrono::{Datelike, Duration, NaiveDate};
use serde_json::{Value, json};
use uuid::Uuid;

/// Stato di CiviCRM → codice della regola della banda.
fn expected(civi: &str) -> Option<&'static str> {
    match civi {
        "New" => Some("new"),
        "Current" => Some("current"),
        "Grace" => Some("grace"),
        "Expired" => Some("expired"),
        _ => None,
    }
}

/// Mesi aggiunti come `mktime` di PHP, che CiviCRM usa: il giorno che non esiste trabocca nel
/// mese dopo (31 gennaio + 1 mese = 3 marzo).
fn php_add_months(d: NaiveDate, months: i32) -> NaiveDate {
    let total = d.year() * 12 + d.month0() as i32 + months;
    let first =
        NaiveDate::from_ymd_opt(total.div_euclid(12), total.rem_euclid(12) as u32 + 1, 1).unwrap();
    first + Duration::days(i64::from(d.day()) - 1)
}

/// Lo stato che CiviCRM calcolerebbe in quel giorno: il primo stato non amministrativo, per peso,
/// i cui eventi di inizio e fine (estremi compresi) contengono il giorno.
fn civi_status(
    statuses: &[Value],
    join: NaiveDate,
    start: NaiveDate,
    end: NaiveDate,
    day: NaiveDate,
) -> Option<String> {
    let event = |name: &Value, unit: &Value, interval: &Value| -> Option<NaiveDate> {
        let base = match name.as_str()? {
            "join_date" => join,
            "start_date" => start,
            "end_date" => end,
            _ => return None,
        };
        let n = interval.as_i64().unwrap_or(0) as i32;
        Some(match unit.as_str() {
            Some("month") => php_add_months(base, n),
            Some("year") => php_add_months(base, 12 * n),
            Some("day") => base + Duration::days(i64::from(n)),
            _ => base,
        })
    };
    statuses
        .iter()
        .filter(|s| s["is_active"] == true && s["is_admin"] != true)
        .find(|s| {
            let from = event(
                &s["start_event"],
                &s["start_event_adjust_unit"],
                &s["start_event_adjust_interval"],
            );
            let to = event(
                &s["end_event"],
                &s["end_event_adjust_unit"],
                &s["end_event_adjust_interval"],
            );
            from.is_some_and(|f| day >= f) && to.is_none_or(|t| day <= t)
        })
        .and_then(|s| s["name"].as_str().map(str::to_owned))
}

#[laravel::test]
#[ignore = "richiede l'estrazione da CiviCRM in CONFRONTO_CIVICRM"]
async fn confronto_civicrm(app: laravel::Application) {
    let Ok(path) = std::env::var("CONFRONTO_CIVICRM") else {
        eprintln!("CONFRONTO_CIVICRM non impostata: nessun confronto");
        return;
    };
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let rows = file
        .get("values")
        .unwrap_or(&file)
        .as_array()
        .unwrap()
        .clone();
    let date = |m: &Value, f: &str| m[f].as_str().and_then(|s| s.parse::<NaiveDate>().ok());

    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let call = |method: &'static str, path: String, body: Option<Value>| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            let r = send(&ctx.app, method, &ctx.a, &path, Some(&c), body).await;
            assert!(r.status.is_success(), "{path}: {} {}", r.status, r.body);
            r.body
        }
    };
    let entity = call(
        "POST",
        "/api/legal-entities".into(),
        Some(json!({"code": "banda", "name": "Banda APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let socio = call("POST", "/api/membership-types".into(), Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution"})))
        .await["id"].as_str().unwrap().to_owned();
    call(
        "PUT",
        format!("/api/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"rules": crate::soci::rules(3), "preview": false})),
    )
    .await;

    let tenant: Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    // tessera CiviCRM → (rapporto qui, stato CiviCRM, cessato)
    let mut compared: Vec<(Uuid, String, bool, i64)> = vec![];
    let mut alive: Vec<(Uuid, i64, NaiveDate, NaiveDate, NaiveDate)> = vec![];
    let mut applications = 0;
    for m in &rows {
        let status = m["status_id:name"].as_str().unwrap_or_default().to_owned();
        let (Some(join), Some(start), Some(end)) = (
            date(m, "join_date"),
            date(m, "start_date"),
            date(m, "end_date"),
        ) else {
            panic!("tessera {} senza date", m["id"]);
        };
        if status == "Richiesta" {
            applications += 1;
            continue;
        }
        let civi_id = m["id"].as_i64().unwrap();
        let person = call(
            "POST",
            "/api/persons".into(),
            Some(json!({"first_name": "Socio",
            "last_name": format!("CiviCRM {}", m["contact_id"])})),
        )
        .await["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let membership: Uuid = call(
            "POST",
            "/api/memberships".into(),
            Some(json!({"legal_entity_id": entity,
            "person_id": person, "membership_type_id": socio, "category": "ordinario",
            "admitted_on": join, "admission_ref": "Import CiviCRM"})),
        )
        .await["id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        // cessato in CiviCRM: tessera forzata a "Expired" con la data di cessazione
        let ended = status == "Expired" && m["is_override"] == true;
        let mut tx = begin(&ctx.pool, tenant).await.unwrap();
        sqlx::query(
            "insert into membership_period (membership_id, membership_type_id, starts_on, ends_on, source)
             values ($1, $2::uuid, $3, $4, 'import')",
        )
        .bind(membership)
        .bind(&socio)
        .bind(start)
        .bind(if ended { end.max(start) } else { end })
        .execute(&mut *tx)
        .await
        .unwrap();
        if ended {
            sqlx::query("update membership set ended_on = greatest($2, admitted_on), end_reason = 'withdrawal' where id = $1")
                .bind(membership)
                .bind(end)
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        tx.commit().await.unwrap();
        if !ended {
            alive.push((membership, civi_id, join, start, end));
        }
        compared.push((membership, status, ended, civi_id));
    }

    let today = app::tenancy::today_offline();
    let ids: Vec<Uuid> = compared.iter().map(|c| c.0).collect();
    let now = statuses_at(tenant, today, &ids).await;
    let mut summary: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut differences = vec![];
    for (membership, civi, ended, civi_id) in &compared {
        let (code, counts) = now[membership].clone();
        let ours = if *ended {
            "cessato".to_owned()
        } else {
            code.clone().unwrap_or_else(|| "—".into())
        };
        let same = if *ended {
            !counts.unwrap_or(false)
        } else {
            expected(civi) == code.as_deref()
        };
        if !same {
            differences.push(format!("tessera CiviCRM {civi_id}: {civi} / {ours}"));
        }
        *summary.entry((civi.clone(), ours)).or_default() += 1;
    }

    eprintln!(
        "Confronto con CiviCRM al {today}: {} tessere, {applications} domande non confrontate",
        rows.len()
    );
    for ((civi, ours), n) in &summary {
        eprintln!("  {civi:>10} → {ours:<10} {n}");
    }

    // le regole di CiviCRM applicate nei giorni di confine, contro il nostro calcolo
    if let Ok(path) = std::env::var("CONFRONTO_CIVICRM_STATI") {
        let file: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let statuses = file
            .get("values")
            .unwrap_or(&file)
            .as_array()
            .unwrap()
            .clone();
        let mut days: BTreeMap<NaiveDate, Vec<usize>> = BTreeMap::new();
        for (i, (_, _, join, start, end)) in alive.iter().enumerate() {
            let three = php_add_months(*join, 3);
            let five = php_add_months(*end, 5);
            let edges: BTreeSet<NaiveDate> = [
                *join,
                three,
                three + Duration::days(1),
                *start,
                *end,
                *end + Duration::days(1),
                five,
                five + Duration::days(1),
            ]
            .into();
            for d in edges {
                days.entry(d).or_default().push(i);
            }
        }
        let mut checks = 0;
        let mut by_status: BTreeMap<String, usize> = BTreeMap::new();
        for (day, members) in &days {
            let ids: Vec<Uuid> = members.iter().map(|&i| alive[i].0).collect();
            let at = statuses_at(tenant, *day, &ids).await;
            for &i in members {
                let (membership, civi_id, join, start, end) = alive[i];
                let code = at[&membership].0.clone();
                let civi = civi_status(&statuses, join, start, end, *day);
                let want = civi.as_deref().and_then(expected);
                if want != code.as_deref() {
                    differences.push(format!(
                        "tessera CiviCRM {civi_id} al {day}: {civi:?} / {code:?}"
                    ));
                }
                *by_status
                    .entry(civi.unwrap_or_else(|| "—".into()))
                    .or_default() += 1;
                checks += 1;
            }
        }
        eprintln!(
            "Regole di CiviCRM nei giorni di confine: {checks} confronti in {} giorni",
            days.len()
        );
        for (status, n) in &by_status {
            eprintln!("  {status:>10} {n}");
        }
    }
    assert!(
        differences.is_empty(),
        "stati diversi:\n{}",
        differences.join("\n")
    );
}

#[test]
fn mesi_come_php() {
    let d = |s: &str| s.parse::<NaiveDate>().unwrap();
    assert_eq!(php_add_months(d("2026-01-31"), 1), d("2026-03-03"));
    assert_eq!(php_add_months(d("2026-12-31"), 5), d("2027-05-31"));
    assert_eq!(php_add_months(d("2026-11-30"), 3), d("2027-03-02"));
}

/// Gli stati calcolati al giorno dato (codice, conta come socio), in una transazione che poi si
/// annulla: il ricalcolo della notte, senza lasciare traccia.
async fn statuses_at(
    tenant: Uuid,
    day: NaiveDate,
    ids: &[Uuid],
) -> std::collections::HashMap<Uuid, (Option<String>, Option<bool>)> {
    use app::sql::Fetch as _;
    let mut out = None;
    let _ = app::tenancy::run(tenant, async || {
        recompute(None, day, "confronto con CiviCRM").await?;
        let rows: Vec<(Uuid, Option<String>, Option<bool>)> = app::sql::query(
            "select m.id, m.status_code, r.counts_as_member
             from membership m left join membership_status_rule r
               on r.tenant_id = m.tenant_id and r.legal_entity_id = m.legal_entity_id and r.code = m.status_code
             where m.id = any($1)",
        )
        .bind(ids)
        .all()
        .await?;
        out = Some(rows.into_iter().map(|(id, code, counts)| (id, (code, counts))).collect());
        Err::<(), app::error::AppError>(app::error::AppError::Internal("annullata".into()))
    })
    .await;
    out.expect("stati calcolati")
}
