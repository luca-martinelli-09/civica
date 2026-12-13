//! Il riepilogo della scheda di una persona: i conteggi della barra delle sezioni e i riassunti della
//! panoramica in una risposta, perché la scheda carichi solo la sezione aperta.

use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::actions::data::memberships::{self, Member};
use crate::actions::data::person_summaries::counts;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::bookings::may_book;
use crate::models::PersonPolicy;

/// I numeri della scheda, contati come gli elenchi delle sezioni. Le sezioni che l'account non
/// può leggere sono nulle.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PersonSummary {
    /// Il rapporto associativo in corso; assente se la persona non è socia.
    pub membership: Option<Member>,
    pub cards: i64,
    pub standing_groups: i64,
    pub enrollments: i64,
    /// Lezioni degli ultimi 90 giorni.
    pub lessons: i64,
    /// Titoli d'ingresso vivi; nullo per chi non vede quelli della persona (come `person_passes.index`).
    pub passes: Option<i64>,
    /// Le attività in corso: le offerte con l'iscrizione attiva, poi i gruppi senza fine.
    pub running: Vec<String>,
    /// Prenotazioni di un anno prima e uno dopo; nullo per chi non le vede (come `bookings.index`).
    pub bookings: Option<i64>,
    /// La prossima prenotazione non annullata, fra quelle contate.
    pub next_booking_at: Option<DateTime<Utc>>,
    pub next_booking_space: Option<String>,
    /// Incarichi, compensi e rimborsi spese.
    pub staff: i64,
    pub charges: i64,
    /// Ancora da pagare sulle rate non annullate.
    pub open_cents: i64,
    /// Di quello, già scaduto.
    pub overdue_cents: i64,
    pub documents: i64,
    /// Tutori, minori e rapporti con l'ente.
    pub family: i64,
}

/// Riepilogo della scheda di una persona. Permesso `person.read`; prenotazioni e titoli d'ingresso
/// con le regole dei loro elenchi.
#[utoipa::path(get, path = "/persons/{person}/summary", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = PersonSummary),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<PersonSummary>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let bookable = match may_book(&current, person.id).await {
        Ok(()) => true,
        Err(AppError::NotFound) => false,
        Err(e) => return Err(e.into()),
    };
    let membership = memberships::list(locale, None, false, Some(person.id))
        .await?
        .into_iter()
        .next();
    let c = counts(person.id, locale).await?;
    let shown = |n| bookable.then_some(n);

    Ok(Json(PersonSummary {
        membership,
        cards: c.cards,
        standing_groups: c.standing_groups,
        enrollments: c.enrollments,
        lessons: c.lessons,
        passes: shown(c.passes),
        running: c.running,
        bookings: shown(c.bookings),
        next_booking_at: c.next_booking_at.filter(|_| bookable),
        next_booking_space: c.next_booking_space.filter(|_| bookable),
        staff: c.engagements + c.compensations + c.expense_claims,
        charges: c.charges,
        open_cents: c.open_cents,
        overdue_cents: c.overdue_cents,
        documents: c.documents,
        family: c.guardians + c.wards + c.relationships,
    }))
}
