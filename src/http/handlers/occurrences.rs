//! Le occorrenze del registro: elencare, vedere, togliere quelle fuori calendario e registrarle
//! (stato, presenze, contenuti). La logica del registro è in `actions::register`.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::db::{self, col, values};
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::offer_types::{AttendanceState, OccurrenceState};
use crate::actions::register::{
    ENROLLED, OccurrenceRow, ROWS, RosterEntry, may_add, roster, staff_busy, states_of, with_labels,
};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Enrollment, Occurrence, OccurrencePolicy, RecoveryCredit};
use crate::pagination::{FilterChoice, PageQuery};
use crate::permissions::{PERSON_READ, has};
use crate::support::time::to_utc;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    #[param(value_type = DateTime<Utc>)]
    pub from: laravel::time::Timestamp,
    #[param(value_type = DateTime<Utc>)]
    pub to: laravel::time::Timestamp,
    #[param(nullable)]
    pub offer_id: Option<Uuid>,
    /// Solo le mie, come insegnante.
    #[default]
    pub mine: bool,
}

/// Occorrenze di un periodo: chi ha `person.read` le vede tutte, gli altri solo le proprie
/// come insegnante.
#[utoipa::path(get, path = "/occurrences", tag = "register", params(ListQuery),
    security(("session" = [])), responses((status = 200, body = Vec<OccurrenceRow>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ListQuery>,
) -> laravel::Result<Json<Vec<OccurrenceRow>>> {
    let all = has(current.id, PERSON_READ).await?;
    // SQL: le righe del registro (`ROWS`), come sopra
    let rows = crate::sql::query_built(&format!(
        "{ROWS} where o.starts_at < $3 and o.ends_at > $2 and ($4::uuid is null or o.offer_id = $4)
                  and (($5 and o.staff_person_id = $6) or (not $5 and ($7 or o.staff_person_id = $6)))
         order by o.starts_at, offer_name"
    ))
    .bind(&current.tenant.default_locale)
    .bind(to_utc(q.from))
    .bind(to_utc(q.to))
    .bind(q.offer_id)
    .bind(q.mine)
    .bind(current.person_id)
    .bind(all).all()
    .await?;
    Ok(Json(with_labels(rows)))
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PagedQuery {
    #[param(value_type = DateTime<Utc>)]
    pub from: laravel::time::Timestamp,
    #[param(value_type = DateTime<Utc>)]
    pub to: laravel::time::Timestamp,
    /// Solo le mie, come insegnante.
    #[default]
    pub mine: bool,
    #[param(nullable)]
    pub offer_id: Option<Uuid>,
    /// Solo di chi insegna.
    #[param(nullable)]
    pub staff_person_id: Option<Uuid>,
    /// Solo le registrate (o solo quelle da registrare).
    #[param(nullable)]
    pub recorded: Option<bool>,
}

/// Una pagina delle occorrenze del periodo, con le scelte dei filtri.
#[derive(Serialize, utoipa::ToSchema)]
pub struct OccurrencePage {
    pub items: Vec<OccurrenceRow>,
    /// Occorrenze in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Le offerte delle occorrenze del periodo, per nome.
    pub offers: Vec<FilterChoice>,
    /// Chi insegna nelle occorrenze del periodo, per nome.
    pub teachers: Vec<FilterChoice>,
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: OccurrenceRow,
    total: i64,
}

/// Le occorrenze di un periodo a pagine, per ora e offerta, coi filtri del registro: chi ha
/// `person.read` le vede tutte, gli altri solo le proprie come insegnante.
#[utoipa::path(get, path = "/occurrences/paged", tag = "register", params(PagedQuery, PageQuery),
    security(("session" = [])), responses((status = 200, body = OccurrencePage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn paged(
    current: CurrentAccount,
    Query(q): Query<PagedQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<OccurrencePage>> {
    let all = has(current.id, PERSON_READ).await?;
    let locale = &current.tenant.default_locale;
    // le occorrenze del periodo che si vedono, prima degli altri filtri (`$2`–`$6`)
    let visible = format!(
        "{ROWS} where o.starts_at < $3 and o.ends_at > $2
                  and (($4 and o.staff_person_id = $5) or (not $4 and ($6 or o.staff_person_id = $5)))"
    );
    let (from, to) = (to_utc(q.from), to_utc(q.to));
    // SQL: le righe del registro (`ROWS`) filtrate, con il conteggio a finestra
    let (rows, total) = page
        .fetch(
            |limit, offset| {
                crate::sql::query_built(&format!(
                    "select x.*, count(*) over () as total from ({visible}) x
         where ($7::uuid is null or x.offer_id = $7)
           and ($8::uuid is null or x.staff_person_id = $8)
           and ($9::bool is null or $9 = (x.state is not null))
         order by x.starts_at, x.offer_name, x.id
         limit $10 offset $11"
                ))
                .bind(locale)
                .bind(from)
                .bind(to)
                .bind(q.mine)
                .bind(current.person_id)
                .bind(all)
                .bind(q.offer_id)
                .bind(q.staff_person_id)
                .bind(q.recorded)
                .bind(limit)
                .bind(offset)
            },
            |r: &Counted| r.total,
        )
        .await?;
    // SQL: offerte e insegnanti distinti delle occorrenze visibili del periodo
    let choices = |id: &str, name: &str| {
        format!(
            "select distinct x.{id} as id, x.{name} as name from ({visible}) x
             where x.{id} is not null and x.{name} is not null order by name, id"
        )
    };
    let mut lists = Vec::with_capacity(2);
    for (id, name) in [
        ("offer_id", "offer_name"),
        ("staff_person_id", "staff_name"),
    ] {
        let list: Vec<FilterChoice> = crate::sql::query_built(&choices(id, name))
            .bind(locale)
            .bind(from)
            .bind(to)
            .bind(q.mine)
            .bind(current.person_id)
            .bind(all)
            .all()
            .await?;
        lists.push(list);
    }
    let teachers = lists.pop().unwrap_or_default();
    let offers = lists.pop().unwrap_or_default();
    Ok(Json(OccurrencePage {
        items: with_labels(rows.into_iter().map(|r| r.row).collect()),
        total,
        page: page.page(),
        per_page: page.per_page(),
        offers,
        teachers,
    }))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OccurrenceDetail {
    pub occurrence: OccurrenceRow,
    pub content: Value,
    /// Solo per l'insegnante e chi ha `occurrence.record`.
    pub private_note: Option<String>,
    pub states: Vec<OccurrenceState>,
    pub attendance_states: Vec<AttendanceState>,
    /// Chi partecipa quel giorno: iscritti vivi e non sospesi, più chi ha già una presenza.
    pub roster: Vec<RosterEntry>,
    pub can_record: bool,
    /// Può concedere un recupero fuori regola (`recovery.grant`).
    pub can_grant: bool,
    /// Diritti al recupero che questa lezione ha dato e nessuno ha ancora usato.
    pub open_credits: i64,
    /// Le lezioni che la recuperano.
    pub recovered_by: Vec<Uuid>,
    /// La lezione che recupera, se è un recupero.
    pub recovers: Option<Uuid>,
}

/// Un'occorrenza con chi partecipa e le presenze. L'insegnante vede le sue; chi ha `person.read`
/// tutte.
#[utoipa::path(get, path = "/occurrences/{occurrence}", tag = "register", params(("occurrence" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = OccurrenceDetail), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    o: Occurrence,
) -> laravel::Result<Json<OccurrenceDetail>> {
    let id = o.id;
    current.authorize(OccurrencePolicy::view, &o).await?;
    let can_record = OccurrencePolicy::records(&current, &o).await?;
    // SQL: le righe del registro (`ROWS`)
    let occurrence: OccurrenceRow = crate::sql::query_built(&format!("{ROWS} where o.id = $2"))
        .bind(&current.tenant.default_locale)
        .bind(id)
        .one()
        .await?;
    let open_credits = RecoveryCredit::query()
        .filter(RecoveryCredit::source_occurrence_id.eq(id) & RecoveryCredit::status.eq("open"))
        .count()
        .await? as i64;
    let recovered_by = Occurrence::query()
        .filter(Occurrence::recovers_occurrence_id.eq(id))
        .order_by(Occurrence::starts_at)
        .pluck(Occurrence::id)
        .await?;
    let (states, attendance_states) = states_of(occurrence.offer_id).await?;
    let roster = roster(id).await?;
    let can_grant = can_record && has(current.id, crate::permissions::RECOVERY_GRANT).await?;
    Ok(Json(OccurrenceDetail {
        occurrence: with_labels(vec![occurrence]).remove(0),
        content: o.content,
        private_note: o.private_note.filter(|_| can_record),
        states,
        attendance_states,
        roster,
        can_record,
        can_grant,
        open_credits,
        recovered_by,
        recovers: o.recovers_occurrence_id,
    }))
}

#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct AttendanceInput {
    pub person_id: Uuid,
    pub status: String,
    pub note: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RecordInput {
    /// Codice di uno stato del registro dell'offerta.
    pub state: String,
    #[serde(default)]
    pub attendances: Vec<AttendanceInput>,
    /// Argomento, compiti, nota per la famiglia.
    #[serde(default)]
    pub content: Option<Value>,
    pub private_note: Option<String>,
}

/// Toglie una lezione fuori calendario ancora da registrare (inserita per sbaglio). Le lezioni
/// del calendario non si tolgono: si registrano come non svolte. Stessi permessi della creazione.
#[utoipa::path(delete, path = "/occurrences/{occurrence}", tag = "register", params(("occurrence" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`occurrence.invalid`"),
              (status = 403, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn destroy(current: CurrentAccount, o: Occurrence) -> laravel::Result<NoContent> {
    let id = o.id;
    may_add(&current, o.offer_id, o.staff_person_id).await?;
    let recorded = o.recorded_at.is_some()
        || db::table("attendance")
            .filter(col("occurrence_id").eq(id))
            .exists()
            .await?;
    if o.origin != "extra" || recorded {
        return Err(AppError::OccurrenceInvalid(
            "si tolgono solo le lezioni fuori calendario non ancora registrate".into(),
        )
        .into());
    }
    crate::actions::spaces::release("occurrence", id).await?;
    o.delete().await?;
    Ok(NoContent)
}

/// Registra un'occorrenza: stato, presenze, contenuti. Uno stato che non conta come svolta libera
/// spazio e insegnante; tornare a uno che conta li riprende, se sono ancora liberi.
#[utoipa::path(put, path = "/occurrences/{occurrence}/record", tag = "register", params(("occurrence" = Uuid, Path)),
    request_body = RecordInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`space.busy`, `occurrence.staff_busy`")))]
pub async fn record(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(r): Valid<RecordInput>,
) -> laravel::Result<NoContent> {
    let mut o = Occurrence::query()
        .filter(Occurrence::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    current.authorize(OccurrencePolicy::record, &o).await?;
    let (offer, space, was_active) = (o.offer_id, o.space_id, o.active);
    let (start, end) = (to_utc(o.starts_at), to_utc(o.ends_at));
    let (states, attendance_states) = states_of(offer).await?;
    let chosen = states
        .iter()
        .find(|s| s.code == r.state)
        .ok_or_else(|| AppError::OccurrenceInvalid(format!("stato {}", r.state)))?;
    let roster: Vec<Uuid> = roster(id).await?.into_iter().map(|p| p.person_id).collect();
    for a in &r.attendances {
        if !attendance_states.iter().any(|s| s.code == a.status) {
            return Err(AppError::OccurrenceInvalid(format!("presenza {}", a.status)).into());
        }
        if !roster.contains(&a.person_id) {
            return Err(AppError::OccurrenceInvalid("persona fuori dall'elenco".into()).into());
        }
    }
    let content = r
        .content
        .unwrap_or_else(|| Value::Object(Default::default()));
    if !content.is_object() {
        return Err(AppError::OccurrenceInvalid("contenuti".into()).into());
    }
    let active = chosen.counts_as_held;
    let private_note = r
        .private_note
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    update!(o {
        state: &chosen.code,
        active,
        content,
        private_note,
        recorded_at: laravel::now(),
        recorded_by_account_id: current.id,
    })
    .await
    .map_err(staff_busy)?;
    if let Some(space) = space {
        match (was_active, active) {
            (true, false) => crate::actions::spaces::release("occurrence", id).await?,
            (false, true) => {
                crate::actions::spaces::occupy(space, start, end, "occurrence", id).await?
            }
            _ => {}
        }
    }
    db::table("attendance")
        .filter(col("occurrence_id").eq(id))
        .delete()
        .await?;
    for a in &r.attendances {
        db::table("attendance")
            .insert(values! {
                occurrence_id: id,
                person_id: a.person_id,
                status: &a.status,
                note: a.note.as_deref().map(str::trim).filter(|n| !n.is_empty()),
            })
            .await?;
    }
    // un recupero a ciascuno; cambiando idea i diritti non ancora usati decadono
    if chosen.generates_recovery {
        // SQL: CTE (`ENROLLED`) e upsert con una `where` (torna aperto solo un diritto annullato)
        crate::sql::query_built(&format!(
            "{ENROLLED}
             insert into recovery_credit (enrollment_id, source_occurrence_id, reason)
             select enrollment_id, $1, 'cancelled_by_staff' from enrolled
             on conflict (tenant_id, source_occurrence_id, enrollment_id)
                 do update set status = 'open' where recovery_credit.status = 'void'"
        ))
        .bind(id)
        .bind(Enrollment::ATTENDING.to_vec())
        .exec()
        .await?;
    } else {
        update!(RecoveryCredit::query().filter(
            RecoveryCredit::source_occurrence_id.eq(id)
                & RecoveryCredit::status.eq("open")
                & RecoveryCredit::reason.eq("cancelled_by_staff")
        ) {
            status: "void",
        })
        .await?;
    }
    Ok(NoContent)
}
