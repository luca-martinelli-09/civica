//! Lista d'attesa a tempo (analisi §18.1): con `offer.waitlist_offer_hours` il posto liberato è
//! offerto al primo in lista, che lo tiene fino alla scadenza e riceve un'email (lui o i tutori,
//! se è minorenne). La segreteria conferma per lui, o assegna a mano il posto a chiunque sia in
//! lista se c'è posto. Un'offerta scaduta ritira l'iscrizione e il posto passa al successivo.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use laravel::auth::Authorizable as _;
use laravel::db::{self, col};
use laravel::model::update;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::actions::enrollments::{fits_enrollment, settle, waitlisted};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{Enrollment, EnrollmentPolicy, Offer};

/// Offre il posto all'iscrizione in lista d'attesa per `hours` ore e avvisa chi deve confermare.
pub(crate) async fn offer_place(
    id: Uuid,
    hours: i32,
    locale: &str,
    tenant_name: &str,
) -> Result<(), AppError> {
    // SQL: `update … from … returning` con persona, nome dell'offerta e scadenza formattata nel fuso
    let (person, first_name, offer_name, until): (Uuid, String, String, String) =
        crate::sql::query(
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
        .one()
        .await?;
    // la persona, se ha un'email, e i tutori che ricevono le comunicazioni
    // SQL: `union` della persona coi tutori in corso
    let recipients: Vec<(Uuid, String, String)> = crate::sql::query(
        "select p.id, p.email, p.first_name from person p where p.id = $1 and p.email is not null
         union
         select g.id, g.email, g.first_name
         from guardianship t join person g on g.tenant_id = t.tenant_id and g.id = t.guardian_id
         where t.ward_id = $1 and t.receives_communications and g.email is not null
           and t.valid_from <= current_date and (t.valid_to is null or t.valid_to >= current_date)",
    )
    .bind(person)
    .all()
    .await?;
    for (to, email, name) in recipients {
        enqueue_email(NewEmail {
            person_id: Some(to),
            recipient: &email,
            template: "place-offered",
            locale,
            payload: json!({"name": name, "person": first_name, "offer": offer_name,
                                "until": until, "tenant": tenant_name}),
        })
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
#[utoipa::path(post, path = "/enrollments/{enrollment}/acceptance", tag = "offers", params(("enrollment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Accepted),
              (status = 409, body = ErrorBody, description = "`offer.full`: posto non più disponibile"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn accept(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<Accepted>, AppError> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let mut enrollment = Enrollment::query()
        .filter(Enrollment::id.eq(id))
        .filter(Enrollment::status.is_in(["place_offered", "waitlisted"]))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let offer = enrollment.offer_id;
    let capacity = Offer::query()
        .filter(Offer::id.eq(offer))
        .lock_for_update()
        .first_or_fail()
        .await?
        .capacity;
    let ok = match enrollment.status.as_str() {
        "place_offered" => enrollment
            .place_offered_until
            .is_some_and(|until| until > laravel::now().timestamp()),
        _ => fits_enrollment(offer, capacity, id).await?,
    };
    if !ok {
        return Err(AppError::OfferFull);
    }
    update!(enrollment {
        place_offered_until: None,
    })
    .await?;
    let status = settle(&current, id).await?;
    Ok(Json(Accepted { status }))
}

/// Ritira le offerte scadute e offre i posti ai successivi in lista, ente per ente.
/// Restituisce quante offerte sono scadute.
pub async fn expire_offers() -> Result<usize, AppError> {
    let tenants: Vec<(Uuid, String, String)> = db::table("platform.tenant")
        .select(["id", "name", "default_locale"])
        .filter(col("status").eq("active"))
        .get()
        .await?;
    let mut expired = 0;
    for (tenant, tenant_name, locale) in tenants {
        let one = crate::tenancy::run(tenant, async || {
            // SQL: `update … returning` delle offerte toccate, in una sola istruzione
            let offers: Vec<Uuid> = crate::sql::query(
                "update enrollment set status = 'withdrawn', withdrawn_at = now(), ended_on = current_date,
                        withdrawal_reason = 'Posto offerto non confermato entro la scadenza'
                 where status = 'place_offered' and place_offered_until <= now() returning offer_id",
            ).scalar_all()
            .await?;
            expired += offers.len();
            let mut offers = offers;
            offers.sort();
            offers.dedup();
            for offer in offers {
                let locked = Offer::query()
                    .filter(Offer::id.eq(offer))
                    .lock_for_update()
                    .first_or_fail()
                    .await?;
                let (capacity, hours) = (locked.capacity, locked.waitlist_offer_hours);
                // shortcut: se l'offerta non è più a tempo il posto resta libero per la segreteria
                let Some(hours) = hours else { continue };
                let waiting = waitlisted(offer).await?;
                for id in waiting {
                    if fits_enrollment(offer, capacity, id).await? {
                        offer_place(id, hours, &locale, &tenant_name).await?;
                    }
                }
            }
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "posti offerti dalla lista d'attesa", one);
    }
    Ok(expired)
}
