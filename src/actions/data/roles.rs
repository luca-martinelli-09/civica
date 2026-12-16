//! Le query di `http::handlers::roles` e dei nomi di ruoli e ambiti usati da `person_access`.

use chrono::NaiveDate;
use laravel::db::{self, col, values};
use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;
use crate::models;
use crate::sql::Fetch as _;

pub(crate) const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";

pub(crate) const SCOPE_NAME: &str = "coalesce(
        (select coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') from section s
         where s.tenant_id = ra.tenant_id and s.id = ra.section_id),
        (select coalesce(g.name_i18n ->> $1, g.name_i18n ->> 'it') from standing_group g
         where g.tenant_id = ra.tenant_id and g.id = ra.standing_group_id))";

#[derive(Serialize, utoipa::ToSchema)]
pub struct Role {
    pub id: Uuid,
    pub key: String,
    pub name: String,
    /// Il ruolo di sistema `admin` ha tutti i permessi e non si modifica.
    pub is_system: bool,
    /// `all`, `section`, `group` (quale si sceglie assegnandolo) o `own` (le persone che segue).
    pub reach: String,
    pub permissions: Vec<String>,
    /// Assegnazioni in corso.
    pub holders: i64,
}

/// Ambito possibile di un'assegnazione: una sezione o un gruppo.
#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct Scope {
    /// `section` o `group`.
    pub kind: String,
    pub id: Uuid,
    pub name: String,
}

#[derive(db::FromRow)]
struct RoleRow {
    id: Uuid,
    key: String,
    name: String,
    is_system: bool,
    reach: String,
    holders: i64,
}

/// I ruoli (tutti o uno), di sistema prima, con i permessi e quante assegnazioni sono in corso.
pub async fn roles(locale: &str, only: Option<Uuid>) -> Result<Vec<Role>, AppError> {
    let holders = db::table("role_assignment as a")
        .select([col("*").count()])
        .filter(col("a.role_id").eq(col("r.id")))
        .filter(db::raw!(
            "(now() at time zone 'Europe/Rome')::date >= a.valid_from and (a.valid_to is null or (now() at time zone 'Europe/Rome')::date <= a.valid_to)"
        ));
    let rows: Vec<RoleRow> = db::table("role as r")
        .select(["r.id", "r.key"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select(["r.is_system", "r.reach"])
        .add_select([holders.alias("holders")])
        .when_some(only, |q, id| q.filter(col("r.id").eq(id)))
        .order_by(db::raw!("not r.is_system"))
        .order_by("name")
        .get()
        .await?;
    let permissions: Vec<(Uuid, String)> = db::table("role_permission")
        .select(["role_id", "permission"])
        .when_some(only, |q, id| q.filter(col("role_id").eq(id)))
        .order_by("permission")
        .get()
        .await?;
    Ok(rows
        .into_iter()
        .map(|r| Role {
            permissions: permissions
                .iter()
                .filter(|(role, _)| *role == r.id)
                .map(|(_, p)| p.clone())
                .collect(),
            id: r.id,
            key: r.key,
            name: r.name,
            is_system: r.is_system,
            reach: r.reach,
            holders: r.holders,
        })
        .collect())
}

/// Le sezioni e i gruppi attivi, possibili ambiti di un'assegnazione.
pub async fn scopes(locale: &str) -> laravel::Result<Vec<Scope>> {
    let scope = |kind: &str, table: &str| {
        db::table(table)
            .select([db::raw!("{kind}::text").alias("kind")])
            .add_select(["id"])
            .add_select([models::name_in(locale).alias("name")])
            .filter(col("active").eq(true))
    };
    db::union_all([
        scope("section", "section"),
        scope("group", "standing_group"),
    ])
    .order_by(col("kind").desc())
    .order_by("name")
    .get()
    .await
}

/// Chi ha il ruolo, oggi o da una data futura.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Holder {
    /// L'assegnazione.
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub scope_name: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub note: Option<String>,
}

/// Le assegnazioni del ruolo in corso o future, per cognome.
pub async fn holders(locale: &str, id: Uuid) -> laravel::Result<Vec<Holder>> {
    // SQL: join con account e persona, nome dell'ambito dai jsonb i18n, date nel contratto
    crate::sql::query_built(&format!(
        "select ra.id, p.id as person_id, p.last_name || ' ' || p.first_name as person_name,
                {SCOPE_NAME} as scope_name, ra.valid_from, ra.valid_to, ra.note
         from role_assignment ra
         join account a on a.tenant_id = ra.tenant_id and a.id = ra.account_id
         join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
         where ra.role_id = $2 and (ra.valid_to is null or ra.valid_to >= (now() at time zone 'Europe/Rome')::date)
         order by 3, ra.valid_from"
    ))
    .bind(locale)
    .bind(id)
    .all()
    .await
}

/// Sostituisce i permessi del ruolo.
pub async fn set_permissions(role: Uuid, permissions: &[String]) -> Result<(), AppError> {
    db::table("role_permission")
        .filter(col("role_id").eq(role))
        .delete()
        .await?;
    if !permissions.is_empty() {
        let rows: Vec<_> = permissions
            .iter()
            .map(|p| values! { role_id: role, permission: p.as_str() })
            .collect();
        db::table("role_permission").insert_or_ignore(rows).await?;
    }
    Ok(())
}

/// Se un campo personalizzato si fa leggere dal ruolo o una carica lo concede: lo nominano per chiave.
pub async fn named(key: &str) -> laravel::Result<bool> {
    // SQL: la chiave dentro array jsonb
    crate::sql::query(
        "select exists (select 1 from custom_field_def where read_roles @> to_jsonb(array[$1::text]))
             or exists (select 1 from option_item where attrs -> 'grants_roles' @> to_jsonb(array[$1::text]))",
    )
    .bind(key.to_owned())
    .scalar_one()
    .await
}
