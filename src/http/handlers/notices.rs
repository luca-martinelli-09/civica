//! Informative versionate per lingua: si scrivono in bozza, si pubblicano (e la versione
//! precedente nella stessa lingua si ritira) e da lì non cambiano più.

use crate::http::Query;
use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::consents::{Notice, NoticeInput, check_notice, insert, same_version};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, NoticePolicy};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct NoticesQuery {
    #[param(nullable)]
    pub legal_entity_id: Option<Uuid>,
}

/// Informative di tutte le versioni, le più recenti prima. Permesso `person.read`.
#[utoipa::path(get, path = "/notices", tag = "persons", params(NoticesQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Notice>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<NoticesQuery>,
) -> laravel::Result<Json<Vec<Notice>>> {
    current.authorize(NoticePolicy::view_any, ()).await?;
    let rows = models::Notice::query()
        .filter(
            q.legal_entity_id
                .map(|entity| models::Notice::legal_entity_id.eq(entity)),
        )
        .order_by(models::Notice::kind)
        .order_by(models::Notice::created_at.desc())
        .get()
        .await?;
    Ok(Json(rows.into_iter().map(Notice::from).collect()))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct NoticeSaved {
    pub id: Uuid,
}

/// Nuova informativa in bozza. Permesso `structure.manage`.
#[utoipa::path(post, path = "/notices", tag = "persons", request_body = NoticeInput,
    security(("session" = [])),
    responses((status = 200, body = NoticeSaved), (status = 400, body = ErrorBody, description = "`notice.invalid`"),
              (status = 409, body = ErrorBody, description = "`notice.version_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(n): Valid<NoticeInput>,
) -> laravel::Result<Json<NoticeSaved>> {
    check_notice(&n, false).await?;
    current.authorize(NoticePolicy::create, ()).await?;
    let id = insert(&n)
        .await
        .map_err(|e| match laravel::db::is_unique_violation(&e) {
            true => AppError::NoticeVersionTaken,
            false => e.into(),
        })?;
    Ok(Json(NoticeSaved { id }))
}

/// La bozza, bloccata: chi la pubblica intanto aspetta, e un testo pubblicato non cambia.
async fn draft(id: Uuid) -> Result<models::Notice, AppError> {
    let notice = models::Notice::query()
        .filter(models::Notice::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    if notice.published_at.is_some() {
        return Err(AppError::NoticePublished);
    }
    Ok(notice)
}

/// Modifica di un'informativa ancora in bozza: una pubblicata non cambia più, se ne fa una nuova
/// versione. Permesso `structure.manage`.
#[utoipa::path(put, path = "/notices/{notice}", tag = "persons", request_body = NoticeInput,
    params(("notice" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`notice.invalid`"),
              (status = 409, body = ErrorBody, description = "`notice.published`, `notice.version_taken`")))]
pub async fn update(
    current: CurrentAccount,
    notice: models::Notice,
    Valid(n): Valid<NoticeInput>,
) -> laravel::Result<NoContent> {
    check_notice(&n, false).await?;
    let id = notice.id;
    current.authorize(NoticePolicy::update, &notice).await?;
    let mut notice = draft(id).await?;
    let taken = models::Notice::query()
        .filter(models::Notice::id.ne(id))
        .filter(same_version(
            n.legal_entity_id,
            &n.kind,
            &n.version,
            &n.locale,
        ))
        .exists()
        .await?;
    if taken {
        return Err(AppError::NoticeVersionTaken.into());
    }
    update!(notice {
        legal_entity_id: n.legal_entity_id,
        kind: &n.kind,
        version: n.version.trim(),
        locale: n.locale.trim(),
        title: n.title.trim(),
        body: crate::rich_text::html(&n.body),
        self_consent_age: n.self_consent_age,
        guardian_signature_rule: &n.guardian_signature_rule,
    })
    .await?;
    Ok(NoContent)
}

/// Elimina un'informativa ancora in bozza: una pubblicata resta, con i suoi consensi. Permesso
/// `structure.manage`.
#[utoipa::path(delete, path = "/notices/{notice}", tag = "persons", params(("notice" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminata"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`notice.published`")))]
pub async fn destroy(
    current: CurrentAccount,
    notice: models::Notice,
) -> laravel::Result<NoContent> {
    current.authorize(NoticePolicy::update, &notice).await?;
    draft(notice.id).await?.delete().await?;
    Ok(NoContent)
}

#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct NoticeReplacement {
    /// Il testo da cambiare, com'è nell'HTML dell'informativa: deve comparire una volta sola.
    pub old: String,
    pub new: String,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NoticePatchInput {
    /// Sostituzioni nel testo, applicate in ordine.
    #[serde(default)]
    pub replacements: Vec<NoticeReplacement>,
    pub title: Option<String>,
}

/// Correzioni puntuali di una bozza, senza rimandare tutto il testo: le sostituzioni (testo
/// vecchio → nuovo) e il titolo. Per una pubblicata, prima `POST /notices/{notice}/draft`.
/// Permesso `structure.manage`.
#[utoipa::path(patch, path = "/notices/{notice}", tag = "persons", request_body = NoticePatchInput,
    params(("notice" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody,
        description = "`notice.replacement_invalid` (il dettaglio è il testo che non compare una volta sola), `notice.invalid`"),
              (status = 409, body = ErrorBody, description = "`notice.published`")))]
pub async fn amend(
    current: CurrentAccount,
    notice: models::Notice,
    Valid(p): Valid<NoticePatchInput>,
) -> laravel::Result<NoContent> {
    current.authorize(NoticePolicy::update, &notice).await?;
    let mut notice = draft(notice.id).await?;
    let pairs: Vec<(String, String)> = p.replacements.into_iter().map(|r| (r.old, r.new)).collect();
    let body = crate::rich_text::html(&crate::actions::notice_drafts::replace(
        &notice.body,
        &pairs,
    )?);
    let title = p
        .title
        .as_deref()
        .map_or(notice.title.clone(), |t| t.trim().to_owned());
    if title.is_empty() || crate::rich_text::is_blank(&body) {
        return Err(AppError::NoticeInvalid.into());
    }
    update!(notice {
        title: &title,
        body: &body
    })
    .await?;
    Ok(NoContent)
}
