//! Le query di `http::handlers::portal_cards`.

use laravel::db::{self, col, values};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// La tessera come la disegna il modello "tessera" dell'ente: una pagina HTML senza script, da
/// mostrare isolata, con le sue misure in pixel CSS.
#[derive(Serialize, utoipa::ToSchema)]
pub struct CardPage {
    pub html: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PortalCard {
    pub entity_name: String,
    pub member_number: i32,
    pub type_name: Option<String>,
    pub status_label: Option<String>,
    /// Lo stato del socio rende valida la tessera.
    pub valid: bool,
    pub covered_until: Option<chrono::NaiveDate>,
    pub code: String,
    #[serde(skip)]
    pub legal_entity_id: Uuid,
    /// Si può salvare in Google Wallet: l'entità o la piattaforma hanno un emittente.
    #[sqlx(skip)]
    pub google_wallet: bool,
    #[sqlx(skip)]
    pub verify_url: String,
    /// QR della verifica, in SVG.
    #[sqlx(skip)]
    pub qr_svg: String,
    /// Assente se il modello dell'ente non si compone.
    #[sqlx(skip)]
    pub page: Option<CardPage>,
}

/// Validità della tessera: stato con l'effetto "tessera valida" e rapporto non cessato.
pub const CARD_SELECT: &str = "select e.name as entity_name, m.member_number,
        coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name,
        coalesce(r.label_i18n ->> $1, r.label_i18n ->> 'it') as status_label,
        (m.ended_on is null and coalesce(r.card_valid, false)) as valid,
        (select max(ends_on) from membership_period x where x.tenant_id = m.tenant_id and x.membership_id = m.id) as covered_until,
        m.card_code as code, m.legal_entity_id
     from membership m
     join legal_entity e on e.tenant_id = m.tenant_id and e.id = m.legal_entity_id
     left join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
     left join lateral (select * from membership_status_rule r
                        where r.tenant_id = m.tenant_id and r.legal_entity_id = m.legal_entity_id and r.code = m.status_code
                          and (r.membership_type_id is null or r.membership_type_id = m.membership_type_id)
                        order by r.membership_type_id is null limit 1) r on true";

/// Dà il codice alle tessere vive della persona che non l'hanno ancora: nasce alla prima richiesta.
pub async fn ensure_codes(person: Uuid) -> laravel::Result<()> {
    db::table("membership")
        .filter(
            col("person_id").eq(person) & col("ended_on").is_null() & col("card_code").is_null(),
        )
        .update(values! {
            card_code: db::raw!("upper(substr(md5(gen_random_uuid()::text), 1, 16))"),
        })
        .await?;
    Ok(())
}

/// Le tessere vive della persona, per entità; URL e QR restano da riempire.
pub async fn list(locale: &str, person: Uuid) -> laravel::Result<Vec<PortalCard>> {
    // SQL: la tessera con entità, stato e copertura da più tabelle (`CARD_SELECT`)
    crate::sql::query_built(&format!(
        "{CARD_SELECT} where m.person_id = $2 and m.ended_on is null order by e.name"
    ))
    .bind(locale)
    .bind(person)
    .all()
    .await
}

/// Numero, categoria, copertura ed entità della tessera viva della persona col codice dato, se c'è.
pub async fn card(
    person: Uuid,
    code: &str,
) -> laravel::Result<Option<(i32, String, Option<laravel::time::civil::Date>, Uuid)>> {
    db::table("membership as m")
        .select((
            "m.member_number",
            "m.category",
            db::raw!(
                "(select max(ends_on) from membership_period x
                      where x.tenant_id = m.tenant_id and x.membership_id = m.id)"
            )
            .alias("until"),
            "m.legal_entity_id",
        ))
        .filter(
            col("m.person_id").eq(person)
                & col("m.card_code").eq(code)
                & col("m.ended_on").is_null(),
        )
        .first()
        .await
}

/// La tessera viva per Google Wallet: i dati della tessera, l'entità e il nome del socio.
pub struct WalletCard {
    pub number: i32,
    pub category: String,
    pub until: Option<laravel::time::civil::Date>,
    pub admitted_on: Option<laravel::time::civil::Date>,
    pub legal_entity_id: Uuid,
    pub entity_name: String,
    pub name: String,
}

/// La tessera viva della persona col codice dato, per Google Wallet, se c'è.
pub async fn wallet_card(person: Uuid, code: &str) -> laravel::Result<Option<WalletCard>> {
    type Row = (
        i32,
        String,
        Option<laravel::time::civil::Date>,
        Option<laravel::time::civil::Date>,
        Uuid,
        String,
        String,
    );
    let row: Option<Row> = db::table("membership as m")
        .join(
            "legal_entity as e",
            col("e.id").eq(col("m.legal_entity_id")),
        )
        .join("person as p", col("p.id").eq(col("m.person_id")))
        .select((
            "m.member_number",
            "m.category",
            db::raw!(
                "(select max(ends_on) from membership_period x
                      where x.tenant_id = m.tenant_id and x.membership_id = m.id)"
            )
            .alias("until"),
            "m.admitted_on",
            "m.legal_entity_id",
            "e.name",
            db::raw!("concat_ws(' ', p.first_name, p.last_name)").alias("name"),
        ))
        .filter(
            col("m.person_id").eq(person)
                & col("m.card_code").eq(code)
                & col("m.ended_on").is_null(),
        )
        .first()
        .await?;
    Ok(row.map(
        |(number, category, until, admitted_on, legal_entity_id, entity_name, name)| WalletCard {
            number,
            category,
            until,
            admitted_on,
            legal_entity_id,
            entity_name,
            name,
        },
    ))
}
