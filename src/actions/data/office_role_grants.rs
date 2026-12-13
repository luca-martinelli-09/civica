//! Le query di `http::handlers::office_role_grants`.

use crate::sql::Fetch as _;

/// Scrive i ruoli concessi dalla carica `code`; restituisce quante voci ha cambiato.
pub async fn set_grants(code: &str, roles: &[String]) -> laravel::Result<u64> {
    // SQL: `update … from` l'elenco, che fonde i ruoli (`text[]` come jsonb) negli attributi della voce
    crate::sql::query(
        "update option_item i set attrs = i.attrs || jsonb_build_object('grants_roles', to_jsonb($2::text[]))
         from option_list l where l.tenant_id = i.tenant_id and l.id = i.option_list_id and l.code = 'office_roles' and i.code = $1",
    )
    .bind(code)
    .bind(roles)
    .exec()
    .await
}
