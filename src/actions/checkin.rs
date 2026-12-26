//! Il passaggio di una prenotazione da una lista d'ingresso: una prenotazione (confermata o in
//! attesa, di oggi) passa una volta sola per lista, con tutte le sue persone. Lo usano la
//! segreteria, i volontari e i webhook in entrata.

use crate::sql::Fetch as _;
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::time::Timestamp;
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::AppError;
use crate::models;
use crate::support::time::to_utc;

pub(crate) fn invalid(why: impl Into<String>) -> AppError {
    AppError::SpaceInvalid(why.into())
}

/// Nome e iniziale del cognome di chi ha prenotato: quanto basta all'ingresso.
pub(crate) const HOLDER: &str =
    "(select p.first_name || coalesce(' ' || left(p.last_name, 1) || '.', '')
                       from person p where p.id = b.person_id)";

/// Come `HOLDER`, per il biglietto di una sola persona (`x`): del nome scritto nel modulo restano la
/// prima parola e l'iniziale dell'ultima.
pub(crate) const PASS_HOLDER: &str =
    "(split_part(x.holder, ' ', 1) || case when x.holder ~ ' ' and x.holder !~ '^Persona [0-9]+$'
        then ' ' || left(split_part(x.holder, ' ', -1), 1) || '.'
        when x.holder ~ ' ' then ' ' || split_part(x.holder, ' ', -1) else '' end)";

/// Le tariffe scelte, come «2 × Intero, 1 × Ridotto» (vuoto senza tariffario).
pub(crate) const DETAIL: &str =
    "coalesce((select string_agg((l ->> 'quantity') || ' × ' || (l ->> 'label'), ', ')
                                from jsonb_array_elements(b.rate_applied -> 'lines') l), '')";

/// La prenotazione entra oggi: confermata o in attesa, e del giorno.
pub(crate) const VALID: &str = "b.status in ('pending', 'confirmed')
    and ((b.starts_at at time zone 'UTC') at time zone 'Europe/Rome')::date = (now() at time zone 'Europe/Rome')::date";

/// Il codice dal QR o scritto a mano: può essere anche il link della prenotazione, e conta
/// l'ultimo pezzo del percorso.
pub(crate) fn code_of(input: &str) -> String {
    input
        .trim()
        .split('?')
        .next()
        .unwrap_or_default()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_uppercase()
}

/// L'hash del codice d'accesso di un volontario: si salva solo questo.
pub(crate) fn access_hash(code: &str) -> Vec<u8> {
    Sha256::digest(code.trim().to_uppercase().as_bytes()).to_vec()
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ScanResult {
    /// `ok`, `already` (già passata), `unknown`, `not_this_list` (di un altro spazio),
    /// `not_today`, `cancelled` (annullata, rifiutata o non confermata).
    pub result: String,
    pub holder: Option<String>,
    /// Quante persone entrano.
    pub people: Option<i32>,
    /// Le tariffe scelte («2 × Intero»).
    pub detail: Option<String>,
    /// Quante persone della prenotazione sono passate da questa lista, con i codici per persona.
    pub entered: Option<i64>,
    /// Quando era già passato.
    pub previous_at: Option<DateTime<Utc>>,
}

/// Il codice letto: della prenotazione o di una sua persona.
pub(crate) struct Found {
    pub(crate) booking: Uuid,
    pub(crate) pass: Option<Uuid>,
    pub(crate) status: String,
    pub(crate) today: bool,
    pub(crate) holder: String,
    pub(crate) people: i32,
    pub(crate) detail: String,
    pub(crate) here: bool,
}

pub(crate) async fn find(
    list: Uuid,
    code: &str,
    at: Option<DateTime<Utc>>,
) -> Result<Option<Found>, AppError> {
    type Row = (Uuid, Option<Uuid>, String, bool, String, i32, String, bool);
    // SQL: CTE con `union all` sui due indici dei codici e il giorno nell'ora locale
    let row: Option<Row> = crate::sql::query_built(&format!(
        "with hit as (
             -- codice della prenotazione o di una persona: due ricerche sugli indici dei codici
             (select b.id as booking, null::uuid as pass from booking b where b.code = $2
              union all
              select x.booking_id, x.id from booking_pass x where x.code = $2)
             limit 1
         )
         select b.id, x.id, b.status,
                ((b.starts_at at time zone 'UTC') at time zone 'Europe/Rome')::date = (coalesce($3::timestamptz,now()) at time zone 'Europe/Rome')::date,
                coalesce({PASS_HOLDER}, {HOLDER}), case when x.id is null then b.party_size else 1 end, {DETAIL},
                b.space_id = l.space_id
         from hit h join booking b on b.id = h.booking
         left join booking_pass x on x.id = h.pass
         join checkin_list l on l.id = $1"
    ))
    .bind(list)
    .bind(code_of(code)).bind(at).optional()
    .await?;
    Ok(row.map(
        |(booking, pass, status, today, holder, people, detail, here)| Found {
            booking,
            pass,
            status,
            today,
            holder,
            people,
            detail,
            here,
        },
    ))
}

