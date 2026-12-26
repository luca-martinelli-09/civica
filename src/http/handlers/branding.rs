//! Identità visiva per entità giuridica (analisi §20.3): colori della carta intestata, con il
//! controllo di contrasto sulla carta bianca. Logo e firme in `branding_logos` e
//! `branding_signatures`; i controlli sui colori e sulle immagini in `actions::branding`.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::model::{Columns, IntoRow, row};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::branding::{INK, MIN_CONTRAST, contrast, logo_url, rgb};
use crate::actions::site_theme;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::Branding as Saved;
use crate::models::{self, LegalEntity, LegalEntityPolicy};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Branding {
    pub legal_entity_id: Uuid,
    pub name: String,
    /// Logo come `data:` URL, se c'è.
    pub logo: Option<String>,
    /// Firme del presidente e del segretario come `data:` URL, se ci sono.
    pub president_signature: Option<String>,
    pub secretary_signature: Option<String>,
    /// Il colore in uso: quello dell'entità, o `tenant_color` finché non ne ha uno suo.
    pub primary_color: String,
    /// L'entità ha un colore suo.
    pub own_color: bool,
    /// Il colore scelto dall'ente per le pagine, scurito se serve sulla carta bianca; inchiostro
    /// finché l'ente tiene quello di serie.
    pub tenant_color: String,
    pub secondary_color: String,
    /// Contrasto del colore principale sulla carta bianca (almeno 3).
    pub primary_contrast: f64,
    /// Colore del testo scritto sopra il colore principale: bianco o inchiostro, il più leggibile.
    pub text_on_primary: String,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ColorsInput {
    /// `#rrggbb`; assente = segue il colore dell'ente.
    pub primary_color: Option<String>,
    pub secondary_color: String,
}

fn with_contrast(mut b: Branding) -> Branding {
    b.primary_contrast = contrast(&b.primary_color, "#ffffff");
    b.text_on_primary = if contrast(&b.primary_color, "#ffffff") >= contrast(&b.primary_color, INK)
    {
        "#ffffff".into()
    } else {
        INK.into()
    };
    b
}

async fn image_url(sha256: Option<String>) -> Result<Option<String>, AppError> {
    match sha256 {
        Some(sha) => logo_url(&sha).await,
        None => Ok(None),
    }
}

/// Identità visiva di ogni entità giuridica, con i valori predefiniti dove manca.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/branding", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<Branding>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Branding>>> {
    current
        .authorize(models::PersonPolicy::view_any, ())
        .await?;
    // le firme servono solo a chi le carica: un'immagine di firma si riusa altrove
    let signatures = current
        .permits(crate::permissions::STRUCTURE_MANAGE)
        .await?
        .allowed();
    let signed = |sha: Option<String>| sha.filter(|_| signatures);
    let entities = LegalEntity::query()
        .with(LegalEntity::branding)
        .order_by(LegalEntity::name)
        .get()
        .await?;
    let tenant_color = site_theme::paper_color(current.tenant.id).await?;
    let mut out = Vec::with_capacity(entities.len());
    for e in entities {
        let b = e.branding.as_ref();
        let own = b.and_then(|b| b.own_color());
        out.push(with_contrast(Branding {
            legal_entity_id: e.id,
            logo: image_url(b.and_then(|b| b.logo_sha256.clone())).await?,
            president_signature: image_url(signed(
                b.and_then(|b| b.president_signature_sha256.clone()),
            ))
            .await?,
            secretary_signature: image_url(signed(
                b.and_then(|b| b.secretary_signature_sha256.clone()),
            ))
            .await?,
            primary_color: own.unwrap_or(&tenant_color).to_owned(),
            own_color: own.is_some(),
            tenant_color: tenant_color.clone(),
            secondary_color: b.map_or("#6b655c".into(), |b| b.secondary_color.clone()),
            name: e.name,
            primary_contrast: 0.0,
            text_on_primary: String::new(),
        }));
    }
    Ok(Json(out))
}

pub(crate) async fn entity_exists(id: Uuid) -> Result<(), AppError> {
    LegalEntity::find(id).await?.ok_or(AppError::NotFound)?;
    Ok(())
}

/// Scrive la riga dell'entità, nuova o esistente, cambiando solo le colonne `columns`.
pub(crate) async fn upsert(
    row: impl IntoRow<Saved>,
    columns: impl Columns<Saved>,
) -> Result<(), AppError> {
    Saved::upsert([row], [Saved::tenant_id, Saved::legal_entity_id], columns).await?;
    Ok(())
}

/// Colori dell'entità. Il principale deve avere contrasto almeno 3 sulla carta bianca.
/// Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/branding", tag = "structure", params(("legal_entity" = Uuid, Path)),
    request_body = ColorsInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`branding.color_invalid`, `branding.contrast_low`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    entity: LegalEntity,
    Valid(c): Valid<ColorsInput>,
) -> laravel::Result<NoContent> {
    let primary = c
        .primary_color
        .map_or(INK.into(), |p| p.trim().to_lowercase());
    let secondary = c.secondary_color.trim().to_lowercase();
    if rgb(&primary).is_none() || rgb(&secondary).is_none() {
        return Err(AppError::ColorInvalid.into());
    }
    if contrast(&primary, "#ffffff") < MIN_CONTRAST {
        return Err(AppError::ContrastLow.into());
    }
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let id = entity.id;
    upsert(
        row!(Saved {
            legal_entity_id: id,
            primary_color: primary,
            secondary_color: secondary,
        }),
        [Saved::primary_color, Saved::secondary_color],
    )
    .await?;
    Ok(NoContent)
}
