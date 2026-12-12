//! Tipi di tessera di ogni entità: periodo, durata, categorie dei soci e modo di ammissione.

use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::memberships::{conflict, slug_ok};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::memberships::Saved;
use crate::membership;
use crate::models::MembershipPolicy;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct MembershipType {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub code: String,
    pub name: String,
    /// `fixed` o `rolling`.
    pub period_kind: String,
    pub duration_months: i32,
    /// Mese-giorno, es. `01-01`.
    pub fixed_start: Option<String>,
    /// Mese-giorno da cui la quota copre anche il periodo dopo, es. `10-01`.
    pub rollover_day: Option<String>,
    /// Categorie dei soci, nell'ordine; la prima è la proposta.
    #[schema(value_type = Vec<Category>)]
    pub categories: Value,
    /// Codici delle categorie dei soci minorenni: al compimento dei 18 anni si propone `adult_category`.
    #[sqlx(json)]
    pub minor_categories: Vec<String>,
    pub adult_category: Option<String>,
    /// `board_resolution`, `on_payment_with_ratification`, `delegated`.
    pub admission_mode: String,
    pub active: bool,
    /// Quota annuale proposta quando si registra il pagamento; assente = da scrivere ogni volta.
    pub fee_cents: Option<i64>,
    /// L'entità del tipo ammette altri enti come soci (col rappresentante).
    pub admits_entity_members: bool,
    /// Firme dei tutori sulla domanda di un minore: `one` (basta un tutore),
    /// `one_with_declaration` (uno che dichiara l'accordo dell'altro), `both`.
    pub guardian_signature_rule: String,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct MembershipTypeInput {
    pub legal_entity_id: Uuid,
    pub code: String,
    pub name: String,
    pub period_kind: String,
    pub duration_months: i32,
    pub fixed_start: Option<String>,
    pub rollover_day: Option<String>,
    #[serde(default)]
    pub categories: Vec<Category>,
    #[serde(default)]
    pub minor_categories: Vec<String>,
    pub adult_category: Option<String>,
    pub admission_mode: String,
    #[serde(default = "crate::support::yes")]
    pub active: bool,
    #[serde(default)]
    pub fee_cents: Option<i64>,
    /// Assente = `one`.
    #[serde(default)]
    pub guardian_signature_rule: Option<String>,
}

/// Categoria di un tipo di tessera: il codice resta sui soci, il nome si mostra.
#[laravel::input]
#[derive(Serialize, utoipa::ToSchema)]
pub struct Category {
    pub code: String,
    pub name: String,
}

const TYPE_COLUMNS: &str = "id, legal_entity_id, code,
    coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1)) as name,
    period_kind, duration_months,
    fixed_start, rollover_day,
    (select coalesce(jsonb_agg(jsonb_build_object('code', c, 'name', coalesce(category_names ->> c, c)) order by o), '[]')
       from jsonb_array_elements_text(categories) with ordinality u(c, o)) as categories, minor_categories, adult_category, admission_mode, active, fee_cents,
    (select e.admits_entity_members from legal_entity e where e.id = membership_type.legal_entity_id) as admits_entity_members,
    guardian_signature_rule";

