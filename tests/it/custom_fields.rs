//! Campi personalizzati: "Sa nuotare" senza sviluppo, scheda sanitaria leggibile solo dai ruoli
//! autorizzati con health_data.read, cifrata e con ogni lettura registrata.

use crate::common::{Ctx, login, send, setup};
use app::models::Person;
use app::sql::{self, Fetch as _};
use app::tenancy;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

async fn call(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(cookie), body).await
}

fn id(res: &crate::common::Resp) -> String {
    assert!(res.status.is_success(), "{}", res.body);
    res.body["id"].as_str().unwrap().to_owned()
}

#[laravel::test]
async fn campi_personalizzati_e_dati_particolari(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let a = admin.as_str();
    let livelli = id(&call(
        &ctx,
        a,
        "POST",
        "/api/option-lists",
        Some(json!({"code": "livello-nuoto", "name": "Livello di nuoto",
        "items": [{"code": "base", "label": "Base"}, {"code": "avanzato", "label": "Avanzato"}]})),
    )
    .await);
    let sport = id(&call(
        &ctx,
        a,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "sport", "name": "Sport"})),
    )
    .await);
    let sanitaria = id(&call(
        &ctx,
        a,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "sanitaria", "name": "Scheda sanitaria"})),
    )
    .await);
    let field = |group: &str, key: &str, t: &str, class: &str, roles: Value, list: Option<&str>| {
        json!({
        "group_id": group, "key": key, "label": key, "type": t, "privacy_class": class, "read_roles": roles, "option_list_id": list})
    };
    for body in [
        field(&sport, "sa_nuotare", "boolean", "common", json!([]), None),
        field(
            &sport,
            "livello",
            "choice",
            "common",
            json!([]),
            Some(&livelli),
        ),
        field(
            &sanitaria,
            "allergie",
            "long_text",
            "special",
            json!(["admin"]),
            None,
        ),
        field(
            &sport,
            "nota_segreteria",
            "text",
            "restricted",
            json!(["segreteria"]),
            None,
        ),
    ] {
        id(&call(&ctx, a, "POST", "/api/custom-fields", Some(body)).await);
    }
    let bad = call(
        &ctx,
        a,
        "POST",
        "/api/custom-fields",
        Some(field(&sport, "x", "choice", "common", json!([]), None)),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "custom.list_mismatch");

    let p = id(&call(
        &ctx,
        a,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Nina", "last_name": "Riva"})),
    )
    .await);
    let res = call(
        &ctx,
        a,
        "PUT",
        &format!("/api/persons/{p}/custom"),
        Some(json!({"values": {"sa_nuotare": true, "livello": "base", "allergie": "Arachidi"}})),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{}", res.body);
    let res = call(
        &ctx,
        a,
        "PUT",
        &format!("/api/persons/{p}/custom"),
        Some(json!({"values": {"livello": "olimpico"}})),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "custom.value_invalid");
    let res = call(
        &ctx,
        a,
        "PUT",
        &format!("/api/persons/{p}/custom"),
        Some(json!({"values": {"nota_segreteria": "x"}})),
    )
    .await;
    assert_eq!(
        res.status,
        StatusCode::FORBIDDEN,
        "l'amministratore non ha il ruolo segreteria"
    );

    let values = call(&ctx, a, "GET", &format!("/api/persons/{p}/custom"), None).await;
    assert_eq!(
        values.body["values"],
        json!({"sa_nuotare": true, "livello": "base", "allergie": "Arachidi"})
    );
    assert_eq!(values.body["hidden"], json!(["nota_segreteria"]));

    // nel database e nel registro il dato sanitario non c'è in chiaro; la lettura è registrata
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let person = Uuid::parse_str(&p).unwrap();
    let (custom, enc, leaked, reads): (Value, Option<Vec<u8>>, i64, i64) =
        tenancy::run(tenant, async || {
            let (custom, enc) = Person::find_or_fail(person)
                .await
                .map(|p| (p.custom, p.custom_special_enc))?;
            let leaked = sql::query("select count(*) from audit_log where after::text like '%Arachidi%' or before::text like '%Arachidi%'")
                .scalar_one().await?;
            let reads = sql::query(
                "select count(*) from audit_log where action = 'read' and entity_id = $1",
            )
            .bind(person)
            .scalar_one()
            .await?;
            Ok::<_, laravel::Error>((custom, enc, leaked, reads))
        })
        .await
        .unwrap();
    assert!(custom.get("allergie").is_none() && enc.is_some());
    assert_eq!(leaked, 0);
    assert_eq!(reads, 1);

    // la segreteria (senza health_data.read) non vede la scheda sanitaria, ma scrive la sua nota
    let role = id(&call(
        &ctx,
        a,
        "POST",
        "/api/roles",
        Some(json!({"key": "segreteria", "name": "Segreteria",
        "permissions": ["person.read", "person.write"]})),
    )
    .await);
    let carla = id(&call(
        &ctx,
        a,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Carla", "last_name": "Neri", "email": "carla@example.org"})),
    )
    .await);
    let account = call(
        &ctx,
        a,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": carla})),
    )
    .await
    .body["account_id"]
        .as_str()
        .unwrap()
        .to_owned();
    call(
        &ctx,
        a,
        "POST",
        "/api/role-assignments",
        Some(json!({"account_id": account, "role_id": role})),
    )
    .await;
    crate::common::activate(
        tenant,
        Uuid::parse_str(&account).unwrap(),
        "password-di-carla",
    )
    .await;
    let c = login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
        .await
        .session_cookie
        .unwrap();
    let res = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/persons/{p}/custom"),
        Some(json!({"values": {"nota_segreteria": "Quota ridotta"}})),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let theirs = call(&ctx, &c, "GET", &format!("/api/persons/{p}/custom"), None).await;
    assert!(theirs.body["values"].get("allergie").is_none());
    assert_eq!(theirs.body["values"]["nota_segreteria"], "Quota ridotta");
    assert_eq!(theirs.body["hidden"], json!(["allergie"]));

    // esportazione: i campi comuni come colonne, i dati particolari mai
    let download = |query: &str| {
        let req = axum::http::Request::get(format!("/api/persons/export?{query}"))
            .header(axum::http::header::HOST, format!("{}.localhost", ctx.a))
            .header(axum::http::header::COOKIE, a)
            .body(axum::body::Body::empty())
            .unwrap();
        let app = ctx.app.clone();
        async move {
            use http_body_util::BodyExt;
            use tower::ServiceExt;
            let res = app.oneshot(req).await.unwrap();
            let status = res.status();
            (
                status,
                String::from_utf8_lossy(&res.into_body().collect().await.unwrap().to_bytes())
                    .into_owned(),
            )
        }
    };
    let (status, csv) =
        download("format=csv&columns=last_name,custom.sa_nuotare,custom.livello&q=riva").await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        csv.contains("Cognome;sa_nuotare;livello") && csv.contains("Riva;Sì;Base"),
        "{csv}"
    );
    let (status, _) = download("format=csv&columns=last_name,custom.allergie").await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "i dati particolari non si esportano"
    );
}

