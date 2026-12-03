//! Cariche: nomina e chiusura, coi ruoli del gestionale che concedono e il passaggio di consegne.

use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::db::{self, values};
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::governance::ensure_defaults;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, GovernancePolicy};
use crate::support::time::from_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OfficeInput {
    pub body_id: Uuid,
    pub person_id: Uuid,
    pub role: String,
    #[schema(value_type = Option<NaiveDate>)]
    pub starts_on: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<NaiveDate>)]
    pub term_ends_on: Option<laravel::time::civil::Date>,
    /// Chi l'ha eletto o nominato, es. «Assemblea dei soci del 12/04/2025».
    #[serde(default)]
    pub appointed_by: Option<String>,
    /// Compenso annuo in centesimi; 0 = a titolo gratuito.
    #[serde(default)]
    pub compensation_cents: Option<i64>,
}

/// Nomina in una carica. Permesso `governance.manage`.
#[utoipa::path(post, path = "/offices", tag = "governance", request_body = OfficeInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(o): Valid<OfficeInput>,
) -> laravel::Result<Created<Saved>> {
    let starts = o
        .starts_on
        .unwrap_or_else(|| from_naive(crate::tenancy::today_offline()));
    if o.term_ends_on.is_some_and(|t| t < starts) {
        return Err(
            AppError::GovernanceInvalid("fine del mandato prima dell'inizio".into()).into(),
        );
    }
    if o.compensation_cents.is_some_and(|c| c < 0) {
        return Err(AppError::GovernanceInvalid("compenso".into()).into());
    }
    current.authorize(GovernancePolicy::manage, ()).await?;
    ensure_defaults(&current.tenant.default_locale).await?;
    if !crate::actions::inventory::in_list("office_roles", &o.role).await? {
        return Err(AppError::GovernanceInvalid("carica fuori dall'elenco".into()).into());
    }
    let id = create!(models::Office {
        body_id: o.body_id,
        person_id: o.person_id,
        role: &o.role,
        starts_on: starts,
        term_ends_on: o.term_ends_on,
        appointed_by: o
            .appointed_by
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        compensation_cents: o.compensation_cents,
    })
    .await?
    .id;
    grant_roles(id).await?;
    Ok(Created(Saved { id }))
}

/// I ruoli che la carica concede all'account della persona, fino a fine mandato. Senza account,
/// un incarico ricorda di invitarla.
async fn grant_roles(office: Uuid) -> Result<(), AppError> {
    // SQL: `insert … select` con le chiavi dei ruoli dall'array jsonb (`jsonb_array_elements_text`)
    let granted = crate::sql::query(
        "insert into role_assignment (account_id, role_id, valid_from, valid_to, office_id, note)
         select a.id, r.id, o.starts_on, coalesce(o.ended_on, o.term_ends_on), o.id, 'Carica'
         from office o
         join option_list l on l.tenant_id = o.tenant_id and l.code = 'office_roles'
         join option_item i on i.tenant_id = l.tenant_id and i.option_list_id = l.id and i.code = o.role
         cross join lateral jsonb_array_elements_text(coalesce(i.attrs -> 'grants_roles', '[]')) g(key)
         join role r on r.tenant_id = o.tenant_id and r.key = g.key
         join account a on a.tenant_id = o.tenant_id and a.person_id = o.person_id and a.status <> 'disabled'
         where o.id = $1",
    )
    .bind(office).exec()
    .await?;
    if granted == 0 {
        // SQL: `insert … select` del titolo con il nome, solo se la carica concede ruoli
        crate::sql::query(
            "insert into task (title, assignee_person_id, office_id, item_code)
             select 'Invitare ' || p.first_name || ' ' || p.last_name || ' nel gestionale per i ruoli della carica', null, o.id, 'invite'
             from office o join person p on p.tenant_id = o.tenant_id and p.id = o.person_id
             join option_list l on l.tenant_id = o.tenant_id and l.code = 'office_roles'
             join option_item i on i.tenant_id = l.tenant_id and i.option_list_id = l.id and i.code = o.role
             where o.id = $1 and jsonb_array_length(coalesce(i.attrs -> 'grants_roles', '[]')) > 0
             on conflict (tenant_id, office_id, item_code) do nothing",
        )
        .bind(office).exec()
        .await?;
    }
    Ok(())
}

/// Le voci del passaggio di consegne quando una carica finisce.
const HANDOVER: [(&str, &str); 6] = [
    ("roles", "Ruoli e accessi del gestionale"),
    ("signature", "Firma nei documenti"),
    (
        "payment_provider_kyc",
        "Referente del provider di pagamento e verifica dell'identità",
    ),
    ("service_email", "Email di servizio"),
    ("domains", "Domini"),
    ("integration_credentials", "Credenziali delle integrazioni"),
];

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OfficeEnd {
    #[schema(value_type = NaiveDate)]
    pub ended_on: laravel::time::civil::Date,
    pub end_reason: Option<String>,
}

/// Chiude una carica (dimissioni, fine mandato). Permesso `governance.manage`.
#[utoipa::path(post, path = "/offices/{office}/end", tag = "governance", params(("office" = Uuid, Path)),
    request_body = OfficeEnd, security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn end(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(e): Valid<OfficeEnd>,
) -> laravel::Result<NoContent> {
    current.authorize(GovernancePolicy::manage, ()).await?;
    use models::Office;
    let ended = e.ended_on;
    let done = update!(Office::query()
        .filter(Office::id.eq(id) & Office::ended_on.is_null() & Office::starts_on.le(ended)) {
        ended_on: ended,
        end_reason: e.end_reason.as_deref().map(str::trim).filter(|r| !r.is_empty()),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    // i ruoli concessi dalla carica finiscono con lei
    models::RoleAssignment::query()
        .filter(models::RoleAssignment::office_id.eq(id))
        .update_values(values! {
            valid_to: db::raw!("greatest(valid_from, least(coalesce(valid_to, {ended}), {ended}))"),
        })
        .await?;
    // le voci che ci sono già restano (`on conflict do nothing`)
    let handover: Vec<_> = HANDOVER
        .iter()
        .map(|(code, title)| values! { title: *title, office_id: id, item_code: *code })
        .collect();
    db::table("task").insert_or_ignore(handover).await?;
    Ok(NoContent)
}