/// Il passaggio di una prenotazione valida da una lista: col codice di una persona passa lei, col
/// codice della prenotazione passano tutti quelli non ancora passati (o la prenotazione intera,
/// senza codici per persona). Restituisce quanti passaggi nuovi ha registrato.
pub(crate) async fn admit(
    list: Uuid,
    f: &Found,
    at: Option<DateTime<Utc>>,
    account: Option<Uuid>,
    access: Option<Uuid>,
    device: Option<&str>,
) -> Result<i64, AppError> {
    let passes: Vec<Uuid> = match f.pass {
        Some(pass) => vec![pass],
        None => {
            models::BookingPass::query()
                .filter(models::BookingPass::booking_id.eq(f.booking))
                .order_by(models::BookingPass::seq)
                .pluck(models::BookingPass::id)
                .await?
        }
    };
    let mut recorded = 0;
    if passes.is_empty() {
        // SQL: `on conflict … do nothing returning` sull'indice parziale: passa una volta sola
        let first: Option<Uuid> = crate::sql::query(
            "insert into checkin (checkin_list_id, booking_id, at, by_account_id, checkin_access_id, device_id, synced_at)
             values ($1, $2, coalesce($3, now()), $4, $5, $6, case when $6 is null then null else now() end)
             on conflict (tenant_id, checkin_list_id, booking_id) where conflict is null and booking_pass_id is null
             do nothing returning id",
        )
        .bind(list)
        .bind(f.booking)
        .bind(at)
        .bind(account)
        .bind(access)
        .bind(device).scalar_optional()
        .await?;
        recorded += i64::from(first.is_some());
    }
    for pass in passes {
        // SQL: come sopra, sull'indice parziale dei codici per persona
        let first: Option<Uuid> = crate::sql::query(
            "insert into checkin (checkin_list_id, booking_id, booking_pass_id, at, by_account_id, checkin_access_id,
                                  device_id, synced_at)
             values ($1, $2, $3, coalesce($4, now()), $5, $6, $7, case when $7 is null then null else now() end)
             on conflict (tenant_id, checkin_list_id, booking_pass_id) where conflict is null and booking_pass_id is not null
             do nothing returning id",
        )
        .bind(list)
        .bind(f.booking)
        .bind(pass)
        .bind(at)
        .bind(account)
        .bind(access)
        .bind(device).scalar_optional()
        .await?;
        recorded += i64::from(first.is_some());
    }
    if recorded > 0 {
        models::Booking::query()
            .filter(models::Booking::id.eq(f.booking))
            .update_values(values! { checked_in_at: db::raw!("coalesce(checked_in_at, now())") })
            .await?;
    }
    Ok(recorded)
}

/// Quante persone della prenotazione sono passate dalla lista.
async fn entered_count(list: Uuid, booking: Uuid) -> Result<i64, AppError> {
    // SQL: `case` su due conteggi in sottoquery, in una sola lettura
    Ok(crate::sql::query(
        "select case when exists (select 1 from booking_pass p where p.booking_id = $2)
                     then (select count(*) from checkin c where c.checkin_list_id = $1 and c.booking_id = $2
                           and c.booking_pass_id is not null and c.conflict is null)
                     else (select coalesce(max(b.party_size), 0) from booking b
                           where b.id = $2 and exists (select 1 from checkin c where c.checkin_list_id = $1
                                                       and c.booking_id = $2 and c.conflict is null)) end",
    )
    .bind(list)
    .bind(booking).scalar_one()
    .await?)
}

/// Il passaggio di una prenotazione da una lista: dello spazio della lista, valida oggi, una
/// volta sola per persona. Il primo passaggio segna la prenotazione come entrata.
pub(crate) async fn scan(
    list: Uuid,
    code: &str,
    account: Option<Uuid>,
    access: Option<Uuid>,
) -> Result<ScanResult, AppError> {
    let Some(f) = find(list, code, None).await? else {
        return Ok(ScanResult {
            result: "unknown".into(),
            holder: None,
            people: None,
            detail: None,
            entered: None,
            previous_at: None,
        });
    };
    let mut out = ScanResult {
        result: String::new(),
        holder: Some(f.holder.clone()),
        people: Some(f.people),
        detail: Some(f.detail.clone()),
        entered: None,
        previous_at: None,
    };
    out.result = if !f.here {
        "not_this_list".into()
    } else if !["pending", "confirmed"].contains(&f.status.as_str()) {
        "cancelled".into()
    } else if !f.today {
        "not_today".into()
    } else if admit(list, &f, None, account, access, None).await? > 0 {
        "ok".into()
    } else {
        let first: Option<Timestamp> = db::table("checkin")
            .filter(col("checkin_list_id").eq(list) & col("booking_id").eq(f.booking))
            .filter(col("conflict").is_null())
            .filter(f.pass.map(|p| col("booking_pass_id").eq(p)))
            .min("at")
            .await?;
        out.previous_at = first.map(to_utc);
        "already".into()
    };
    if f.here {
        out.entered = Some(entered_count(list, f.booking).await?);
    }
    Ok(out)
}
