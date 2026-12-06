//! Tutele (analisi §13.3.1): chi è tutore di chi, con i permessi del tutore sul minore. Si
//! chiudono con una data e un motivo, mai cancellate: restano nello storico e nell'audit.

use crate::http::Valid;
use chrono::NaiveDate;
use laravel::http::{self, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Request};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{Guardianship, GuardianshipPolicy};
use crate::sql::Fetch as _;

pub use crate::models::{EndReason, GuardianKind};

/// Permessi del tutore sul minore.
#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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

// `flatten` non c'è negli input di Laravel: si legge dal JSON della richiesta (`store`)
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
#[utoipa::path(get, path = "/persons/{person}/family", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Family), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Family>> {
    let person = person.id;
    current.authorize(GuardianshipPolicy::view_any, ()).await?;
    // SQL: join con la persona, `nulls last` e date chrono del contratto
    let links = |other: &str, this: &str| {
        format!(
            "select {LINK_COLUMNS} from guardianship g
             join person p on p.tenant_id = g.tenant_id and p.id = g.{other}
             where g.{this} = $1 and p.deleted_at is null and p.merged_into_person_id is null
             order by g.valid_to is not null, g.valid_to desc, p.birth_date nulls last, p.first_name"
        )
    };
    let guardians = crate::sql::query_built(&links("guardian_id", "ward_id"))
        .bind(person)
        .all()
        .await?;
    let wards = crate::sql::query_built(&links("ward_id", "guardian_id"))
        .bind(person)
        .all()
        .await?;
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
pub async fn store(
    current: CurrentAccount,
    request: Request,
) -> laravel::Result<http::Created<Created>> {
    crate::http::require_json(request.header("content-type"))?;
    let req: NewGuardianship = serde_json::from_value(request.json()?)
        .map_err(|e| AppError::RequestInvalid(e.to_string()))?;
    if req.guardian_id == req.ward_id {
        return Err(AppError::GuardianshipSelf.into());
    }
    current.authorize(GuardianshipPolicy::create, ()).await?;
    let r = &req.rights;
    let guardianship = create!(Guardianship {
        guardian_id: req.guardian_id,
        ward_id: req.ward_id,
        kind: r.kind,
        can_view: r.can_view,
        can_enroll: r.can_enroll,
        can_pay: r.can_pay,
        receives_communications: r.receives_communications,
        can_sign: r.can_sign,
        restriction_note: note(r),
    })
    .await
    .map_err(|e| match crate::sql::constraint(&e) {
        Some("guardianship_active") => AppError::GuardianshipExists,
        _ if laravel::db::is_foreign_key_violation(&e) => AppError::NotFound,
        _ => e.into(),
    })?;
    let id = guardianship.id;
    events::emit(
        "guardianship.created",
        "guardianship",
        id,
        json!({"guardian_id": req.guardian_id, "ward_id": req.ward_id}),
    )
    .await?;
    Ok(http::Created(Created { id }))
}

/// Cambia tipo e permessi di una tutela in corso (anche limitazioni). Permesso `person.write`.
#[utoipa::path(put, path = "/guardianships/{guardianship}", tag = "persons", params(("guardianship" = Uuid, Path)),
    request_body = GuardianRights, security(("session" = [])),
    responses((status = 204, description = "Aggiornata"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o già chiusa")))]
pub async fn update(
    current: CurrentAccount,
    guardianship: Guardianship,
    Valid(r): Valid<GuardianRights>,
) -> laravel::Result<NoContent> {
    current.authorize(GuardianshipPolicy::update, ()).await?;
    let mut guardianship = open(guardianship)?;
    let id = guardianship.id;
    update!(guardianship {
        kind: r.kind,
        can_view: r.can_view,
        can_enroll: r.can_enroll,
        can_pay: r.can_pay,
        receives_communications: r.receives_communications,
        can_sign: r.can_sign,
        restriction_note: note(&r),
    })
    .await?;
    events::emit("guardianship.updated", "guardianship", id, json!({})).await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct EndGuardianship {
    pub end_reason: EndReason,
}

/// Chiude oggi una tutela in corso. Permesso `person.write`.
#[utoipa::path(post, path = "/guardianships/{guardianship}/end", tag = "persons", params(("guardianship" = Uuid, Path)),
    request_body = EndGuardianship, security(("session" = [])),
    responses((status = 204, description = "Chiusa"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o già chiusa")))]
pub async fn end(
    current: CurrentAccount,
    guardianship: Guardianship,
    Valid(req): Valid<EndGuardianship>,
) -> laravel::Result<NoContent> {
    current.authorize(GuardianshipPolicy::update, ()).await?;
    let mut guardianship = open(guardianship)?;
    let id = guardianship.id;
    let today = crate::support::time::from_naive(crate::tenancy::today().await?);
    let valid_to = today.max(guardianship.valid_from);
    update!(guardianship {
        valid_to,
        end_reason: req.end_reason,
    })
    .await?;
    events::emit(
        "guardianship.ended",
        "guardianship",
        id,
        json!({"end_reason": req.end_reason}),
    )
    .await?;
    Ok(NoContent)
}

/// Una tutela in corso: quelle chiuse non si toccano più.
fn open(guardianship: Guardianship) -> Result<Guardianship, AppError> {
    match guardianship.valid_to {
        None => Ok(guardianship),
        Some(_) => Err(AppError::NotFound),
    }
}
