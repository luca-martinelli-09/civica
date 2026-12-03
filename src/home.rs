//! Home a widget (analisi M16): ogni utente vede i widget che il suo ruolo gli permette, nell'ordine
//! che sceglie. Predefinito: le lezioni di oggi per chi insegna, poi i da fare della segreteria
//! (uno per permesso, solo quelli con qualcosa da fare), gli incassi di oggi e il portale.

use crate::sql::Fetch as _;
use axum::Json;
use axum::http::StatusCode;
use laravel::db::{self, col};
use serde::{Deserialize, Serialize};

use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::{Engagement, LegalEntity, Occurrence, Payment};
use crate::permissions::{
    ENROLLMENT_WRITE, MEMBERSHIP_ADMIT, PAYMENT_RECORD, PAYOUT_MANAGE, PERSON_READ, PERSON_WRITE,
    SAFEGUARDING_MANAGE, has,
};
use crate::register::OccurrenceRow;

/// I widget, nell'ordine predefinito.
const CATALOG: &[&str] = &["lessons", "todos", "payments_today", "portal"];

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
    /// Persone del portale (sé e i minori di cui è tutore).
    pub family: i64,
}

/// Chi deve ancora accettare il codice di condotta, in tutte le entità.
async fn conduct_pending() -> laravel::Result<i64> {
    let entities = LegalEntity::query().pluck(LegalEntity::id).await?;
    let mut total = 0;
    for entity in entities {
        let Some(code) = crate::safeguarding::latest_code(entity).await? else {
            continue;
        };
        // SQL: chi deve accettare (`REQUIRED`) e chi non l'ha fatto (`ACCEPTED`)
        let n: i64 = crate::sql::query_built(&format!(
            "select count(*) from ({}) r where not {}",
            crate::safeguarding::REQUIRED,
            crate::safeguarding::ACCEPTED
        ))
        .bind(entity)
        .bind(code.id)
        .scalar_one()
        .await?;
        total += n;
    }
    Ok(total)
}

/// I da fare: le proprie lezioni da registrare, poi ogni voce solo con il suo permesso.
async fn todos(current: &CurrentAccount) -> Result<Vec<Todo>, AppError> {
    let me = current.person_id;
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
        (
            MEMBERSHIP_ADMIT,
            "applications",
            db::table("membership_application").filter(col("status").eq("pending")),
        ),
        (
            ENROLLMENT_WRITE,
            "enrollments",
            db::table("enrollment").filter(col("status").eq("pending_approval")),
        ),
        (
            PERSON_WRITE,
            "requests",
            db::table("document_request").filter(col("status").eq("requested")),
        ),
        (
            PAYMENT_RECORD,
            "bank",
            db::table("bank_transaction")
                .filter(col("payment_id").is_null() & col("amount_cents").gt(0)),
        ),
        (
            PAYOUT_MANAGE,
            "claims",
            db::table("expense_claim").filter(col("status").eq("submitted")),
        ),
        (
            PAYOUT_MANAGE,
            "ibans",
            db::table("payee_bank_account")
                .filter(col("valid_to").is_null() & col("verified_at").is_null()),
        ),
    ];
    for (permission, code, query) in checks {
        if has(current.id, permission).await? {
            out.push(Todo {
                code: code.into(),
                count: query.count().await? as i64,
            });
        }
    }
    if has(current.id, PERSON_READ).await? {
        // SQL: le rate aperte col residuo (`actions::dunning::OPEN`)
        let overdue: i64 = crate::sql::query_built(&format!(
            "select count(*) from ({} and i.due_date < current_date) x where x.left_cents > 0",
            crate::actions::dunning::OPEN
        ))
        .scalar_one()
        .await?;
        out.push(Todo {
            code: "overdue".into(),
            count: overdue,
        });
    }
    if has(current.id, SAFEGUARDING_MANAGE).await? {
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
pub async fn home(current: CurrentAccount) -> Result<Json<Home>, AppError> {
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
                "valid_from <= current_date and (valid_to is null or valid_to >= current_date)"
            ))
            .exists()
            .await?;
    let records_payments = has(current.id, PAYMENT_RECORD).await?;
    let todos = todos(&current).await?;
    let backoffice = has(current.id, PERSON_READ).await? || !todos.is_empty();
    let available: Vec<String> = CATALOG
        .iter()
        .filter(|w| match **w {
            "lessons" => teaches,
            "todos" => backoffice || teaches,
            "payments_today" => records_payments,
            _ => true,
        })
        .map(|w| (*w).to_owned())
        .collect();
    // SQL: `home_widgets` è un `text[]`, che i modelli non hanno
    let chosen: Option<Vec<String>> =
        crate::sql::query("select home_widgets from account where id = $1")
            .bind(current.id)
            .scalar_one()
            .await?;
    let widgets = chosen
        .map(|c| c.into_iter().filter(|w| available.contains(w)).collect())
        .unwrap_or_else(|| available.clone());
    let lessons = if widgets.iter().any(|w| w == "lessons") {
        crate::register::today_for(&current.tenant.default_locale, me).await?
    } else {
        vec![]
    };
    let payments_today = if records_payments {
        let today = Payment::query()
            .filter(Payment::status.eq("succeeded") & Payment::method.ne("credit"))
            .filter(db::raw!("received_on = current_date"));
        Some(PaymentsToday {
            count: today.count().await? as i64,
            total_cents: today.sum(Payment::amount_cents).await?.unwrap_or(0),
        })
    } else {
        None
    };
    let family = crate::portal::family(me).await?.len() as i64;
    Ok(Json(Home {
        widgets,
        available,
        lessons,
        todos,
        payments_today,
        family,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct HomeLayout {
    /// I widget nell'ordine scelto; quelli assenti sono nascosti. Null torna al predefinito.
    pub widgets: Option<Vec<String>>,
}

/// Salva l'ordine e la scelta dei widget di chi accede.
#[utoipa::path(put, path = "/home/layout", tag = "home", request_body = HomeLayout,
    security(("session" = [])), responses((status = 204)))]
pub async fn set_layout(
    current: CurrentAccount,
    Json(l): Json<HomeLayout>,
) -> Result<StatusCode, AppError> {
    let widgets: Option<Vec<String>> = l.widgets.map(|w| {
        w.into_iter()
            .filter(|w| CATALOG.contains(&w.as_str()))
            .collect()
    });
    // SQL: `home_widgets` è un `text[]`, che il query builder non lega
    crate::sql::query("update account set home_widgets = $2 where id = $1")
        .bind(current.id)
        .bind(widgets)
        .exec()
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
