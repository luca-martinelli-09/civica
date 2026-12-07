//! Doppioni, fusione campo per campo con annullamento, decesso annullabile.

use crate::common::{Ctx, login, send, setup};
use app::sql::{self, Fetch as _};
use app::tenancy;
use axum::http::StatusCode;
use serde_json::{Value, json};

async fn call(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(cookie), body).await
}

async fn person(ctx: &Ctx, cookie: &str, body: Value) -> String {
    let res = call(ctx, cookie, "POST", "/api/persons", Some(body)).await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    res.body["id"].as_str().unwrap().to_owned()
}

fn link(guardian: &str, ward: &str) -> Value {
    json!({"guardian_id": guardian, "ward_id": ward, "kind": "parent", "can_view": true, "can_enroll": true,
           "can_pay": true, "receives_communications": true, "can_sign": true})
}

#[laravel::test]
async fn fusione_annullabile(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let a = person(
        &ctx,
        &c,
        json!({"first_name": "Laura", "last_name": "Bianchi", "tax_code": "BNCLRA12P45L781R"}),
    )
    .await;
    let b = person(
        &ctx,
        &c,
        json!({"first_name": "Laura", "last_name": "Bianchi", "birth_date": "2012-09-05",
                                    "email": "laura@esempio.it", "city": "Sona"}),
    )
    .await;
    let mamma = person(
        &ctx,
        &c,
        json!({"first_name": "Paola", "last_name": "Bianchi"}),
    )
    .await;
    let other = person(
        &ctx,
        &c,
        json!({"first_name": "Laura", "last_name": "Bianco", "birth_date": "1970-01-01"}),
    )
    .await;
    call(
        &ctx,
        &c,
        "POST",
        "/api/guardianships",
        Some(link(&mamma, &b)),
    )
    .await;
    call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{b}/notes"),
        Some(json!({"body": "Nota sulla scheda doppia", "visibility": "staff"})),
    )
    .await;

    let dups = call(&ctx, &c, "GET", "/api/persons/duplicates", None).await;
    let pairs = dups.body.as_array().unwrap();
    let has = |x: &str, y: &str| {
        pairs.iter().any(|p| {
            let (pa, pb) = (
                p["a"]["id"].as_str().unwrap(),
                p["b"]["id"].as_str().unwrap(),
            );
            (pa == x && pb == y) || (pa == y && pb == x)
        })
    };
    assert!(has(&a, &b), "stesso nome, una data mancante: {}", dups.body);
    assert!(!has(&a, &other), "nome diverso e date diverse");

    // tutte e due le schede hanno la stessa preferenza: prima la fusione falliva sul doppione
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        sql::query(
            "insert into notification_preference (person_id, category, enabled)
             values ($1::uuid, 'digest', true), ($2::uuid, 'digest', false)",
        )
        .bind(&a)
        .bind(&b)
        .exec()
        .await
    })
    .await
    .unwrap();

    let merged = call(
        &ctx,
        &c,
        "POST",
        "/api/persons/merge",
        Some(json!({"kept_id": a, "merged_id": b, "fields": {"city": "merged"}})),
    )
    .await;
    assert_eq!(merged.status, StatusCode::OK, "{}", merged.body);
    let merge_id = merged.body["id"].as_str().unwrap().to_owned();

    let kept = call(&ctx, &c, "GET", &format!("/api/persons/{a}"), None)
        .await
        .body;
    assert_eq!(
        (
            kept["tax_code"].as_str(),
            kept["birth_date"].as_str(),
            kept["email"].as_str(),
            kept["city"].as_str()
        ),
        (
            Some("BNCLRA12P45L781R"),
            Some("2012-09-05"),
            Some("laura@esempio.it"),
            Some("Sona")
        ),
        "i campi vuoti si riempiono dall'altra scheda"
    );
    let family = call(&ctx, &c, "GET", &format!("/api/persons/{a}/family"), None).await;
    assert_eq!(
        family.body["guardians"][0]["person_id"],
        mamma.as_str(),
        "la tutela passa alla scheda che resta"
    );
    let timeline = call(&ctx, &c, "GET", &format!("/api/persons/{a}/timeline"), None).await;
    assert!(
        timeline
            .body
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["body"] == "Nota sulla scheda doppia")
    );
    let gone = call(&ctx, &c, "GET", "/api/persons?q=bianchi%20laura", None).await;
    assert_eq!(gone.body["total"], 1);
    assert_eq!(
        call(&ctx, &c, "GET", &format!("/api/persons/{b}"), None)
            .await
            .body["merged_into_person_id"],
        a.as_str()
    );

    let merges = call(&ctx, &c, "GET", &format!("/api/persons/{a}/merges"), None).await;
    assert_eq!(merges.body.as_array().unwrap().len(), 1);
    let res = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/merges/{merge_id}/undo"),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);

    let kept = call(&ctx, &c, "GET", &format!("/api/persons/{a}"), None)
        .await
        .body;
    assert_eq!(
        (kept["email"].as_str(), kept["city"].as_str()),
        (None, None),
        "la scheda principale torna com'era"
    );
    let back = call(&ctx, &c, "GET", &format!("/api/persons/{b}"), None)
        .await
        .body;
    assert_eq!(
        (
            back["merged_into_person_id"].as_str(),
            back["email"].as_str()
        ),
        (None, Some("laura@esempio.it"))
    );
    let family = call(&ctx, &c, "GET", &format!("/api/persons/{b}/family"), None).await;
    assert_eq!(
        family.body["guardians"][0]["person_id"],
        mamma.as_str(),
        "la tutela torna alla scheda unita"
    );
    let again = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/merges/{merge_id}/undo"),
        None,
    )
    .await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);

    let res = call(
        &ctx,
        &c,
        "POST",
        "/api/persons/not-duplicates",
        Some(json!({"person_id": b, "other_person_id": a})),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let dups = call(&ctx, &c, "GET", "/api/persons/duplicates", None).await;
    assert!(!dups.body.as_array().unwrap().iter().any(|p| {
        [&a, &b].contains(&&p["a"]["id"].as_str().unwrap().to_owned())
            && [&a, &b].contains(&&p["b"]["id"].as_str().unwrap().to_owned())
    }));
}