/// Tipi di tessera di tutte le entità. Permesso `person.read`.
#[utoipa::path(get, path = "/membership-types", tag = "members", security(("session" = [])),
    responses((status = 200, body = Vec<MembershipType>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<MembershipType>>> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    // SQL: durata da un `interval`, categorie da un jsonb con `jsonb_array_elements_text … with ordinality`
    let rows = crate::sql::query_built(&format!(
        "select {TYPE_COLUMNS} from membership_type order by not active, name"
    ))
    .bind(&current.tenant.default_locale)
    .all()
    .await?;
    Ok(Json(rows))
}

/// Codice del tipo, codici delle categorie e mappa codice → nome.
fn check_type(t: &MembershipTypeInput) -> Result<(String, Vec<String>, Value), AppError> {
    let code = t.code.trim().to_lowercase();
    if !slug_ok(&code) {
        return Err(AppError::CodeInvalid);
    }
    if t.name.trim().is_empty() {
        return Err(AppError::NameRequired);
    }
    let rule = t.guardian_signature_rule.as_deref().unwrap_or("one");
    if !(1..=120).contains(&t.duration_months) || !crate::actions::signatures::RULES.contains(&rule)
    {
        return Err(AppError::MembershipInvalid);
    }
    let mut codes: Vec<String> = Vec::new();
    let mut names = serde_json::Map::new();
    for c in &t.categories {
        let (c_code, c_name) = (c.code.trim(), c.name.trim());
        if c_code.is_empty() || codes.iter().any(|x| x == c_code) {
            return Err(AppError::MembershipInvalid);
        }
        names.insert(
            c_code.to_owned(),
            Value::from(if c_name.is_empty() { c_code } else { c_name }),
        );
        codes.push(c_code.to_owned());
    }
    // minorenni e categoria a 18 anni vanno scelti fra le categorie del tipo
    let known = |c: &String| codes.is_empty() || codes.contains(c);
    let adult = t.adult_category.as_ref().filter(|c| !c.is_empty());
    if !t.minor_categories.iter().all(known) || !adult.is_none_or(known) {
        return Err(AppError::MembershipInvalid);
    }
    Ok((code, codes, Value::Object(names)))
}

async fn save_type(
    current: &CurrentAccount,
    id: Option<Uuid>,
    t: &MembershipTypeInput,
) -> Result<Uuid, AppError> {
    let (code, codes, names) = check_type(t)?;
    let sql = match id {
        None => {
            "insert into membership_type (legal_entity_id, code, name_i18n, period_kind, duration_months, fixed_start,
                    rollover_day, categories, admission_mode, active, minor_categories, adult_category, fee_cents,
                    category_names, guardian_signature_rule)
             values ($2, $3, jsonb_build_object($4::text, $5::text), $6, $7, $8, $9, $10, $11, $12,
                     $13, $14, $15, $16, $17)
             returning id"
        }
        Some(_) => {
            "update membership_type set legal_entity_id = $2, code = $3,
                    name_i18n = name_i18n || jsonb_build_object($4::text, $5::text), period_kind = $6,
                    duration_months = $7, fixed_start = $8, rollover_day = $9,
                    categories = $10, admission_mode = $11, active = $12, minor_categories = $13, adult_category = $14,
                    fee_cents = $15, category_names = $16, guardian_signature_rule = $17
             where id = $1 returning id"
        }
    };
    // SQL: colonne jsonb e nome che si fonde nel jsonb della lingua
    crate::sql::query_built(sql)
        .bind(id)
        .bind(t.legal_entity_id)
        .bind(code)
        .bind(&current.tenant.default_locale)
        .bind(t.name.trim())
        .bind(&t.period_kind)
        .bind(t.duration_months)
        .bind(t.fixed_start.as_deref().filter(|s| !s.is_empty()))
        .bind(t.rollover_day.as_deref().filter(|s| !s.is_empty()))
        .bind(serde_json::json!(codes))
        .bind(&t.admission_mode)
        .bind(t.active)
        .bind(serde_json::json!(t.minor_categories))
        .bind(t.adult_category.as_deref().filter(|c| !c.is_empty()))
        .bind(t.fee_cents)
        .bind(names)
        .bind(t.guardian_signature_rule.as_deref().unwrap_or("one"))
        .scalar_optional()
        .await
        .map_err(conflict)?
        .ok_or(AppError::NotFound)
}

/// Nuovo tipo di tessera. Permesso `structure.manage`.
#[utoipa::path(post, path = "/membership-types", tag = "members", request_body = MembershipTypeInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`membership.invalid`, `structure.code_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(t): Valid<MembershipTypeInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(MembershipPolicy::manage, ()).await?;
    let id = save_type(&current, None, &t).await?;
    Ok(Created(Saved { id }))
}

/// Modifica un tipo di tessera. Permesso `structure.manage`.
#[utoipa::path(put, path = "/membership-types/{membership_type}", tag = "members", params(("membership_type" = Uuid, Path)),
    request_body = MembershipTypeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(t): Valid<MembershipTypeInput>,
) -> laravel::Result<NoContent> {
    current.authorize(MembershipPolicy::manage, ()).await?;
    save_type(&current, Some(id), &t).await?;
    let today = crate::tenancy::today().await?;
    membership::recompute(None, today, "modifica del tipo di tessera").await?;
    Ok(NoContent)
}
