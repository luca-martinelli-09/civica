//! Widget per i siti dell'ente (analisi F5): attività o spazi da prenotare, con il loro stile.

use crate::http::Valid;
use laravel::db::{self, col};
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, WidgetPolicy, WidgetStyle};

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, utoipa::ToSchema)]
pub struct WidgetInput {
    pub code: String,
    pub name: String,
    /// `activities` o `spaces` (spazi ed eventi che si prenotano dal sito).
    pub kind: String,
    /// Codice dell'evento o dello spazio da mostrare da solo; assente = tutti.
    pub target: Option<String>,
    #[serde(default)]
    pub style: WidgetStyle,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Widget {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub kind: String,
    pub target: Option<String>,
    pub style: WidgetStyle,
    /// Colore del testo sui pulsanti, il più leggibile.
    pub text_on_primary: String,
}

pub(crate) fn widget(w: models::Widget) -> Widget {
    Widget {
        text_on_primary: crate::actions::branding::text_on(&w.style.primary).into(),
        id: w.id,
        code: w.code,
        name: w.name,
        kind: w.kind,
        target: w.target,
        style: w.style,
    }
}

fn invalid(why: &str) -> AppError {
    AppError::WidgetInvalid(why.into())
}

/// Codice, tipo, stile e oggetto: lo spazio indicato esiste, o è un tag.
async fn check(w: &WidgetInput) -> Result<(), AppError> {
    let slug = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    if w.code.is_empty() || !w.code.chars().all(slug) || w.name.trim().is_empty() {
        return Err(invalid("codice e nome"));
    }
    if !["activities", "spaces"].contains(&w.kind.as_str()) {
        return Err(invalid("tipo"));
    }
    let s = &w.style;
    if crate::actions::branding::rgb(&s.primary).is_none()
        || crate::actions::branding::rgb(&s.background).is_none()
    {
        return Err(invalid("colori in forma #rrggbb"));
    }
    if crate::actions::branding::contrast(&s.primary, &s.background) < 3.0 {
        return Err(invalid("i pulsanti non si distinguono dallo sfondo"));
    }
    if !["none", "small", "medium", "large"].contains(&s.radius.as_str())
        || !["sans", "serif", "system"].contains(&s.font.as_str())
    {
        return Err(invalid("angoli o carattere"));
    }
    let Some(target) = &w.target else {
        return Ok(());
    };
    // `#tag`: gli spazi e gli eventi con quel tag (es. tutti gli eventi della stagione)
    if w.kind == "spaces" && target.starts_with('#') && target.len() > 1 {
        return Ok(());
    }
    let found = match w.kind.as_str() {
        "spaces" => {
            db::table("space")
                .filter(col("code").eq(target.as_str()))
                .filter(col("booking_status").is_in(["published", "hidden"]))
                .filter(col("booking_access").eq("public"))
                .exists()
                .await?
        }
        _ => return Err(invalid("le attività si mostrano tutte")),
    };
    if found {
        Ok(())
    } else {
        Err(invalid("evento o spazio aperto a tutti con quel codice"))
    }
}

/// I widget dell'ente. Permesso `domain.manage`.
#[utoipa::path(get, path = "/widgets", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<Widget>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Widget>>> {
    current.authorize(WidgetPolicy::manage, ()).await?;
    let rows = models::Widget::query()
        .order_by(models::Widget::name)
        .get()
        .await?;
    Ok(Json(rows.into_iter().map(widget).collect()))
}

fn conflict(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => invalid("codice già usato"),
        _ => e.into(),
    }
}

/// Crea un widget. Permesso `domain.manage`.
#[utoipa::path(post, path = "/widgets", tag = "structure", request_body = WidgetInput, security(("session" = [])),
    responses((status = 201, body = Widget), (status = 400, body = ErrorBody, description = "`widget.invalid` (con `detail`)")))]
pub async fn store(
    current: CurrentAccount,
    Valid(w): Valid<WidgetInput>,
) -> laravel::Result<Created<Widget>> {
    current.authorize(WidgetPolicy::manage, ()).await?;
    check(&w).await?;
    let row = create!(models::Widget {
        code: w.code,
        name: w.name.trim(),
        kind: w.kind,
        target: w.target,
        style: w.style,
    })
    .await
    .map_err(conflict)?;
    Ok(Created(widget(row)))
}

/// Modifica un widget: il codice resta, perché è nel codice incollato nei siti. Permesso
/// `domain.manage`.
#[utoipa::path(put, path = "/widgets/{widget}", tag = "structure", params(("widget" = Uuid, Path)), request_body = WidgetInput,
    security(("session" = [])),
    responses((status = 200, body = Widget), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    mut row: models::Widget,
    Valid(w): Valid<WidgetInput>,
) -> laravel::Result<Json<Widget>> {
    current.authorize(WidgetPolicy::manage, ()).await?;
    check(&w).await?;
    update!(row {
        name: w.name.trim(),
        kind: w.kind,
        target: w.target,
        style: w.style,
    })
    .await?;
    Ok(Json(widget(row)))
}

/// Toglie un widget: nei siti che lo incollano non si apre più. Permesso `domain.manage`.
#[utoipa::path(delete, path = "/widgets/{widget}", tag = "structure", params(("widget" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(current: CurrentAccount, row: models::Widget) -> laravel::Result<NoContent> {
    current.authorize(WidgetPolicy::manage, ()).await?;
    row.delete().await?;
    Ok(NoContent)
}
