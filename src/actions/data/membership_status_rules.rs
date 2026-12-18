//! Le query di `http::handlers::membership_status_rules`.

use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::memberships::conflict;
use crate::error::AppError;
use crate::sql::Fetch as _;

/// Scarto dall'ancora, in mesi e giorni (es. 5 mesi di tolleranza dopo la fine del periodo).
#[laravel::input]
#[derive(Serialize, Clone, Copy, Default, utoipa::ToSchema)]
pub struct Offset {
    pub months: i32,
    pub days: i32,
}

/// Da dove si conta l'inizio o la fine di uno stato: la domanda, l'ammissione, l'inizio o la
/// fine del periodo coperto dalla quota. Solo per il contratto: nel codice resta un testo.
#[derive(Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum Anchor {
    Application,
    Admission,
    PeriodStart,
    PeriodEnd,
}

#[laravel::input]
#[derive(Serialize, utoipa::ToSchema)]
pub struct StatusRule {
    /// Tipo di tessera; assente = vale per tutti i tipi dell'entità.
    pub membership_type_id: Option<Uuid>,
    pub code: String,
    pub label: String,
    /// Assente nelle regole manuali.
    #[schema(value_type = Option<Anchor>)]
    pub start_anchor: Option<String>,
    #[serde(default)]
    pub start_offset: Offset,
    /// Come `start_anchor`; assente = senza fine. Il giorno di fine è compreso: «per 3 mesi
    /// dall'ammissione» è `admission` con 3 mesi e −1 giorno.
    #[schema(value_type = Option<Anchor>)]
    pub end_anchor: Option<String>,
    #[serde(default)]
    pub end_offset: Offset,
    #[serde(default)]
    pub is_manual: bool,
    #[serde(default)]
    pub ends_membership: bool,
    pub end_reason_code: Option<String>,
    #[serde(default)]
    pub counts_as_member: bool,
    #[serde(default)]
    pub can_vote: bool,
    #[serde(default)]
    pub portal_access: bool,
    #[serde(default)]
    pub card_valid: bool,
    #[serde(default = "crate::support::yes")]
    pub renewal_reminders: bool,
    #[serde(default)]
    pub sort: i32,
}

/// Una regola di stato come sta nella tabella, con l'etichetta nella lingua chiesta.
#[derive(sqlx::FromRow)]
pub struct RuleRow {
    pub membership_type_id: Option<Uuid>,
    pub code: String,
    pub label: String,
    pub start_anchor: Option<String>,
    pub start_months: i32,
    pub start_days: i32,
    pub end_anchor: Option<String>,
    pub end_months: i32,
    pub end_days: i32,
    pub is_manual: bool,
    pub ends_membership: bool,
    pub end_reason_code: Option<String>,
    pub counts_as_member: bool,
    pub can_vote: bool,
    pub portal_access: bool,
    pub card_valid: bool,
    pub renewal_reminders: bool,
    pub sort: i32,
}

/// Le regole di stato di un'entità, nell'ordine di valutazione.
pub async fn rules(legal_entity_id: Uuid, locale: &str) -> laravel::Result<Vec<RuleRow>> {
    // SQL: etichetta dal jsonb della lingua, con ripiego sulla prima
    crate::sql::query(
        "select membership_type_id, code,
                coalesce(label_i18n ->> $2, label_i18n ->> 'it', (select value from jsonb_each_text(label_i18n) limit 1)) as label,
                start_anchor, start_offset_months as start_months,
                start_offset_days as start_days, end_anchor,
                end_offset_months as end_months,
                end_offset_days as end_days, is_manual, ends_membership, end_reason_code,
                counts_as_member, can_vote, portal_access, card_valid, renewal_reminders, sort
         from membership_status_rule where legal_entity_id = $1
         order by is_manual, membership_type_id is null, sort, code",
    )
    .bind(legal_entity_id)
    .bind(locale)
    .all()
    .await
}

/// Numero socio, nome e cognome della persona e nome dell'ente socio di un rapporto.
pub async fn member_names(
    membership_id: Uuid,
) -> laravel::Result<(i32, Option<String>, Option<String>, Option<String>)> {
    db::table("membership as m")
        .left_join(
            "person as p",
            col("p.tenant_id").eq(col("m.tenant_id")) & col("p.id").eq(col("m.person_id")),
        )
        .left_join(
            "organization as o",
            col("o.tenant_id").eq(col("m.tenant_id")) & col("o.id").eq(col("m.organization_id")),
        )
        .select(["m.member_number", "p.first_name", "p.last_name", "o.name"])
        .filter(col("m.id").eq(membership_id))
        .sole()
        .await
}

/// Lo stato di oggi del socio.
pub async fn status_code(membership_id: Uuid) -> laravel::Result<Option<String>> {
    db::table("membership")
        .select(["status_code"])
        .filter(col("id").eq(membership_id))
        .sole()
        .await
}

/// Toglie tutte le regole di stato dell'entità.
pub async fn delete_rules(legal_entity_id: Uuid) -> laravel::Result<u64> {
    db::table("membership_status_rule")
        .filter(col("legal_entity_id").eq(legal_entity_id))
        .delete()
        .await
}

/// Salva una regola di stato dell'entità, col nome nella lingua `locale`.
pub async fn insert_rule(
    legal_entity_id: Uuid,
    locale: &str,
    r: &StatusRule,
) -> Result<u64, AppError> {
    // SQL: nome nel jsonb della lingua
    crate::sql::query(
        "insert into membership_status_rule (legal_entity_id, membership_type_id, code, label_i18n,
                start_anchor, start_offset_months, start_offset_days, end_anchor, end_offset_months,
                end_offset_days, is_manual, ends_membership, end_reason_code,
                counts_as_member, can_vote, portal_access, card_valid, renewal_reminders, sort)
         values ($1, $2, $3, jsonb_build_object($4::text, $5::text), $6, $7, $8,
                 $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20)",
    )
    .bind(legal_entity_id)
    .bind(r.membership_type_id)
    .bind(&r.code)
    .bind(locale)
    .bind(r.label.trim())
    .bind(&r.start_anchor)
    .bind(r.start_offset.months)
    .bind(r.start_offset.days)
    .bind(&r.end_anchor)
    .bind(r.end_offset.months)
    .bind(r.end_offset.days)
    .bind(r.is_manual)
    .bind(r.ends_membership)
    .bind(&r.end_reason_code)
    .bind(r.counts_as_member)
    .bind(r.can_vote)
    .bind(r.portal_access)
    .bind(r.card_valid)
    .bind(r.renewal_reminders)
    .bind(r.sort)
    .exec()
    .await
    .map_err(conflict)
}

/// I soci attivi dell'entità che oggi possono votare, secondo la regola del loro stato.
pub async fn voters(legal_entity_id: Uuid) -> laravel::Result<Vec<Uuid>> {
    // SQL: la regola del tipo di tessera vince su quella di tutta l'entità, come in query_data
    let rows: Vec<(Uuid,)> = crate::sql::query(
        "select m.id from membership m
         where m.legal_entity_id = $1 and m.ended_on is null
           and coalesce((select r.can_vote from membership_status_rule r
                         where r.legal_entity_id = m.legal_entity_id and r.code = m.status_code
                           and (r.membership_type_id is null or r.membership_type_id = m.membership_type_id)
                         order by r.membership_type_id is null limit 1), false)",
    )
    .bind(legal_entity_id)
    .all()
    .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}
