//! La tessera del socio in Google Wallet (pass «Generic»): l'aspetto scelto dall'ente per ogni
//! entità, l'emittente (quello dell'entità o della piattaforma) e il link «Salva in Google Wallet»,
//! un JWT firmato con la chiave dell'account di servizio.
//!
//! Il JWT porta classe e oggetto interi: basta al primo salvataggio. Google però ignora quelli che
//! esistono già, quindi prima si aggiornano con l'API REST (classe sempre, oggetto se c'è): così
//! un nuovo aspetto o una tessera rinnovata arrivano a chi l'aveva già salvata.

use std::sync::Arc;

use laravel::db::{self, col, values};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::actions::data::portal_cards::WalletCard;
use crate::error::AppError;

const CONTEXT: &str = "wallet_pass.key";
const SCOPE: &str = "https://www.googleapis.com/auth/wallet_object.issuer";

/// Un emittente di Google Wallet: l'ID della console e l'account di servizio che firma.
pub struct Issuer {
    pub issuer_id: String,
    pub email: String,
    pub key_pem: String,
}

/// La chiave JSON dell'account di servizio, come la scarica Google Cloud.
#[derive(Deserialize)]
struct ServiceAccount {
    client_email: String,
    private_key: String,
}

impl Issuer {
    /// Dall'ID dell'emittente e dal JSON della chiave; la chiave deve firmare davvero.
    pub fn parse(issuer_id: &str, key_json: &str) -> Result<Self, AppError> {
        let issuer_id = issuer_id.trim();
        if issuer_id.is_empty() || !issuer_id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(AppError::WalletInvalid("ID emittente".into()));
        }
        let account: ServiceAccount = serde_json::from_str(key_json.trim())
            .map_err(|_| AppError::WalletInvalid("chiave JSON".into()))?;
        jsonwebtoken::EncodingKey::from_rsa_pem(account.private_key.as_bytes())
            .map_err(|_| AppError::WalletInvalid("chiave privata".into()))?;
        Ok(Self {
            issuer_id: issuer_id.to_owned(),
            email: account.client_email,
            key_pem: account.private_key,
        })
    }

    /// L'emittente della piattaforma: `GOOGLE_WALLET_ISSUER_ID` e il file della chiave
    /// `GOOGLE_WALLET_KEY_FILE`. Senza, solo le entità con un emittente proprio.
    pub fn from_env() -> Option<Arc<Self>> {
        let id = std::env::var("GOOGLE_WALLET_ISSUER_ID").ok()?;
        let path = std::env::var("GOOGLE_WALLET_KEY_FILE").ok()?;
        let json = std::fs::read_to_string(&path)
            .inspect_err(|e| tracing::warn!("GOOGLE_WALLET_KEY_FILE: {e}"))
            .ok()?;
        Self::parse(&id, &json)
            .inspect_err(|e| tracing::warn!("emittente Google Wallet della piattaforma: {e}"))
            .ok()
            .map(Arc::new)
    }
}

/// Un dato della tessera da mettere nel pass.
#[derive(
    Serialize,
    Deserialize,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Debug,
    laravel::prelude::Enum,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WalletField {
    Number,
    Category,
    ValidUntil,
    MemberSince,
    Year,
}

impl WalletField {
    fn id(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Category => "category",
            Self::ValidUntil => "valid_until",
            Self::MemberSince => "member_since",
            Self::Year => "year",
        }
    }

    fn default_label(self) -> &'static str {
        match self {
            Self::Number => "Tessera n°",
            Self::Category => "Categoria",
            Self::ValidUntil => "Scadenza",
            Self::MemberSince => "Socio dal",
            Self::Year => "Anno",
        }
    }
}

/// Una voce di una riga: il dato e la sua etichetta (vuota = quella predefinita).
#[laravel::input]
#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct WalletItem {
    pub field: WalletField,
    pub label: Option<String>,
}

/// L'aspetto della tessera in Google Wallet. Google mette i dati in posti fissi: in alto logo e
/// titolo, poi il nome del socio col sottotitolo, le righe di dati, il QR della verifica e in fondo
/// l'immagine grande.
#[laravel::input]
#[derive(Serialize, Clone, Debug, utoipa::ToSchema)]
pub struct Design {
    /// Il titolo accanto al logo; assente = il nome dell'entità.
    pub card_title: Option<String>,
    /// Sopra il nome del socio, es. «Socio»; assente = nessuno.
    pub subheader: Option<String>,
    /// Colore di sfondo `#rrggbb`; assente = il colore principale dell'entità.
    pub background: Option<String>,
    /// Il logo dell'entità in alto a sinistra.
    #[serde(default)]
    pub show_logo: bool,
    /// Righe di dati sotto il nome: al massimo 3, da 1 a 3 voci ciascuna.
    pub rows: Vec<Vec<WalletItem>>,
    /// Il dato scritto sotto il QR; assente = nessuno.
    pub barcode_text: Option<WalletField>,
    /// L'avviso di Google due giorni prima della scadenza.
    #[serde(default)]
    pub expiry_notification: bool,
}

