//! Tutele (analisi §13.3.1): chi è tutore di chi, con i permessi del tutore sul minore. Si
//! chiudono con una data e un motivo, mai cancellate: restano nello storico e nell'audit.

use crate::http::Valid;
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
    /// Il giorno da cui vale la tutela, non nel futuro; assente = oggi (nella modifica resta com'è).
    #[serde(default)]
    #[schema(value_type = Option<chrono::NaiveDate>)]
    pub valid_from: Option<laravel::time::civil::Date>,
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

pub use crate::actions::data::guardianships::FamilyLink;

#[derive(Serialize, utoipa::ToSchema)]
pub struct Family {
    /// Chi è tutore di questa persona.
    pub guardians: Vec<FamilyLink>,
    /// Di chi è tutore questa persona.
    pub wards: Vec<FamilyLink>,
}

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
    let guardians =
        crate::actions::data::guardianships::links(person, "guardian_id", "ward_id").await?;
    let wards =
        crate::actions::data::guardianships::links(person, "ward_id", "guardian_id").await?;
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
    reachable(&current, req.guardian_id, req.ward_id).await?;
    let r = &req.rights;
    let valid_from = match r.valid_from {
        Some(day) => past(day).await?,
        None => crate::support::time::from_naive(crate::tenancy::today().await?),
    };
    let guardianship = create!(Guardianship {
        valid_from,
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
    reachable(&current, guardianship.guardian_id, guardianship.ward_id).await?;
    let id = guardianship.id;
    let valid_from = match r.valid_from {
        Some(day) => past(day).await?,
        None => guardianship.valid_from,
    };
    update!(guardianship {
        valid_from,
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

/// Le due persone sono alla portata di chi scrive. La propria tutela dà accesso ai dati del minore
/// anche dal portale: la scrive solo chi gestisce i ruoli.
pub(crate) async fn reachable(
    current: &CurrentAccount,
    guardian: Uuid,
    ward: Uuid,
) -> Result<(), AppError> {
    for person in [guardian, ward] {
        crate::models::Person::find(person)
            .await?
            .ok_or(AppError::NotFound)?;
    }
    if guardian == current.person_id {
        current.require(crate::permissions::ROLE_MANAGE).await?;
    }
    Ok(())
}

/// Un giorno d'inizio non nel futuro.
async fn past(day: laravel::time::civil::Date) -> Result<laravel::time::civil::Date, AppError> {
    if crate::support::time::to_naive(day) > crate::tenancy::today().await? {
        return Err(AppError::RequestInvalid("valid_from".into()));
    }
    Ok(day)
}

/// Una tutela in corso: quelle chiuse non si toccano più.
pub(crate) fn open(guardianship: Guardianship) -> Result<Guardianship, AppError> {
    match guardianship.valid_to {
        None => Ok(guardianship),
        Some(_) => Err(AppError::NotFound),
    }
}
