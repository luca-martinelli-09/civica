//! Lista d'attesa a tempo (analisi §18.1): con `offer.waitlist_offer_hours` il posto liberato è
//! offerto al primo in lista, che lo tiene fino alla scadenza e riceve un'email (lui o i tutori,
//! se è minorenne). La segreteria conferma per lui, o assegna a mano il posto a chiunque sia in
//! lista se c'è posto. Un'offerta scaduta ritira l'iscrizione e il posto passa al successivo.

use crate::State;
use axum::Json;
use axum::extract::Path;
use serde::Serialize;
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::enrollments::{fits_enrollment, settle};
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::permissions::ENROLLMENT_WRITE;
use crate::tenancy::begin;

/// Offre il posto all'iscrizione in lista d'attesa per `hours` ore e avvisa chi deve confermare.
pub(crate) async fn offer_place(
    conn: &mut PgConnection,
    id: Uuid,
    hours: i32,
    locale: &str,
    tenant_name: &str,
) -> Result<(), AppError> {
    let (person, first_name, offer_name, until): (Uuid, String, String, String) = sqlx::query_as(
        "update enrollment e set status = 'place_offered',
                place_offered_until = now() + make_interval(hours => $2)
         from person p, offer o
         where e.id = $1 and p.tenant_id = e.tenant_id and p.id = e.person_id
           and o.tenant_id = e.tenant_id and o.id = e.offer_id
         returning p.id, p.first_name, coalesce(o.name_i18n ->> $3, o.name_i18n ->> 'it'),
                   to_char(e.place_offered_until at time zone 'Europe/Rome', 'DD/MM/YYYY HH24:MI')",
    )
    .bind(id)
    .bind(hours)
    .bind(locale)
    .fetch_one(&mut *conn)
    .await?;
    // la persona, se ha un'email, e i tutori che ricevono le comunicazioni
    let recipients: Vec<(Uuid, String, String)> = sqlx::query_as(
        "select p.id, p.email, p.first_name from person p where p.id = $1 and p.email is not null
         union
         select g.id, g.email, g.first_name
         from guardianship t join person g on g.tenant_id = t.tenant_id and g.id = t.guardian_id
         where t.ward_id = $1 and t.receives_communications and g.email is not null
           and t.valid_from <= current_date and (t.valid_to is null or t.valid_to >= current_date)",
    )
    .bind(person)
    .fetch_all(&mut *conn)
    .await?;
    for (to, email, name) in recipients {
        enqueue_email(
            conn,
            NewEmail {
                person_id: Some(to),
                recipient: &email,
                template: "place-offered",
                locale,
                payload: json!({"name": name, "person": first_name, "offer": offer_name,
                                "until": until, "tenant": tenant_name}),
            },
        )
        .await?;
    }
    Ok(())
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Accepted {
    /// Stato dell'iscrizione dopo la conferma (firme e approvazione possono ancora mancare).
    pub status: String,
}

/// Conferma il posto offerto, o assegna a mano il posto a chi è in lista d'attesa se c'è posto.
/// Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{id}/acceptance", tag = "offers", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Accepted),
              (status = 409, body = ErrorBody, description = "`offer.full`: posto non più disponibile"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn accept(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<Accepted>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, ENROLLMENT_WRITE).await?;
    let (offer, status, valid): (Uuid, String, bool) = sqlx::query_as(
        "select offer_id, status, coalesce(place_offered_until > now(), false) from enrollment
         where id = $1 and status in ('place_offered', 'waitlisted')",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let capacity: Option<i32> =
        sqlx::query_scalar("select capacity from offer where id = $1 for update")
            .bind(offer)
            .fetch_one(&mut *tx)
            .await?;
    let ok = match status.as_str() {
        "place_offered" => valid,
        _ => fits_enrollment(&mut tx, offer, capacity, id).await?,
    };
    if !ok {
        return Err(AppError::OfferFull);
    }
    sqlx::query("update enrollment set place_offered_until = null where id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let status = settle(&mut tx, &current, id).await?;
    tx.commit().await?;
    Ok(Json(Accepted { status }))
}

/// Ritira le offerte scadute e offre i posti ai successivi in lista, ente per ente.
/// Restituisce quante offerte sono scadute.
pub async fn expire_offers(pool: &PgPool) -> Result<usize, AppError> {
    let tenants: Vec<(Uuid, String, String)> = sqlx::query_as(
        "select id, name, default_locale from platform.tenant where status = 'active'",
    )
    .fetch_all(pool)
    .await?;
    let mut expired = 0;
    for (tenant, tenant_name, locale) in tenants {
        let one = async {
            let mut tx = begin(pool, tenant).await?;
            let offers: Vec<Uuid> = sqlx::query_scalar(
                "update enrollment set status = 'withdrawn', withdrawn_at = now(), ended_on = current_date,
                        withdrawal_reason = 'Posto offerto non confermato entro la scadenza'
                 where status = 'place_offered' and place_offered_until <= now() returning offer_id",
            )
            .fetch_all(&mut *tx)
            .await?;
            expired += offers.len();
            let mut offers = offers;
            offers.sort();
            offers.dedup();
            for offer in offers {
                let (capacity, hours): (Option<i32>, Option<i32>) = sqlx::query_as(
                    "select capacity, waitlist_offer_hours from offer where id = $1 for update",
                )
                .bind(offer)
                .fetch_one(&mut *tx)
                .await?;
                // shortcut: se l'offerta non è più a tempo il posto resta libero per la segreteria
                let Some(hours) = hours else { continue };
                let waiting: Vec<Uuid> = sqlx::query_scalar(
                    "select id from enrollment where offer_id = $1 and status = 'waitlisted' order by waitlisted_at, id",
                )
                .bind(offer)
                .fetch_all(&mut *tx)
                .await?;
                for id in waiting {
                    if fits_enrollment(&mut tx, offer, capacity, id).await? {
                        offer_place(&mut tx, id, hours, &locale, &tenant_name).await?;
                    }
                }
            }
            tx.commit().await?;
            Ok::<_, AppError>(())
        }
        .await;
        crate::tenancy::logged(tenant, "posti offerti dalla lista d'attesa", one);
    }
    Ok(expired)
}
