//! Informative versionate per lingua: si scrivono in bozza, si pubblicano (e la versione
//! precedente nella stessa lingua si ritira) e da lì non cambiano più.

use crate::http::Query;
use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::consents::{
    Notice, NoticeInput, check_notice, insert, publish as publish_notice, same_version,
};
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

/// Modifica di un'informativa ancora in bozza: una pubblicata non cambia più, se ne fa una nuova
/// versione. Permesso `structure.manage`.
#[utoipa::path(put, path = "/notices/{notice}", tag = "persons", request_body = NoticeInput,
    params(("notice" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`notice.invalid`"),
              (status = 409, body = ErrorBody, description = "`notice.published`, `notice.version_taken`")))]
pub async fn update(
    current: CurrentAccount,
    mut notice: models::Notice,
    Valid(n): Valid<NoticeInput>,
) -> laravel::Result<NoContent> {
    check_notice(&n, false).await?;
    let id = notice.id;
    current.authorize(NoticePolicy::update, &notice).await?;
    if notice.published_at.is_some() {
        return Err(AppError::NoticePublished.into());
    }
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
        body: &n.body,
        self_consent_age: n.self_consent_age,
        guardian_signature_rule: &n.guardian_signature_rule,
    })
    .await?;
    Ok(NoContent)
}

/// Pubblica l'informativa e ritira la versione precedente dello stesso tipo nella stessa lingua.
/// I consensi dati alla versione ritirata restano, segnati come "versione precedente".
/// Permesso `structure.manage`.
#[utoipa::path(post, path = "/notices/{notice}/publish", tag = "persons", params(("notice" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 409, body = ErrorBody, description = "`notice.published`")))]
// l'informativa si legge bloccata (`lock_for_update`): niente binding del modello
pub async fn publish(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let notice = models::Notice::query()
        .filter(models::Notice::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    current.authorize(NoticePolicy::update, &notice).await?;
    if notice.published_at.is_some() {
        return Err(AppError::NoticePublished.into());
    }
    let archived = crate::actions::consent_kinds::all("it")
        .await?
        .iter()
        .any(|k| k.code == notice.kind && k.archived);
    if archived {
        return Err(AppError::NoticeInvalid.into());
    }
    publish_notice(id).await?;
    Ok(NoContent)
}
