//! Domande di ammissione con la modalità del tipo di tessera (analisi M3): delibera del consiglio,
//! ammissione al pagamento con ratifica successiva, o delegata a chi ha `membership.admit`.

use crate::http::Query;
use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::enrollments::SignatureInput;
use crate::actions::membership_applications::{NewApplication, submit};
use crate::actions::memberships::admittee;
use crate::actions::signatures::{self, DocumentSignatures};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::memberships::Saved;
use crate::models::{MembershipApplication, MembershipPolicy};
use crate::permissions::PERSON_WRITE;

pub use crate::actions::data::membership_applications::Application;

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
    /// `desk` (predefinito), `paper` se arriva su un modulo cartaceo, `online` per una domanda
    /// arrivata online altrove e registrata dopo (solo con `submitted_on`).
    pub channel: Option<String>,
    /// Giorno in cui la domanda è stata presentata, se non è oggi (una domanda registrata dopo, non
    /// nel futuro).
    #[serde(default)]
    #[schema(value_type = Option<chrono::NaiveDate>)]
    pub submitted_on: Option<laravel::time::civil::Date>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ApplicationsQuery {
    /// Assente = solo quelle in attesa.
    #[param(nullable)]
    pub status: Option<String>,
}

/// Domande di ammissione, dalla più vecchia. Permesso `person.read`.
#[utoipa::path(get, path = "/membership-applications", tag = "members", params(ApplicationsQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Application>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ApplicationsQuery>,
) -> laravel::Result<Json<Vec<Application>>> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    let mut rows = crate::actions::data::membership_applications::list(
        &current.tenant.default_locale,
        q.status,
    )
    .await?;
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
              (status = 409, body = ErrorBody, description = "`membership.already_member`, `membership.application_pending`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(a): Valid<ApplicationInput>,
) -> laravel::Result<Created<Saved>> {
    if a.category.trim().is_empty() {
        return Err(AppError::MembershipInvalid.into());
    }
    current.require(PERSON_WRITE).await?;
    let entity =
        crate::actions::data::membership_applications::active_type_entity(a.membership_type_id)
            .await?
            .ok_or(AppError::MembershipInvalid)?;
    let channel = a.channel.as_deref().unwrap_or("desk");
    if !(matches!(channel, "desk" | "paper") || channel == "online" && a.submitted_on.is_some()) {
        return Err(AppError::MembershipInvalid.into());
    }
    let day = a.submitted_on.map(crate::support::time::to_naive);
    if let Some(d) = day
        && d > crate::tenancy::today().await?
    {
        return Err(AppError::MembershipInvalid.into());
    }
    let who = admittee(entity, a.party_id, a.representative_person_id).await?;
    let id = submit(NewApplication {
        legal_entity_id: entity,
        who,
        membership_type_id: a.membership_type_id,
        category: &a.category,
        channel,
        account_id: current.id,
        signatures: &a.signatures,
        custom: Default::default(),
    })
    .await?;
    if let Some(day) = day {
        // SQL: la presentazione alla mezzanotte italiana del giorno indicato
        use crate::sql::Fetch as _;
        crate::sql::query("update membership_application set submitted_at = $2 where id = $1")
            .bind(id)
            .bind(crate::actions::register::midnight(day).naive_utc())
            .exec()
            .await?;
    }
    Ok(Created(Saved { id }))
}

/// Firme di una domanda, con la regola del tipo di tessera se chi chiede è minorenne.
pub(crate) async fn collected(
    id: Uuid,
    ward: Uuid,
    type_id: Uuid,
) -> Result<DocumentSignatures, AppError> {
    let rule = crate::actions::data::membership_applications::signature_rule(type_id, ward).await?;
    signatures::of_subject("membership_application", id, ward, rule).await
}

/// Una domanda si approva solo con le firme dei tutori che il tipo di tessera chiede.
pub(crate) async fn require_signatures(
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
    let mode = crate::actions::data::membership_applications::admission_mode(type_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok((application, type_id, mode))
}
