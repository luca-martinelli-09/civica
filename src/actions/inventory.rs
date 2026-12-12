//! Beni dell'ente (analisi M16, schema §5.10): categorie (bene singolo o a quantità per
//! variante), beni singoli con codice d'inventario stampato nel QR, ubicazione, stato e
//! condizione dagli elenchi di opzioni, manutenzioni; articoli a quantità con il disponibile
//! calcolato dalle consegne aperte. Stati, condizioni e tipi di consegna sono elenchi dell'ente
//! (`asset_statuses`, `asset_conditions`, `loan_kinds`) con il comportamento in `attrs.behavior`:
//! si creano alla prima occorrenza e l'ente li modifica come gli altri elenchi.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use serde_json::json;
use uuid::Uuid;

use laravel::db::{self, col, values};
use laravel::model::create;

use crate::error::AppError;
use crate::models::{self, OptionItem};

/// Un bene, una categoria o una quantità non validi (`asset.invalid`, con `detail`).
pub(crate) fn invalid(why: impl Into<String>) -> AppError {
    AppError::AssetInvalid(why.into())
}

/// Elenchi predefiniti: codice, nome, voci (codice, etichetta, comportamento).
/// Voce predefinita: codice, etichetta, comportamento.
type Item = (&'static str, &'static str, &'static str);

pub(crate) const LISTS: [(&str, &str, &[Item]); 3] = [
    (
        "asset_statuses",
        "Stati dei beni",
        &[
            ("available", "Disponibile", "available"),
            ("on_loan", "Consegnato", "on_loan"),
            ("repair", "In riparazione", "repair"),
            ("lost", "Smarrito", "lost"),
            ("retired", "Dismesso", "retired"),
        ],
    ),
    (
        "asset_conditions",
        "Condizioni dei beni",
        &[
            ("new", "Nuovo", ""),
            ("good", "Buono", ""),
            ("to_check", "Da revisionare", ""),
            ("damaged", "Danneggiato", ""),
        ],
    ),
    (
        "loan_kinds",
        "Tipi di consegna",
        &[
            ("endowment", "Dotazione", "endowment"),
            ("free_loan", "Comodato gratuito", "free_loan"),
            ("rental", "Noleggio", "rental"),
            ("temporary", "Prestito temporaneo", "temporary"),
        ],
    ),
];

pub(crate) async fn ensure_lists(locale: &str) -> Result<(), AppError> {
    for (code, name, items) in LISTS {
        // SQL: `on conflict do nothing returning id`: le voci solo a chi crea l'elenco
        let list: Option<Uuid> = crate::sql::query(
            "insert into option_list (code, name_i18n) values ($1, jsonb_build_object($2::text, $3::text))
             on conflict (tenant_id, code) do nothing returning id",
        )
        .bind(code)
        .bind(locale)
        .bind(name).scalar_optional()
        .await?;
        // solo un elenco appena nato riceve le voci: quelle che l'ente ha tolto non tornano
        let Some(list) = list else { continue };
        for (sort, (item, label, behavior)) in items.iter().enumerate() {
            let attrs = if behavior.is_empty() {
                json!({})
            } else {
                json!({ "behavior": behavior })
            };
            create!(OptionItem {
                option_list_id: list,
                code: *item,
                label_i18n: json!({ locale: label }),
                sort: sort as i32,
                attrs,
            })
            .await?;
        }
    }
    Ok(())
}

/// La voce esiste ed è attiva nell'elenco.
pub(crate) async fn in_list(list: &str, code: &str) -> Result<bool, AppError> {
    Ok(items_of(list)
        .filter(col("i.code").eq(code) & col("i.active").eq(true))
        .exists()
        .await?)
}

/// Le voci dell'elenco `list` (`i`, con l'elenco `l`).
pub(crate) fn items_of(list: &str) -> db::Builder {
    db::table("option_item as i")
        .join("option_list as l", col("l.id").eq(col("i.option_list_id")))
        .filter(col("l.code").eq(list))
}
/// Le revisioni previste entro 14 giorni (o passate) vanno, una volta per revisione, nell'email a
/// chi gestisce l'inventario della sezione del bene (o di tutto l'ente). Solo l'ultima revisione di
/// ogni bene e solo i beni non dismessi (worker).
pub async fn send_maintenance_reminders() -> Result<usize, AppError> {
    let tenants: Vec<(Uuid, String, String)> = db::table("platform.tenant")
        .select(["id", "name", "default_locale"])
        .filter(col("status").eq("active"))
        .get()
        .await?;
    let mut sent = 0;
    for (tenant, tenant_name, locale) in tenants {
        let one = crate::tenancy::run(tenant, async || {
            // SQL: solo l'ultima manutenzione di ogni bene (sottoquery ordinata), giorni dell'ente
            let due: Vec<(Uuid, Uuid, String, NaiveDate)> = crate::sql::query(
                "select m.id, a.section_id, a.code || ' · ' || a.name, m.next_due
                 from asset_maintenance m join asset a on a.tenant_id = m.tenant_id and a.id = m.asset_id
                 where m.reminded_on is null and m.next_due <= (now() at time zone 'Europe/Rome')::date + 14 and a.disposed_on is null
                   and m.id = (select x.id from asset_maintenance x where x.asset_id = a.id
                               order by x.done_on desc, x.id desc limit 1)
                 order by m.next_due",
            ).all()
            .await?;
            let mut lists: std::collections::BTreeMap<(Option<Uuid>, String), Vec<String>> =
                Default::default();
            for (_, section, name, next_due) in &due {
                // SQL: CTE di chi gestisce l'inventario, della sezione o di tutto l'ente
                let managers: Vec<(Option<Uuid>, String)> = crate::sql::query(
                    "with holders as (
                         select a.person_id, a.email, ra.section_id
                         from role_assignment ra
                         join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
                         join account a on a.tenant_id = ra.tenant_id and a.id = ra.account_id
                         where (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
                           and a.status = 'active'
                           and ((r.is_system and r.key = 'admin')
                                or exists (select 1 from role_permission rp where rp.tenant_id = r.tenant_id
                                           and rp.role_id = r.id and rp.permission = 'inventory.manage'))
                           and (ra.section_id = $1 or num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0))
                     select distinct person_id, email from holders
                     where section_id = $1 or not exists (select 1 from holders where section_id = $1)",
                )
                .bind(section).all()
                .await?;
                let line = format!("- {name} · entro il {}", next_due.format("%d/%m/%Y"));
                for manager in managers {
                    lists.entry(manager).or_default().push(line.clone());
                }
            }
            for ((person, email), lines) in lists {
                crate::messages::enqueue_email(
                    crate::messages::NewEmail {
                        source: None,
                        person_id: person,
                        recipient: &email,
                        template: "asset-maintenance-due",
                        locale: &locale,
                        payload: serde_json::json!({"count": lines.len(), "list": lines.join("\n"), "tenant": tenant_name}),
                    },
                )
                .await?;
                sent += 1;
            }
            let ids: Vec<Uuid> = due.iter().map(|d| d.0).collect();
            models::AssetMaintenance::query()
                .filter(models::AssetMaintenance::id.is_in(ids))
                .update_values(values! { reminded_on: db::raw!("(now() at time zone 'Europe/Rome')::date") })
                .await?;
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "promemoria delle revisioni dei beni", one);
    }
    Ok(sent)
}
