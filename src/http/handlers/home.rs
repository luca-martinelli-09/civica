//! Home a widget (analisi M16): ogni utente vede i widget che il suo ruolo gli permette, nell'ordine
//! che sceglie. Predefinito: le lezioni di oggi per chi insegna, poi i da fare della segreteria
//! (uno per permesso, solo quelli con qualcosa da fare), gli incassi di oggi, i riquadri del
//! cruscotto (`actions::dashboard`) e il portale.

use laravel::db;
use laravel::http::Json;
use serde::Serialize;

use crate::actions::dashboard;
use crate::actions::data::home as data;
use crate::actions::register::OccurrenceRow;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::{Engagement, LegalEntity, Occurrence, Payment};
use crate::permissions::{
    ENROLLMENT_WRITE, MEMBERSHIP_ADMIT, PAYMENT_RECORD, PAYOUT_MANAGE, PERSON_READ, PERSON_WRITE,
    SAFEGUARDING_MANAGE, held,
};

/// I widget, nell'ordine predefinito.
pub(crate) const CATALOG: &[&str] = &[
    "lessons",
    "todos",
    "payments_today",
    "members",
    "revenue",
    "deadlines",
    "top_offers",
    "enrolled_by_section",
    "portal",
];

#[derive(Serialize, utoipa::ToSchema)]
pub struct Todo {
    /// `applications`, `enrollments`, `overdue`, `bank`, `claims`, `ibans`, `conduct`,
    /// `requests`, `to_record`.
    pub code: String,
    pub count: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PaymentsToday {
    pub count: i64,
    pub total_cents: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Home {
    /// I widget da mostrare, nell'ordine.
    pub widgets: Vec<String>,
    /// Tutti quelli che l'utente può scegliere.
    pub available: Vec<String>,
    pub lessons: Vec<OccurrenceRow>,
    pub todos: Vec<Todo>,
    pub payments_today: Option<PaymentsToday>,
    /// I riquadri del cruscotto scelti, gli altri mancano.
    pub members: Option<dashboard::MembersWidget>,
    pub revenue: Option<dashboard::RevenueWidget>,
    pub deadlines: Option<dashboard::DeadlinesWidget>,
    pub top_offers: Option<Vec<dashboard::TopOffer>>,
    pub enrolled_by_section: Option<Vec<dashboard::SectionCount>>,
    /// Persone del portale (sé e i minori di cui è tutore).
    pub family: i64,
}

/// Chi deve ancora accettare il codice di condotta, in tutte le entità.
async fn conduct_pending() -> laravel::Result<i64> {
    let entities = LegalEntity::query().pluck(LegalEntity::id).await?;
    let mut total = 0;
    for entity in entities {
        let Some(code) = crate::actions::safeguarding::latest_code(entity).await? else {
            continue;
        };
        let n = data::conduct_missing(entity, code.id).await?;
        total += n;
    }
    Ok(total)
}

/// I da fare: le proprie lezioni da registrare, poi ogni voce solo con il suo permesso.
async fn todos(me: uuid::Uuid, held: &[String]) -> Result<Vec<Todo>, AppError> {
    let has = |permission: &str| held.iter().any(|p| p == permission);
    let to_record = Occurrence::query()
        .filter(Occurrence::staff_person_id.eq(me) & Occurrence::active.eq(true))
        .filter(Occurrence::state.is_null())
        .filter(db::raw!(
            "ends_at < now() and ends_at > now() - interval '30 days'"
        ))
        .count()
        .await?;
    let mut out = vec![Todo {
        code: "to_record".into(),
        count: to_record as i64,
    }];
    let checks = [
        (MEMBERSHIP_ADMIT, "applications"),
        (ENROLLMENT_WRITE, "enrollments"),
        (PERSON_WRITE, "requests"),
        (PAYMENT_RECORD, "bank"),
        (PAYOUT_MANAGE, "claims"),
        (PAYOUT_MANAGE, "ibans"),
    ];
    for (permission, code) in checks {
        if has(permission) {
            out.push(Todo {
                code: code.into(),
                count: data::pending(code).await? as i64,
            });
        }
    }
    if has(PERSON_READ) {
        let overdue = data::overdue().await?;
        out.push(Todo {
            code: "overdue".into(),
            count: overdue,
        });
    }
    if has(SAFEGUARDING_MANAGE) {
        out.push(Todo {
            code: "conduct".into(),
            count: conduct_pending().await?,
        });
    }
    Ok(out.into_iter().filter(|t| t.count > 0).collect())
}

/// La home di chi accede.
#[utoipa::path(get, path = "/home", tag = "home", security(("session" = [])),
    responses((status = 200, body = Home)))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<Home>> {
    let me = current.person_id;
    let teaches = Occurrence::query()
        .filter(Occurrence::staff_person_id.eq(me))
        .filter(db::raw!(
            "starts_at between now() - interval '60 days' and now() + interval '60 days'"
        ))
        .exists()
        .await?
        || Engagement::query()
            .filter(Engagement::person_id.eq(me))
            .filter(db::raw!(
                "valid_from <= (now() at time zone 'Europe/Rome')::date and (valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date)"
            ))
            .exists()
            .await?;
    let held = held(
        current.id,
        &[
            ENROLLMENT_WRITE,
            MEMBERSHIP_ADMIT,
            PAYMENT_RECORD,
            PAYOUT_MANAGE,
            PERSON_READ,
            PERSON_WRITE,
            SAFEGUARDING_MANAGE,
        ],
    )
    .await?;
    let records_payments = held.iter().any(|p| p == PAYMENT_RECORD);
    let reads_people = held.iter().any(|p| p == PERSON_READ);
    let todos = todos(me, &held).await?;
    let backoffice = reads_people || !todos.is_empty();
    let available: Vec<String> = CATALOG
        .iter()
        .filter(|w| match **w {
            "lessons" => teaches,
            "todos" => backoffice || teaches,
            "payments_today" | "revenue" => records_payments,
            "members" | "deadlines" | "top_offers" | "enrolled_by_section" => reads_people,
            _ => true,
        })
        .map(|w| (*w).to_owned())
        .collect();
    let chosen = data::chosen_widgets(current.id).await?;
    let widgets = chosen
        .map(|c| c.0.into_iter().filter(|w| available.contains(w)).collect())
        .unwrap_or_else(|| available.clone());
    let lessons = if widgets.iter().any(|w| w == "lessons") {
        crate::actions::register::today_for(&current.tenant.default_locale, me).await?
    } else {
        vec![]
    };
    let payments_today = if records_payments {
        let today = Payment::query()
            .filter(Payment::status.eq("succeeded") & Payment::method.ne("credit"))
            .filter(db::raw!(
                "received_on = (now() at time zone 'Europe/Rome')::date"
            ));
        Some(PaymentsToday {
            count: today.count().await? as i64,
            total_cents: today.sum(Payment::amount_cents).await?.unwrap_or(0),
        })
    } else {
        None
    };
    // `widgets` contiene solo quelli permessi: si calcola ciò che si mostra
    let shows = |w: &str| widgets.iter().any(|x| x == w);
    let locale = &current.tenant.default_locale;
    let members = match shows("members") {
        true => Some(dashboard::members().await?),
        false => None,
    };
    let revenue = match shows("revenue") {
        true => Some(dashboard::revenue().await?),
        false => None,
    };
    let deadlines = match shows("deadlines") {
        true => Some(dashboard::deadlines(locale).await?),
        false => None,
    };
    let top_offers = match shows("top_offers") {
        true => Some(dashboard::top_offers(locale).await?),
        false => None,
    };
    let enrolled_by_section = match shows("enrolled_by_section") {
        true => Some(dashboard::by_section(locale).await?),
        false => None,
    };
    let family = crate::actions::portal::family(me).await?.len() as i64;
    Ok(Json(Home {
        widgets,
        available,
        lessons,
        todos,
        payments_today,
        members,
        revenue,
        deadlines,
        top_offers,
        enrolled_by_section,
        family,
    }))
}
