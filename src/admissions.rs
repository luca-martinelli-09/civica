//! Domande di ammissione con la modalità del tipo di tessera (analisi M3): delibera del consiglio,
//! ammissione al pagamento con ratifica successiva, o delegata a chi ha `membership.admit`.
//! Qui anche gli strumenti per il consiglio: soci da ratificare, soci scaduti oltre la
//! tolleranza (la decadenza resta una delibera) e il libro soci da stampare.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::Response;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::members::{MEMBER_SELECT, Member, NewMembership, Saved, insert_membership};
use crate::membership::{self, Duration};
use crate::permissions::{MEMBERSHIP_ADMIT, PERSON_READ, PERSON_WRITE};
use crate::tabular::{Cell, FileFormat, Table};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Application {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub membership_type_id: Option<Uuid>,
    pub type_name: Option<String>,
    /// `board_resolution`, `on_payment_with_ratification`, `delegated`.
    pub admission_mode: Option<String>,
    pub category: Option<String>,
    pub submitted_at: DateTime<Utc>,
    /// `pending`, `approved`, `rejected`, `withdrawn`.
    pub status: String,
    pub decided_on: Option<NaiveDate>,
    pub decision_ref: Option<String>,
    pub rejection_reason: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ApplicationInput {
    pub person_id: Uuid,
    pub membership_type_id: Uuid,
    pub category: String,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ApplicationsQuery {
    /// Assente = solo quelle in attesa.
    pub status: Option<String>,
}

const APPLICATION_SELECT: &str = "select a.id, a.legal_entity_id, a.person_id, p.first_name, p.last_name,
        a.membership_type_id, coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name,
        t.admission_mode, a.category, a.submitted_at, a.status, a.decided_on, a.decision_ref, a.rejection_reason
     from membership_application a
     join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
     left join membership_type t on t.tenant_id = a.tenant_id and t.id = a.membership_type_id";

/// Domande di ammissione, dalla più vecchia. Permesso `person.read`.
#[utoipa::path(get, path = "/membership-applications", tag = "members", params(ApplicationsQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Application>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<ApplicationsQuery>,
) -> Result<Json<Vec<Application>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{APPLICATION_SELECT} where a.status = coalesce($2, 'pending') order by a.submitted_at"
    ))
    .bind(&current.tenant.default_locale)
    .bind(q.status)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Registra una domanda di ammissione (dallo sportello; dal portale arriva con F5).
/// Permesso `person.write`.
#[utoipa::path(post, path = "/membership-applications", tag = "members", request_body = ApplicationInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`membership.invalid`"),
              (status = 409, body = ErrorBody, description = "`membership.already_member`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(a): Json<ApplicationInput>,
) -> Result<(StatusCode, Json<Saved>), AppError> {
    if a.category.trim().is_empty() {
        return Err(AppError::MembershipInvalid);
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let entity: Uuid =
        sqlx::query_scalar("select legal_entity_id from membership_type where id = $1 and active")
            .bind(a.membership_type_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::MembershipInvalid)?;
    let member: bool = sqlx::query_scalar(
        "select exists (select 1 from membership where legal_entity_id = $1 and person_id = $2 and ended_on is null)",
    )
    .bind(entity)
    .bind(a.person_id)
    .fetch_one(&mut *tx)
    .await?;
    if member {
        return Err(AppError::AlreadyMember);
    }
    let id = sqlx::query_scalar(
        "insert into membership_application (legal_entity_id, person_id, membership_type_id, category,
                                             submitted_by_account_id)
         values ($1, $2, $3, $4, $5) returning id",
    )
    .bind(entity)
    .bind(a.person_id)
    .bind(a.membership_type_id)
    .bind(a.category.trim())
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Saved { id })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Decision {
    pub approve: bool,
    pub decided_on: NaiveDate,
    /// Delibera: obbligatoria per approvare con la modalità `board_resolution`.
    pub decision_ref: Option<String>,
    /// Obbligatorio per respingere.
    pub rejection_reason: Option<String>,
}

