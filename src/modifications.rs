//! Modifica di un'iscrizione pagata (analisi M6): settimane del grest o laboratori aggiunti o tolti.
//! Le scelte tolte annullano i loro supplementi con una rettifica `modification`: le rate da pagare
//! spariscono, quelle già pagate liberano l'importo sull'incasso, da rimborsare o mettere a credito.
//! Le scelte aggiunte fanno nascere il loro supplemento, in una rata dovuta subito.

use crate::State;
use axum::Json;
use axum::extract::Path;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::ENROLLMENT_WRITE;

#[derive(Deserialize, utoipa::ToSchema)]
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
#[utoipa::path(put, path = "/enrollments/{id}/choices", tag = "offers", params(("id" = Uuid, Path)),
    request_body = ChoicesInput, security(("session" = [])),
    responses((status = 200, body = Modified), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`enrollment.choices_invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`offer.full`: una scelta aggiunta non ha posto")))]
pub async fn change(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(c): Json<ChoicesInput>,
) -> Result<Json<Modified>, AppError> {
    let locale = &current.tenant.default_locale;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ENROLLMENT_WRITE).await?;
    let offer: Uuid = sqlx::query_scalar(
        "select offer_id from enrollment
         where id = $1 and status not in ('withdrawn', 'rejected', 'transferred') for update",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let options = crate::offers::options_of(&mut tx, locale, offer).await?;
    crate::enrollments::check_choices(&options, &c.choices).map_err(AppError::ChoicesInvalid)?;
    let now: Vec<Uuid> = sqlx::query_scalar(
        "select offer_option_choice_id from enrollment_option where enrollment_id = $1 and removed_at is null",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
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
    if !crate::enrollments::fits(&mut tx, Uuid::nil(), None, &added).await? {
        return Err(AppError::OfferFull);
    }
    sqlx::query(
        "update enrollment_option set removed_at = now()
         where enrollment_id = $1 and offer_option_choice_id = any($2) and removed_at is null",
    )
    .bind(id)
    .bind(&removed)
    .execute(&mut *tx)
    .await?;
    let mut out = Modified {
        added_cents: 0,
        removed_cents: 0,
        released_cents: 0,
    };
    let charges: Vec<Uuid> = sqlx::query_scalar(
        "select id from charge where enrollment_id = $1 and offer_option_choice_id = any($2) and cancelled_at is null",
    )
    .bind(id)
    .bind(&removed)
    .fetch_all(&mut *tx)
    .await?;
    for charge in charges {
        let (gone, freed) =
            crate::credit::cancel_charge(&mut tx, charge, "modification", "Scelta tolta").await?;
        out.removed_cents += gone;
        out.released_cents += freed;
    }
    for choice in &added {
        sqlx::query(
            "insert into enrollment_option (enrollment_id, offer_option_choice_id) values ($1, $2)
             on conflict (tenant_id, enrollment_id, offer_option_choice_id) do update set removed_at = null",
        )
        .bind(id)
        .bind(choice)
        .execute(&mut *tx)
        .await?;
        // il supplemento con entità, sezione, stagione ed esercizio dell'iscrizione, e gli stessi
        // sconti che avrebbe avuto scelto all'iscrizione (charges::ensure_for_enrollment)
        let row: Option<(i64, NaiveDate)> = sqlx::query_as(
            "select c.price_cents, (e.created_at at time zone 'Europe/Rome')::date
             from enrollment e join offer_option_choice c on c.tenant_id = e.tenant_id and c.id = $2
             where e.id = $1 and c.price_cents > 0",
        )
        .bind(id)
        .bind(choice)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((price, enrolled_on)) = row else {
            continue;
        };
        let (rules, facts) =
            crate::charges::matching_rules(&mut tx, locale, id, enrolled_on).await?;
        let applied = crate::charges::adjustments(&rules, &facts, price);
        let applied_json: Vec<serde_json::Value> = applied
            .iter()
            .map(|(code, name, d)| serde_json::json!({"code": code, "name": name, "amount_cents": d}))
            .collect();
        let charge: Uuid = sqlx::query_scalar(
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
        .bind(serde_json::Value::Array(applied_json))
        .fetch_one(&mut *tx)
        .await?;
        crate::charges::record_adjustments(&mut tx, charge, &applied, current.id).await?;
        let total = price + applied.iter().map(|a| a.2).sum::<i64>();
        sqlx::query(
            "insert into installment (charge_id, seq, due_date, amount_cents) values ($1, 1, current_date, $2)",
        )
        .bind(charge)
        .bind(total)
        .execute(&mut *tx)
        .await?;
        out.added_cents += total;
    }
    tx.commit().await?;
    Ok(Json(out))
}