/// Un gruppo dell'anagrafica vale per persone, organizzazioni o entrambe; i dati particolari
/// restano delle sole persone.
#[laravel::test]
async fn gruppi_per_persone_e_organizzazioni(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let a = admin.as_str();
    let ctx = &ctx;
    let contatti = id(&call(
        ctx,
        a,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "contatti", "name": "Contatti", "entity": "party"})),
    )
    .await);
    id(&call(
        ctx,
        a,
        "POST",
        "/api/custom-fields",
        Some(json!({"group_id": contatti, "key": "referente",
        "label": "Referente", "type": "text", "privacy_class": "common", "read_roles": []})),
    )
    .await);
    let special = call(
        ctx,
        a,
        "POST",
        "/api/custom-fields",
        Some(json!({"group_id": contatti, "key": "salute",
        "label": "Salute", "type": "text", "privacy_class": "special", "read_roles": ["admin"]})),
    )
    .await;
    assert_eq!(special.status, StatusCode::BAD_REQUEST, "{}", special.body);
    let groups = |entity: &'static str| {
        let path = format!("/api/custom-fields?entity={entity}");
        async move {
            let r = call(ctx, a, "GET", &path, None).await;
            r.body
                .as_array()
                .unwrap()
                .iter()
                .map(|g| g["code"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        }
    };
    assert!(
        groups("organization")
            .await
            .contains(&"contatti".to_owned())
    );
    assert!(groups("person").await.contains(&"contatti".to_owned()));
    let org = id(&call(
        ctx,
        a,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Bocciofila", "custom": {"referente": "Gino"}})),
    )
    .await);
    let saved = call(ctx, a, "GET", &format!("/api/organizations/{org}"), None).await;
    assert_eq!(saved.body["custom"]["referente"], "Gino");

    let path = format!("/api/custom-field-groups/{contatti}/applies-to");
    let r = call(ctx, a, "PUT", &path, Some(json!({"entity": "person"}))).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    assert!(
        !groups("organization")
            .await
            .contains(&"contatti".to_owned())
    );
    assert!(groups("party").await.contains(&"contatti".to_owned()));
    let r = call(ctx, a, "PUT", &path, Some(json!({"entity": "asset"}))).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    // un gruppo con dati particolari non passa alle organizzazioni
    let salute = id(&call(
        ctx,
        a,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "salute", "name": "Salute"})),
    )
    .await);
    id(&call(
        ctx,
        a,
        "POST",
        "/api/custom-fields",
        Some(json!({"group_id": salute, "key": "allergie",
        "label": "Allergie", "type": "text", "privacy_class": "special", "read_roles": ["admin"]})),
    )
    .await);
    let r = call(
        ctx,
        a,
        "PUT",
        &format!("/api/custom-field-groups/{salute}/applies-to"),
        Some(json!({"entity": "party"})),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}
