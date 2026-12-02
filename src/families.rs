//! Le famiglie dal portale: se l'ente lo consente, chi non ha un account si registra da solo (nome,
//! cognome, email) e riceve il link per scegliere la password, lo stesso degli inviti, che prova
//! anche che l'email è sua; poi aggiunge i figli minorenni, di cui diventa tutore, e invita l'altro
//! genitore, che riceve a sua volta il link. Un figlio già in anagrafica (stesso codice fiscale) non
//! si collega da qui: lo collega la segreteria, perché il codice fiscale non prova la parentela.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use chrono::{Months, NaiveDate};
use laravel::db::{self, col, values};
use laravel::model::create;
use laravel::prelude::Valid;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::http::handlers::guardianships::Created;
use crate::http::handlers::persons::{PersonInput, Sex};
use crate::models::{Account, GuardianKind, Guardianship, Person};
use crate::permissions::STRUCTURE_MANAGE;
use crate::recovery::{invite_person, origin, remind};
use crate::tenancy::Tenant;

#[derive(Deserialize, utoipa::ToSchema)]
pub struct FamilySignupSetting {
    pub enabled: bool,
}

/// Accende o spegne la registrazione delle famiglie dal portale. Permesso `structure.manage`.
#[utoipa::path(put, path = "/tenant/family-signup", tag = "portal", request_body = FamilySignupSetting,
    security(("session" = [])), responses((status = 204), (status = 403, body = ErrorBody)))]
pub async fn set_signup(
    current: CurrentAccount,
    Json(s): Json<FamilySignupSetting>,
) -> Result<StatusCode, AppError> {
    current.require(STRUCTURE_MANAGE).await?;
    db::table("platform.tenant")
        .filter(col("id").eq(current.tenant.id))
        .update(values! { family_signup: s.enabled })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Moduli che si possono togliere dal menu, se l'ente non li usa.
pub const MODULES: [&str; 13] = [
    "members",
    "groups",
    "register",
    "bookings",
    "inventory",
    "staff",
    "safeguarding",
    "dunning",
    "bank",
    "cash",
    "section_revenue",
    "invoicing",
    "integrations",
];

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ModulesSetting {
    /// Moduli nascosti dal menu; vuoto = tutti visibili.
    pub hidden: Vec<String>,
}

/// Nasconde dal menu del gestionale i moduli che l'ente non usa. Le pagine e le API restano:
/// è ordine, non un permesso. Permesso `structure.manage`.
#[utoipa::path(put, path = "/tenant/modules", tag = "structure", request_body = ModulesSetting,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`structure.module_unknown`"),
              (status = 403, body = ErrorBody)))]
pub async fn set_modules(
    current: CurrentAccount,
    Json(s): Json<ModulesSetting>,
) -> Result<StatusCode, AppError> {
    if s.hidden.iter().any(|m| !MODULES.contains(&m.as_str())) {
        return Err(AppError::ModuleUnknown);
    }
    current.require(STRUCTURE_MANAGE).await?;
    // SQL: `hidden_modules` è un array di testo, che i valori del query builder non legano
    crate::sql::query("update platform.tenant set hidden_modules = $2 where id = $1")
        .bind(current.tenant.id)
        .bind(&s.hidden)
        .exec()
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct FamilySignup {
    #[validate(required.message("person.name_required"))]
    pub first_name: String,
    #[validate(required.message("person.name_required"))]
    pub last_name: String,
    pub email: String,
}

/// Nome, cognome ed email controllati come nella scheda della persona.
pub(crate) fn adult(
    first_name: String,
    last_name: String,
    email: String,
) -> Result<PersonInput, AppError> {
    let input = crate::actions::persons::validate(
        PersonInput {
            first_name,
            last_name,
            email: Some(email),
            ..Default::default()
        },
        crate::tenancy::today_offline(),
    )?;
    if input.email.is_none() {
        return Err(AppError::EmailInvalid);
    }
    Ok(input)
}

/// La persona con questa email, nome e cognome; se manca nasce. Così chi la segreteria ha già in
/// anagrafica ritrova la sua scheda, e un'email di famiglia condivisa non confonde le persone.
pub(crate) async fn person_for(p: PersonInput) -> Result<Uuid, AppError> {
    let (email, first, last) = (p.email.as_deref(), &p.first_name, &p.last_name);
    let found = Person::query()
        .filter(db::raw!(
            "lower(email) = lower({email}) and lower(first_name) = lower({first})
             and lower(last_name) = lower({last})"
        ))
        .filter(Person::deleted_at.is_null() & Person::merged_into_person_id.is_null())
        .order_by(Person::created_at)
        .value(Person::id)
        .await?;
    if let Some(id) = found {
        return Ok(id);
    }
    let id = crate::actions::persons::insert(p).await?;
    events::emit("person.created", "person", id, json!({"channel": "portal"})).await?;
    Ok(id)
}

/// Registrazione di una famiglia, senza accesso: arriva per email il link per scegliere la password
/// (o, a chi ha già un account, un link di accesso). Risponde sempre 204, così non rivela chi ha
/// già un account. 404 se l'ente non la consente.
#[utoipa::path(post, path = "/public/family-signup", tag = "portal", request_body = FamilySignup,
    responses((status = 204), (status = 400, body = ErrorBody, description = "`person.name_required`, `person.email_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: l'ente non accetta registrazioni")))]
