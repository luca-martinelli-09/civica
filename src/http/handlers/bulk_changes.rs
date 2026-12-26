//! Modifiche in massa (`actions::bulk`): l'anteprima, l'elenco delle ultime e una per id.
//! L'esecuzione e l'annullo stanno in `bulk_change_runs` e `bulk_change_reversals`.

use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::actions::bulk::{self, BulkChange, Target};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::MembershipPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BulkChangeInput {
    /// `memberships`, `persons` o `organizations`.
    pub entity: String,
    /// Soci: `set_category` (values.category), `set_custom` (values sono i campi; `null` toglie il
    /// valore), `set_status` (values.code, uno stato manuale che non chiude il rapporto, con
    /// values.reason e values.ref). Persone: `set_custom`, `set_archived` (values.archived),
    /// `add_tag` e `remove_tag` (values.tag), `request_review` (values.reason: chiede di rivedere
    /// i dati nel portale; values.notify, facoltativo, avvisa chi la vede all'esecuzione).
    /// Organizzazioni: `set_custom`.
    pub action: String,
    /// Su quali record, uno solo fra `ids`, `filter` e `all`: gli id…
    #[serde(default)]
    pub ids: Vec<Uuid>,
    /// …il `$filter` di una richiesta OData sull'insieme (come in query_data), es.
    /// `category eq 'allievo'`…
    pub filter: Option<String>,
    /// …o tutti i record dell'insieme, che vanno chiesti apposta.
    #[serde(default)]
    pub all: bool,
    #[schema(value_type = Object)]
    pub values: Map<String, Value>,
}

/// L'anteprima di una modifica in massa: chi cambia (prima e dopo) e chi si salta e perché. Fissa
/// gli id: l'esecuzione (`POST /bulk-changes/{change}/run`, entro 15 minuti) tocca solo quelli.
/// Al più 500 record; per prenderli tutti serve `target.all`. Permesso dell'azione:
/// `membership.admit` per i soci, `person.write` per le persone.
#[utoipa::path(post, path = "/bulk-changes", tag = "persons", request_body = BulkChangeInput,
    security(("session" = [])),
    responses((status = 201, body = BulkChange),
              (status = 400, body = ErrorBody, description = "`bulk.action_unknown`, `bulk.target_invalid` (ids, filter o all: uno solo), `bulk.target_empty`, `bulk.too_many`, `custom.value_invalid`, `membership.invalid`, `query.invalid`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(input): Valid<BulkChangeInput>,
) -> laravel::Result<Created<BulkChange>> {
    Ok(Created(
        bulk::preview(
            &current,
            &input.entity,
            &input.action,
            &Target {
                ids: input.ids,
                filter: input.filter,
                all: input.all,
            },
            &input.values,
        )
        .await?,
    ))
}

/// Le ultime modifiche in massa eseguite o annullate. Permesso `person.read`.
#[utoipa::path(get, path = "/bulk-changes", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<BulkChange>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<BulkChange>>> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    let mut out = vec![];
    for change in bulk::recent().await? {
        out.push(bulk::hide(&current, change).await?);
    }
    Ok(Json(out))
}

/// Una modifica in massa, con l'esito di ogni record. Permesso `person.read`.
#[utoipa::path(get, path = "/bulk-changes/{change}", tag = "persons", params(("change" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = BulkChange), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    current: CurrentAccount,
    Params(change): Params<Uuid>,
) -> laravel::Result<Json<BulkChange>> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    Ok(Json(bulk::hide(&current, bulk::find(change).await?).await?))
}
