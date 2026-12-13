//! Le query di `http::handlers::guardianships`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::models::{EndReason, GuardianKind};
use crate::sql::Fetch as _;

/// L'altra persona della tutela, vista dalla scheda.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FamilyLink {
    pub id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: Option<NaiveDate>,
    pub kind: GuardianKind,
    pub can_view: bool,
    pub can_enroll: bool,
    pub can_pay: bool,
    pub receives_communications: bool,
    pub can_sign: bool,
    pub restriction_note: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub end_reason: Option<EndReason>,
}

const LINK_COLUMNS: &str = "g.id, p.id as person_id, p.first_name, p.last_name, p.birth_date,
    g.kind, g.can_view, g.can_enroll, g.can_pay, g.receives_communications, g.can_sign,
    g.restriction_note, g.valid_from, g.valid_to, g.end_reason";

/// Le tutele della persona viste dall'altro lato: `other` è la colonna dell'altra persona, `this`
/// quella della persona (`guardian_id`/`ward_id`), prima le tutele in corso.
pub async fn links(person: Uuid, other: &str, this: &str) -> laravel::Result<Vec<FamilyLink>> {
    // SQL: join con la persona, `nulls last` e date chrono del contratto
    crate::sql::query_built(&format!(
        "select {LINK_COLUMNS} from guardianship g
             join person p on p.tenant_id = g.tenant_id and p.id = g.{other}
             where g.{this} = $1 and p.deleted_at is null and p.merged_into_person_id is null
             order by g.valid_to is not null, g.valid_to desc, p.birth_date nulls last, p.first_name"
    ))
    .bind(person)
    .all()
    .await
}
