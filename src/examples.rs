//! Enti d'esempio dei quattro profili (piano F14). Ognuno nasce come un ente vero: attivazione dal
//! sito con il suo profilo, poi l'API usata come la userebbe la segreteria (unità, persone, tipo di
//! tessera e soci, un'offerta con listino, un'iscrizione pagata in contanti con la ricevuta). Lo
//! usano il seeder `examples`, per provare i profili nel browser, e i test d'integrazione,
//! che lo fanno girare per tutti i profili: una modifica che rompe un profilo rompe il test.
//! Nomi e codici fiscali sono inventati.

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, header};
use serde::Serialize;
use serde_json::{Value, json};
use tower::ServiceExt;

/// Un ente d'esempio per profilo: indirizzo, nome, profilo, codice fiscale dell'ente.
pub const EXAMPLES: [(&str, &str, &str, &str); 4] = [
    (
        "esempio-sport",
        "Polisportiva Lago Blu ASD",
        "sport",
        "93012340233",
    ),
    (
        "esempio-banda",
        "Corpo Bandistico Valle Verde APS",
        "banda",
        "93012350232",
    ),
    (
        "esempio-aps",
        "Pro Loco Colle Alto APS",
        "aps",
        "93012360231",
    ),
    (
        "esempio-oratorio",
        "Oratorio San Luca",
        "oratorio",
        "93012370230",
    ),
];

/// Quel che l'ente d'esempio contiene alla fine.
#[derive(Debug, Serialize)]
pub struct Built {
    pub slug: String,
    pub profile: String,
    pub persons: usize,
    pub members: usize,
    /// Codice del tipo di offerta usato per l'iscrizione, se il profilo ne ha uno a gruppo o individuale.
    pub offer_type: Option<String>,
    pub receipt: Option<String>,
}

/// L'API chiamata dentro il processo, con il dominio dell'ente e il cookie di sessione.
struct Api {
    app: Router,
    host: String,
    cookie: Option<String>,
}

impl Api {
    async fn call(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> Result<(u16, Value, Option<String>), String> {
        let mut req = Request::builder()
            .method(method)
            .uri(format!("/api{path}"))
            .header(header::HOST, &self.host)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(c) = &self.cookie {
            req = req.header(header::COOKIE, c);
        }
        let req = req
            .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
            .map_err(|e| e.to_string())?;
        // l'errore è `Infallible`: il router risponde sempre
        let Ok(res) = self.app.clone().oneshot(req).await;
        let status = res.status().as_u16();
        let cookie = res
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find(|v| v.starts_with("sid="))
            .map(|v| v.split(';').next().unwrap_or_default().to_owned());
        let bytes = to_bytes(res.into_body(), 10 << 20)
            .await
            .map_err(|e| e.to_string())?;
        Ok((
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            cookie,
        ))
    }

    /// Chiamata che deve riuscire: altrimenti l'errore dice dove.
    async fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
        let (status, body, _) = self.call(method, path, body).await?;
        if (200..300).contains(&status) {
            Ok(body)
        } else {
            Err(format!("{method} {path}: {status} {body}"))
        }
    }
}