#[laravel::test]
async fn decesso_di_un_tutore(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let papa = person(
        &ctx,
        &c,
        json!({"first_name": "Marco", "last_name": "Neri", "email": "marco@esempio.it"}),
    )
    .await;
    let figlio = person(
        &ctx,
        &c,
        json!({"first_name": "Leo", "last_name": "Neri", "birth_date": "2015-01-01"}),
    )
    .await;
    call(
        &ctx,
        &c,
        "POST",
        "/api/guardianships",
        Some(link(&papa, &figlio)),
    )
    .await;
    call(
        &ctx,
        &c,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": papa})),
    )
    .await;

    let res = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{papa}/deceased"),
        Some(json!({"deceased_on": "2026-10-30"})),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{}", res.body);
    let family = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{figlio}/family"),
        None,
    )
    .await;
    assert_eq!(family.body["guardians"][0]["end_reason"], "death");
    let timeline = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{figlio}/timeline"),
        None,
    )
    .await;
    assert!(
        timeline.body[0]["body"]
            .as_str()
            .unwrap()
            .contains("Marco Neri"),
        "avviso alla segreteria sul minore"
    );
    let access = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{papa}/access"),
        None,
    )
    .await;
    assert_eq!(access.body["account"]["status"], "disabled");
    // nessuna email a una persona deceduta
    let res = call(
        &ctx,
        &c,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": papa})),
    )
    .await;
    assert_ne!(
        res.status,
        StatusCode::INTERNAL_SERVER_ERROR,
        "{}",
        res.body
    );

    let res = call(
        &ctx,
        &c,
        "DELETE",
        &format!("/api/persons/{papa}/deceased"),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let p = call(&ctx, &c, "GET", &format!("/api/persons/{papa}"), None)
        .await
        .body;
    assert_eq!(p["deceased_on"], Value::Null);
    let family = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{figlio}/family"),
        None,
    )
    .await;
    assert_eq!(
        family.body["guardians"][0]["end_reason"],
        Value::Null,
        "la tutela torna in corso"
    );
    let timeline = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{figlio}/timeline"),
        None,
    )
    .await;
    assert!(
        !timeline
            .body
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["body"].as_str().is_some_and(|b| b.contains("Marco Neri")))
    );
    let access = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{papa}/access"),
        None,
    )
    .await;
    assert_eq!(access.body["account"]["status"], "invited");
}

#[laravel::test]
async fn fusione_con_cose_da_fare(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let a = person(
        &ctx,
        &c,
        json!({"first_name": "Laura", "last_name": "Bianchi", "tax_code": "BNCLRA12P45L781R"}),
    )
    .await;
    let b = person(
        &ctx,
        &c,
        json!({"first_name": "Laura", "last_name": "Bianchi", "birth_date": "2012-09-05"}),
    )
    .await;
    let t = call(
        &ctx,
        &c,
        "POST",
        "/api/tasks",
        Some(json!({"title": "Preparare la sala",
        "assignees": [a, b], "persons": [a, b], "organizations": []})),
    )
    .await;
    assert_eq!(t.status, StatusCode::CREATED, "{}", t.body);
    let task = t.body["id"].as_str().unwrap().to_owned();
    assert_eq!(assignees(&ctx, &c, &task).await, 2);
    let merged = call(
        &ctx,
        &c,
        "POST",
        "/api/persons/merge",
        Some(json!({"kept_id": a, "merged_id": b, "fields": {}})),
    )
    .await;
    assert_eq!(merged.status, StatusCode::OK, "{}", merged.body);
    assert_eq!(
        assignees(&ctx, &c, &task).await,
        1,
        "un solo assegnato dopo la fusione"
    );
    let id = merged.body["id"].as_str().unwrap();
    let undo = call(&ctx, &c, "POST", &format!("/api/merges/{id}/undo"), None).await;
    assert_eq!(undo.status, StatusCode::NO_CONTENT);
    assert_eq!(
        assignees(&ctx, &c, &task).await,
        2,
        "annullando tornano due"
    );
}

