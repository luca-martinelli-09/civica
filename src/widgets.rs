//! Widget per i siti dell'ente (analisi F5): le pagine /widget/… si mostrano in un iframe solo dai
//! siti autorizzati. L'elenco lo legge il server delle pagine per l'intestazione `frame-ancestors`,
//! che il browser applica: su un sito non autorizzato il widget non si apre.

use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use laravel::auth::Authorizable as _;
use laravel::db::{self, col};
use laravel::model::{create, row, update};

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, WidgetOrigin, WidgetPolicy};
use crate::tenancy::Tenant;
use uuid::Uuid;

/// Origine valida: schema http o https, host e porta facoltativa, niente percorso. In minuscolo.
pub fn normalize(origin: &str) -> Option<String> {
    let o = origin.trim().trim_end_matches('/').to_lowercase();
    let rest = o
        .strip_prefix("https://")
        .or_else(|| o.strip_prefix("http://"))?;
    let (host, port) = rest.split_once(':').unwrap_or((rest, ""));
    let host_ok = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    let port_ok = port.is_empty() || (port.len() <= 5 && port.chars().all(|c| c.is_ascii_digit()));
    (host_ok && port_ok).then_some(o)
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct WidgetOrigins {
    /// Es. `https://www.bandadisona.it`.
    pub origins: Vec<String>,
}

async fn load() -> Result<Vec<String>, AppError> {
    Ok(WidgetOrigin::query()
        .order_by(WidgetOrigin::origin)
        .pluck(WidgetOrigin::origin)
        .await?)
}

/// Siti che possono mostrare i widget. Permesso `domain.manage`.
#[utoipa::path(get, path = "/widget-origins", tag = "structure", security(("session" = [])),
    responses((status = 200, body = WidgetOrigins)))]
pub async fn list(current: CurrentAccount) -> Result<Json<WidgetOrigins>, AppError> {
    current.authorize(WidgetPolicy::manage, ()).await?;
    let origins = load().await?;
    Ok(Json(WidgetOrigins { origins }))
}

/// Sostituisce i siti autorizzati. Permesso `domain.manage`.
#[utoipa::path(put, path = "/widget-origins", tag = "structure", request_body = WidgetOrigins,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`domain.invalid`")))]
pub async fn put(
    current: CurrentAccount,
    Json(w): Json<WidgetOrigins>,
) -> Result<StatusCode, AppError> {
    let mut origins: Vec<String> = w
        .origins
        .iter()
        .filter(|o| !o.trim().is_empty())
        .map(|o| normalize(o).ok_or(AppError::DomainInvalid))
        .collect::<Result<_, _>>()?;
    current.authorize(WidgetPolicy::manage, ()).await?;
    WidgetOrigin::query().delete().await?;
    origins.sort();
    origins.dedup();
    if !origins.is_empty() {
        WidgetOrigin::insert(
            origins
                .into_iter()
                .map(|origin| row!(WidgetOrigin { origin })),
        )
        .await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Siti autorizzati dell'ente del dominio, per l'intestazione delle pagine /widget. Nessun accesso.
#[utoipa::path(get, path = "/public/widget-origins", tag = "public",
    responses((status = 200, body = WidgetOrigins)))]
pub async fn public_list(_tenant: Tenant) -> Result<Json<WidgetOrigins>, AppError> {
    let origins = load().await?;
    Ok(Json(WidgetOrigins { origins }))
}

/// Lo stile di un widget: colori, angoli e carattere.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, db::Json, utoipa::ToSchema)]
#[serde(default)]
pub struct WidgetStyle {
    /// Pulsanti e scelte, `#rrggbb`.
    pub primary: String,
    /// Sfondo della pagina, `#rrggbb`.
    pub background: String,
    /// `none`, `small`, `medium` o `large`.
    pub radius: String,
    /// `sans`, `serif` o `system` (quello del sito che lo ospita, se il sito lo eredita).
    pub font: String,
    /// Mostra il titolo sopra il contenuto.
    pub title: bool,
}

impl Default for WidgetStyle {
    fn default() -> Self {
        Self {
            primary: "#161616".into(),
            background: "#ffffff".into(),
            radius: "medium".into(),
            font: "sans".into(),
            title: false,
        }
    }
}

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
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

fn widget(w: models::Widget) -> Widget {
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
pub async fn widgets(current: CurrentAccount) -> Result<Json<Vec<Widget>>, AppError> {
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
pub async fn create(
    current: CurrentAccount,
    Json(w): Json<WidgetInput>,
) -> Result<(StatusCode, Json<Widget>), AppError> {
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
    Ok((StatusCode::CREATED, Json(widget(row))))
}

/// Modifica un widget: il codice resta, perché è nel codice incollato nei siti. Permesso
/// `domain.manage`.
#[utoipa::path(put, path = "/widgets/{widget}", tag = "structure", params(("widget" = Uuid, Path)), request_body = WidgetInput,
    security(("session" = [])),
    responses((status = 200, body = Widget), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(w): Json<WidgetInput>,
) -> Result<Json<Widget>, AppError> {
    current.authorize(WidgetPolicy::manage, ()).await?;
    check(&w).await?;
    let mut row = models::Widget::find(id).await?.ok_or(AppError::NotFound)?;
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
pub async fn remove(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.authorize(WidgetPolicy::manage, ()).await?;
    models::Widget::find(id)
        .await?
        .ok_or(AppError::NotFound)?
        .delete()
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Il widget per la pagina /widget/w/<codice>: cosa mostra e con che stile. Nessun accesso.
#[utoipa::path(get, path = "/public/widgets/{code}", tag = "public", params(("code" = String, Path)),
    responses((status = 200, body = Widget), (status = 404, body = ErrorBody)))]
pub async fn public_widget(
    _tenant: Tenant,
    Path(code): Path<String>,
) -> Result<Json<Widget>, AppError> {
    let row = models::Widget::query()
        .filter(models::Widget::code.eq(&code))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(widget(row)))
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn origini_dei_siti() {
        assert_eq!(
            normalize(" https://WWW.Banda.it/ "),
            Some("https://www.banda.it".into())
        );
        assert_eq!(
            normalize("http://localhost:8099"),
            Some("http://localhost:8099".into())
        );
        assert_eq!(
            normalize("https://banda.it/pagina"),
            None,
            "niente percorso"
        );
        assert_eq!(normalize("ftp://banda.it"), None);
        assert_eq!(normalize("https://banda.it:abc"), None);
    }
}
