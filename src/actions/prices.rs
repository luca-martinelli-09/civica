//! Voci di listino delle offerte (analisi §8.5, §16.1): ognuna punta a una voce d'entrata dell'ente
//! o direttamente a una natura; nel file di configurazione e nell'API per codice.

use crate::sql::Fetch as _;
use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;
use crate::models::{self, Section};

pub(crate) fn slug_ok(code: &str) -> bool {
    !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Voce di listino di un'offerta.
#[laravel::input]
#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct OfferPrice {
    pub code: String,
    pub label: String,
    pub amount_cents: i64,
    /// Voce d'entrata dell'ente (codice); in alternativa `revenue_nature`.
    pub revenue_category: Option<String>,
    /// Natura dell'entrata del catalogo, se la voce non passa da una voce dell'ente.
    pub revenue_nature: Option<String>,
    #[serde(default = "crate::http::handlers::option_lists::yes")]
    pub mandatory: bool,
    #[serde(default = "crate::http::handlers::option_lists::yes")]
    pub discountable: bool,
    #[serde(default = "crate::http::handlers::option_lists::yes")]
    pub refundable: bool,
    /// Conta nella detrazione del tipo di offerta (es. il corso sì, la quota associativa no).
    #[serde(default)]
    pub deductible: bool,
    /// Prezzo libero con questo minimo.
    #[serde(default)]
    pub pay_what_you_want_min_cents: Option<i64>,
    /// Prezzo riservato a una categoria di partecipante.
    #[serde(default)]
    pub participant_category: Option<String>,
    /// Piano rate (codice); assente = rata unica.
    #[serde(default)]
    pub installment_plan: Option<String>,
    /// Ripartizione fra sezioni (pacchetto multi-sport): `[{ section, share_bp }]`, somma 10000.
    #[serde(default)]
    #[schema(value_type = Option<Vec<SectionShare>>)]
    pub section_split: Option<serde_json::Value>,
    /// Tipo di tessera (codice) di cui la voce è la quota associativa: pagata, copre l'anno a chi è
    /// socio e fa entrare come socio da ratificare chi non lo è.
    #[serde(default)]
    pub membership_type: Option<String>,
    /// Categoria di chi entra come socio; assente = la prima del tipo.
    #[serde(default)]
    pub membership_category: Option<String>,
}

/// Quota di una sezione in un pacchetto, in punti base (10000 = tutto).
#[derive(utoipa::ToSchema)]
#[allow(dead_code)]
pub struct SectionShare {
    /// Codice della sezione.
    section: String,
    share_bp: i64,
}

pub(crate) async fn prices_of(locale: &str, offer: Uuid) -> Result<Vec<OfferPrice>, AppError> {
    let joined = |table: &str, key: &str| {
        col(format!("{table}.tenant_id")).eq(col("p.tenant_id"))
            & col(format!("{table}.id")).eq(col(format!("p.{key}")))
    };
    Ok(db::table("offer_price as p")
        .left_join("revenue_category as c", joined("c", "revenue_category_id"))
        .left_join(
            "installment_plan as ip",
            joined("ip", "installment_plan_id"),
        )
        .left_join("membership_type as mt", joined("mt", "membership_type_id"))
        .select(["p.code", "p.amount_cents", "c.code as revenue_category"])
        .add_select([
            db::raw!("coalesce(p.label_i18n ->> {locale}, p.label_i18n ->> 'it')").alias("label"),
        ])
        .add_select([
            "p.revenue_nature_code as revenue_nature",
            "p.mandatory",
            "p.discountable",
            "p.refundable",
            "p.deductible",
            "p.pay_what_you_want_min_cents",
            "p.participant_category",
            "ip.code as installment_plan",
            "p.section_split",
            "mt.code as membership_type",
            "p.membership_category",
        ])
        .filter(col("p.offer_id").eq(offer))
        .order_by("p.sort")
        .order_by("p.code")
        .get()
        .await?)
}