pub async fn signup(
    State(state): State<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Valid(r): Valid<FamilySignup>,
) -> Result<StatusCode, AppError> {
    if !tenant.family_signup {
        return Err(AppError::NotFound);
    }
    let input = adult(r.first_name, r.last_name, r.email)?;
    let email = input.email.clone().unwrap_or_default();
    let origin = origin(&headers, state.secure_cookies);
    let account = Account::query()
        .filter(email_is(&email))
        .first()
        .await?
        .map(|a| (a.id, a.person_id, a.status));
    match account {
        Some((id, _, status)) if status == "active" => remind(&tenant, id, &origin).await?,
        Some((_, person, status)) if status == "invited" => {
            invite_person(&tenant, person, &email, &origin).await?;
        }
        // account sospeso o chiuso: decide la segreteria
        Some(_) => {}
        None => {
            let person = person_for(input).await?;
            invite_person(&tenant, person, &email, &origin).await?;
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NewChild {
    pub first_name: String,
    pub last_name: String,
    pub birth_date: NaiveDate,
    /// Facoltativo; se c'è deve tornare con data di nascita e sesso.
    pub tax_code: Option<String>,
    pub sex: Option<Sex>,
}

/// L'account con questa email, senza badare alle maiuscole.
fn email_is(email: &str) -> db::Condition {
    db::raw!("lower(email) = lower({email})").into()
}

/// Nuova tutela da genitore, con tutti i permessi.
async fn parent_of(guardian: Uuid, ward: Uuid) -> Result<Uuid, AppError> {
    let id = create!(Guardianship {
        guardian_id: guardian,
        ward_id: ward,
        kind: GuardianKind::Parent,
        can_view: true,
        can_enroll: true,
        can_pay: true,
        receives_communications: true,
        can_sign: true,
    })
    .await
    .map_err(|e| match crate::sql::constraint(&e) {
        Some("guardianship_active") => AppError::GuardianshipExists,
        _ => e.into(),
    })?
    .id;
    events::emit(
        "guardianship.created",
        "guardianship",
        id,
        json!({"guardian_id": guardian, "ward_id": ward, "channel": "portal"}),
    )
    .await?;
    Ok(id)
}

/// Aggiunge un figlio minorenne: nasce la sua scheda e chi accede ne diventa genitore con tutti i
/// permessi. Un codice fiscale già in anagrafica risponde `person.tax_code_taken`: quel figlio lo
/// collega la segreteria. Basta l'accesso.
#[utoipa::path(post, path = "/portal/children", tag = "portal", request_body = NewChild,
    security(("session" = [])),
    responses((status = 201, body = Created),
              (status = 400, body = ErrorBody, description = "`family.not_minor`, `person.name_required`, `person.tax_code_invalid`, `person.tax_code_mismatch`"),
              (status = 409, body = ErrorBody, description = "`person.tax_code_taken`")))]
pub async fn add_child(
    current: CurrentAccount,
    Json(c): Json<NewChild>,
) -> Result<(StatusCode, Json<Created>), AppError> {
    let today = crate::tenancy::today_offline();
    let adult_from = today.checked_sub_months(Months::new(18 * 12));
    if c.birth_date > today || adult_from.is_some_and(|d| c.birth_date <= d) {
        return Err(AppError::FamilyNotMinor);
    }
    let input = crate::actions::persons::validate(
        PersonInput {
            first_name: c.first_name,
            last_name: c.last_name,
            birth_date: Some(crate::support::time::from_naive(c.birth_date)),
            tax_code: c.tax_code,
            sex: c.sex,
            ..Default::default()
        },
        today,
    )?;
    let child = crate::actions::persons::insert(input).await?;
    events::emit(
        "person.created",
        "person",
        child,
        json!({"channel": "portal"}),
    )
    .await?;
    parent_of(current.person_id, child).await?;
    Ok((StatusCode::CREATED, Json(Created { id: child })))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CoGuardianInput {
    #[validate(required.message("person.name_required"))]
    pub first_name: String,
    #[validate(required.message("person.name_required"))]
    pub last_name: String,
    pub email: String,
}

/// Invita l'altro genitore di un figlio: diventa suo tutore con tutti i permessi e riceve il link per
/// scegliere la password (se ha già un account, ritrova il figlio al prossimo accesso). Lo può fare
/// chi ne è tutore; la segreteria vede e può cambiare la tutela come tutte le altre.
#[utoipa::path(post, path = "/portal/people/{person}/guardians", tag = "portal", params(("person" = Uuid, Path)),
    request_body = CoGuardianInput, security(("session" = [])),
    responses((status = 201, body = Created),
              (status = 400, body = ErrorBody, description = "`person.name_required`, `person.email_invalid`, `guardianship.self`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`: la tutela di chi invita è limitata"),
              (status = 404, body = ErrorBody, description = "`not_found`: non è un figlio di chi accede"),
              (status = 409, body = ErrorBody, description = "`guardianship.exists`")))]
