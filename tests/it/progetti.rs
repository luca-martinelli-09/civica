//! Progetti e stati: gli stati predefiniti dell'ente si copiano nel progetto, che poi li cambia da sé.

use crate::common::{Ctx, Resp, login, send, setup};
use app::tenancy::begin;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

async fn call(ctx: &Ctx, c: &str, method: &str, path: &str, body: Option<Value>) -> Resp {
    send(&ctx.app, method, &ctx.a, path, Some(c), body).await
}

async fn tenant(ctx: &Ctx) -> Uuid {
    sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap()
}

fn names(statuses: &Value) -> Vec<&str> {
    statuses
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect()
}

fn status_id(statuses: &Value, name: &str) -> String {
    statuses
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == name)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Le liste di stati da inviare: lo stato attuale più le modifiche.
fn input(statuses: &Value, drop: &[&str]) -> Vec<Value> {
    statuses
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| !drop.contains(&s["name"].as_str().unwrap()))
        .map(|s| json!({"id": s["id"], "name": s["name"], "category": s["category"]}))
        .collect()
}

#[laravel::test]
async fn progetti_e_stati(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let t = tenant(&ctx).await;

    let defaults = call(&ctx, &c, "GET", "/api/task-statuses", None).await;
    assert_eq!(defaults.status, StatusCode::OK, "{}", defaults.body);
    assert_eq!(
        names(&defaults.body),
        [
            "Da fare",
            "In corso",
            "In attesa di risposta",
            "Fatto",
            "Annullato"
        ]
    );

    let p = call(
        &ctx,
        &c,
        "POST",
        "/api/projects",
        Some(json!({"name": "Festa"})),
    )
    .await;
    assert_eq!(p.status, StatusCode::CREATED, "{}", p.body);
    let p = p.body["id"].as_str().unwrap().to_owned();
    let detail = call(&ctx, &c, "GET", &format!("/api/projects/{p}"), None).await;
    let statuses = detail.body["statuses"].clone();
    assert_eq!(names(&statuses), names(&defaults.body));
    assert_eq!(detail.body["archived"], false);

    // cambiare gli stati dell'ente non tocca quelli del progetto
    let mut list = input(&defaults.body, &[]);
    list[1]["name"] = json!("Al lavoro");
    let put = call(
        &ctx,
        &c,
        "PUT",
        "/api/task-statuses",
        Some(json!({"statuses": list, "moves": {}})),
    )
    .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT, "{}", put.body);
    let again = call(&ctx, &c, "GET", &format!("/api/projects/{p}"), None).await;
    assert_eq!(names(&again.body["statuses"]), names(&statuses));
    let defaults = call(&ctx, &c, "GET", "/api/task-statuses", None).await;
    assert_eq!(names(&defaults.body)[1], "Al lavoro");

    // cose da fare inserite in SQL: una aperta in ritardo, una chiusa
    let da_fare = status_id(&statuses, "Da fare");
    let attesa = status_id(&statuses, "In attesa di risposta");
    let fatto = status_id(&statuses, "Fatto");
    let mut tx = begin(&ctx.pool, t).await.unwrap();
    let project = Uuid::parse_str(&p).unwrap();
    let mut ids = vec![];
    for (title, status, due) in [
        ("Locandina", &da_fare, Some("yesterday")),
        ("Attendi il Comune", &attesa, None),
        ("Chiusa", &fatto, Some("yesterday")),
    ] {
        let id: Uuid = sqlx::query_scalar(
            "insert into task (project_id, title, status_id, due_on)
             values ($1, $2, $3, case $4::text when 'yesterday' then current_date - 1 end) returning id",
        )
        .bind(project)
        .bind(title)
        .bind(Uuid::parse_str(status).unwrap())
        .bind(due)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        ids.push(id);
    }
    tx.commit().await.unwrap();

    let counts = call(&ctx, &c, "GET", "/api/projects", None).await;
    assert_eq!(counts.status, StatusCode::OK, "{}", counts.body);
    let row = &counts.body[0];
    assert_eq!(row["open_count"], 1, "{row}");
    assert_eq!(row["waiting_count"], 1, "{row}");
    assert_eq!(row["overdue_count"], 1, "{row}");
    let archived = call(&ctx, &c, "GET", "/api/projects?archived=true", None).await;
    assert_eq!(archived.body.as_array().unwrap().len(), 0);

    // togliere uno stato in uso senza dire dove spostare
    let path = format!("/api/projects/{p}/statuses");
    let senza = input(&statuses, &["In attesa di risposta"]);
    let bad = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"statuses": senza, "moves": {}})),
    )
    .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    assert_eq!(bad.body["error"]["code"], "project.status_in_use");
    // destinazione fuori dalla lista
    let bad = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"statuses": senza, "moves": {attesa.clone(): attesa.clone()}})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "project.status_invalid");
    // con lo spostamento
    let ok = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"statuses": senza, "moves": {attesa.clone(): da_fare.clone()}})),
    )
    .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT, "{}", ok.body);
    let mut tx = begin(&ctx.pool, t).await.unwrap();
    let in_stato: Uuid = sqlx::query_scalar("select status_id from task where id = $1")
        .bind(ids[1])
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(in_stato.to_string(), da_fare);
    tx.rollback().await.unwrap();

    // senza stati chiusi
    let detail = call(&ctx, &c, "GET", &format!("/api/projects/{p}"), None).await;
    let statuses = detail.body["statuses"].clone();
    let aperti: Vec<Value> = input(&statuses, &["Fatto", "Annullato"]);
    let bad = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"statuses": aperti, "moves": {}})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "project.statuses_incomplete");
    // nomi doppi
    let mut dup = input(&statuses, &[]);
    dup[1]["name"] = json!("da FARE");
    let bad = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"statuses": dup, "moves": {}})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "project.status_duplicate");

    // scambio di due nomi nella stessa richiesta, e uno stato nuovo
    let mut swap = input(&statuses, &[]);
    swap[0]["name"] = json!("In corso");
    swap[1]["name"] = json!("Da fare");
    swap.push(json!({"name": "Revisione", "category": "open"}));
    let ok = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"statuses": swap, "moves": {}})),
    )
    .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT, "{}", ok.body);

    // togliere uno stato e spostare in uno chiuso mette `closed_at`
    let detail = call(&ctx, &c, "GET", &format!("/api/projects/{p}"), None).await;
    let statuses = detail.body["statuses"].clone();
    let lista: Vec<Value> = statuses
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["id"] != da_fare.as_str())
        .map(|s| json!({"id": s["id"], "name": s["name"], "category": s["category"]}))
        .collect();
    let ok = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"statuses": lista, "moves": {da_fare.clone(): fatto.clone()}})),
    )
    .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT, "{}", ok.body);
    let mut tx = begin(&ctx.pool, t).await.unwrap();
    let chiuse: i64 = sqlx::query_scalar(
        "select count(*) from task where status_id = $1 and closed_at is not null",
    )
    .bind(Uuid::parse_str(&fatto).unwrap())
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    // anche "Chiusa", inserita in "Fatto" senza `closed_at`, si riallinea
    assert_eq!(chiuse, 3);
    tx.rollback().await.unwrap();

    // archiviare
    let put = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/projects/{p}"),
        Some(json!({"name": "Festa 2027", "archived": true})),
    )
    .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT, "{}", put.body);
    let archived = call(&ctx, &c, "GET", "/api/projects?archived=true", None).await;
    assert_eq!(archived.body[0]["name"], "Festa 2027");
    assert_eq!(archived.body[0]["archived"], true);
}

