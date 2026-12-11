//! Il decesso di una persona: account disattivato, ruoli e tutele in cui è tutore chiusi, nessuna
//! comunicazione. È un'operazione che si annulla insieme (`undo_operation`).

use crate::http::Valid;
use laravel::db::{self, col, values};
use laravel::http::NoContent;
use laravel::model::{create, update};
use laravel::prelude::Params;
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{Account, EndReason, Guardianship, Person, PersonNote};
use crate::permissions::PERSON_SET_DECEASED;
use crate::sql::Fetch as _;
use crate::support::time::{from_naive, to_naive};
use crate::tenancy::start_operation;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct Deceased {
    #[schema(value_type = NaiveDate)]
    pub deceased_on: laravel::time::civil::Date,
}

/// Registra il decesso: account disattivato, ruoli e tutele in cui è tutore chiusi, nessuna
/// comunicazione; per ogni minore rimasto senza quel tutore una nota fissata alla segreteria.
/// Annullabile. Permesso `person.set_deceased`.
#[utoipa::path(post, path = "/persons/{person}/deceased", tag = "persons", params(("person" = Uuid, Path)),
    request_body = Deceased, security(("session" = [])),
    responses((status = 204, description = "Registrato"),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`: data futura"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
// la persona si legge bloccata e solo se viva e non nel cestino: niente binding del modello
pub async fn store(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(req): Valid<Deceased>,
) -> laravel::Result<NoContent> {
    let deceased_on = to_naive(req.deceased_on);
    if deceased_on > crate::tenancy::today_offline() {
        return Err(AppError::DatesInvalid.into());
    }
    current.require(PERSON_SET_DECEASED).await?;
    let operation = start_operation().await?;
    let mut deceased = Person::query()
        .filter(Person::id.eq(person))
        .filter(Person::deceased_on.is_null() & Person::deleted_at.is_null())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    update!(deceased {
        deceased_on: req.deceased_on,
    })
    .await?;
    let name = format!("{} {}", deceased.first_name, deceased.last_name);
    let today = from_naive(crate::tenancy::today().await?);
    let mut wards = Vec::new();
    for mut guardianship in Guardianship::query()
        .filter(Guardianship::guardian_id.eq(person) & Guardianship::is_open())
        .get()
        .await?
    {
        let valid_to = today.max(guardianship.valid_from);
        update!(guardianship {
            valid_to,
            end_reason: EndReason::Death,
        })
        .await?;
        wards.push(guardianship.ward_id);
    }
    let note = crate::i18n::t(
        &current.tenant.default_locale,
        "notice-guardian-deceased",
        &[
            ("name", &name),
            ("date", &deceased_on.format("%d/%m/%Y").to_string()),
        ],
    );
    let minors = Person::query()
        .filter(Person::id.is_in(&wards))
        .filter(db::raw!(
            "birth_date is null or birth_date > (now() at time zone 'Europe/Rome')::date - interval '18 years'"
        ))
        .pluck(Person::id)
        .await?;
    for minor in minors {
        create!(PersonNote {
            person_id: Some(minor),
            body: &note,
            pinned: true,
        })
        .await?;
    }
    update!(Account::query()
        .filter(Account::person_id.eq(person) & Account::status.ne("disabled")) {
        status: "disabled",
    })
    .await?;
    let accounts = db::table("account")
        .select(["id"])
        .filter(col("person_id").eq(person));
    db::table("role_assignment")
        .filter(col("account_id").is_in(accounts.clone()))
        .filter(db::raw!("valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date"))
        .update(values! { valid_to: db::raw!("greatest((now() at time zone 'Europe/Rome')::date - 1, valid_from)") })
        .await?;
    db::table("sessions")
        .filter(col("user_id").is_in(accounts))
        .delete()
        .await?;
    events::emit(
        "person.deceased",
        "person",
        person,
        json!({"operation_id": operation}),
    )
    .await?;
    Ok(NoContent)
}

/// Annulla la registrazione del decesso (errore di segreteria): tutto torna come prima.
/// Permesso `person.set_deceased`.
#[utoipa::path(delete, path = "/persons/{person}/deceased", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Annullato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(PERSON_SET_DECEASED).await?;
    // SQL: l'operazione dal payload jsonb (`->>`) dell'ultimo evento di decesso
    let operation: Option<String> = crate::sql::query(
        "select e.payload ->> 'operation_id' from domain_event e join person p on p.id = e.subject_id
         where e.subject_table = 'person' and e.subject_id = $1 and e.type = 'person.deceased'
           and p.deceased_on is not null
         order by e.occurred_at desc limit 1",
    )
    .bind(person).scalar_optional()
    .await?;
    let operation = operation
        .and_then(|o| Uuid::parse_str(&o).ok())
        .ok_or(AppError::NotFound)?;
    start_operation().await?;
    // SQL: funzione del database che annulla le scritture dell'operazione
    crate::sql::query("select undo_operation($1)")
        .bind(operation)
        .exec()
        .await?;
    events::emit("person.deceased_undone", "person", person, json!({})).await?;
    Ok(NoContent)
}
