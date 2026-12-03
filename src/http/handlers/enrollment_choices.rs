//! Modifica di un'iscrizione pagata (analisi M6): settimane del grest o laboratori aggiunti o tolti.
//! Le scelte tolte annullano i loro supplementi con una rettifica `modification`: le rate da pagare
//! spariscono, quelle già pagate liberano l'importo sull'incasso, da rimborsare o mettere a credito.
//! Le scelte aggiunte fanno nascere il loro supplemento, in una rata dovuta subito.

use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::db::{self, col, values};
use laravel::http::Json;
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use laravel::time::Timestamp;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, Enrollment, EnrollmentPolicy, OfferOptionChoice};
use crate::support::time::{from_naive, to_utc};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ChoicesInput {
    /// Tutte le scelte dell'iscrizione dopo la modifica.
    pub choices: Vec<Uuid>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Modified {
    /// Supplementi delle scelte aggiunte.
    pub added_cents: i64,
    /// Supplementi delle scelte tolte.
    pub removed_cents: i64,
    /// Già pagato per le scelte tolte: torna libero sugli incassi.
    pub released_cents: i64,
}

/// Cambia le scelte di un'iscrizione, anche pagata, ricalcolando i supplementi. Permesso
/// `enrollment.write`.
#[utoipa::path(put, path = "/enrollments/{enrollment}/choices", tag = "offers", params(("enrollment" = Uuid, Path)),
    request_body = ChoicesInput, security(("session" = [])),
    responses((status = 200, body = Modified), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`enrollment.choices_invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`offer.full`: una scelta aggiunta non ha posto")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(c): Valid<ChoicesInput>,
) -> laravel::Result<Json<Modified>> {
    let locale = &current.tenant.default_locale;
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let enrollment = Enrollment::query()
        .filter(Enrollment::id.eq(id) & Enrollment::is_open())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let options = crate::actions::offers::options_of(locale, enrollment.offer_id).await?;
    crate::actions::enrollments::check_choices(&options, &c.choices)
        .map_err(AppError::ChoicesInvalid)?;
    let now = crate::actions::enrollments::chosen_choices(id).await?;
    let removed: Vec<Uuid> = now
        .iter()
        .filter(|x| !c.choices.contains(x))
        .copied()
        .collect();
    let added: Vec<Uuid> = c
        .choices
        .iter()
        .filter(|x| !now.contains(x))
        .copied()
        .collect();
    // solo i posti delle scelte nuove: l'iscrizione occupa già il suo
    if !crate::actions::enrollments::fits(Uuid::nil(), None, &added).await? {
        return Err(AppError::OfferFull.into());
    }
    db::table("enrollment_option")
        .filter(col("enrollment_id").eq(id) & col("removed_at").is_null())
        .filter(col("offer_option_choice_id").is_in(&removed))
        .update(values! { removed_at: laravel::now().timestamp() })
        .await?;
    let mut out = Modified {
        added_cents: 0,
        removed_cents: 0,
        released_cents: 0,
    };
    let charges = models::Charge::query()
        .filter(models::Charge::enrollment_id.eq(id) & models::Charge::cancelled_at.is_null())
        .filter(models::Charge::offer_option_choice_id.is_in(removed.clone()))
        .pluck(models::Charge::id)
        .await?;
    for charge in charges {
        let (gone, freed) =
            crate::actions::credit::cancel_charge(charge, "modification", "Scelta tolta").await?;
        out.removed_cents += gone;
        out.released_cents += freed;
    }
    // il giorno dell'iscrizione in ora italiana, e oggi per la rata
    let enrolled_on = crate::booking_flow::day_of(to_utc(enrollment.created_at));
    let today = from_naive(crate::tenancy::today().await?);
    for choice in &added {
        // tolta e rimessa: torna la stessa riga
        db::table("enrollment_option")
            .upsert(
                values! {
                    enrollment_id: id,
                    offer_option_choice_id: *choice,
                    removed_at: None::<Timestamp>,
                },
                ["tenant_id", "enrollment_id", "offer_option_choice_id"],
                ["removed_at"],
            )
            .await?;
        // il supplemento con entità, sezione, stagione ed esercizio dell'iscrizione, e gli stessi
        // sconti che avrebbe avuto scelto all'iscrizione (charges::ensure_for_enrollment)
        let priced = OfferOptionChoice::query()
            .filter(OfferOptionChoice::id.eq(*choice) & OfferOptionChoice::price_cents.gt(0))
            .value(OfferOptionChoice::price_cents)
            .await?;
        let Some(price) = priced else {
            continue;
        };
        let (rules, facts) =
            crate::actions::charges::matching_rules(locale, id, enrolled_on).await?;
        let applied = crate::actions::charges::adjustments(&rules, &facts, price);
        let applied_json: Vec<serde_json::Value> = applied
            .iter()
            .map(|(code, name, d)| serde_json::json!({"code": code, "name": name, "amount_cents": d}))
            .collect();
        // SQL: `insert … select` con entità, sezione, stagione ed esercizio presi dall'offerta
        let charge: Uuid = crate::sql::query(
            "insert into charge (legal_entity_id, section_id, person_id, enrollment_id, source, description, season_id,
                                 fiscal_year, list_amount_cents, created_by_account_id, revenue_nature_code,
                                 offer_option_choice_id, applied_rules)
             select s.legal_entity_id, s.id, e.person_id, e.id, 'enrollment',
                    coalesce(c.label_i18n ->> $3, c.label_i18n ->> 'it'), o.season_id,
                    (extract(year from $5::date)
                     - case when extract(month from $5::date) < l.fiscal_year_start_month then 1 else 0 end)::smallint,
                    c.price_cents, $4, 'specific_consideration', c.id, $6
             from enrollment e
             join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
             join section s on s.tenant_id = o.tenant_id and s.id = o.section_id
             join legal_entity l on l.tenant_id = s.tenant_id and l.id = s.legal_entity_id
             join offer_option_choice c on c.tenant_id = e.tenant_id and c.id = $2
             where e.id = $1
             returning id",
        )
        .bind(id)
        .bind(choice)
        .bind(locale)
        .bind(current.id)
        .bind(enrolled_on)
        .bind(serde_json::Value::Array(applied_json)).scalar_one()
        .await?;
        crate::actions::charges::record_adjustments(charge, &applied, current.id).await?;
        let total = price + applied.iter().map(|a| a.2).sum::<i64>();
        create!(models::Installment {
            charge_id: charge,
            seq: 1_i16,
            due_date: today,
            amount_cents: total,
        })
        .await?;
        out.added_cents += total;
    }
    Ok(Json(out))
}