pub async fn invite_guardian(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(ward): Path<Uuid>,
    Valid(g): Valid<CoGuardianInput>,
) -> Result<(StatusCode, Json<Created>), AppError> {
    let input = adult(g.first_name, g.last_name, g.email)?;
    let email = input.email.clone().unwrap_or_default();
    let child = crate::portal::visible(current.person_id, ward).await?;
    if child.relation != "ward" {
        return Err(AppError::NotFound);
    }
    // il nuovo tutore ha tutti i permessi: invita solo chi li ha già (una tutela limitata non si allarga)
    let today = crate::support::time::from_naive(crate::tenancy::today().await?);
    let full = Guardianship::query()
        .filter(Guardianship::guardian_id.eq(current.person_id))
        .filter(Guardianship::ward_id.eq(ward))
        .filter(
            Guardianship::can_sign.eq(true)
                & Guardianship::can_enroll.eq(true)
                & Guardianship::can_pay.eq(true),
        )
        .filter(Guardianship::valid_from.le(today))
        .filter(Guardianship::valid_to.is_null() | Guardianship::valid_to.ge(today))
        .exists()
        .await?;
    if !full {
        return Err(AppError::Forbidden("guardianship.limited"));
    }
    let guardian = person_for(input).await?;
    if guardian == current.person_id || guardian == ward {
        return Err(AppError::GuardianshipSelf);
    }
    let id = parent_of(guardian, ward).await?;
    let has_account = Account::query()
        .filter(Account::person_id.eq(guardian))
        .exists()
        .await?;
    let taken = Account::query().filter(email_is(&email)).exists().await?;
    // l'email di un altro account non si riusa: la tutela resta, l'accesso lo dà la segreteria
    if has_account || !taken {
        let origin = origin(&headers, state.secure_cookies);
        invite_person(&current.tenant, guardian, &email, &origin).await?;
    }
    Ok((StatusCode::CREATED, Json(Created { id })))
}
