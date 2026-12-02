//! Home a widget (analisi M16): ogni utente vede i widget che il suo ruolo gli permette, nell'ordine
//! che sceglie. Predefinito: le lezioni di oggi per chi insegna, poi i da fare della segreteria
//! (uno per permesso, solo quelli con qualcosa da fare), gli incassi di oggi e il portale.

use crate::State;
use axum::Json;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::AppError;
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
async fn conduct_pending(conn: &mut PgConnection) -> Result<i64, sqlx::Error> {
    let entities: Vec<Uuid> = sqlx::query_scalar("select id from legal_entity")
        .fetch_all(&mut *conn)
        .await?;
    let mut total = 0;
    for entity in entities {
        let Some(code) = crate::safeguarding::latest_code(&mut *conn, entity).await? else {
            continue;
        };
        let n: i64 = sqlx::query_scalar(&format!(
            "select count(*) from ({}) r where not {}",
            crate::safeguarding::REQUIRED,
            crate::safeguarding::ACCEPTED
        ))
        .bind(entity)
        .bind(code.id)
        .fetch_one(&mut *conn)
        .await?;
        total += n;
    }
    Ok(total)
}

/// I da fare: le proprie lezioni da registrare, poi ogni voce solo con il suo permesso.
async fn todos(conn: &mut PgConnection, current: &CurrentAccount) -> Result<Vec<Todo>, AppError> {
    let me = current.person_id;
    let mut out = vec![Todo {
        code: "to_record".into(),
        count: sqlx::query_scalar(
            "select count(*) from occurrence where staff_person_id = $1 and active and state is null
               and ends_at < now() and ends_at > now() - interval '30 days'",
        )
        .bind(me)
        .fetch_one(&mut *conn)
        .await?,
    }];
    let checks: &[(&str, &str, &str)] = &[
        (
            MEMBERSHIP_ADMIT,
            "applications",
            "select count(*) from membership_application where status = 'pending'",
        ),
        (
            ENROLLMENT_WRITE,
            "enrollments",
            "select count(*) from enrollment where status = 'pending_approval'",
        ),
        (
            PERSON_WRITE,
            "requests",
            "select count(*) from document_request where status = 'requested'",
        ),
        (
            PAYMENT_RECORD,
            "bank",
            "select count(*) from bank_transaction where payment_id is null and amount_cents > 0",
        ),
        (
            PAYOUT_MANAGE,
            "claims",
            "select count(*) from expense_claim where status = 'submitted'",
        ),
        (
            PAYOUT_MANAGE,
            "ibans",
            "select count(*) from payee_bank_account where valid_to is null and verified_at is null",
        ),
    ];
    for (permission, code, sql) in checks {
        if has(conn, current.id, permission).await? {
            out.push(Todo {
                code: (*code).into(),
                count: sqlx::query_scalar(sql).fetch_one(&mut *conn).await?,
            });
        }
    }
    if has(conn, current.id, PERSON_READ).await? {
        let overdue: i64 = sqlx::query_scalar(&format!(
            "select count(*) from ({} and i.due_date < current_date) x where x.left_cents > 0",
            crate::dunning::OPEN
        ))
        .fetch_one(&mut *conn)
        .await?;
        out.push(Todo {
            code: "overdue".into(),
            count: overdue,
        });
    }
    if has(conn, current.id, SAFEGUARDING_MANAGE).await? {
        out.push(Todo {
            code: "conduct".into(),
            count: conduct_pending(conn).await?,
        });
    }
    Ok(out.into_iter().filter(|t| t.count > 0).collect())
}

/// La home di chi accede.
#[utoipa::path(get, path = "/home", tag = "home", security(("session" = [])),
    responses((status = 200, body = Home)))]
pub async fn home(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Home>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let me = current.person_id;
    let teaches: bool = sqlx::query_scalar(
        "select exists (select 1 from occurrence where staff_person_id = $1
                          and starts_at between now() - interval '60 days' and now() + interval '60 days')
             or exists (select 1 from engagement where person_id = $1 and valid_from <= current_date
                          and (valid_to is null or valid_to >= current_date))",
    )
    .bind(me)
    .fetch_one(&mut *tx)
    .await?;
    let records_payments = has(&mut tx, current.id, PAYMENT_RECORD).await?;
    let todos = todos(&mut tx, &current).await?;
    let backoffice = has(&mut tx, current.id, PERSON_READ).await? || !todos.is_empty();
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
    let chosen: Option<Vec<String>> =
        sqlx::query_scalar("select home_widgets from account where id = $1")
            .bind(current.id)
            .fetch_one(&mut *tx)
            .await?;
    let widgets = chosen
        .map(|c| c.into_iter().filter(|w| available.contains(w)).collect())
        .unwrap_or_else(|| available.clone());
    let lessons = if widgets.iter().any(|w| w == "lessons") {
        crate::register::today_for(&mut tx, &current.tenant.default_locale, me).await?
    } else {
        vec![]
    };
    let payments_today = if records_payments {
        let (count, total_cents): (i64, i64) = sqlx::query_as(
            "select count(*), coalesce(sum(amount_cents), 0)::bigint from payment
             where status = 'succeeded' and received_on = current_date and method <> 'credit'",
        )
        .fetch_one(&mut *tx)
        .await?;
        Some(PaymentsToday { count, total_cents })
    } else {
        None
    };
    let family = crate::portal::family(&mut tx, me).await?.len() as i64;
    tx.commit().await?;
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(l): Json<HomeLayout>,
) -> Result<StatusCode, AppError> {
    let widgets: Option<Vec<String>> = l.widgets.map(|w| {
        w.into_iter()
            .filter(|w| CATALOG.contains(&w.as_str()))
            .collect()
    });
    let mut tx = current.begin(&state.pool).await?;
    sqlx::query("update account set home_widgets = $2 where id = $1")
        .bind(current.id)
        .bind(widgets)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
