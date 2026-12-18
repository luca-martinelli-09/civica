//! La domanda di ammissione dall'area personale, per sé o per un figlio che si può iscrivere: la
//! segreteria la trova fra le domande da decidere, col canale `online`.

use crate::http::Valid;
use crate::sql::Fetch;
use chrono::{DateTime, Utc};
use laravel::http::{Created, Json};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::membership_types::{MembershipType, list};
use crate::actions::enrollments::SignatureInput;
use crate::actions::membership_applications::{NewApplication, submit};
use crate::actions::memberships::Admittee;
use crate::actions::portal::{family, visible};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::memberships::Saved;

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalMembershipApplications {
    /// I tipi di tessera attivi, con le categorie da scegliere.
    pub types: Vec<MembershipType>,
    /// Le persone della famiglia per cui si può chiedere, con lo stato di oggi.
    pub people: Vec<PortalApplicant>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PortalApplicant {
    pub person_id: Uuid,
    /// Le entità di cui è già socio.
    #[sqlx(json)]
    pub member_of: Vec<Uuid>,
    /// Le domande in attesa: entità e data.
    #[sqlx(json)]
    #[schema(value_type = Vec<PortalPendingApplication>)]
    pub pending: Vec<PortalPendingApplication>,
}

#[derive(Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct PortalPendingApplication {
    pub legal_entity_id: Uuid,
    pub submitted_at: DateTime<Utc>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PortalMembershipApplication {
    pub person_id: Uuid,
    pub membership_type_id: Uuid,
    pub category: String,
    /// Per un figlio: il genitore dichiara che l'altro è d'accordo (quando il tipo lo chiede).
    #[serde(default)]
    pub declaration: bool,
}

/// I tipi di tessera e, per sé e per i figli che si possono iscrivere, se sono già soci o hanno
/// una domanda in attesa. Basta l'accesso.
#[utoipa::path(get, path = "/portal/membership-applications", tag = "portal", security(("session" = [])),
    responses((status = 200, body = PortalMembershipApplications)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<PortalMembershipApplications>> {
    let types = list(&current.tenant.default_locale)
        .await?
        .into_iter()
        .filter(|t| t.active)
        .collect();
    let ids: Vec<Uuid> = family(current.person_id)
        .await?
        .into_iter()
        .filter(|p| p.can_enroll)
        .map(|p| p.id)
        .collect();
    // SQL: per ogni persona le entità di cui è socio e le domande in attesa, in jsonb
    let people = crate::sql::query(
        "select p.id as person_id,
            (select coalesce(jsonb_agg(m.legal_entity_id), '[]') from membership m
              where m.person_id = p.id and m.ended_on is null) as member_of,
            (select coalesce(jsonb_agg(jsonb_build_object('legal_entity_id', a.legal_entity_id,
                'submitted_at', to_char(a.submitted_at, 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')) order by a.submitted_at), '[]')
               from membership_application a where a.person_id = p.id and a.status = 'pending') as pending
         from person p where p.id = any($1)",
    )
    .bind(&ids)
    .all()
    .await?;
    Ok(Json(PortalMembershipApplications { types, people }))
}

/// Fa domanda di ammissione per sé o per un figlio che si può iscrivere; per un figlio firma chi
/// accede. La segreteria la decide come quelle dello sportello. Basta l'accesso.
#[utoipa::path(post, path = "/portal/membership-applications", tag = "portal",
    request_body = PortalMembershipApplication, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`membership.invalid`: tipo spento o categoria che non è del tipo"),
              (status = 409, body = ErrorBody, description = "`membership.already_member`, `membership.application_pending`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(a): Valid<PortalMembershipApplication>,
) -> laravel::Result<Created<Saved>> {
    let person = visible(current.person_id, a.person_id).await?;
    if !person.can_enroll {
        return Err(AppError::NotFound.into());
    }
    let kind = list(&current.tenant.default_locale)
        .await?
        .into_iter()
        .find(|t| t.id == a.membership_type_id && t.active)
        .ok_or(AppError::MembershipInvalid)?;
    let category = a.category.trim();
    let known = kind
        .categories
        .as_array()
        .is_some_and(|c| c.iter().any(|c| c["code"] == category));
    if !known {
        return Err(AppError::MembershipInvalid.into());
    }
    let signatures = if person.relation == "ward" {
        vec![SignatureInput {
            guardian_id: current.person_id,
            declaration: a.declaration,
        }]
    } else {
        vec![]
    };
    let id = submit(NewApplication {
        legal_entity_id: kind.legal_entity_id,
        who: Admittee::person(a.person_id),
        membership_type_id: kind.id,
        category,
        channel: "online",
        account_id: current.id,
        signatures: &signatures,
    })
    .await?;
    Ok(Created(Saved { id }))
}