fn id(v: &Value) -> Result<String, String> {
    v["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("senza id: {v}"))
}

/// Crea l'ente d'esempio del profilo; `None` se l'indirizzo è già preso (già creato).
/// `domain` è il dominio degli enti con la porta, es. `localhost:5173`.
pub async fn build(
    app: &Router,
    domain: &str,
    (slug, name, profile, tax_code): (&str, &str, &str, &str),
    email: &str,
    password: &str,
) -> Result<Option<Built>, String> {
    let mut api = Api {
        app: app.clone(),
        host: domain.to_owned(),
        cookie: None,
    };
    let (status, body, _) = api
        .call(
            "POST",
            "/platform/signup",
            Some(json!({"name": name, "slug": slug, "legal_form": if profile == "sport" { "asd" } else if profile == "oratorio" { "other" } else { "aps" },
                        "tax_code": tax_code, "first_name": "Segreteria", "last_name": name, "email": email,
                        "password": password, "accept_dpa": true, "profile": profile})),
        )
        .await?;
    match status {
        201 => {}
        409 => return Ok(None),
        _ => return Err(format!("attivazione di {slug}: {status} {body}")),
    }
    api.host = format!("{slug}.{domain}");
    let (status, body, cookie) = api
        .call(
            "POST",
            "/auth/login",
            Some(json!({"email": email, "password": password})),
        )
        .await?;
    api.cookie = Some(cookie.ok_or_else(|| format!("accesso a {slug}: {status} {body}"))?);
    // come ogni ente nuovo, chi ha un ruolo attiva la verifica in due passaggi prima di lavorare
    let me = api.ok("GET", "/me", None).await?;
    if me["two_factor_setup_required"] == true {
        let secret = api.ok("POST", "/auth/2fa/setup", None).await?["secret"]
            .as_str()
            .map(str::to_owned)
            .ok_or("2FA senza segreto")?;
        let bytes = totp_rs::Secret::Encoded(secret)
            .to_bytes()
            .map_err(|e| e.to_string())?;
        let totp = totp_rs::TOTP::new(
            totp_rs::Algorithm::SHA1,
            6,
            1,
            30,
            bytes,
            None,
            slug.to_owned(),
        )
        .map_err(|e| e.to_string())?;
        let code = totp.generate_current().map_err(|e| e.to_string())?;
        api.ok("POST", "/auth/2fa/activation", Some(json!({"code": code})))
            .await?;
    }

    let structure = api.ok("GET", "/structure", None).await?;
    let entity = id(&structure["legal_entities"][0])?;
    let unit_type = structure["unit_types"][0]["id"].as_str().map(str::to_owned);
    let unit = id(&api
        .ok(
            "POST",
            "/units",
            Some(json!({"code": "principale", "name": "Attività principale",
            "legal_entity_id": entity, "unit_type_id": unit_type, "active": true})),
        )
        .await?)?;

    let people = [
        ("Giulia", "Ferri", "1984-03-12"),
        ("Marco", "Ferri", "1982-07-30"),
        ("Sofia", "Ferri", "2015-05-21"),
        ("Luca", "Bassi", "1990-11-02"),
    ];
    let mut persons = vec![];
    for (first, last, born) in people {
        persons.push(id(&api
            .ok("POST", "/persons", Some(json!({"first_name": first, "last_name": last, "birth_date": born,
                "email": format!("{}.{}@esempio.invalid", first.to_lowercase(), last.to_lowercase())})))
            .await?)?);
    }
    // Giulia tutrice di Sofia
    api.ok("POST", "/guardianships", Some(json!({"guardian_id": persons[0], "ward_id": persons[2], "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true})))
        .await?;

    // il profilo «aps» porta già la tessera `socio`
    let types = api.ok("GET", "/membership-types", None).await?;
    let socio = match types.as_array().and_then(|t| t.iter().find(|t| t["code"] == "socio")) {
        Some(t) => id(t)?,
        None => id(&api
            .ok("POST", "/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio", "name": "Socio",
                "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
                "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution"})))
            .await?)?,
    };
    // senza regole lo stato dei soci resta vuoto
    api.ok(
        "PUT",
        &format!("/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"preview": false, "rules": [
            {"code": "new", "label": "Nuovo", "start_anchor": "admission", "end_anchor": "admission",
             "end_offset": {"months": 1, "days": 0}, "counts_as_member": true, "portal_access": true, "sort": 1},
            {"code": "current", "label": "In regola", "start_anchor": "period_start", "end_anchor": "period_end",
             "counts_as_member": true, "can_vote": true, "portal_access": true, "card_valid": true, "sort": 2},
            {"code": "grace", "label": "Tolleranza", "start_anchor": "period_end", "end_anchor": "period_end",
             "end_offset": {"months": 3, "days": 0}, "counts_as_member": true, "sort": 3},
            {"code": "expired", "label": "Scaduto", "start_anchor": "period_end", "start_offset": {"months": 3, "days": 0}, "sort": 4}
        ]})),
    )
    .await?;
    for p in [&persons[0], &persons[3]] {
        api.ok(
            "POST",
            "/memberships",
            Some(json!({"legal_entity_id": entity, "party_id": p,
            "membership_type_id": socio, "category": "ordinario", "admitted_on": "2026-01-15",
            "admission_ref": "Delibera del consiglio 1/2026"})),
        )
        .await?;
    }

    let types = api.ok("GET", "/offer-types", None).await?;
    // l'offerta tipica del profilo, altrimenti la prima a gruppo o individuale
    let types: Vec<&Value> = types.as_array().into_iter().flatten().collect();
    let kind = ["grest", "corso", "corso-collettivo"]
        .iter()
        .find_map(|code| types.iter().find(|t| t["code"] == *code))
        .or_else(|| {
            types
                .iter()
                .find(|t| matches!(t["delivery"].as_str(), Some("group" | "individual")))
        })
        .copied();
    let (offer_type, receipt) = match kind {
        Some(kind) => {
            let offer = id(&api
                .ok("POST", "/offers", Some(json!({"code": "primo-corso", "name": format!("{} 2026/27", kind["name"].as_str().unwrap_or("Corso")),
                    "offer_type_id": kind["id"], "section_id": unit, "status": "published"})))
                .await?)?;
            api.ok(
                "PUT",
                &format!("/offers/{offer}/prices"),
                Some(json!([{"code": "quota", "label": "Quota",
                "amount_cents": 12000, "revenue_nature": "specific_consideration"}])),
            )
            .await?;
            api.ok(
                "POST",
                &format!("/offers/{offer}/enrollments"),
                Some(json!({"person_id": persons[2]})),
            )
            .await?;
            let charges = api
                .ok("GET", &format!("/persons/{}/charges", persons[2]), None)
                .await?;
            let installments: Vec<Value> = charges[0]["installments"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|i| i["id"].clone())
                .collect();
            let paid = api
                .ok("POST", "/payments", Some(json!({"payer_person_id": persons[0], "method": "cash",
                    "amount_cents": 12000, "received_on": "2026-11-02", "installment_ids": installments})))
                .await?;
            (
                kind["code"].as_str().map(str::to_owned),
                paid["receipt"]["number"].as_str().map(str::to_owned),
            )
        }
        None => (None, None),
    };
    Ok(Some(Built {
        slug: slug.to_owned(),
        profile: profile.to_owned(),
        persons: persons.len(),
        members: 2,
        offer_type,
        receipt,
    }))
}