impl Default for Design {
    fn default() -> Self {
        let item = |field| WalletItem { field, label: None };
        Self {
            card_title: None,
            subheader: Some("Socio".into()),
            background: None,
            show_logo: true,
            rows: vec![
                vec![item(WalletField::Number), item(WalletField::MemberSince)],
                vec![item(WalletField::Category), item(WalletField::ValidUntil)],
            ],
            barcode_text: Some(WalletField::Number),
            expiry_notification: true,
        }
    }
}

impl Design {
    /// Le regole di Google e le lunghezze consigliate dalle sue linee guida.
    pub fn validate(&self) -> Result<(), AppError> {
        let invalid = |what: &str| Err(AppError::WalletInvalid(what.into()));
        let len = |s: &Option<String>| s.as_deref().map_or(0, |s| s.chars().count());
        if len(&self.card_title) > 47 {
            return invalid("titolo troppo lungo");
        }
        if len(&self.subheader) > 40 {
            return invalid("sottotitolo troppo lungo");
        }
        if self.background.as_deref().is_some_and(|c| !is_hex_color(c)) {
            return invalid("colore");
        }
        if self.rows.len() > 3 || self.rows.iter().any(|r| r.is_empty() || r.len() > 3) {
            return invalid("righe");
        }
        let items = self.rows.iter().flatten();
        if items.clone().any(|i| len(&i.label) > 20) {
            return invalid("etichetta troppo lunga");
        }
        let mut seen: Vec<WalletField> = items.map(|i| i.field).collect();
        let total = seen.len();
        seen.sort_by_key(|f| f.id());
        seen.dedup();
        if seen.len() != total {
            return invalid("dato ripetuto");
        }
        Ok(())
    }
}