pub(crate) async fn pending(
    conn: &mut sqlx::PgConnection,
    id: Uuid,
) -> Result<(Uuid, Uuid, Uuid, String, String), AppError> {
    sqlx::query_as(
        "select a.legal_entity_id, a.person_id, a.membership_type_id, coalesce(a.category, ''), t.admission_mode
         from membership_application a join membership_type t on t.tenant_id = a.tenant_id and t.id = a.membership_type_id
         where a.id = $1 and a.status = 'pending' for update of a",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or(AppError::NotFound)
}

/// Decide una domanda: approvata, il socio entra nel libro con la data e la delibera; respinta,
/// resta con il motivo. Permesso `membership.admit`.
#[utoipa::path(post, path = "/membership-applications/{id}/decision", tag = "members",
    params(("id" = Uuid, Path)), request_body = Decision, security(("session" = [])),
    responses((status = 200, body = Saved, description = "Socio creato (o domanda respinta: id della domanda)"),
              (status = 400, body = ErrorBody, description = "`membership.resolution_required`, `membership.invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: domanda inesistente o già decisa")))]
pub async fn decide(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(d): Json<Decision>,
) -> Result<Json<Saved>, AppError> {
    let reference = d
        .decision_ref
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, MEMBERSHIP_ADMIT).await?;
    let (entity, person, type_id, category, mode) = pending(&mut tx, id).await?;
    if !d.approve {
        let reason = d
            .rejection_reason
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        sqlx::query(
            "update membership_application set status = 'rejected', decided_on = $2, decision_ref = $3,
                    rejection_reason = $4 where id = $1",
        )
        .bind(id)
        .bind(d.decided_on)
        .bind(reference)
        .bind(reason.ok_or(AppError::MembershipInvalid)?)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(Json(Saved { id }));
    }
    if mode == "board_resolution" && reference.is_none() {
        return Err(AppError::ResolutionRequired);
    }
    sqlx::query("update membership_application set status = 'approved', decided_on = $2, decision_ref = $3 where id = $1")
        .bind(id)
        .bind(d.decided_on)
        .bind(reference)
        .execute(&mut *tx)
        .await?;
    let member = insert_membership(
        &mut tx,
        &NewMembership {
            legal_entity_id: entity,
            person_id: person,
            membership_type_id: type_id,
            category: &category,
            admitted_on: d.decided_on,
            admission_ref: reference,
            ratified_on: Some(d.decided_on),
            application_id: Some(id),
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Json(Saved { id: member }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Payment {
    pub paid_on: NaiveDate,
}

/// Quota pagata su una domanda con ammissione al pagamento: il socio entra subito, con il periodo
/// coperto, e compare fra quelli da ratificare. Gli incassi veri arrivano con F4 e chiameranno
/// questo stesso passaggio. Permesso `membership.admit`.
#[utoipa::path(post, path = "/membership-applications/{id}/payment", tag = "members",
    params(("id" = Uuid, Path)), request_body = Payment, security(("session" = [])),
    responses((status = 200, body = Saved, description = "Socio creato"),
              (status = 400, body = ErrorBody, description = "`membership.invalid`: il tipo non ammette al pagamento")))]
pub async fn pay(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(p): Json<Payment>,
) -> Result<Json<Saved>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, MEMBERSHIP_ADMIT).await?;
    let (entity, person, type_id, category, mode) = pending(&mut tx, id).await?;
    if mode != "on_payment_with_ratification" {
        return Err(AppError::MembershipInvalid);
    }
    sqlx::query(
        "update membership_application set status = 'approved', decided_on = $2 where id = $1",
    )
    .bind(id)
    .bind(p.paid_on)
    .execute(&mut *tx)
    .await?;
    let member = insert_membership(
        &mut tx,
        &NewMembership {
            legal_entity_id: entity,
            person_id: person,
            membership_type_id: type_id,
            category: &category,
            admitted_on: p.paid_on,
            admission_ref: None,
            ratified_on: None,
            application_id: Some(id),
        },
    )
    .await?;
    let (kind, months, days, fixed_start, rollover): (String, i32, i32, Option<String>, Option<String>) = sqlx::query_as(
        "select period_kind, (extract(year from duration) * 12 + extract(month from duration))::int,
                extract(day from duration)::int, fixed_start, rollover_day from membership_type where id = $1",
    )
    .bind(type_id)
    .fetch_one(&mut *tx)
    .await?;
    let (starts_on, ends_on) = membership::period_for(
        kind == "rolling",
        Duration { months, days },
        fixed_start.as_deref(),
        rollover.as_deref(),
        p.paid_on,
    )
    .ok_or(AppError::MembershipInvalid)?;
    sqlx::query(
        "insert into membership_period (membership_id, membership_type_id, starts_on, ends_on, source)
         values ($1, $2, $3, $4, 'payment')",
    )
    .bind(member)
    .bind(type_id)
    .bind(starts_on)
    .bind(ends_on)
    .execute(&mut *tx)
    .await?;
    let today = crate::tenancy::today(&mut tx).await?;
    membership::recompute(&mut tx, Some(member), today, "pagamento della quota").await?;
    tx.commit().await?;
    Ok(Json(Saved { id: member }))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct EntityFilter {
    pub legal_entity_id: Option<Uuid>,
}