#[laravel::test]
async fn fusione_con_solo_il_doppione_assegnato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let a = person(
        &ctx,
        &c,
        json!({"first_name": "Laura", "last_name": "Bianchi", "tax_code": "BNCLRA12P45L781R"}),
    )
    .await;
    let b = person(
        &ctx,
        &c,
        json!({"first_name": "Laura", "last_name": "Bianchi", "birth_date": "2012-09-05"}),
    )
    .await;
    let t = call(
        &ctx,
        &c,
        "POST",
        "/api/tasks",
        Some(json!({"title": "Preparare la sala", "assignees": [b], "persons": [], "organizations": []})),
    )
    .await;
    assert_eq!(t.status, StatusCode::CREATED, "{}", t.body);
    let task = t.body["id"].as_str().unwrap().to_owned();
    let merged = call(
        &ctx,
        &c,
        "POST",
        "/api/persons/merge",
        Some(json!({"kept_id": a, "merged_id": b, "fields": {}})),
    )
    .await;
    assert_eq!(merged.status, StatusCode::OK, "{}", merged.body);
    assert_eq!(
        who(&ctx, &c, &task).await,
        vec![a.clone()],
        "passa a chi resta"
    );
    let id = merged.body["id"].as_str().unwrap();
    let undo = call(&ctx, &c, "POST", &format!("/api/merges/{id}/undo"), None).await;
    assert_eq!(undo.status, StatusCode::NO_CONTENT, "{}", undo.body);
    assert_eq!(
        who(&ctx, &c, &task).await,
        vec![b],
        "annullando torna al doppione"
    );
}

async fn who(ctx: &Ctx, c: &str, task: &str) -> Vec<String> {
    let t = call(ctx, c, "GET", &format!("/api/tasks/{task}"), None).await;
    t.body["assignees"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_owned())
        .collect()
}

async fn assignees(ctx: &Ctx, c: &str, task: &str) -> usize {
    let t = call(ctx, c, "GET", &format!("/api/tasks/{task}"), None).await;
    t.body["assignees"].as_array().unwrap().len()
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0";

async fn photo_path(p: &str) -> Option<String> {
    sql::query("select path from media where model_id = $1::uuid and collection = 'photo'")
        .bind(p)
        .scalar_optional()
        .await
        .unwrap()
}

#[laravel::test]
async fn la_foto_nella_fusione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let tenant = ctx.tenant(&ctx.a).await;
    let add = async |p: &str| {
        let owner: uuid::Uuid = p.parse().unwrap();
        tenancy::run(tenant, async || {
            app::actions::media::add(
                app::actions::media::Collection::PersonPhoto,
                owner,
                "f.png",
                PNG,
                None,
                false,
                None,
            )
            .await
        })
        .await
        .unwrap();
    };
    // tenuta senza foto, unita con foto: ne prende una copia
    let a = person(&ctx, &c, json!({"first_name": "Ada", "last_name": "Neri"})).await;
    let b = person(
        &ctx,
        &c,
        json!({"first_name": "Ada", "last_name": "Neri", "city": "Sona"}),
    )
    .await;
    add(&b).await;
    let merged = call(
        &ctx,
        &c,
        "POST",
        "/api/persons/merge",
        Some(json!({"kept_id": a, "merged_id": b})),
    )
    .await;
    assert_eq!(merged.status, StatusCode::OK, "{}", merged.body);
    let (pa, pb) = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>((photo_path(&a).await, photo_path(&b).await))
    })
    .await
    .unwrap();
    let (pa, pb) = (
        pa.expect("la tenuta ha la copia"),
        pb.expect("l'unita tiene la sua"),
    );
    assert_ne!(pa, pb, "ognuna il suo file");
    let undo = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/merges/{}/undo", merged.body["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(undo.status, StatusCode::NO_CONTENT, "{}", undo.body);
    let (pa2, pb2) = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>((photo_path(&a).await, photo_path(&b).await))
    })
    .await
    .unwrap();
    assert_eq!(
        (pa2, pb2),
        (None, Some(pb.clone())),
        "dopo l'annullamento la copia non c'è più"
    );

    // con la foto già, non cambia niente
    let x = person(&ctx, &c, json!({"first_name": "Eva", "last_name": "Rossi"})).await;
    let y = person(
        &ctx,
        &c,
        json!({"first_name": "Eva", "last_name": "Rossi", "city": "Sona"}),
    )
    .await;
    add(&x).await;
    add(&y).await;
    let before = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>(photo_path(&x).await)
    })
    .await
    .unwrap();
    let m = call(
        &ctx,
        &c,
        "POST",
        "/api/persons/merge",
        Some(json!({"kept_id": x, "merged_id": y})),
    )
    .await;
    assert_eq!(m.status, StatusCode::OK, "{}", m.body);
    let after = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>(photo_path(&x).await)
    })
    .await
    .unwrap();
    assert_eq!(before, after);
}