/// Il testo scritto, senza spazi intorno; vuoto vale assente.
fn text(s: &Option<String>) -> Option<&str> {
    s.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Aspetto, immagine grande ed emittente proprio dell'entità, come sono salvati.
pub struct Saved {
    pub design: Design,
    pub hero_sha256: Option<String>,
    pub issuer_id: Option<String>,
    pub account_email: Option<String>,
}

pub async fn saved(entity: Uuid) -> laravel::Result<Saved> {
    type Row = (Value, Option<String>, Option<String>, Option<String>);
    let row: Option<Row> = db::table("wallet_pass")
        .select(("design", "hero_sha256", "issuer_id", "account_email"))
        .filter(col("legal_entity_id").eq(entity))
        .first()
        .await?;
    let (design, hero_sha256, issuer_id, account_email) =
        row.unwrap_or((json!({}), None, None, None));
    Ok(Saved {
        // un aspetto salvato da una versione precedente si legge coi valori predefiniti che mancano
        design: serde_json::from_value(design).unwrap_or_default(),
        hero_sha256,
        issuer_id,
        account_email,
    })
}

pub async fn save_design(entity: Uuid, design: &Design) -> Result<(), AppError> {
    design.validate()?;
    let design = serde_json::to_value(design).map_err(|e| AppError::Internal(e.to_string()))?;
    upsert(entity, values! { design: design }).await
}

pub async fn save_hero(entity: Uuid, sha: Option<String>) -> Result<(), AppError> {
    upsert(entity, values! { hero_sha256: sha }).await
}

pub async fn save_issuer(
    state: &AppState,
    tenant: Uuid,
    entity: Uuid,
    issuer: Option<&Issuer>,
) -> Result<(), AppError> {
    let secret = match issuer {
        Some(i) => Some(
            crate::crypto::encrypt(&state.master_key, tenant, CONTEXT, i.key_pem.as_bytes())
                .await?,
        ),
        None => None,
    };
    upsert(
        entity,
        values! {
            issuer_id: issuer.map(|i| i.issuer_id.clone()),
            account_email: issuer.map(|i| i.email.clone()),
            secret_enc: secret,
        },
    )
    .await
}

async fn upsert(entity: Uuid, changes: db::Values) -> Result<(), AppError> {
    db::table("wallet_pass")
        .insert_or_ignore(values! { legal_entity_id: entity })
        .await?;
    db::table("wallet_pass")
        .filter(col("legal_entity_id").eq(entity))
        .update(changes.set("updated_at", db::raw!("(now() at time zone 'utc')")))
        .await?;
    Ok(())
}

/// L'emittente che firma le tessere dell'entità: il suo o quello della piattaforma.
pub async fn issuer(
    state: &AppState,
    tenant: Uuid,
    entity: Uuid,
) -> Result<Option<Arc<Issuer>>, AppError> {
    type Own = (Option<String>, Option<String>, Option<Vec<u8>>);
    let own: Option<Own> = db::table("wallet_pass")
        .select(("issuer_id", "account_email", "secret_enc"))
        .filter(col("legal_entity_id").eq(entity))
        .first()
        .await?;
    if let Some((Some(issuer_id), Some(email), Some(enc))) = own {
        let plain = crate::crypto::decrypt(&state.master_key, tenant, CONTEXT, &enc).await?;
        let key_pem = String::from_utf8(plain).map_err(|e| AppError::Internal(e.to_string()))?;
        return Ok(Some(Arc::new(Issuer {
            issuer_id,
            email,
            key_pem,
        })));
    }
    Ok(state.google_wallet.clone())
}

/// L'entità ha un emittente, suo o della piattaforma.
pub async fn available(state: &AppState, entity: Uuid) -> laravel::Result<bool> {
    Ok(state.google_wallet.is_some()
        || db::table("wallet_pass")
            .filter(col("legal_entity_id").eq(entity) & col("issuer_id").is_not_null())
            .exists()
            .await?)
}

/// Indirizzi pubblici delle immagini e della verifica, per la classe e l'oggetto.
pub struct Links {
    /// Il sito dell'ente, es. `https://banda.example.org`.
    pub origin: String,
    pub logo: Option<String>,
    pub hero: Option<String>,
    pub verify: String,
}

/// L'ID della classe: una per entità, sotto l'emittente.
fn class_id(issuer: &Issuer, tenant: Uuid, entity: Uuid) -> String {
    format!(
        "{}.civica_{}_{}",
        issuer.issuer_id,
        tenant.simple(),
        entity.simple()
    )
}

fn localized(value: &str) -> Value {
    json!({ "defaultValue": { "language": "it-IT", "value": value } })
}

fn image(uri: &str, description: &str) -> Value {
    json!({ "sourceUri": { "uri": uri }, "contentDescription": localized(description) })
}

/// La classe: come si dispongono le righe di dati.
pub fn class(issuer: &Issuer, tenant: Uuid, entity: Uuid, design: &Design, links: &Links) -> Value {
    let item = |i: &WalletItem| {
        json!({ "firstValue": { "fields": [
            { "fieldPath": format!("object.textModulesData['{}']", i.field.id()) }
        ] } })
    };
    let rows: Vec<Value> = design
        .rows
        .iter()
        .map(|row| match row.as_slice() {
            [a] => json!({ "oneItem": { "item": item(a) } }),
            [a, b] => json!({ "twoItems": { "startItem": item(a), "endItem": item(b) } }),
            [a, b, c, ..] => json!({ "threeItems": {
                "startItem": item(a), "middleItem": item(b), "endItem": item(c) } }),
            [] => json!({}),
        })
        .collect();
    let mut class = json!({
        "id": class_id(issuer, tenant, entity),
        "multipleDevicesAndHoldersAllowedStatus": "ONE_USER_ALL_DEVICES",
        "enableSmartTap": false,
        "linksModuleData": { "uris": [
            { "uri": links.origin, "description": "Sito", "id": "site" }
        ] },
    });
    if !rows.is_empty() {
        class["classTemplateInfo"] =
            json!({ "cardTemplateOverride": { "cardRowTemplateInfos": rows } });
    }
    class
}

/// L'oggetto: la tessera di un socio.
#[allow(clippy::too_many_arguments)]
pub fn object(
    issuer: &Issuer,
    tenant: Uuid,
    code: &str,
    card: &WalletCard,
    design: &Design,
    color: &str,
    links: &Links,
) -> Value {
    let date = |d: Option<laravel::time::civil::Date>| {
        d.map(|d| d.strftime("%d/%m/%Y").to_string())
            .unwrap_or_default()
    };
    let value = |f: WalletField| match f {
        WalletField::Number => card.number.to_string(),
        WalletField::Category => card.category.clone(),
        WalletField::ValidUntil => date(card.until),
        WalletField::MemberSince => date(card.admitted_on),
        WalletField::Year => card.until.map_or_else(
            || crate::tenancy::today_offline().format("%Y").to_string(),
            |u| u.year().to_string(),
        ),
    };
    let modules: Vec<Value> = design
        .rows
        .iter()
        .flatten()
        .map(|i| {
            let label = text(&i.label).unwrap_or(i.field.default_label());
            json!({ "id": i.field.id(), "header": label, "body": value(i.field) })
        })
        .collect();
    let title = text(&design.card_title).unwrap_or(&card.entity_name);
    let background = text(&design.background).unwrap_or(color);
    let mut barcode = json!({ "type": "QR_CODE", "value": links.verify });
    if let Some(f) = design.barcode_text {
        barcode["alternateText"] = json!(value(f));
    }
    let mut object = json!({
        "id": format!("{}.{}_{}", issuer.issuer_id, tenant.simple(), code),
        "classId": class_id(issuer, tenant, card.legal_entity_id),
        "genericType": "GENERIC_OTHER",
        "state": "ACTIVE",
        "cardTitle": localized(title),
        "header": localized(&card.name),
        "hexBackgroundColor": background,
        "textModulesData": modules,
        "barcode": barcode,
    });
    if let Some(subheader) = text(&design.subheader) {
        object["subheader"] = localized(subheader);
    }
    if let (true, Some(logo)) = (design.show_logo, &links.logo) {
        object["logo"] = image(logo, &card.entity_name);
    }
    if let Some(hero) = &links.hero {
        object["heroImage"] = image(hero, &card.entity_name);
    }
    if let Some(until) = card.until {
        // fino alla fine del giorno italiano della scadenza
        object["validTimeInterval"] =
            json!({ "end": { "date": format!("{until}T23:59:59+01:00") } });
        if design.expiry_notification {
            object["notifications"] =
                json!({ "expiryNotification": { "enableNotification": true } });
        }
    }
    object
}

#[derive(Serialize)]
struct Claims<'a> {
    iss: &'a str,
    aud: &'a str,
    typ: &'a str,
    iat: i64,
    origins: Vec<String>,
    payload: Value,
}