async fn members_where(
    state: &AppState,
    current: &CurrentAccount,
    entity: Option<Uuid>,
    filter: &'static str,
) -> Result<Vec<Member>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "{MEMBER_SELECT} where ($2::uuid is null or m.legal_entity_id = $2) and m.ended_on is null and {filter}
         order by m.legal_entity_id, m.member_number"
    ))
    .bind(&current.tenant.default_locale)
    .bind(entity)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(rows)
}

/// Soci entrati al pagamento e non ancora ratificati dal consiglio. Permesso `person.read`.
#[utoipa::path(get, path = "/memberships/to-ratify", tag = "members", params(EntityFilter),
    security(("session" = [])), responses((status = 200, body = Vec<Member>)))]
pub async fn to_ratify(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<EntityFilter>,
) -> Result<Json<Vec<Member>>, AppError> {
    members_where(&state, &current, q.legal_entity_id, "m.ratified_on is null")
        .await
        .map(Json)
}

/// Soci scaduti oltre la tolleranza: lo stato calcolato non vale più come socio in regola. È
/// l'elenco proposto al consiglio; la decadenza è uno stato manuale con la delibera.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/memberships/lapsing", tag = "members", params(EntityFilter),
    security(("session" = [])), responses((status = 200, body = Vec<Member>)))]
pub async fn lapsing(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<EntityFilter>,
) -> Result<Json<Vec<Member>>, AppError> {
    members_where(
        &state,
        &current,
        q.legal_entity_id,
        "not m.status_is_manual and m.status_code is not null and r.counts_as_member is false",
    )
    .await
    .map(Json)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Ratification {
    pub membership_ids: Vec<Uuid>,
    pub ratified_on: NaiveDate,
    /// Delibera del consiglio.
    pub decision_ref: String,
}

/// Ratifica in blocco le ammissioni al pagamento con la delibera. Permesso `membership.admit`.
#[utoipa::path(post, path = "/memberships/ratification", tag = "members", request_body = Ratification,
    security(("session" = [])),
    responses((status = 204, description = "Ratificati"),
              (status = 400, body = ErrorBody, description = "`membership.resolution_required`")))]
