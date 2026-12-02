//! Tutele (analisi §13.3.1): chi è tutore di chi, con i permessi del tutore sul minore. Si
//! chiudono con una data e un motivo, mai cancellate: restano nello storico e nell'audit.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

#[derive(Clone, Copy, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum GuardianKind {
    Parent,
    LegalGuardian,
    Other,
}

#[derive(Clone, Copy, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    Majority,
    Restriction,
    Death,
    Other,
}

/// Permessi del tutore sul minore.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct GuardianRights {
    pub kind: GuardianKind,
    pub can_view: bool,
    pub can_enroll: bool,
    pub can_pay: bool,
    pub receives_communications: bool,
    pub can_sign: bool,
    /// Motivo di una limitazione decisa dalla segreteria (es. provvedimento del giudice).
    pub restriction_note: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NewGuardianship {
    pub guardian_id: Uuid,
    pub ward_id: Uuid,
    #[serde(flatten)]
    pub rights: GuardianRights,
}

/// L'altra persona della tutela, vista dalla scheda.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FamilyLink {
    pub id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: Option<NaiveDate>,
    pub kind: GuardianKind,
    pub can_view: bool,
    pub can_enroll: bool,
    pub can_pay: bool,
    pub receives_communications: bool,
    pub can_sign: bool,
    pub restriction_note: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub end_reason: Option<EndReason>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Family {
    /// Chi è tutore di questa persona.
    pub guardians: Vec<FamilyLink>,
    /// Di chi è tutore questa persona.
    pub wards: Vec<FamilyLink>,
}

const LINK_COLUMNS: &str = "g.id, p.id as person_id, p.first_name, p.last_name, p.birth_date,
    g.kind, g.can_view, g.can_enroll, g.can_pay, g.receives_communications, g.can_sign,
    g.restriction_note, g.valid_from, g.valid_to, g.end_reason";

/// Tutori e minori di una persona, prima le tutele in corso. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{id}/family", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Family), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn family(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<Family>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let links = |other: &str, this: &str| {
        format!(
            "select {LINK_COLUMNS} from guardianship g
             join person p on p.tenant_id = g.tenant_id and p.id = g.{other}
             where g.{this} = $1 and p.deleted_at is null and p.merged_into_person_id is null
             order by g.valid_to is not null, g.valid_to desc, p.birth_date nulls last, p.first_name"
        )
    };
    let guardians = sqlx::query_as(&links("guardian_id", "ward_id"))
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
    let wards = sqlx::query_as(&links("ward_id", "guardian_id"))
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(Family { guardians, wards }))
}

fn note(rights: &GuardianRights) -> Option<String> {
    rights
        .restriction_note
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Created {
    pub id: Uuid,
}

/// Nuova tutela. Permesso `person.write`.
#[utoipa::path(post, path = "/guardianships", tag = "persons", request_body = NewGuardianship,
    security(("session" = [])),
    responses((status = 201, body = Created),
              (status = 400, body = ErrorBody, description = "`guardianship.self`"),
              (status = 404, body = ErrorBody, description = "`not_found`: una delle due persone non esiste"),
              (status = 409, body = ErrorBody, description = "`guardianship.exists`: tutela già in corso")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(req): Json<NewGuardianship>,
) -> Result<(StatusCode, Json<Created>), AppError> {
    if req.guardian_id == req.ward_id {
        return Err(AppError::GuardianshipSelf);
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let r = &req.rights;
    let id: Uuid = sqlx::query_scalar(
        "insert into guardianship (guardian_id, ward_id, kind, can_view, can_enroll, can_pay,
                                   receives_communications, can_sign, restriction_note)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9) returning id",
    )
    .bind(req.guardian_id)
    .bind(req.ward_id)
    .bind(r.kind)
    .bind(r.can_view)
    .bind(r.can_enroll)
    .bind(r.can_pay)
    .bind(r.receives_communications)
    .bind(r.can_sign)
    .bind(note(r))
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.constraint() == Some("guardianship_active") => {
            AppError::GuardianshipExists
        }
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    })?;
    events::emit(
        &mut tx,
        "guardianship.created",
        "guardianship",
        id,
        json!({"guardian_id": req.guardian_id, "ward_id": req.ward_id}),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Created { id })))
}

/// Cambia tipo e permessi di una tutela in corso (anche limitazioni). Permesso `person.write`.
#[utoipa::path(put, path = "/guardianships/{id}", tag = "persons", params(("id" = Uuid, Path)),
    request_body = GuardianRights, security(("session" = [])),
    responses((status = 204, description = "Aggiornata"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o già chiusa")))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(r): Json<GuardianRights>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let updated = sqlx::query(
        "update guardianship set kind = $2, can_view = $3, can_enroll = $4, can_pay = $5,
                receives_communications = $6, can_sign = $7, restriction_note = $8
         where id = $1 and valid_to is null",
    )
    .bind(id)
    .bind(r.kind)
    .bind(r.can_view)
    .bind(r.can_enroll)
    .bind(r.can_pay)
    .bind(r.receives_communications)
    .bind(r.can_sign)
    .bind(note(&r))
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if updated == 0 {
        return Err(AppError::NotFound);
    }
    events::emit(
        &mut tx,
        "guardianship.updated",
        "guardianship",
        id,
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct EndGuardianship {
    pub end_reason: EndReason,
}

/// Chiude oggi una tutela in corso. Permesso `person.write`.
#[utoipa::path(post, path = "/guardianships/{id}/end", tag = "persons", params(("id" = Uuid, Path)),
    request_body = EndGuardianship, security(("session" = [])),
    responses((status = 204, description = "Chiusa"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o già chiusa")))]
pub async fn end(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(req): Json<EndGuardianship>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let ended = sqlx::query(
        "update guardianship set valid_to = greatest(current_date, valid_from), end_reason = $2
         where id = $1 and valid_to is null",
    )
    .bind(id)
    .bind(req.end_reason)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if ended == 0 {
        return Err(AppError::NotFound);
    }
    events::emit(
        &mut tx,
        "guardianship.ended",
        "guardianship",
        id,
        json!({"end_reason": req.end_reason}),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
