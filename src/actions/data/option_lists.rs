//! Le query di `http::handlers::option_lists`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Inserisce o aggiorna una voce della lista, fondendo l'etichetta nella lingua con le altre.
pub async fn upsert_item(
    list: Uuid,
    code: &str,
    locale: &str,
    label: &str,
    sort: i32,
    active: bool,
) -> laravel::Result<()> {
    // SQL: upsert che fonde le etichette con quelle già salvate (`label_i18n || excluded.label_i18n`)
    crate::sql::query(
        "insert into option_item (option_list_id, code, label_i18n, sort, active)
             values ($1, $2, jsonb_build_object($3::text, $4::text), $5, $6)
             on conflict (tenant_id, option_list_id, code) do update
             set label_i18n = option_item.label_i18n || excluded.label_i18n, sort = excluded.sort, active = excluded.active",
    )
    .bind(list)
    .bind(code)
    .bind(locale)
    .bind(label)
    .bind(sort)
    .bind(active).exec()
    .await?;
    Ok(())
}