/// Sostituisce il listino dell'offerta: voci per codice; una voce già addebitata non si toglie.
pub(crate) async fn save_prices(
    locale: &str,
    offer: Uuid,
    prices: &[OfferPrice],
) -> Result<(), AppError> {
    for p in prices {
        if !slug_ok(&p.code) || p.label.trim().is_empty() || p.amount_cents < 0 {
            return Err(AppError::PriceInvalid(p.code.clone()));
        }
        if p.revenue_category.is_some() == p.revenue_nature.is_some() {
            return Err(AppError::PriceInvalid(format!(
                "{}: serve una voce d'entrata o una natura",
                p.code
            )));
        }
    }
    for p in prices {
        if let Some(split) = p.section_split.as_ref().filter(|s| !s.is_null()) {
            check_split(split)
                .await
                .map_err(|why| AppError::PriceInvalid(format!("{}: {why}", p.code)))?;
        }
    }
    let codes: Vec<&str> = prices.iter().map(|p| p.code.as_str()).collect();
    models::OfferPrice::query()
        .filter(models::OfferPrice::offer_id.eq(offer))
        .filter(models::OfferPrice::code.is_not_in(codes.clone()))
        .delete()
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_foreign_key_violation() => AppError::PriceInUse,
            _ => e.into(),
        })?;
    for (sort, p) in prices.iter().enumerate() {
        let category: Option<Uuid> = match &p.revenue_category {
            Some(code) => Some(
                db::table("revenue_category")
                    .filter(col("code").eq(code))
                    .value::<Uuid>("id")
                    .await?
                    .ok_or_else(|| {
                        AppError::PriceInvalid(format!("voce d'entrata sconosciuta: {code}"))
                    })?,
            ),
            None => None,
        };
        let plan: Option<Uuid> = match &p.installment_plan {
            Some(code) => Some(
                db::table("installment_plan")
                    .filter(col("code").eq(code))
                    .value::<Uuid>("id")
                    .await?
                    .ok_or_else(|| {
                        AppError::PriceInvalid(format!("piano rate sconosciuto: {code}"))
                    })?,
            ),
            None => None,
        };
        // il tipo di tessera dell'entità dell'offerta, e una sua categoria
        let membership_type: Option<Uuid> = match &p.membership_type {
            Some(code) => {
                // SQL: categorie in un `text[]` del tipo di tessera
                let (id, categories): (Uuid, Vec<String>) = crate::sql::query(
                    "select t.id, t.categories from membership_type t
                     join offer o on o.id = $2 join section s on s.tenant_id = o.tenant_id and s.id = o.section_id
                     where t.code = $1 and t.legal_entity_id = s.legal_entity_id",
                )
                .bind(code)
                .bind(offer).optional()
                .await?
                .ok_or_else(|| AppError::PriceInvalid(format!("tipo di tessera sconosciuto: {code}")))?;
                if p.membership_category
                    .as_ref()
                    .is_some_and(|c| !categories.contains(c))
                {
                    return Err(AppError::PriceInvalid(format!(
                        "{}: categoria del socio",
                        p.code
                    )));
                }
                Some(id)
            }
            None => None,
        };
        // SQL: upsert che fonde l'etichetta nel jsonb delle lingue
        crate::sql::query(
            "insert into offer_price (offer_id, code, label_i18n, amount_cents, revenue_category_id, revenue_nature_code,
                                      mandatory, discountable, refundable, pay_what_you_want_min_cents,
                                      participant_category, sort, installment_plan_id, section_split,
                                      membership_type_id, membership_category, deductible)
             values ($1, $2, jsonb_build_object($3::text, $4::text), $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
             on conflict (tenant_id, offer_id, code) do update
             set label_i18n = offer_price.label_i18n || excluded.label_i18n, amount_cents = excluded.amount_cents,
                 revenue_category_id = excluded.revenue_category_id, revenue_nature_code = excluded.revenue_nature_code,
                 mandatory = excluded.mandatory, discountable = excluded.discountable, refundable = excluded.refundable,
                 pay_what_you_want_min_cents = excluded.pay_what_you_want_min_cents,
                 participant_category = excluded.participant_category, sort = excluded.sort,
                 installment_plan_id = excluded.installment_plan_id, section_split = excluded.section_split,
                 membership_type_id = excluded.membership_type_id, membership_category = excluded.membership_category,
                 deductible = excluded.deductible",
        )
        .bind(offer)
        .bind(&p.code)
        .bind(locale)
        .bind(p.label.trim())
        .bind(p.amount_cents)
        .bind(category)
        .bind(&p.revenue_nature)
        .bind(p.mandatory)
        .bind(p.discountable)
        .bind(p.refundable)
        .bind(p.pay_what_you_want_min_cents)
        .bind(p.participant_category.as_deref().filter(|c| !c.is_empty()))
        .bind(i16::try_from(sort).unwrap_or(i16::MAX))
        .bind(plan)
        .bind(p.section_split.as_ref().filter(|s| !s.is_null()))
        .bind(membership_type)
        .bind(p.membership_category.as_deref().filter(|c| !c.is_empty()))
        .bind(p.deductible).exec()
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_foreign_key_violation() => {
                AppError::PriceInvalid(format!("{}: natura sconosciuta", p.code))
            }
            _ => e.into(),
        })?;
    }
    Ok(())
}

/// La ripartizione ha sezioni dell'ente, ognuna una volta, e quote che fanno il totale.
async fn check_split(split: &serde_json::Value) -> Result<(), String> {
    let shares: Vec<(String, i64)> = split
        .as_array()
        .ok_or("ripartizione: un elenco")?
        .iter()
        .map(|s| {
            Some((
                s.get("section")?.as_str()?.to_owned(),
                s.get("share_bp")?.as_i64().filter(|b| *b > 0)?,
            ))
        })
        .collect::<Option<_>>()
        .ok_or("ripartizione: sezione e quota positiva")?;
    if shares.iter().map(|s| s.1).sum::<i64>() != 10_000 {
        return Err("ripartizione: le quote fanno il 100%".into());
    }
    let codes: Vec<&str> = shares.iter().map(|s| s.0.as_str()).collect();
    let known: std::collections::HashSet<String> = Section::query()
        .filter(Section::code.is_in(codes.clone()))
        .pluck(Section::code)
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .collect();
    if known.len() != codes.len() {
        return Err("ripartizione: sezioni sconosciute o ripetute".into());
    }
    Ok(())
}
