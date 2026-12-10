//! Addebiti della persona: elenco con le rate e addebito a mano.

use crate::http::Valid;
use chrono::Datelike;
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use laravel::db::{self, col};
use laravel::model::create;

use crate::actions::charges::{Charge, list};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};
use crate::support::time::{from_naive, to_naive};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ManualCharge {
    pub legal_entity_id: Uuid,
    /// Sezione (centro di costo); assente = l'ente.
    #[serde(default)]
    pub section_id: Option<Uuid>,
    /// Cosa si paga, come compare sulla ricevuta.
    pub description: String,
    pub amount_cents: i64,
    /// Voce d'entrata dell'ente (codice); in alternativa `revenue_nature`.
    #[serde(default)]
    pub revenue_category: Option<String>,
    #[serde(default)]
    pub revenue_nature: Option<String>,
    /// Scadenza della rata unica; assente = oggi.
    #[serde(default)]
    #[schema(value_type = Option<NaiveDate>)]
    pub due_on: Option<laravel::time::civil::Date>,
}

/// Addebito a mano, fuori da un'offerta (un libro di spartiti, un rimborso spese): una rata sola,
/// che poi si incassa e si riceve come le altre. Permesso `payment.record`.
#[utoipa::path(post, path = "/persons/{person}/charges", tag = "money", params(("person" = Uuid, Path)),
    request_body = ManualCharge, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved),
              (status = 400, body = ErrorBody, description = "`payment.invalid`")))]
pub async fn store(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(c): Valid<ManualCharge>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    manual(current, Some(person), None, c).await
}

/// L'addebito a mano a una persona o a un ente.
pub(crate) async fn manual(
    current: CurrentAccount,
    person: Option<Uuid>,
    organization: Option<Uuid>,
    c: ManualCharge,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    let description = c.description.trim();
    if description.is_empty() || description.chars().count() > 200 || c.amount_cents <= 0 {
        return Err(AppError::PaymentInvalid("descrizione e importo".into()).into());
    }
    if c.revenue_category.is_some() == c.revenue_nature.is_some() {
        return Err(
            AppError::PaymentInvalid("serve una voce d'entrata o una natura".into()).into(),
        );
    }
    current.authorize(PaymentPolicy::record, ()).await?;
    let due = match c.due_on.map(to_naive) {
        Some(d) => d,
        None => crate::tenancy::today().await?,
    };
    let category: Option<Uuid> = match &c.revenue_category {
        Some(code) => Some(
            db::table("revenue_category")
                .filter(col("code").eq(code.as_str()))
                .value("id")
                .await?
                .ok_or_else(|| AppError::PaymentInvalid(format!("voce d'entrata {code}")))?,
        ),
        None => None,
    };
    let id = create!(models::Charge {
        legal_entity_id: c.legal_entity_id,
        section_id: c.section_id,
        person_id: person,
        organization_id: organization,
        source: "manual",
        description,
        fiscal_year: due.year() as i16,
        list_amount_cents: c.amount_cents,
        revenue_category_id: category,
        revenue_nature_code: c.revenue_nature.clone(),
        created_by_account_id: current.id,
    })
    .await
    .map_err(|e| {
        if laravel::db::is_foreign_key_violation(&e) {
            AppError::PaymentInvalid("entità, sezione, soggetto o natura".into())
        } else {
            e.into()
        }
    })?
    .id;
    create!(models::Installment {
        charge_id: id,
        seq: 1_i16,
        due_date: from_naive(due),
        amount_cents: c.amount_cents,
    })
    .await?;
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}

/// Addebiti della persona con le loro rate. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/charges", tag = "money", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Charge>)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<Charge>>> {
    let person = person.id;
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = list(person, &current.tenant.default_locale).await?;
    Ok(Json(rows))
}