/// Il link «Salva in Google Wallet» per classe e oggetto.
pub fn save_url(
    issuer: &Issuer,
    origin: &str,
    class: Value,
    object: Value,
) -> Result<String, AppError> {
    let host = origin.split("://").nth(1).unwrap_or(origin).to_owned();
    let claims = Claims {
        iss: &issuer.email,
        aud: "google",
        typ: "savetowallet",
        iat: jiff_now(),
        origins: vec![host],
        payload: json!({ "genericClasses": [class], "genericObjects": [object] }),
    };
    let key = jsonwebtoken::EncodingKey::from_rsa_pem(issuer.key_pem.as_bytes())
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let jwt = jsonwebtoken::encode(
        &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256),
        &claims,
        &key,
    )
    .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(format!("https://pay.google.com/gp/v/save/{jwt}"))
}

fn jiff_now() -> i64 {
    laravel::time::Timestamp::now().as_second()
}

/// Aggiorna con l'API REST la classe (sempre) e l'oggetto (se Google ce l'ha già). Un errore non
/// ferma il link: al primo salvataggio basta il JWT.
pub async fn refresh(state: &AppState, issuer: &Issuer, class: &Value, object: &Value) {
    if let Err(e) = try_refresh(state, issuer, class, object).await {
        tracing::warn!("Google Wallet, aggiornamento di classe e oggetto: {e}");
    }
}

