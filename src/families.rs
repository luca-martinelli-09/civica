//! Le famiglie dal portale: se l'ente lo consente, chi non ha un account si registra da solo (nome,
//! cognome, email) e riceve il link per scegliere la password, lo stesso degli inviti, che prova
//! anche che l'email è sua; poi aggiunge i figli minorenni, di cui diventa tutore, e invita l'altro
//! genitore, che riceve a sua volta il link. Un figlio già in anagrafica (stesso codice fiscale) non
//! si collega da qui: lo collega la segreteria, perché il codice fiscale non prova la parentela.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use chrono::{Months, NaiveDate};
use serde::Deserialize;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::guardianships::Created;
use crate::permissions::STRUCTURE_MANAGE;
use crate::persons::{PersonInput, Sex};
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(s): Json<FamilySignupSetting>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    sqlx::query("update platform.tenant set family_signup = $2 where id = $1")
        .bind(current.tenant.id)
        .bind(s.enabled)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(s): Json<ModulesSetting>,
) -> Result<StatusCode, AppError> {
    if s.hidden.iter().any(|m| !MODULES.contains(&m.as_str())) {
        return Err(AppError::ModuleUnknown);
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    sqlx::query("update platform.tenant set hidden_modules = $2 where id = $1")
        .bind(current.tenant.id)
        .bind(&s.hidden)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct FamilySignup {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
}

/// Nome, cognome ed email controllati come nella scheda della persona.
pub(crate) fn adult(
    first_name: String,
    last_name: String,
    email: String,
) -> Result<PersonInput, AppError> {
    let input = crate::persons::validate(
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
pub(crate) async fn person_for(conn: &mut PgConnection, p: PersonInput) -> Result<Uuid, AppError> {
    let found: Option<Uuid> = sqlx::query_scalar(
        "select id from person
         where lower(email) = lower($1) and lower(first_name) = lower($2) and lower(last_name) = lower($3)
           and deleted_at is null and merged_into_person_id is null
         order by created_at limit 1",
    )
    .bind(&p.email)
    .bind(&p.first_name)
    .bind(&p.last_name)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(id) = found {
        return Ok(id);
    }
    let id = crate::persons::insert(&mut *conn, p).await?;
    events::emit(
        conn,
        "person.created",
        "person",
        id,
        json!({"channel": "portal"}),
    )
    .await?;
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
    Json(r): Json<FamilySignup>,
) -> Result<StatusCode, AppError> {
    if !tenant.family_signup {
        return Err(AppError::NotFound);
    }
    let input = adult(r.first_name, r.last_name, r.email)?;
    let email = input.email.clone().unwrap_or_default();
    let origin = origin(&headers, state.secure_cookies);
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let account: Option<(Uuid, Uuid, String)> =
        sqlx::query_as("select id, person_id, status from account where lower(email) = lower($1)")
            .bind(&email)
            .fetch_optional(&mut *tx)
            .await?;
    match account {
        Some((id, _, status)) if status == "active" => {
            remind(&mut tx, &tenant, id, &origin).await?
        }
        Some((_, person, status)) if status == "invited" => {
            invite_person(&mut tx, &tenant, person, &email, &origin).await?;
        }
        // account sospeso o chiuso: decide la segreteria
        Some(_) => {}
        None => {
            let person = person_for(&mut tx, input).await?;
            invite_person(&mut tx, &tenant, person, &email, &origin).await?;
        }
    }
    tx.commit().await?;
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

/// Nuova tutela da genitore, con tutti i permessi.
async fn parent_of(conn: &mut PgConnection, guardian: Uuid, ward: Uuid) -> Result<Uuid, AppError> {
    let id: Uuid = sqlx::query_scalar(
        "insert into guardianship (guardian_id, ward_id, kind, can_view, can_enroll, can_pay,
                                   receives_communications, can_sign)
         values ($1, $2, 'parent', true, true, true, true, true) returning id",
    )
    .bind(guardian)
    .bind(ward)
    .fetch_one(&mut *conn)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.constraint() == Some("guardianship_active") => {
            AppError::GuardianshipExists
        }
        _ => e.into(),
    })?;
    events::emit(
        conn,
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(c): Json<NewChild>,
) -> Result<(StatusCode, Json<Created>), AppError> {
    let today = crate::tenancy::today_offline();
    let adult_from = today.checked_sub_months(Months::new(18 * 12));
    if c.birth_date > today || adult_from.is_some_and(|d| c.birth_date <= d) {
        return Err(AppError::FamilyNotMinor);
    }
    let input = crate::persons::validate(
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
    let mut tx = current.begin(&state.pool).await?;
    let child = crate::persons::insert(&mut tx, input).await?;
    events::emit(
        &mut tx,
        "person.created",
        "person",
        child,
        json!({"channel": "portal"}),
    )
    .await?;
    parent_of(&mut tx, current.person_id, child).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Created { id: child })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CoGuardianInput {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
}

/// Invita l'altro genitore di un figlio: diventa suo tutore con tutti i permessi e riceve il link per
/// scegliere la password (se ha già un account, ritrova il figlio al prossimo accesso). Lo può fare
/// chi ne è tutore; la segreteria vede e può cambiare la tutela come tutte le altre.
#[utoipa::path(post, path = "/portal/people/{id}/guardians", tag = "portal", params(("id" = Uuid, Path)),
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
    Json(g): Json<CoGuardianInput>,
) -> Result<(StatusCode, Json<Created>), AppError> {
    let input = adult(g.first_name, g.last_name, g.email)?;
    let email = input.email.clone().unwrap_or_default();
    let mut tx = current.begin(&state.pool).await?;
    let child = crate::portal::visible(&mut tx, current.person_id, ward).await?;
    if child.relation != "ward" {
        return Err(AppError::NotFound);
    }
    // il nuovo tutore ha tutti i permessi: invita solo chi li ha già (una tutela limitata non si allarga)
    let full: bool = sqlx::query_scalar(
        "select exists (select 1 from guardianship where guardian_id = $1 and ward_id = $2
                        and can_sign and can_enroll and can_pay
                        and valid_from <= current_date and (valid_to is null or valid_to >= current_date))",
    )
    .bind(current.person_id)
    .bind(ward)
    .fetch_one(&mut *tx)
    .await?;
    if !full {
        return Err(AppError::Forbidden("guardianship.limited"));
    }
    let guardian = person_for(&mut tx, input).await?;
    if guardian == current.person_id || guardian == ward {
        return Err(AppError::GuardianshipSelf);
    }
    let id = parent_of(&mut tx, guardian, ward).await?;
    let has_account: bool =
        sqlx::query_scalar("select exists (select 1 from account where person_id = $1)")
            .bind(guardian)
            .fetch_one(&mut *tx)
            .await?;
    let taken: bool =
        sqlx::query_scalar("select exists (select 1 from account where lower(email) = lower($1))")
            .bind(&email)
            .fetch_one(&mut *tx)
            .await?;
    // l'email di un altro account non si riusa: la tutela resta, l'accesso lo dà la segreteria
    if has_account || !taken {
        let origin = origin(&headers, state.secure_cookies);
        invite_person(&mut tx, &current.tenant, guardian, &email, &origin).await?;
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(Created { id })))
}
