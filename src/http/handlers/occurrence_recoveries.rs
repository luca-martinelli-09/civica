//! Il recupero di una lezione: consuma i diritti ancora aperti che quella lezione ha dato.

use crate::http::Valid;
use laravel::http::Created;
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::register::{may_add, staff_busy};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{Occurrence, OccurrencePolicy, RecoveryCredit};
use crate::support::time::to_utc;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RecoveryInput {
    #[schema(value_type = DateTime<Utc>)]
    pub starts_at: laravel::time::Timestamp,
    #[schema(value_type = DateTime<Utc>)]
    pub ends_at: laravel::time::Timestamp,
    /// Predefiniti quelli della lezione da recuperare.
    pub space_id: Option<Uuid>,
    pub staff_person_id: Option<Uuid>,
}

/// Programma il recupero di una lezione: consuma i diritti ancora aperti che quella lezione ha
/// dato, e chi li aveva è l'elenco del recupero. Dall'insegnante o con `occurrence.record`.
#[utoipa::path(post, path = "/occurrences/{occurrence}/recovery", tag = "register", params(("occurrence" = Uuid, Path)),
    request_body = RecoveryInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`occurrence.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`space.busy`, `occurrence.staff_busy`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(r): Valid<RecoveryInput>,
) -> laravel::Result<Created<Saved>> {
    if r.ends_at <= r.starts_at {
        return Err(AppError::OccurrenceInvalid("la fine viene dopo l'inizio".into()).into());
    }
    let minutes = (to_utc(r.ends_at) - to_utc(r.starts_at)).num_minutes();
    if !(5..=600).contains(&minutes) {
        return Err(AppError::OccurrenceInvalid("la durata va da 5 a 600 minuti".into()).into());
    }
    let source = Occurrence::find(id).await?.ok_or(AppError::NotFound)?;
    current.authorize(OccurrencePolicy::record, &source).await?;
    // chi registra le sue lezioni non ne mette in calendario a un altro insegnante
    let staff = r.staff_person_id.or(source.staff_person_id);
    if staff != source.staff_person_id {
        may_add(&current, source.offer_id, staff).await?;
    }
    // i diritti ancora validi il giorno del recupero, bloccati finché non sono usati
    let day = crate::support::time::from_naive(crate::booking_flow::day_of(to_utc(r.starts_at)));
    let open = RecoveryCredit::query()
        .filter(RecoveryCredit::source_occurrence_id.eq(id) & RecoveryCredit::status.eq("open"))
        .filter(RecoveryCredit::expires_on.is_null() | RecoveryCredit::expires_on.ge(day))
        .lock_for_update()
        .pluck(RecoveryCredit::id)
        .await?;
    if open.is_empty() {
        return Err(AppError::OccurrenceInvalid("nessun recupero da fare".into()).into());
    }
    let space = r.space_id.or(source.space_id);
    let recovery = create!(Occurrence {
        offer_id: source.offer_id,
        origin: "recovery",
        recovers_occurrence_id: id,
        starts_at: r.starts_at,
        ends_at: r.ends_at,
        space_id: space,
        staff_person_id: staff,
    })
    .await
    .map_err(staff_busy)?
    .id;
    if let Some(space) = space {
        crate::actions::spaces::occupy(
            space,
            to_utc(r.starts_at),
            to_utc(r.ends_at),
            "occurrence",
            recovery,
        )
        .await?;
    }
    update!(RecoveryCredit::query().filter(RecoveryCredit::id.is_in(open)) {
        status: "used",
        used_by_occurrence_id: recovery,
    })
    .await?;
    Ok(Created(Saved { id: recovery }))
}