#[laravel::test]
async fn progetti_solo_lettura(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let role = call(
        &ctx,
        &a,
        "POST",
        "/api/roles",
        Some(
            json!({"key": "lettura-progetti", "name": "Lettura progetti", "reach": "all",
                    "permissions": ["project.read"]}),
        ),
    )
    .await;
    assert!(role.status.is_success(), "{}", role.body);
    let role = role.body["id"].as_str().unwrap().to_owned();
    let carla = call(
        &ctx,
        &a,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Carla", "last_name": "Neri", "email": "carla@example.org"})),
    )
    .await;
    let carla = carla.body["id"].as_str().unwrap().to_owned();
    let account = call(
        &ctx,
        &a,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": carla})),
    )
    .await;
    let account = Uuid::parse_str(account.body["account_id"].as_str().unwrap()).unwrap();
    let mut tx = begin(&ctx.pool, tenant(&ctx).await).await.unwrap();
    sqlx::query("update account set password_hash = $2, status = 'active' where id = $1")
        .bind(account)
        .bind(app::auth::hash_password("password-di-carla").await.unwrap())
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let r = call(
        &ctx,
        &a,
        "POST",
        "/api/role-assignments",
        Some(json!({"account_id": account, "role_id": role})),
    )
    .await;
    assert!(r.status.is_success(), "{}", r.body);

    let c = login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
        .await
        .session_cookie
        .unwrap();
    let list = call(&ctx, &c, "GET", "/api/projects", None).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    let post = call(
        &ctx,
        &c,
        "POST",
        "/api/projects",
        Some(json!({"name": "Nuovo"})),
    )
    .await;
    assert_eq!(post.status, StatusCode::FORBIDDEN);
    let put = call(
        &ctx,
        &c,
        "PUT",
        "/api/task-statuses",
        Some(json!({"statuses": [], "moves": {}})),
    )
    .await;
    assert_eq!(put.status, StatusCode::FORBIDDEN);
}

