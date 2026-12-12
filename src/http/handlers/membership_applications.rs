//! Domande di ammissione con la modalità del tipo di tessera (analisi M3): delibera del consiglio,
//! ammissione al pagamento con ratifica successiva, o delegata a chi ha `membership.admit`.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use chrono::{DateTime, NaiveDate, Utc};
use laravel::db::{self, col};
use laravel::http::{Created, Json};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::enrollments::SignatureInput;
use crate::actions::memberships::{Admittee, NewMembership, admittee, insert_membership};
use crate::actions::signatures::{self, DocumentSignatures};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::memberships::Saved;
use crate::membership::{self, Duration};
use crate::models::{Membership, MembershipApplication, MembershipPeriod, MembershipPolicy};
use crate::permissions::PERSON_WRITE;
use crate::support::time::{from_naive, to_naive};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Application {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// Chi chiede: la persona, o l'ente (`organization_id`) col suo rappresentante.
    pub party_id: Uuid,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    /// Nome della persona o dell'ente.
    pub name: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub representative_person_id: Option<Uuid>,
    pub representative_name: Option<String>,
    pub membership_type_id: Option<Uuid>,
    pub type_name: Option<String>,
    /// `board_resolution`, `on_payment_with_ratification`, `delegated`.
    pub admission_mode: Option<String>,
    pub category: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub submitted_at: DateTime<Utc>,
    /// `pending`, `approved`, `rejected`, `withdrawn`.
    pub status: String,
    pub decided_on: Option<NaiveDate>,
    pub decision_ref: Option<String>,
    pub rejection_reason: Option<String>,
    /// Regola delle firme del tipo di tessera, se chi chiede è minorenne.
    #[serde(skip)]
    pub signature_rule: Option<String>,
    /// Firme dei tutori di un minore: senza quelle che il tipo chiede la domanda non si approva.
    #[sqlx(skip)]
    pub signatures: DocumentSignatures,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ApplicationInput {
    /// Chi chiede: una persona o, se l'entità ammette enti come soci, un'organizzazione.
    pub party_id: Uuid,
    /// Chi vota e firma per l'ente: obbligatorio per un'organizzazione.
    pub representative_person_id: Option<Uuid>,
    pub membership_type_id: Uuid,
    pub category: String,
    /// Per un minore: i tutori che firmano la domanda (la regola è del tipo di tessera).
    #[serde(default)]
    pub signatures: Vec<SignatureInput>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ApplicationsQuery {
    /// Assente = solo quelle in attesa.
    #[param(nullable)]
    pub status: Option<String>,
}

const APPLICATION_SELECT: &str = "select a.id, a.legal_entity_id, a.party_id, a.person_id, a.organization_id,
        coalesce(nullif(concat_ws(' ', p.first_name, p.last_name), ''), o.name) as name, p.first_name, p.last_name,
        a.representative_person_id, nullif(concat_ws(' ', r.first_name, r.last_name), '') as representative_name,
        a.membership_type_id, coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name,
        t.admission_mode, a.category, a.submitted_at, a.status, a.decided_on, a.decision_ref, a.rejection_reason,
        case when p.birth_date > (now() at time zone 'Europe/Rome')::date - interval '18 years' then t.guardian_signature_rule end as signature_rule
     from membership_application a
     left join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
     left join organization o on o.tenant_id = a.tenant_id and o.id = a.organization_id
     left join person r on r.tenant_id = a.tenant_id and r.id = a.representative_person_id
     left join membership_type t on t.tenant_id = a.tenant_id and t.id = a.membership_type_id";

/// Domande di ammissione, dalla più vecchia. Permesso `person.read`.
#[utoipa::path(get, path = "/membership-applications", tag = "members", params(ApplicationsQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Application>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ApplicationsQuery>,
) -> laravel::Result<Json<Vec<Application>>> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    // SQL: join con persona e tipo (nome nella lingua), righe coi tipi chrono del contratto
    let rows = crate::sql::query_built(&format!(
        "{APPLICATION_SELECT} where a.status = coalesce($2, 'pending') order by a.submitted_at"
    ))
    .bind(&current.tenant.default_locale)
    .bind(q.status)
    .all()
    .await?;
    let mut rows: Vec<Application> = rows;
    for a in &mut rows {
        if let Some(ward) = a.person_id {
            let rule = a.signature_rule.take();
            a.signatures =
                signatures::of_subject("membership_application", a.id, ward, rule).await?;
        } else {
            a.signatures.complete = true;
        }
    }
    Ok(Json(rows))
}

