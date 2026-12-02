//! Widget per i siti dell'ente (analisi F5): le pagine /widget/… si mostrano in un iframe solo dai
//! siti autorizzati. L'elenco lo legge il server delle pagine per l'intestazione `frame-ancestors`,
//! che il browser applica: su un sito non autorizzato il widget non si apre.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::DOMAIN_MANAGE;
use crate::tenancy::{Tenant, begin};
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

async fn load(conn: &mut sqlx::PgConnection) -> Result<Vec<String>, AppError> {
    Ok(
        sqlx::query_scalar("select origin from widget_origin order by origin")
            .fetch_all(conn)
            .await?,
    )
}

/// Siti che possono mostrare i widget. Permesso `domain.manage`.
#[utoipa::path(get, path = "/widget-origins", tag = "structure", security(("session" = [])),
    responses((status = 200, body = WidgetOrigins)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<WidgetOrigins>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DOMAIN_MANAGE).await?;
    let origins = load(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(WidgetOrigins { origins }))
}

/// Sostituisce i siti autorizzati. Permesso `domain.manage`.
#[utoipa::path(put, path = "/widget-origins", tag = "structure", request_body = WidgetOrigins,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`domain.invalid`")))]
pub async fn put(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(w): Json<WidgetOrigins>,
) -> Result<StatusCode, AppError> {
    let origins: Vec<String> = w
        .origins
        .iter()
        .filter(|o| !o.trim().is_empty())
        .map(|o| normalize(o).ok_or(AppError::DomainInvalid))
        .collect::<Result<_, _>>()?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DOMAIN_MANAGE).await?;
    sqlx::query("delete from widget_origin")
        .execute(&mut *tx)
        .await?;
    sqlx::query("insert into widget_origin (origin) select distinct unnest($1::text[])")
        .bind(&origins)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Siti autorizzati dell'ente del dominio, per l'intestazione delle pagine /widget. Nessun accesso.
#[utoipa::path(get, path = "/public/widget-origins", tag = "public",
    responses((status = 200, body = WidgetOrigins)))]
pub async fn public_list(
    State(state): State<AppState>,
    tenant: Tenant,
) -> Result<Json<WidgetOrigins>, AppError> {
    let mut tx = begin(&state.pool, tenant.id).await?;
    let origins = load(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(WidgetOrigins { origins }))
}

/// Lo stile di un widget: colori, angoli e carattere.
#[derive(Serialize, Deserialize, Clone, utoipa::ToSchema)]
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

type WidgetRow = (
    Uuid,
    String,
    String,
    String,
    Option<String>,
    sqlx::types::Json<WidgetStyle>,
);

fn widget((id, code, name, kind, target, style): WidgetRow) -> Widget {
    let style = style.0;
    Widget {
        text_on_primary: crate::branding::text_on(&style.primary).into(),
        id,
        code,
        name,
        kind,
        target,
        style,
    }
}

const WIDGETS: &str = "select id, code, name, kind, target, style from widget";

fn invalid(why: &str) -> AppError {
    AppError::WidgetInvalid(why.into())
}

/// Codice, tipo, stile e oggetto: lo spazio indicato esiste, o è un tag.
async fn check(conn: &mut sqlx::PgConnection, w: &WidgetInput) -> Result<(), AppError> {
    let slug = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_';
    if w.code.is_empty() || !w.code.chars().all(slug) || w.name.trim().is_empty() {
        return Err(invalid("codice e nome"));
    }
    if !["activities", "spaces"].contains(&w.kind.as_str()) {
        return Err(invalid("tipo"));
    }
    let s = &w.style;
    if crate::branding::rgb(&s.primary).is_none() || crate::branding::rgb(&s.background).is_none() {
        return Err(invalid("colori in forma #rrggbb"));
    }
    if crate::branding::contrast(&s.primary, &s.background) < 3.0 {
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
    let found: bool = match w.kind.as_str() {
        "spaces" => sqlx::query_scalar(
            "select exists (select 1 from space where code = $1 and booking_status in ('published', 'hidden') and booking_access = 'public')",
        ),
        _ => return Err(invalid("le attività si mostrano tutte")),
    }
    .bind(target)
    .fetch_one(conn)
    .await?;
    if found {
        Ok(())
    } else {
        Err(invalid("evento o spazio aperto a tutti con quel codice"))
    }
}

/// I widget dell'ente. Permesso `domain.manage`.
#[utoipa::path(get, path = "/widgets", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<Widget>)))]
pub async fn widgets(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Widget>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DOMAIN_MANAGE).await?;
    let rows: Vec<WidgetRow> = sqlx::query_as(&format!("{WIDGETS} order by name"))
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(rows.into_iter().map(widget).collect()))
}

fn conflict(e: sqlx::Error) -> AppError {
    match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => invalid("codice già usato"),
        _ => e.into(),
    }
}

/// Crea un widget. Permesso `domain.manage`.
#[utoipa::path(post, path = "/widgets", tag = "structure", request_body = WidgetInput, security(("session" = [])),
    responses((status = 201, body = Widget), (status = 400, body = ErrorBody, description = "`widget.invalid` (con `detail`)")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(w): Json<WidgetInput>,
) -> Result<(StatusCode, Json<Widget>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DOMAIN_MANAGE).await?;
    check(&mut tx, &w).await?;
    let row: WidgetRow = sqlx::query_as(
        "insert into widget (code, name, kind, target, style) values ($1, $2, $3, $4, $5)
         returning id, code, name, kind, target, style",
    )
    .bind(&w.code)
    .bind(w.name.trim())
    .bind(&w.kind)
    .bind(&w.target)
    .bind(sqlx::types::Json(&w.style))
    .fetch_one(&mut *tx)
    .await
    .map_err(conflict)?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(widget(row))))
}

/// Modifica un widget: il codice resta, perché è nel codice incollato nei siti. Permesso
/// `domain.manage`.
#[utoipa::path(put, path = "/widgets/{id}", tag = "structure", params(("id" = Uuid, Path)), request_body = WidgetInput,
    security(("session" = [])),
    responses((status = 200, body = Widget), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(w): Json<WidgetInput>,
) -> Result<Json<Widget>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DOMAIN_MANAGE).await?;
    check(&mut tx, &w).await?;
    let row: WidgetRow = sqlx::query_as(
        "update widget set name = $2, kind = $3, target = $4, style = $5 where id = $1
         returning id, code, name, kind, target, style",
    )
    .bind(id)
    .bind(w.name.trim())
    .bind(&w.kind)
    .bind(&w.target)
    .bind(sqlx::types::Json(&w.style))
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    Ok(Json(widget(row)))
}

/// Toglie un widget: nei siti che lo incollano non si apre più. Permesso `domain.manage`.
#[utoipa::path(delete, path = "/widgets/{id}", tag = "structure", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn remove(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, DOMAIN_MANAGE).await?;
    let done = sqlx::query("delete from widget where id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Il widget per la pagina /widget/w/<codice>: cosa mostra e con che stile. Nessun accesso.
#[utoipa::path(get, path = "/public/widgets/{code}", tag = "public", params(("code" = String, Path)),
    responses((status = 200, body = Widget), (status = 404, body = ErrorBody)))]
pub async fn public_widget(
    State(state): State<AppState>,
    tenant: Tenant,
    Path(code): Path<String>,
) -> Result<Json<Widget>, AppError> {
    let mut tx = begin(&state.pool, tenant.id).await?;
    let row: WidgetRow = sqlx::query_as(&format!("{WIDGETS} where code = $1"))
        .bind(&code)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    tx.commit().await?;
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
