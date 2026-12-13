//! Il verbale di un giro di inventario, da scaricare in PDF, CSV o Excel.

use crate::http::Query;
use axum::response::Response;
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use laravel::db;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::InventoryPolicy;
use crate::tabular::{Cell, FileFormat, Table};

use crate::actions::data::inventory_sessions::detail as detail_of;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReportQuery {
    /// `pdf` (predefinito), `csv` o `xlsx`.
    #[param(inline, nullable)]
    pub format: Option<FileFormat>,
}

/// Il verbale del giro: ogni bene atteso o letto col suo esito. Permesso `person.read`.
#[utoipa::path(get, path = "/inventory-sessions/{inventory_session}/report", tag = "inventory", params(("inventory_session" = Uuid, Path), ReportQuery),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Query(q): Query<ReportQuery>,
) -> Result<Response, AppError> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let d = detail_of(id).await?;
    let locale = &current.tenant.default_locale;
    let conditions: std::collections::HashMap<String, String> =
        crate::actions::inventory::items_of("asset_conditions")
            .select(["i.code"])
            .add_select([
                db::raw!("coalesce(i.label_i18n ->> {locale}, i.label_i18n ->> 'it')")
                    .alias("label"),
            ])
            .get::<(String, String)>()
            .await?
            .into_iter()
            .collect();
    let operator = crate::actions::data::inventory_sessions::operator(id).await?;
    let signers = [
        format!("Ha fatto il giro: {}", operator.unwrap_or_default()),
        "Il responsabile dell'inventario".to_owned(),
    ];
    let label = |r: &str| match r {
        "found" => "Trovato",
        "changed" => "Cambiato",
        "missing" => "Mancante",
        "unregistered" => "Non registrato",
        "on_loan" => "In consegna",
        _ => "Da controllare",
    };
    let rows = d
        .lines
        .into_iter()
        .map(|l| {
            vec![
                Cell::Text(l.code),
                l.name.into(),
                l.location.into(),
                Cell::Text(label(&l.result).into()),
                l.seen_condition
                    .map(|c| conditions.get(&c).cloned().unwrap_or(c))
                    .into(),
                l.holder_name.into(),
            ]
        })
        .collect();
    Table {
        name: format!("inventario-{}", d.session.started_at.format("%Y-%m-%d")),
        headers: [
            "Codice",
            "Bene",
            "Registrato in",
            "Esito",
            "Condizione",
            "In consegna a",
        ]
        .map(String::from)
        .to_vec(),
        rows,
        archival: false,
    }
    .download_signed(
        q.format.unwrap_or(FileFormat::Pdf),
        state.pdf_service.as_deref(),
        &format!(
            "Verbale di inventario · {} · {}",
            d.session.location,
            d.session.started_at.format("%d/%m/%Y")
        ),
        &signers,
    )
    .await
}
