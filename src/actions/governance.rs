//! Organi e cariche (analisi M13, schema §5.11). I tipi di organo sono un catalogo dell'ente creato
//! alla prima occorrenza (assemblea dei soci, consiglio direttivo, organo di controllo, revisore);
//! le cariche vengono dall'elenco `office_roles` e restano nello storico quando finiscono. Le
//! adunanze e le delibere stanno su un libro a parte: la carica ne ricorda solo il riferimento
//! («Assemblea dei soci del 12/04/2025»). Permesso `governance.manage`.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::db::{self, values};
use laravel::model::create;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::error::AppError;
use crate::models::OptionItem;

/// Tipi di organo predefiniti: codice, nome, membri (`members` = soci, `offices` = cariche).
const TYPES: [(&str, &str, &str); 4] = [
    ("assembly", "Assemblea dei soci", "members"),
    ("board", "Consiglio direttivo", "offices"),
    ("control", "Organo di controllo", "offices"),
    ("auditor", "Revisore legale", "offices"),
];

const ROLES: [(&str, &str); 6] = [
    ("president", "Presidente"),
    ("vice_president", "Vicepresidente"),
    ("secretary", "Segretario"),
    ("treasurer", "Tesoriere"),
    ("councillor", "Consigliere"),
    ("member", "Componente"),
];

pub(crate) async fn ensure_defaults(locale: &str) -> Result<(), AppError> {
    // quelli che ci sono già restano (`on conflict do nothing`)
    let types: Vec<_> = TYPES
        .iter()
        .map(|(code, name, from)| {
            values! { code: *code, name_i18n: json!({ locale: name }), members_from: *from }
        })
        .collect();
    db::table("body_type").insert_or_ignore(types).await?;
    // SQL: `on conflict do nothing returning id`: le voci solo a chi crea l'elenco
    let list: Option<Uuid> = crate::sql::query(
        "insert into option_list (code, name_i18n) values ('office_roles', jsonb_build_object($1::text, 'Cariche'))
         on conflict (tenant_id, code) do nothing returning id",
    )
    .bind(locale).scalar_optional()
    .await?;
    if let Some(list) = list {
        for (sort, (code, label)) in ROLES.iter().enumerate() {
            create!(OptionItem {
                option_list_id: list,
                code: *code,
                label_i18n: json!({ locale: label }),
                sort: sort as i32,
            })
            .await?;
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Office {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub role: String,
    pub role_label: String,
    pub starts_on: NaiveDate,
    pub term_ends_on: Option<NaiveDate>,
    pub ended_on: Option<NaiveDate>,
    pub end_reason: Option<String>,
    /// Chi l'ha eletto o nominato, come nel libro delle adunanze.
    pub appointed_by: Option<String>,
    /// Compenso annuo; 0 = a titolo gratuito, assente = non indicato.
    pub compensation_cents: Option<i64>,
}

// SQL (con `OFFICES`): nomi e etichette delle cariche da altre tabelle, e il contratto in chrono
pub(crate) const OFFICES: &str =
    "select o.id, o.person_id, p.first_name || ' ' || p.last_name as person_name, o.role,
        coalesce((select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') from option_item i
                  join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
                  where l.code = 'office_roles' and i.code = o.role), o.role) as role_label,
        o.starts_on, o.term_ends_on, o.ended_on, o.end_reason, o.appointed_by, o.compensation_cents
     from office o join person p on p.tenant_id = o.tenant_id and p.id = o.person_id";