async fn try_refresh(
    state: &AppState,
    issuer: &Issuer,
    class: &Value,
    object: &Value,
) -> Result<(), String> {
    let base = state.google_wallet_api_base.as_deref();
    let token_url = base.map_or("https://oauth2.googleapis.com/token".into(), |b| {
        format!("{b}/token")
    });
    let api = base.map_or(
        "https://walletobjects.googleapis.com/walletobjects/v1".into(),
        |b| format!("{b}/walletobjects/v1"),
    );
    let now = jiff_now();
    let key = jsonwebtoken::EncodingKey::from_rsa_pem(issuer.key_pem.as_bytes())
        .map_err(|e| e.to_string())?;
    let assertion = jsonwebtoken::encode(
        &jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256),
        &json!({ "iss": issuer.email, "scope": SCOPE, "aud": token_url, "iat": now, "exp": now + 3600 }),
        &key,
    )
    .map_err(|e| e.to_string())?;
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let token: Value = http
        .post(&token_url)
        .form(&[
            ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
            ("assertion", &assertion),
        ])
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let token = token["access_token"].as_str().ok_or("token mancante")?;
    let put = |kind: &str, body: &Value| {
        let id = body["id"].as_str().unwrap_or_default();
        http.put(format!("{api}/{kind}/{id}"))
            .bearer_auth(token)
            .json(body)
            .send()
    };
    let class_put = put("genericClass", class)
        .await
        .map_err(|e| e.to_string())?;
    if class_put.status() == reqwest::StatusCode::NOT_FOUND {
        http.post(format!("{api}/genericClass"))
            .bearer_auth(token)
            .json(class)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|e| e.to_string())?;
    } else {
        class_put.error_for_status().map_err(|e| e.to_string())?;
    }
    let object_put = put("genericObject", object)
        .await
        .map_err(|e| e.to_string())?;
    // un oggetto che Google non ha ancora lo crea il JWT
    if object_put.status() != reqwest::StatusCode::NOT_FOUND {
        object_put.error_for_status().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// L'indirizzo pubblico di un'immagine del pass (logo o immagine grande).
pub fn image_url(origin: &str, sha: &str) -> String {
    format!("{origin}/api/site/wallet-images/{sha}")
}

/// L'immagine pubblica di un'impronta, se è il logo di un'entità o un'immagine grande del pass e se
/// Google la sa leggere (PNG o JPEG).
pub async fn public_image(sha: &str) -> Result<Option<(String, Vec<u8>)>, AppError> {
    let used = db::table("branding")
        .filter(col("logo_sha256").eq(sha))
        .exists()
        .await?
        || db::table("wallet_pass")
            .filter(col("hero_sha256").eq(sha))
            .exists()
            .await?;
    if !used {
        return Ok(None);
    }
    Ok(crate::actions::branding::image(sha)
        .await?
        .filter(|(kind, _)| kind == "image/png" || kind == "image/jpeg"))
}

/// Il link «Salva in Google Wallet» per la tessera viva della persona col codice dato; `None` se la
/// tessera non c'è.
pub async fn card_link(
    state: &AppState,
    tenant: Uuid,
    person: Uuid,
    code: &str,
    origin: &str,
) -> Result<Option<String>, AppError> {
    let Some(card) = crate::actions::data::portal_cards::wallet_card(person, code).await? else {
        return Ok(None);
    };
    let entity = card.legal_entity_id;
    let issuer = issuer(state, tenant, entity)
        .await?
        .ok_or(AppError::WalletUnavailable)?;
    let saved = saved(entity).await?;
    let branding = crate::models::Branding::query()
        .filter(crate::models::Branding::legal_entity_id.eq(entity))
        .first()
        .await?;
    let color = match branding.as_ref().and_then(|b| b.own_color()) {
        Some(c) => c.to_owned(),
        None => crate::actions::site_theme::paper_color(tenant).await?,
    };
    let logo = match branding.and_then(|b| b.logo_sha256) {
        Some(sha) if public_image(&sha).await?.is_some() => Some(image_url(origin, &sha)),
        _ => None,
    };
    let links = Links {
        origin: origin.to_owned(),
        logo,
        hero: saved.hero_sha256.map(|sha| image_url(origin, &sha)),
        verify: crate::actions::membership_cards::verify_url(origin, code),
    };
    let class = class(&issuer, tenant, entity, &saved.design, &links);
    let object = object(&issuer, tenant, code, &card, &saved.design, &color, &links);
    refresh(state, &issuer, &class, &object).await;
    save_url(&issuer, origin, class, object).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aspetto_predefinito_valido() {
        Design::default().validate().unwrap();
    }

    #[test]
    fn regole_dell_aspetto() {
        let item = |field| WalletItem { field, label: None };
        let bad = [
            Design {
                rows: vec![vec![]],
                ..Design::default()
            },
            Design {
                rows: vec![vec![item(WalletField::Year)]; 4],
                ..Design::default()
            },
            Design {
                rows: vec![vec![item(WalletField::Year), item(WalletField::Year)]],
                ..Design::default()
            },
            Design {
                background: Some("rosso".into()),
                ..Design::default()
            },
        ];
        for d in bad {
            assert!(d.validate().is_err(), "{d:?}");
        }
    }
}