#[laravel::test]
async fn stati_coerenti_e_nomi_riusabili(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let p = call(
        &ctx,
        &c,
        "POST",
        "/api/projects",
        Some(json!({"name": "Sagra"})),
    )
    .await;
    let p = p.body["id"].as_str().unwrap().to_owned();
    let path = format!("/api/projects/{p}/statuses");
    let detail = call(&ctx, &c, "GET", &format!("/api/projects/{p}"), None).await;
    let statuses = detail.body["statuses"].clone();
    let (annullato, da_fare) = (
        status_id(&statuses, "Annullato"),
        status_id(&statuses, "Da fare"),
    );
    let t = tenant(&ctx).await;
    let mut tx = begin(&ctx.pool, t).await.unwrap();
    let task = |title: &'static str, status: &str, closed: bool| {
        let (p, status) = (
            Uuid::parse_str(&p).unwrap(),
            Uuid::parse_str(status).unwrap(),
        );
        sqlx::query_scalar::<_, Uuid>(
            "insert into task (project_id, title, status_id, closed_at)
             values ($1, $2, $3, case when $4 then now() end) returning id",
        )
        .bind(p)
        .bind(title)
        .bind(status)
        .bind(closed)
    };
    let chiusa = task("Chiusa", &annullato, true)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    let aperta = task("Aperta", &da_fare, false)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    // closed -> open e open -> closed sugli stati che restano
    let mut list = input(&statuses, &[]);
    for s in list.iter_mut() {
        if s["id"] == annullato.as_str() {
            s["category"] = json!("open");
        } else if s["id"] == da_fare.as_str() {
            s["category"] = json!("closed");
        }
    }
    let ok = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"statuses": list, "moves": {}})),
    )
    .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT, "{}", ok.body);
    let mut tx = begin(&ctx.pool, t).await.unwrap();
    for (id, expected) in [(chiusa, false), (aperta, true)] {
        let got: bool = sqlx::query_scalar("select closed_at is not null from task where id = $1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(got, expected);
    }
    tx.rollback().await.unwrap();

    // un nome liberato da uno stato tolto si riusa nella stessa richiesta
    let detail = call(&ctx, &c, "GET", &format!("/api/projects/{p}"), None).await;
    let statuses = detail.body["statuses"].clone();
    let mut list = input(&statuses, &["Fatto", "In corso"]);
    for s in list.iter_mut() {
        if s["id"] == annullato.as_str() {
            s["name"] = json!("In corso");
        }
    }
    list.push(json!({"name": "Fatto", "category": "closed"}));
    let ok = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"statuses": list, "moves": {}})),
    )
    .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT, "{}", ok.body);
    let detail = call(&ctx, &c, "GET", &format!("/api/projects/{p}"), None).await;
    let n = names(&detail.body["statuses"]);
    assert!(n.contains(&"Fatto") && n.contains(&"In corso"), "{n:?}");
}
