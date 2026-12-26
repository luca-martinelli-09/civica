//! Le query di `http::handlers::custom_fields`.

use laravel::db::{self, col};
use uuid::Uuid;

use crate::actions::custom_fields::{FieldType, PortalAccess, PrivacyClass, scope};
use crate::models;
use crate::sql::Fetch as _;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct FieldInput {
    pub group_id: Uuid,
    /// Chiave stabile nei valori; non si cambia dopo la creazione.
    pub key: String,
    #[validate(required.message("structure.name_required"))]
    pub label: String,
    pub help: Option<String>,
    #[serde(rename = "type")]
    pub field_type: FieldType,
    pub option_list_id: Option<Uuid>,
    #[serde(default)]
    pub required: bool,
    pub privacy_class: PrivacyClass,
    #[serde(default)]
    pub read_roles: Vec<String>,
    #[serde(default = "crate::support::yes")]
    pub active: bool,
    /// Nell'area riservata: `hidden` (predefinito), `read` o `edit`.
    #[serde(default)]
    pub portal: PortalAccess,
}

/// I gruppi attivi di un'entità: id, codice, entità, nome nella lingua e categoria dei beni.
pub async fn groups(
    locale: &str,
    entity: &str,
) -> laravel::Result<Vec<(Uuid, String, String, String, Option<String>)>> {
    let category = db::table("asset_category as c")
        .select(["c.code"])
        .filter(col("c.id").eq(col("custom_field_group.asset_category_id")));
    db::table("custom_field_group")
        .select(["id", "code", "entity"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select([category.alias("asset_category")])
        .filter(col("entity").is_in(scope(entity)) & col("active").eq(true))
        .order_by("sort")
        .order_by("name")
        .get()
        .await
}

/// Aggiunge un campo in fondo al suo gruppo; restituisce il suo id.
pub async fn insert(
    f: &FieldInput,
    key: String,
    locale: &str,
    label: String,
    help: Option<&str>,
) -> laravel::Result<Uuid> {
    // SQL: l'ordine è il successivo del gruppo
    crate::sql::query(
        "insert into custom_field_def (group_id, key, label_i18n, help_i18n, type, option_list_id, required,
                                       privacy_class, read_roles, active, portal,
                                       sort)
         values ($1, $2, jsonb_build_object($3::text, $4::text),
                 case when $5::text is null then null else jsonb_build_object($3::text, $5::text) end,
                 $6, $7, $8, $9, $10, $11, $12,
                 (select coalesce(max(sort), 0) + 1 from custom_field_def where group_id = $1))
         returning id",
    )
    .bind(f.group_id)
    .bind(key)
    .bind(locale)
    .bind(label)
    .bind(help)
    .bind(f.field_type)
    .bind(f.option_list_id)
    .bind(f.required)
    .bind(f.privacy_class)
    .bind(serde_json::json!(f.read_roles))
    .bind(f.active)
    .bind(f.portal)
    .scalar_one()
    .await
}

/// Il gruppo di un campo, se il campo c'è.
pub async fn group_of(id: Uuid) -> laravel::Result<Option<Uuid>> {
    db::table("custom_field_def")
        .filter(col("id").eq(id))
        .value("group_id")
        .await
}

/// La classe di riservatezza di un campo e i ruoli che lo leggono.
pub async fn privacy_of(id: Uuid) -> laravel::Result<Option<(PrivacyClass, Vec<String>)>> {
    // SQL: tipi del contratto e array jsonb
    let row: Option<(PrivacyClass, sqlx::types::Json<Vec<String>>)> = crate::sql::query(
        "select privacy_class, coalesce(read_roles, '[]') from custom_field_def where id = $1",
    )
    .bind(id)
    .optional()
    .await?;
    Ok(row.map(|(class, roles)| (class, roles.0)))
}

/// Modifica etichetta, aiuto e regole di un campo; dice quante righe ha toccato.
pub async fn update(
    id: Uuid,
    f: &FieldInput,
    locale: &str,
    label: String,
    help: Option<&str>,
) -> laravel::Result<u64> {
    // SQL: etichetta e aiuto si fondono nei jsonb
    crate::sql::query(
        "update custom_field_def set label_i18n = label_i18n || jsonb_build_object($2::text, $3::text),
                help_i18n = case when $4::text is null then help_i18n - $2
                                 else coalesce(help_i18n, '{}') || jsonb_build_object($2::text, $4::text) end,
                required = $5, privacy_class = $6, read_roles = $7, active = $8, option_list_id = coalesce($9, option_list_id), portal = $10
         where id = $1",
    )
    .bind(id)
    .bind(locale)
    .bind(label)
    .bind(help)
    .bind(f.required)
    .bind(f.privacy_class)
    .bind(serde_json::json!(f.read_roles))
    .bind(f.active)
    .bind(f.option_list_id)
    .bind(f.portal)
    .exec()
    .await
}

/// Chiave, entità del gruppo e se è un dato particolare.
pub async fn identity(id: Uuid) -> laravel::Result<Option<(String, String, bool)>> {
    // SQL: confronto nella selezione
    crate::sql::query(
        "select f.key, g.entity, f.privacy_class = 'special'
         from custom_field_def f join custom_field_group g on g.tenant_id = f.tenant_id and g.id = f.group_id
         where f.id = $1",
    )
    .bind(id)
    .optional()
    .await
}

/// Se qualcuno ha un valore per il campo. I dati particolari sono cifrati insieme, e non si sa di
/// chi è quale: basta che ce ne sia uno.
pub async fn has_values(key: &str, entity: &str, special: bool) -> laravel::Result<bool> {
    let tables: &[&str] = match entity {
        "party" => &["person", "organization"],
        "relationship" => &["person_relationship"],
        "person" => &["person"],
        "organization" => &["organization"],
        "asset" => &["asset"],
        "offer" => &["offer"],
        "membership" => &["membership"],
        _ => &["enrollment"],
    };
    for table in tables {
        let used = if special {
            db::table(*table)
                .filter(col("custom_special_enc").is_not_null())
                .exists()
                .await?
        } else {
            // SQL: un valore dentro `custom`, nome della tabella dall'elenco qui sopra
            crate::sql::query_built(&format!(
                "select exists (select 1 from {table} where custom -> $1 <> 'null')"
            ))
            .bind(key.to_owned())
            .scalar_one()
            .await?
        };
        if used {
            return Ok(true);
        }
    }
    Ok(false)
}