/// Registra una domanda di ammissione (dallo sportello; dal portale arriva con F5), con le firme
/// dei tutori di un minore che sono presenti; le altre si aggiungono dopo. Permesso `person.write`.
#[utoipa::path(post, path = "/membership-applications", tag = "members", request_body = ApplicationInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`membership.invalid`, `enrollment.signature_not_allowed`"),
              (status = 409, body = ErrorBody, description = "`membership.already_member`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(a): Valid<ApplicationInput>,
) -> laravel::Result<Created<Saved>> {
    if a.category.trim().is_empty() {
        return Err(AppError::MembershipInvalid.into());
    }
    current.require(PERSON_WRITE).await?;
    let entity: Uuid = db::table("membership_type")
        .filter(col("id").eq(a.membership_type_id) & col("active").eq(true))
        .value("legal_entity_id")
        .await?
        .ok_or(AppError::MembershipInvalid)?;
    let who = admittee(entity, a.party_id, a.representative_person_id).await?;
    let member = Membership::query()
        .filter(Membership::legal_entity_id.eq(entity) & col("party_id").eq(who.party_id()))
        .filter(Membership::is_active())
        .exists()
        .await?;
    if member {
        return Err(AppError::AlreadyMember.into());
    }
    let application = create!(MembershipApplication {
        legal_entity_id: entity,
        person_id: who.person_id,
        organization_id: who.organization_id,
        representative_person_id: who.representative_person_id,
        membership_type_id: a.membership_type_id,
        category: a.category.trim(),
        submitted_by_account_id: current.id,
    })
    .await?;
    if !a.signatures.is_empty() {
        // firmano solo i tutori di una persona
        let ward = who.person_id.ok_or(AppError::MembershipInvalid)?;
        for sig in &a.signatures {
            signatures::record("membership_application", application.id, ward, sig, "desk").await?;
        }
    }
    Ok(Created(Saved { id: application.id }))
}

/// Firma di un tutore su una domanda in attesa di un minore; restituisce le firme raccolte.
/// Permesso `person.write`.
#[utoipa::path(post, path = "/membership-applications/{membership_application}/signatures", tag = "members",
    params(("membership_application" = Uuid, Path)), request_body = SignatureInput, security(("session" = [])),
    responses((status = 200, body = DocumentSignatures),
              (status = 400, body = ErrorBody, description = "`enrollment.signature_not_allowed`: non è un tutore che può firmare"),
              (status = 404, body = ErrorBody, description = "`not_found`: domanda inesistente, già decisa o di un ente")))]
pub async fn sign(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(sig): Valid<SignatureInput>,
) -> laravel::Result<Json<DocumentSignatures>> {
    current.require(PERSON_WRITE).await?;
    let (application, type_id, _) = pending(id).await?;
    let ward = application.person_id.ok_or(AppError::NotFound)?;
    signatures::record("membership_application", id, ward, &sig, "desk").await?;
    Ok(Json(collected(id, ward, type_id).await?))
}

/// Firme di una domanda, con la regola del tipo di tessera se chi chiede è minorenne.
async fn collected(id: Uuid, ward: Uuid, type_id: Uuid) -> Result<DocumentSignatures, AppError> {
    // SQL: la regola vale solo per un minorenne (età dal database, come per i documenti)
    let rule: Option<String> = crate::sql::query(
        "select t.guardian_signature_rule from membership_type t, person p
         where t.id = $1 and p.id = $2 and p.birth_date > (now() at time zone 'Europe/Rome')::date - interval '18 years'",
    )
    .bind(type_id)
    .bind(ward)
    .scalar_optional()
    .await?;
    signatures::of_subject("membership_application", id, ward, rule).await
}

/// Una domanda si approva solo con le firme dei tutori che il tipo di tessera chiede.
async fn require_signatures(
    application: &MembershipApplication,
    type_id: Uuid,
) -> Result<(), AppError> {
    let Some(ward) = application.person_id else {
        return Ok(());
    };
    match collected(application.id, ward, type_id).await?.complete {
        true => Ok(()),
        false => Err(AppError::SignaturesMissing),
    }
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct Decision {
    pub approve: bool,
    #[schema(value_type = NaiveDate)]
    pub decided_on: laravel::time::civil::Date,
    /// Delibera: obbligatoria per approvare con la modalità `board_resolution`.
    pub decision_ref: Option<String>,
    /// Obbligatorio per respingere.
    pub rejection_reason: Option<String>,
}

/// La domanda in attesa, bloccata fino alla fine della transazione, con la modalità d'ammissione
/// del suo tipo di tessera.
pub(crate) async fn pending(id: Uuid) -> Result<(MembershipApplication, Uuid, String), AppError> {
    let application = MembershipApplication::query()
        .filter(MembershipApplication::id.eq(id) & MembershipApplication::is_pending())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let type_id = application.membership_type_id.ok_or(AppError::NotFound)?;
    let mode: String = db::table("membership_type")
        .filter(col("id").eq(type_id))
        .value("admission_mode")
        .await?
        .ok_or(AppError::NotFound)?;
    Ok((application, type_id, mode))
}

/// Decide una domanda: approvata, il socio entra nel libro con la data e la delibera; respinta,
/// resta con il motivo. Permesso `membership.admit`.
#[utoipa::path(post, path = "/membership-applications/{membership_application}/decision", tag = "members",
    params(("membership_application" = Uuid, Path)), request_body = Decision, security(("session" = [])),
    responses((status = 200, body = Saved, description = "Socio creato (o domanda respinta: id della domanda)"),
              (status = 400, body = ErrorBody, description = "`membership.resolution_required`, `membership.invalid`, `membership.signatures_missing`"),
              (status = 404, body = ErrorBody, description = "`not_found`: domanda inesistente o già decisa")))]