pub async fn ratify(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(r): Json<Ratification>,
) -> Result<StatusCode, AppError> {
    let reference = r.decision_ref.trim();
    if reference.is_empty() {
        return Err(AppError::ResolutionRequired);
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, MEMBERSHIP_ADMIT).await?;
    sqlx::query(
        "update membership set ratified_on = $2, admission_ref = $3
         where id = any($1) and ratified_on is null and ended_on is null",
    )
    .bind(&r.membership_ids)
    .bind(r.ratified_on)
    .bind(reference)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct BookQuery {
    pub legal_entity_id: Uuid,
    /// `pdf` (predefinito), `xlsx` o `csv`.
    #[param(inline)]
    pub format: Option<FileFormat>,
}

/// La tabella del libro soci dell'entità, senza permessi né transazione.
pub(crate) async fn members_book_table(
    conn: &mut PgConnection,
    _locale: &str,
    legal_entity_id: Uuid,
) -> Result<Table, AppError> {
    let _entity: String = sqlx::query_scalar("select name from legal_entity where id = $1")
        .bind(legal_entity_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(AppError::NotFound)?;
    type Row = (
        i32,
        String,
        String,
        Option<String>,
        Option<NaiveDate>,
        Option<NaiveDate>,
        Option<i16>,
        Option<String>,
        String,
        Option<NaiveDate>,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "select m.member_number, p.last_name, p.first_name, p.tax_code, p.birth_date, m.admitted_on,
                m.admitted_year, m.admission_ref, m.category, m.ended_on, m.end_reason
         from membership m join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
         where m.legal_entity_id = $1 order by m.member_number",
    )
    .bind(legal_entity_id)
    .fetch_all(&mut *conn)
    .await?;
    let text = |v: Option<String>| v.map_or(Cell::Empty, Cell::Text);
    Ok(Table {
        name: format!("libro-soci-{}", crate::tenancy::today_offline()),
        headers: [
            "N.",
            "Cognome",
            "Nome",
            "Codice fiscale",
            "Nascita",
            "Ammissione",
            "Delibera",
            "Categoria",
            "Cessazione",
            "Causale",
        ]
        .map(String::from)
        .to_vec(),
        rows: rows
            .into_iter()
            .map(
                |(n, last, first, cf, birth, on, year, reference, category, ended, reason)| {
                    vec![
                        Cell::Text(n.to_string()),
                        Cell::Text(last),
                        Cell::Text(first),
                        text(cf),
                        birth.map_or(Cell::Empty, Cell::Date),
                        on.map_or_else(|| text(year.map(|y| y.to_string())), Cell::Date),
                        text(reference),
                        Cell::Text(category),
                        ended.map_or(Cell::Empty, Cell::Date),
                        text(reason),
                    ]
                },
            )
            .collect(),
        archival: true,
    })
}

/// Libro soci da stampare o conservare: tutti i soci dell'entità, anche cessati, per numero.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/memberships/book", tag = "members", params(BookQuery), security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream"),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn book(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<BookQuery>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let table =
        members_book_table(&mut tx, &current.tenant.default_locale, q.legal_entity_id).await?;
    let entity: String = sqlx::query_scalar("select name from legal_entity where id = $1")
        .bind(q.legal_entity_id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    table
        .download(
            q.format.unwrap_or(FileFormat::Pdf),
            state.pdf_service.as_deref(),
            &format!("Libro soci · {entity}"),
        )
        .await
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ComingOfAge {
    pub membership_id: Uuid,
    pub member_number: i32,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: NaiveDate,
    pub category: String,
    /// Categoria proposta dal tipo di tessera.
    pub proposed_category: String,
}

/// Soci maggiorenni ancora in una categoria da minorenne: la proposta di cambio categoria
/// (con il voto e la quota dal periodo successivo, secondo le regole). Permesso `person.read`.
#[utoipa::path(get, path = "/memberships/coming-of-age", tag = "members", params(EntityFilter),
    security(("session" = [])), responses((status = 200, body = Vec<ComingOfAge>)))]
pub async fn coming_of_age(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<EntityFilter>,
) -> Result<Json<Vec<ComingOfAge>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select m.id as membership_id, m.member_number, p.first_name, p.last_name, p.birth_date, m.category,
                t.adult_category as proposed_category
         from membership m
         join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
         join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
         where m.ended_on is null and ($1::uuid is null or m.legal_entity_id = $1)
           and t.adult_category is not null and m.category = any(t.minor_categories)
           and p.birth_date <= current_date - interval '18 years'
         order by p.birth_date",
    )
    .bind(q.legal_entity_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CategoryChange {
    pub category: String,
}

/// Cambia la categoria di un socio (es. da allievo a ordinario). Permesso `membership.admit`.
#[utoipa::path(put, path = "/memberships/{id}/category", tag = "members", params(("id" = Uuid, Path)),
    request_body = CategoryChange, security(("session" = [])),
    responses((status = 204, description = "Cambiata"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn change_category(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(c): Json<CategoryChange>,
) -> Result<StatusCode, AppError> {
    let category = c.category.trim();
    if category.is_empty() {
        return Err(AppError::MembershipInvalid);
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, MEMBERSHIP_ADMIT).await?;
    let done =
        sqlx::query("update membership set category = $2 where id = $1 and ended_on is null")
            .bind(id)
            .bind(category)
            .execute(&mut *tx)
            .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    let today = crate::tenancy::today(&mut tx).await?;
    membership::recompute(&mut tx, Some(id), today, "cambio di categoria").await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Tipo di tessera di un socio e se è già coperto il giorno del pagamento.
type RenewalRow = (Uuid, String, i32, i32, Option<String>, Option<String>, bool);

#[derive(Deserialize, utoipa::ToSchema)]
pub struct Renewal {
    pub membership_ids: Vec<Uuid>,
    /// Giorno del pagamento: il periodo di ognuno si calcola dal suo tipo di tessera.
    pub paid_on: NaiveDate,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RenewalOutcome {
    pub renewed: usize,
    /// Soci che avevano già un periodo che copre la stessa data: saltati.
    pub skipped: Vec<Uuid>,
}

/// Rinnovo in blocco: registra la quota pagata lo stesso giorno per più soci e ne ricalcola lo
/// stato. Chi è già coperto in quella data viene saltato. Permesso `membership.admit`.
#[utoipa::path(post, path = "/memberships/renewal", tag = "members", request_body = Renewal,
    security(("session" = [])), responses((status = 200, body = RenewalOutcome)))]
pub async fn renew(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(r): Json<Renewal>,
) -> Result<Json<RenewalOutcome>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, MEMBERSHIP_ADMIT).await?;
    let mut out = RenewalOutcome {
        renewed: 0,
        skipped: vec![],
    };
    for id in &r.membership_ids {
        let row: Option<RenewalRow> = sqlx::query_as(
            "select t.id, t.period_kind, (extract(year from t.duration) * 12 + extract(month from t.duration))::int,
                    extract(day from t.duration)::int, t.fixed_start, t.rollover_day,
                    exists (select 1 from membership_period p where p.membership_id = m.id
                              and $2 between p.starts_on and p.ends_on)
             from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
             where m.id = $1 and m.ended_on is null",
        )
        .bind(id)
        .bind(r.paid_on)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((type_id, kind, months, days, fixed_start, rollover, covered)) = row else {
            out.skipped.push(*id);
            continue;
        };
        if covered {
            out.skipped.push(*id);
            continue;
        }
        let (starts_on, ends_on) = membership::period_for(
            kind == "rolling",
            Duration { months, days },
            fixed_start.as_deref(),
            rollover.as_deref(),
            r.paid_on,
        )
        .ok_or(AppError::MembershipInvalid)?;
        sqlx::query(
            "insert into membership_period (membership_id, membership_type_id, starts_on, ends_on, source)
             values ($1, $2, $3, $4, 'manual')",
        )
        .bind(id)
        .bind(type_id)
        .bind(starts_on)
        .bind(ends_on)
        .execute(&mut *tx)
        .await?;
        let today = crate::tenancy::today(&mut tx).await?;
        membership::recompute(&mut tx, Some(*id), today, "rinnovo").await?;
        out.renewed += 1;
    }
    tx.commit().await?;
    Ok(Json(out))
}