pub async fn decide(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(d): Valid<Decision>,
) -> laravel::Result<Json<Saved>> {
    let reference = d
        .decision_ref
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    current.authorize(MembershipPolicy::admit, ()).await?;
    let (mut application, type_id, mode) = pending(id).await?;
    if !d.approve {
        let reason = d
            .rejection_reason
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or(AppError::MembershipInvalid)?;
        update!(application {
            status: "rejected",
            decided_on: d.decided_on,
            decision_ref: reference,
            rejection_reason: reason,
        })
        .await?;
        return Ok(Json(Saved { id }));
    }
    if mode == "board_resolution" && reference.is_none() {
        return Err(AppError::ResolutionRequired.into());
    }
    require_signatures(&application, type_id).await?;
    update!(application {
        status: "approved",
        decided_on: d.decided_on,
        decision_ref: reference,
    })
    .await?;
    let category = application.category.clone().unwrap_or_default();
    let member = insert_membership(&NewMembership {
        legal_entity_id: application.legal_entity_id,
        admittee: Admittee {
            person_id: application.person_id,
            organization_id: application.organization_id,
            representative_person_id: application.representative_person_id,
        },
        membership_type_id: type_id,
        category: &category,
        admitted_on: to_naive(d.decided_on),
        admission_ref: reference,
        ratified_on: Some(to_naive(d.decided_on)),
        application_id: Some(id),
    })
    .await?;
    Ok(Json(Saved { id: member }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct Payment {
    #[schema(value_type = NaiveDate)]
    pub paid_on: laravel::time::civil::Date,
}

/// Quota pagata su una domanda con ammissione al pagamento: il socio entra subito, con il periodo
/// coperto, e compare fra quelli da ratificare. Gli incassi veri arrivano con F4 e chiameranno
/// questo stesso passaggio. Permesso `membership.admit`.
#[utoipa::path(post, path = "/membership-applications/{membership_application}/payment", tag = "members",
    params(("membership_application" = Uuid, Path)), request_body = Payment, security(("session" = [])),
    responses((status = 200, body = Saved, description = "Socio creato"),
              (status = 400, body = ErrorBody, description = "`membership.invalid`: il tipo non ammette al pagamento; `membership.signatures_missing`")))]
pub async fn pay(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(p): Valid<Payment>,
) -> laravel::Result<Json<Saved>> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let (mut application, type_id, mode) = pending(id).await?;
    if mode != "on_payment_with_ratification" {
        return Err(AppError::MembershipInvalid.into());
    }
    require_signatures(&application, type_id).await?;
    update!(application {
        status: "approved",
        decided_on: p.paid_on,
    })
    .await?;
    let category = application.category.clone().unwrap_or_default();
    let member = insert_membership(&NewMembership {
        legal_entity_id: application.legal_entity_id,
        admittee: Admittee {
            person_id: application.person_id,
            organization_id: application.organization_id,
            representative_person_id: application.representative_person_id,
        },
        membership_type_id: type_id,
        category: &category,
        admitted_on: to_naive(p.paid_on),
        admission_ref: None,
        ratified_on: None,
        application_id: Some(id),
    })
    .await?;
    // SQL: durata del tipo di tessera, con i giorni a 0
    let (kind, months, days, fixed_start, rollover): (String, i32, i32, Option<String>, Option<String>) = crate::sql::query(
        "select period_kind, duration_months, 0, fixed_start, rollover_day from membership_type where id = $1",
    )
    .bind(type_id).one()
    .await?;
    let (starts_on, ends_on) = membership::period_for(
        kind == "rolling",
        Duration { months, days },
        fixed_start.as_deref(),
        rollover.as_deref(),
        to_naive(p.paid_on),
    )
    .ok_or(AppError::MembershipInvalid)?;
    create!(MembershipPeriod {
        membership_id: member,
        membership_type_id: type_id,
        starts_on: from_naive(starts_on),
        ends_on: from_naive(ends_on),
        source: "payment",
    })
    .await?;
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(member), today, "pagamento della quota").await?;
    Ok(Json(Saved { id: member }))
}
