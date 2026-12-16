//! Progetti e stati: gli stati predefiniti dell'ente si copiano nel progetto, che poi li cambia da sé.

use crate::common::{Ctx, Resp, login, send, setup};
use app::models::Task;
use app::sql::{self, Fetch as _};
use app::tenancy;
use axum::http::StatusCode;
use laravel::model::create;
use laravel::time::Timestamp;
use serde_json::{Value, json};
use uuid::Uuid;

async fn call(ctx: &Ctx, c: &str, method: &str, path: &str, body: Option<Value>) -> Resp {
    send(&ctx.app, method, &ctx.a, path, Some(c), body).await
}

async fn tenant(ctx: &Ctx) -> Uuid {
    ctx.tenant(&ctx.a).await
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
    let project = Uuid::parse_str(&p).unwrap();
    // "ieri": una data qualunque nel passato basta a dirle in ritardo
    let ieri = laravel::time::civil::date(2020, 1, 1);
    let ids: Vec<Uuid> = tenancy::run(t, async || {
        let mut ids = vec![];
        for (title, status, due) in [
            ("Locandina", &da_fare, Some(ieri)),
            ("Attendi il Comune", &attesa, None),
            ("Chiusa", &fatto, Some(ieri)),
        ] {
            let task = create!(Task {
                project_id: project,
                title: title,
                status_id: Uuid::parse_str(status).unwrap(),
                due_on: due,
            })
            .await?;
            ids.push(task.id);
        }
        Ok::<_, laravel::Error>(ids)
    })
    .await
    .unwrap();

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
    let in_stato = tenancy::run(t, async || {
        Ok::<_, laravel::Error>(Task::find_or_fail(ids[1]).await?.status_id)
    })
    .await
    .unwrap();
    assert_eq!(in_stato.to_string(), da_fare);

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
    let chiuse: i64 = tenancy::run(t, async || {
        sql::query("select count(*) from task where status_id = $1 and closed_at is not null")
            .bind(Uuid::parse_str(&fatto).unwrap())
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    // le due arrivate da "Da fare"; "Chiusa", inserita a mano in "Fatto" senza `closed_at`, resta
    // com'è: si riallineano solo gli stati tenuti che cambiano categoria
    assert_eq!(chiuse, 2);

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
    crate::common::activate(tenant(&ctx).await, account, "password-di-carla").await;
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
    let (chiusa, aperta) = tenancy::run(t, async || {
        let task = async |title: &'static str, status: &str, closed: bool| {
            let task = create!(Task {
                project_id: Uuid::parse_str(&p).unwrap(),
                title: title,
                status_id: Uuid::parse_str(status).unwrap(),
                closed_at: closed.then(Timestamp::now),
            })
            .await?;
            Ok::<_, laravel::Error>(task.id)
        };
        Ok::<_, laravel::Error>((
            task("Chiusa", &annullato, true).await?,
            task("Aperta", &da_fare, false).await?,
        ))
    })
    .await
    .unwrap();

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
    for (id, expected) in [(chiusa, false), (aperta, true)] {
        let got = tenancy::run(t, async || {
            Ok::<_, laravel::Error>(Task::find_or_fail(id).await?.closed_at.is_some())
        })
        .await
        .unwrap();
        assert_eq!(got, expected);
    }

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

// ---- Cose da fare ----

/// Una persona con un account attivo e, se `perms` non è vuoto, un ruolo con quei permessi.
/// Restituisce l'id della persona e il cookie di sessione.
pub(crate) async fn account(ctx: &Ctx, a: &str, first: &str, perms: &[&str]) -> (String, String) {
    let email = format!("{}@example.org", first.to_lowercase());
    let person = call(
        ctx,
        a,
        "POST",
        "/api/persons",
        Some(json!({"first_name": first, "last_name": "Prova", "email": email})),
    )
    .await;
    let person = person.body["id"].as_str().unwrap().to_owned();
    let invite = call(
        ctx,
        a,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": person})),
    )
    .await;
    let account = Uuid::parse_str(invite.body["account_id"].as_str().unwrap()).unwrap();
    crate::common::activate(tenant(ctx).await, account, "password-di-prova").await;
    if !perms.is_empty() {
        let reach = if first == "Rita" { "own" } else { "all" };
        let role = call(
            ctx,
            a,
            "POST",
            "/api/roles",
            Some(
                json!({"key": format!("r-{}", first.to_lowercase()), "name": first,
                        "reach": reach, "permissions": perms}),
            ),
        )
        .await;
        assert!(role.status.is_success(), "{}", role.body);
        let r = call(
            ctx,
            a,
            "POST",
            "/api/role-assignments",
            Some(json!({"account_id": account, "role_id": role.body["id"]})),
        )
        .await;
        assert!(r.status.is_success(), "{}", r.body);
    }
    let cookie = login(&ctx.app, &ctx.a, &email, "password-di-prova")
        .await
        .session_cookie
        .unwrap();
    (person, cookie)
}

async fn new_project(ctx: &Ctx, c: &str, name: &str) -> (String, Value) {
    let p = call(ctx, c, "POST", "/api/projects", Some(json!({"name": name}))).await;
    assert_eq!(p.status, StatusCode::CREATED, "{}", p.body);
    let p = p.body["id"].as_str().unwrap().to_owned();
    let d = call(ctx, c, "GET", &format!("/api/projects/{p}"), None).await;
    (p, d.body["statuses"].clone())
}

fn task_body(project: Option<&str>, title: &str, assignees: &[&str], persons: &[&str]) -> Value {
    json!({"project_id": project, "title": title, "assignees": assignees,
           "persons": persons, "organizations": []})
}

async fn new_task(ctx: &Ctx, c: &str, body: Value) -> String {
    let t = call(ctx, c, "POST", "/api/tasks", Some(body)).await;
    assert_eq!(t.status, StatusCode::CREATED, "{}", t.body);
    t.body["id"].as_str().unwrap().to_owned()
}

/// Corpo grezzo (un allegato) e risposta con stato, tipo e byte.
async fn raw(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: &'static [u8],
) -> (StatusCode, Vec<u8>) {
    use axum::body::Body;
    use axum::http::{Request, header};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, format!("{}.localhost", ctx.a))
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(body))
        .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    (
        status,
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
}

const PDF: &[u8] = b"%PDF-1.4\n% allegato di prova\n%%EOF\n";

#[laravel::test]
async fn cose_da_fare(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (project, statuses) = new_project(&ctx, &a, "Sagra").await;
    let fatto = status_id(&statuses, "Fatto");
    let (carla, c) = account(&ctx, &a, "Carla", &[]).await;
    let (dario, _) = account(&ctx, &a, "Dario", &[]).await;
    let rosa = call(
        &ctx,
        &a,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Rosa", "last_name": "Contatto"})),
    )
    .await;
    let rosa = rosa.body["id"].as_str().unwrap().to_owned();
    let phone = call(
        &ctx,
        &a,
        "POST",
        "/api/contact-points",
        Some(json!({"person_id": rosa, "kind": "phone", "value": "+393331234567"})),
    )
    .await;
    assert_eq!(phone.status, StatusCode::CREATED, "{}", phone.body);

    let t1 = new_task(
        &ctx,
        &a,
        task_body(
            Some(&project),
            "Chiamare il Comune",
            &[&carla, &dario],
            &[&rosa],
        ),
    )
    .await;
    let t2 = new_task(&ctx, &a, task_body(Some(&project), "Altra cosa", &[], &[])).await;
    // il filtro per persona trova anche le cose in cui è assegnata, non solo citata
    let of_dario = call(
        &ctx,
        &a,
        "GET",
        &format!("/api/tasks?person_id={dario}"),
        None,
    )
    .await;
    assert_eq!(of_dario.status, StatusCode::OK, "{}", of_dario.body);
    assert_eq!(
        of_dario.body.as_array().unwrap().len(),
        1,
        "{}",
        of_dario.body
    );
    assert_eq!(of_dario.body[0]["id"], t1.as_str());

    // il volontario assegnato la vede fra le sue
    let mine = call(&ctx, &c, "GET", "/api/tasks?mine=true", None).await;
    assert_eq!(mine.status, StatusCode::OK, "{}", mine.body);
    assert_eq!(mine.body.as_array().unwrap().len(), 1, "{}", mine.body);
    assert_eq!(mine.body[0]["id"], t1.as_str());
    assert_eq!(mine.body[0]["assignees"].as_array().unwrap().len(), 2);
    assert_eq!(mine.body[0]["project_name"], "Sagra");
    // la apre, con i recapiti del contatto citato anche senza `person.read`
    let open = call(&ctx, &c, "GET", &format!("/api/tasks/{t1}"), None).await;
    assert_eq!(open.status, StatusCode::OK, "{}", open.body);
    // porta gli stati del suo progetto (senza `project.read`) e può spostarsi in uno di loro
    assert_eq!(
        names(&open.body["statuses"]),
        names(&statuses),
        "{}",
        open.body
    );
    let attesa = status_id(&open.body["statuses"], "In attesa di risposta");
    let moved = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/tasks/{t1}/move"),
        Some(json!({"status_id": attesa, "position": 0})),
    )
    .await;
    assert_eq!(moved.status, StatusCode::NO_CONTENT, "{}", moved.body);
    let open = call(&ctx, &c, "GET", &format!("/api/tasks/{t1}"), None).await;
    assert_eq!(open.body["status_id"], attesa.as_str());
    let back = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/tasks/{t1}/move"),
        Some(json!({"status_id": status_id(&statuses, "Da fare"), "position": 0})),
    )
    .await;
    assert_eq!(back.status, StatusCode::NO_CONTENT, "{}", back.body);
    let contact = &open.body["contacts"][0];
    assert_eq!(contact["name"], "Rosa Contatto");
    assert_eq!(contact["kind"], "person");
    assert_eq!(contact["contact_points"][0]["kind"], "phone");
    assert_eq!(contact["contact_points"][0]["value"], "+393331234567");
    let no_card = call(&ctx, &c, "GET", &format!("/api/persons/{rosa}"), None).await;
    assert_eq!(no_card.status, StatusCode::FORBIDDEN);
    // non vede il progetto né le altre cose da fare, né l'elenco generale
    for path in [
        format!("/api/projects/{project}"),
        format!("/api/tasks/{t2}"),
        "/api/tasks".to_owned(),
        format!("/api/tasks?project_id={project}"),
        format!("/api/tasks/{t2}/files"),
    ] {
        let r = call(&ctx, &c, "GET", &path, None).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{path} {}", r.body);
    }
    let del = call(&ctx, &c, "DELETE", &format!("/api/tasks/{t1}"), None).await;
    assert_eq!(del.status, StatusCode::FORBIDDEN);

    // modifica tutto, ma non il progetto
    let mut edit = task_body(
        Some(&project),
        "Chiamare il Comune di Sona",
        &[&carla],
        &[&rosa],
    );
    edit["due_on"] = json!("2027-01-12");
    let put = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/tasks/{t1}"),
        Some(edit.clone()),
    )
    .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT, "{}", put.body);
    let mut away = edit.clone();
    away["project_id"] = Value::Null;
    let put = call(&ctx, &c, "PUT", &format!("/api/tasks/{t1}"), Some(away)).await;
    assert_eq!(put.status, StatusCode::FORBIDDEN, "{}", put.body);
    let open = call(&ctx, &c, "GET", &format!("/api/tasks/{t1}"), None).await;
    assert_eq!(open.body["title"], "Chiamare il Comune di Sona");
    assert_eq!(open.body["due_on"], "2027-01-12");
    assert_eq!(open.body["assignees"].as_array().unwrap().len(), 1);

    // i mezzi di contatto sono configurazione: li legge anche senza `person.read`
    let canali = call(&ctx, &c, "GET", "/api/contact-channels", None).await;
    assert_eq!(canali.status, StatusCode::OK, "{}", canali.body);
    assert!(!canali.body.as_array().unwrap().is_empty());
    // storico: con `task_id` sì, senza no, e solo con le persone di quella cosa da fare
    let log = |task: Value, persons: Vec<&str>| {
        json!({"channel": "phone", "subject": "Telefonata", "task_id": task,
               "persons": persons, "organizations": []})
    };
    let ok = call(
        &ctx,
        &c,
        "POST",
        "/api/contact-logs",
        Some(log(json!(t1), vec![&rosa])),
    )
    .await;
    assert_eq!(ok.status, StatusCode::CREATED, "{}", ok.body);
    let no_task = call(
        &ctx,
        &c,
        "POST",
        "/api/contact-logs",
        Some(log(Value::Null, vec![&rosa])),
    )
    .await;
    assert_eq!(no_task.status, StatusCode::FORBIDDEN);
    let stranger = call(
        &ctx,
        &c,
        "POST",
        "/api/contact-logs",
        Some(log(json!(t1), vec![&dario])),
    )
    .await;
    assert_eq!(stranger.status, StatusCode::FORBIDDEN, "{}", stranger.body);
    let other_task = call(
        &ctx,
        &c,
        "POST",
        "/api/contact-logs",
        Some(log(json!(t2), vec![&rosa])),
    )
    .await;
    assert_eq!(other_task.status, StatusCode::FORBIDDEN);
    let logs = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/contact-logs?task_id={t1}"),
        None,
    )
    .await;
    assert_eq!(logs.status, StatusCode::OK, "{}", logs.body);
    assert_eq!(logs.body.as_array().unwrap().len(), 1);
    let by_person = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/contact-logs?person_id={rosa}"),
        None,
    )
    .await;
    assert_eq!(by_person.status, StatusCode::FORBIDDEN);
    let log_id = ok.body["id"].as_str().unwrap();
    let del = call(
        &ctx,
        &c,
        "DELETE",
        &format!("/api/contact-logs/{log_id}"),
        None,
    )
    .await;
    assert_eq!(del.status, StatusCode::NO_CONTENT, "{}", del.body);

    // allegati: PDF caricato e riletto uguale, un file di testo no
    let up = raw(
        &ctx,
        &c,
        "POST",
        &format!("/api/tasks/{t1}/files?name=verbale.pdf"),
        PDF,
    )
    .await;
    assert_eq!(
        up.0,
        StatusCode::CREATED,
        "{:?}",
        String::from_utf8_lossy(&up.1)
    );
    let file: Value = serde_json::from_slice(&up.1).unwrap();
    let file = file["id"].as_str().unwrap().to_owned();
    let got = raw(&ctx, &c, "GET", &format!("/api/task-files/{file}"), b"").await;
    assert_eq!((got.0, got.1.as_slice()), (StatusCode::OK, PDF));
    let list = call(&ctx, &c, "GET", &format!("/api/tasks/{t1}/files"), None).await;
    assert_eq!(list.body[0]["file_name"], "verbale.pdf");
    let text = raw(
        &ctx,
        &c,
        "POST",
        &format!("/api/tasks/{t1}/files?name=a.txt"),
        b"solo testo",
    )
    .await;
    assert_eq!(text.0, StatusCode::BAD_REQUEST);
    let text: Value = serde_json::from_slice(&text.1).unwrap();
    assert_eq!(text["error"]["code"], "document.file_invalid");
    let admin_file = raw(&ctx, &a, "GET", &format!("/api/task-files/{file}"), b"").await;
    assert_eq!(admin_file.0, StatusCode::OK);

    // la sposta in "Fatto": `closed_at` e chi l'ha chiusa
    let mv = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/tasks/{t1}/move"),
        Some(json!({"status_id": fatto, "position": 0})),
    )
    .await;
    assert_eq!(mv.status, StatusCode::NO_CONTENT, "{}", mv.body);
    let open = call(&ctx, &c, "GET", &format!("/api/tasks/{t1}"), None).await;
    assert_eq!(open.body["category"], "closed");
    assert!(open.body["closed_at"].is_string(), "{}", open.body);
    let by = closed_by(&ctx, &t1).await.0;
    assert_eq!(by, Some(Uuid::parse_str(&carla).unwrap()));
    let mine = call(&ctx, &c, "GET", "/api/tasks?mine=true", None).await;
    assert_eq!(
        mine.body.as_array().unwrap().len(),
        0,
        "chiusa: non più fra le mie"
    );
    // e riaperta, si svuotano
    let da_fare = status_id(&statuses, "Da fare");
    call(
        &ctx,
        &c,
        "POST",
        &format!("/api/tasks/{t1}/move"),
        Some(json!({"status_id": da_fare, "position": 0})),
    )
    .await;
    let open = call(&ctx, &a, "GET", &format!("/api/tasks/{t1}"), None).await;
    assert!(open.body["closed_at"].is_null(), "{}", open.body);
    let by = closed_by(&ctx, &t1).await.0;
    assert_eq!(by, None, "riaperta: nessuno l'ha chiusa");

    // tolto dagli assegnati, non la vede più
    let mut without = edit;
    without["assignees"] = json!([dario]);
    let put = call(&ctx, &a, "PUT", &format!("/api/tasks/{t1}"), Some(without)).await;
    assert_eq!(put.status, StatusCode::NO_CONTENT, "{}", put.body);
    for path in [
        format!("/api/tasks/{t1}"),
        format!("/api/task-files/{file}"),
    ] {
        let r = call(&ctx, &c, "GET", &path, None).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{path}");
    }
    let mine = call(&ctx, &c, "GET", "/api/tasks?mine=true", None).await;
    assert_eq!(mine.body.as_array().unwrap().len(), 0);

    // un file di una cosa da fare non è un file di un bene; togliere la cosa toglie i suoi file
    let r = call(&ctx, &a, "GET", &format!("/api/asset-files/{file}"), None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = call(
        &ctx,
        &a,
        "DELETE",
        &format!("/api/asset-files/{file}"),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let tenant = ctx.tenant(&ctx.a).await;
    let path = app::tenancy::run(tenant, async || {
        use app::sql::Fetch as _;
        app::sql::query("select path from media where id = $1::uuid")
            .bind(&file)
            .scalar_one::<String>()
            .await
    })
    .await
    .unwrap();
    let del = call(&ctx, &a, "DELETE", &format!("/api/tasks/{t1}"), None).await;
    assert_eq!(del.status, StatusCode::NO_CONTENT, "{}", del.body);
    let gone = call(&ctx, &a, "GET", &format!("/api/task-files/{file}"), None).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    assert!(!laravel::storage::exists(&path).await.unwrap());
}

#[laravel::test]
async fn ordine_nelle_colonne(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (project, statuses) = new_project(&ctx, &a, "Concerto").await;
    let mut ids = vec![];
    for n in 1..=5 {
        ids.push(
            new_task(
                &ctx,
                &a,
                task_body(Some(&project), &n.to_string(), &[], &[]),
            )
            .await,
        );
    }
    let order = |res: &Resp| -> Vec<(String, i64)> {
        res.body
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                (
                    t["title"].as_str().unwrap().to_owned(),
                    t["position"].as_i64().unwrap(),
                )
            })
            .collect()
    };
    let list = |status: &str| {
        let (ctx, a, project, status) = (&ctx, a.clone(), project.clone(), status.to_owned());
        async move {
            let r = call(
                ctx,
                &a,
                "GET",
                &format!("/api/tasks?project_id={project}"),
                None,
            )
            .await;
            let filtered: Vec<Value> = r
                .body
                .as_array()
                .unwrap()
                .iter()
                .filter(|t| t["status_id"] == status.as_str())
                .cloned()
                .collect();
            Resp {
                body: Value::Array(filtered),
                ..r
            }
        }
    };
    let da_fare = status_id(&statuses, "Da fare");
    let start = list(&da_fare).await;
    assert_eq!(
        order(&start),
        (1..=5).map(|n| (n.to_string(), n - 1)).collect::<Vec<_>>()
    );
    let mv = call(
        &ctx,
        &a,
        "POST",
        &format!("/api/tasks/{}/move", ids[4]),
        Some(json!({"status_id": da_fare, "position": 0})),
    )
    .await;
    assert_eq!(mv.status, StatusCode::NO_CONTENT, "{}", mv.body);
    let after = list(&da_fare).await;
    let expected: Vec<(String, i64)> = ["5", "1", "2", "3", "4"]
        .iter()
        .enumerate()
        .map(|(i, t)| (t.to_string(), i as i64))
        .collect();
    assert_eq!(order(&after), expected);

    // in un'altra colonna: la partenza si rinumera senza buchi
    let in_corso = status_id(&statuses, "In corso");
    let mv = call(
        &ctx,
        &a,
        "POST",
        &format!("/api/tasks/{}/move", ids[2]),
        Some(json!({"status_id": in_corso, "position": 7})),
    )
    .await;
    assert_eq!(mv.status, StatusCode::NO_CONTENT, "{}", mv.body);
    let left = list(&da_fare).await;
    assert_eq!(
        order(&left),
        [("5", 0), ("1", 1), ("2", 2), ("4", 3)]
            .map(|(t, p)| (t.to_owned(), p))
            .to_vec()
    );
    let arrived = list(&in_corso).await;
    assert_eq!(order(&arrived), vec![("3".to_owned(), 0)]);
    // uno stato di un altro progetto non vale
    let (_, other) = new_project(&ctx, &a, "Altro").await;
    let bad = call(
        &ctx,
        &a,
        "POST",
        &format!("/api/tasks/{}/move", ids[0]),
        Some(json!({"status_id": status_id(&other, "Fatto"), "position": 0})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "task.status_invalid");

    // togliendo "Da fare" le sue cose vanno in fondo a "In corso", senza posizioni doppie
    let senza: Vec<Value> = input(&statuses, &["Da fare"]);
    let put = call(
        &ctx,
        &a,
        "PUT",
        &format!("/api/projects/{project}/statuses"),
        Some(json!({"statuses": senza, "moves": {da_fare.clone(): in_corso.clone()}})),
    )
    .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT, "{}", put.body);
    let merged = list(&in_corso).await;
    assert_eq!(
        order(&merged),
        [("3", 0), ("5", 1), ("1", 2), ("2", 3), ("4", 4)]
            .map(|(t, p)| (t.to_owned(), p))
            .to_vec()
    );
}

#[laravel::test]
async fn progetto_archiviato_e_stati_sbagliati(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (project, statuses) = new_project(&ctx, &a, "Vecchio").await;
    let (_, other) = new_project(&ctx, &a, "Nuovo").await;
    // lo stato di un altro progetto, o uno del progetto per una cosa senza progetto
    let mut body = task_body(Some(&project), "X", &[], &[]);
    body["status_id"] = json!(status_id(&other, "Da fare"));
    let bad = call(&ctx, &a, "POST", "/api/tasks", Some(body)).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    assert_eq!(bad.body["error"]["code"], "task.status_invalid");
    let mut body = task_body(None, "X", &[], &[]);
    body["status_id"] = json!(status_id(&statuses, "Da fare"));
    let bad = call(&ctx, &a, "POST", "/api/tasks", Some(body)).await;
    assert_eq!(bad.body["error"]["code"], "task.status_invalid");
    // senza progetto: stati dell'ente
    let free = new_task(&ctx, &a, task_body(None, "Libera", &[], &[])).await;
    let open = call(&ctx, &a, "GET", &format!("/api/tasks/{free}"), None).await;
    assert_eq!(open.body["status_name"], "Da fare");
    assert!(open.body["project_id"].is_null());
    // cambiare progetto porta nello stato aperto del nuovo
    let mut moved = task_body(Some(&project), "Libera", &[], &[]);
    moved["status_id"] = Value::Null;
    let put = call(&ctx, &a, "PUT", &format!("/api/tasks/{free}"), Some(moved)).await;
    assert_eq!(put.status, StatusCode::NO_CONTENT, "{}", put.body);
    let open = call(&ctx, &a, "GET", &format!("/api/tasks/{free}"), None).await;
    assert_eq!(open.body["project_id"], project.as_str());
    assert_eq!(open.body["status_name"], "Da fare");
    assert_eq!(open.body["archived"], false);

    let put = call(
        &ctx,
        &a,
        "PUT",
        &format!("/api/projects/{project}"),
        Some(json!({"name": "Vecchio", "archived": true})),
    )
    .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT);
    let bad = call(
        &ctx,
        &a,
        "POST",
        "/api/tasks",
        Some(task_body(Some(&project), "Y", &[], &[])),
    )
    .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    assert_eq!(bad.body["error"]["code"], "project.archived");
    // nel progetto archiviato non si scrive: spostare, modificare, allegare, eliminare, storico
    let in_corso = status_id(&statuses, "In corso");
    let mv = call(
        &ctx,
        &a,
        "POST",
        &format!("/api/tasks/{free}/move"),
        Some(json!({"status_id": in_corso, "position": 0})),
    )
    .await;
    assert_eq!(mv.body["error"]["code"], "project.archived", "{}", mv.body);
    let mut edit = task_body(Some(&project), "Libera", &[], &[]);
    edit["status_id"] = json!(in_corso);
    let put = call(&ctx, &a, "PUT", &format!("/api/tasks/{free}"), Some(edit)).await;
    assert_eq!(
        put.body["error"]["code"], "project.archived",
        "{}",
        put.body
    );
    let up = raw(
        &ctx,
        &a,
        "POST",
        &format!("/api/tasks/{free}/files?name=a.pdf"),
        PDF,
    )
    .await;
    assert_eq!(up.0, StatusCode::BAD_REQUEST);
    assert!(String::from_utf8_lossy(&up.1).contains("project.archived"));
    let del = call(&ctx, &a, "DELETE", &format!("/api/tasks/{free}"), None).await;
    assert_eq!(
        del.body["error"]["code"], "project.archived",
        "{}",
        del.body
    );
    let log = call(
        &ctx,
        &a,
        "POST",
        "/api/contact-logs",
        Some(json!({
        "channel": "phone", "subject": "X", "task_id": free,
        "persons": [], "organizations": [Uuid::nil()]})),
    )
    .await;
    assert_eq!(
        log.body["error"]["code"], "project.archived",
        "{}",
        log.body
    );
    // né si cambiano gli stati
    let stati = call(
        &ctx,
        &a,
        "PUT",
        &format!("/api/projects/{project}/statuses"),
        Some(json!({"statuses": input(&statuses, &[]), "moves": {}})),
    )
    .await;
    assert_eq!(stati.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        stati.body["error"]["code"], "project.archived",
        "{}",
        stati.body
    );
    // ma si legge, e la cosa da fare dice che il progetto è archiviato
    let open = call(&ctx, &a, "GET", &format!("/api/tasks/{free}"), None).await;
    assert_eq!(open.status, StatusCode::OK);
    assert_eq!(open.body["archived"], true, "{}", open.body);
}

/// Chi ha chiuso la cosa da fare (`closed_by_person_id`), letto dal database.
async fn closed_by(ctx: &Ctx, task: &str) -> (Option<Uuid>, Option<Timestamp>) {
    let task = Task::find_or_fail(Uuid::parse_str(task).unwrap());
    tenancy::run(tenant(ctx).await, async || {
        let task = task.await?;
        Ok::<_, laravel::Error>((task.closed_by_person_id, task.closed_at))
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn chi_ha_chiuso_non_cambia(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (project, statuses) = new_project(&ctx, &a, "Gita").await;
    let fatto = status_id(&statuses, "Fatto");
    let t = new_task(&ctx, &a, task_body(Some(&project), "Pullman", &[], &[])).await;
    let mv = call(
        &ctx,
        &a,
        "POST",
        &format!("/api/tasks/{t}/move"),
        Some(json!({"status_id": fatto, "position": 0})),
    )
    .await;
    assert_eq!(mv.status, StatusCode::NO_CONTENT, "{}", mv.body);
    // come dopo l'anonimizzazione di chi l'aveva chiusa
    tenancy::run(tenant(&ctx).await, async || {
        Task::query()
            .filter(Task::id.eq(Uuid::parse_str(&t).unwrap()))
            .update_values(laravel::db::values! { closed_by_person_id: None::<Uuid> })
            .await
    })
    .await
    .unwrap();
    let (_, closed_at) = closed_by(&ctx, &t).await;
    assert!(closed_at.is_some());

    // un altro la riordina nella colonna e rinomina gli stati: chi l'ha chiusa resta vuoto
    let (_, lia) = account(&ctx, &a, "Lia", &["project.read", "project.manage"]).await;
    let mv = call(
        &ctx,
        &lia,
        "POST",
        &format!("/api/tasks/{t}/move"),
        Some(json!({"status_id": fatto, "position": 0})),
    )
    .await;
    assert_eq!(mv.status, StatusCode::NO_CONTENT, "{}", mv.body);
    assert_eq!(closed_by(&ctx, &t).await, (None, closed_at));
    let mut renamed = input(&statuses, &[]);
    for s in &mut renamed {
        if s["name"] == "Fatto" {
            s["name"] = json!("Completato");
        }
    }
    let put = call(
        &ctx,
        &lia,
        "PUT",
        &format!("/api/projects/{project}/statuses"),
        Some(json!({"statuses": renamed, "moves": {}})),
    )
    .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT, "{}", put.body);
    assert_eq!(closed_by(&ctx, &t).await, (None, closed_at));
    // anche passando a un altro stato chiuso
    let annullato = status_id(&statuses, "Annullato");
    let mv = call(
        &ctx,
        &lia,
        "POST",
        &format!("/api/tasks/{t}/move"),
        Some(json!({"status_id": annullato, "position": 0})),
    )
    .await;
    assert_eq!(mv.status, StatusCode::NO_CONTENT, "{}", mv.body);
    assert_eq!(closed_by(&ctx, &t).await, (None, closed_at));
}

#[laravel::test]
async fn citazioni_senza_anagrafica(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (carla, c) = account(&ctx, &a, "Carla", &[]).await;
    let (_, reader) = account(&ctx, &a, "Lia", &["project.read"]).await;
    let mut ids = vec![];
    for name in ["Rosa", "Nino"] {
        let p = call(
            &ctx,
            &a,
            "POST",
            "/api/persons",
            Some(json!({"first_name": name, "last_name": "Contatto"})),
        )
        .await;
        let p = p.body["id"].as_str().unwrap().to_owned();
        call(
            &ctx,
            &a,
            "POST",
            "/api/contact-points",
            Some(json!({"person_id": p, "kind": "phone", "value": "+393331234567"})),
        )
        .await;
        ids.push(p);
    }
    let (rosa, nino) = (&ids[0], &ids[1]);
    let t = new_task(&ctx, &a, task_body(None, "Chiama", &[&carla], &[rosa])).await;
    // chi non ha `person.read` non aggiunge citazioni né assegnati altrui (403 senza cercarli)
    let path = format!("/api/tasks/{t}");
    for body in [
        task_body(None, "Chiama", &[&carla], &[rosa, nino]),
        task_body(
            None,
            "Chiama",
            &[&carla],
            &[rosa, &Uuid::new_v4().to_string()],
        ),
        task_body(None, "Chiama", &[&carla, nino], &[rosa]),
    ] {
        let put = call(&ctx, &c, "PUT", &path, Some(body)).await;
        assert_eq!(put.status, StatusCode::FORBIDDEN, "{}", put.body);
    }
    let post = call(
        &ctx,
        &c,
        "POST",
        "/api/tasks",
        Some(task_body(None, "X", &[], &[rosa])),
    )
    .await;
    assert_eq!(post.status, StatusCode::FORBIDDEN);
    // tenere quelle che ci sono va bene, e toglierle pure
    let keep = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(task_body(None, "Chiama bene", &[&carla], &[rosa])),
    )
    .await;
    assert_eq!(keep.status, StatusCode::NO_CONTENT, "{}", keep.body);
    let open = call(&ctx, &c, "GET", &path, None).await;
    assert_eq!(
        open.body["contacts"][0]["contact_points"][0]["value"],
        "+393331234567"
    );
    // chi ha solo `project.read` e non è assegnato vede i nomi, non i recapiti
    let open = call(&ctx, &reader, "GET", &path, None).await;
    assert_eq!(open.status, StatusCode::OK, "{}", open.body);
    let contact = &open.body["contacts"][0];
    assert_eq!(contact["name"], "Rosa Contatto");
    assert_eq!(
        contact["contact_points"].as_array().unwrap().len(),
        0,
        "{contact}"
    );
    assert!(contact["phone"].is_null() && contact["email"].is_null());
    let drop = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(task_body(None, "Chiama bene", &[&carla], &[])),
    )
    .await;
    assert_eq!(drop.status, StatusCode::NO_CONTENT, "{}", drop.body);
    let open = call(&ctx, &c, "GET", &path, None).await;
    assert_eq!(open.body["contacts"].as_array().unwrap().len(), 0);
    // e una volta tolta non la rimette
    let back = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(task_body(None, "Chiama bene", &[&carla], &[rosa])),
    )
    .await;
    assert_eq!(back.status, StatusCode::FORBIDDEN);
    // chi ha `person.read` aggiunge (e vede i recapiti)
    let put = call(
        &ctx,
        &a,
        "PUT",
        &path,
        Some(task_body(None, "Chiama", &[&carla], &[rosa])),
    )
    .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT, "{}", put.body);
}

#[laravel::test]
async fn permessi_delle_cose_da_fare(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (project, _) = new_project(&ctx, &a, "Festa").await;
    let (_, reader) = account(&ctx, &a, "Lia", &["project.read"]).await;
    let (_, writer) = account(&ctx, &a, "Gino", &["person.write"]).await;
    let (_, viewer) = account(&ctx, &a, "Pia", &["person.read"]).await;
    let (_, nobody) = account(&ctx, &a, "Ugo", &[]).await;
    let t = new_task(&ctx, &a, task_body(Some(&project), "Palco", &[], &[])).await;

    // con `project.read` si lavora, ma non si elimina né si cambia progetto
    let own = new_task(&ctx, &reader, task_body(Some(&project), "Sedie", &[], &[])).await;
    let put = call(
        &ctx,
        &reader,
        "PUT",
        &format!("/api/tasks/{own}"),
        Some(task_body(Some(&project), "Sedie e tavoli", &[], &[])),
    )
    .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT, "{}", put.body);
    let away = call(
        &ctx,
        &reader,
        "PUT",
        &format!("/api/tasks/{own}"),
        Some(task_body(None, "Sedie", &[], &[])),
    )
    .await;
    assert_eq!(away.status, StatusCode::FORBIDDEN);
    let del = call(&ctx, &reader, "DELETE", &format!("/api/tasks/{own}"), None).await;
    assert_eq!(del.status, StatusCode::FORBIDDEN);
    let all = call(&ctx, &reader, "GET", "/api/tasks", None).await;
    assert_eq!(all.body.as_array().unwrap().len(), 2);
    // con `person.write` solo senza progetto
    let free = call(
        &ctx,
        &writer,
        "POST",
        "/api/tasks",
        Some(task_body(None, "Da lista", &[], &[])),
    )
    .await;
    assert_eq!(free.status, StatusCode::CREATED, "{}", free.body);
    let with = call(
        &ctx,
        &writer,
        "POST",
        "/api/tasks",
        Some(task_body(Some(&project), "No", &[], &[])),
    )
    .await;
    assert_eq!(with.status, StatusCode::FORBIDDEN);
    let see = call(&ctx, &writer, "GET", &format!("/api/tasks/{t}"), None).await;
    assert_eq!(see.status, StatusCode::FORBIDDEN);
    // `person.read` da solo non apre le cose da fare altrui
    let p = call(
        &ctx,
        &viewer,
        "GET",
        &format!("/api/tasks?person_id={}", Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(p.status, StatusCode::NOT_FOUND);
    let see = call(&ctx, &viewer, "GET", &format!("/api/tasks/{t}"), None).await;
    assert_eq!(see.status, StatusCode::FORBIDDEN);
    // senza permessi: le proprie (nessuna), il resto no
    let mine = call(&ctx, &nobody, "GET", "/api/tasks?mine=true", None).await;
    assert_eq!(mine.status, StatusCode::OK);
    let create = call(
        &ctx,
        &nobody,
        "POST",
        "/api/tasks",
        Some(task_body(None, "No", &[], &[])),
    )
    .await;
    assert_eq!(create.status, StatusCode::FORBIDDEN);
    // l'amministratrice elimina
    let del = call(&ctx, &a, "DELETE", &format!("/api/tasks/{t}"), None).await;
    assert_eq!(del.status, StatusCode::NO_CONTENT, "{}", del.body);
    let gone = call(&ctx, &a, "GET", &format!("/api/tasks/{t}"), None).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
}

#[laravel::test]
async fn assegnata_fuori_portata_senza_recapiti(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    // ruolo limitato ai propri: la persona citata è fuori portata
    let (rita, c) = account(&ctx, &a, "Rita", &["person.read"]).await;
    let rosa = call(
        &ctx,
        &a,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Rosa", "last_name": "Fuori"})),
    )
    .await;
    let rosa = rosa.body["id"].as_str().unwrap().to_owned();
    call(
        &ctx,
        &a,
        "POST",
        "/api/contact-points",
        Some(json!({"person_id": rosa, "kind": "phone", "value": "+393331234567"})),
    )
    .await;
    let t = new_task(&ctx, &a, task_body(None, "Chiama", &[&rita], &[&rosa])).await;
    let hidden = call(&ctx, &c, "GET", &format!("/api/persons/{rosa}"), None).await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
    let open = call(&ctx, &c, "GET", &format!("/api/tasks/{t}"), None).await;
    assert_eq!(open.status, StatusCode::OK, "{}", open.body);
    let contact = &open.body["contacts"][0];
    assert_eq!(contact["id"], rosa.as_str());
    assert_eq!(
        contact["contact_points"].as_array().unwrap().len(),
        0,
        "{contact}"
    );
    assert!(
        contact["phone"].is_null() && contact["email"].is_null(),
        "{contact}"
    );
}

pub(crate) const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0avatar";

/// Corpo grezzo; stato, intestazione `Cache-Control` e byte della risposta.
pub(crate) async fn image_call(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: &'static [u8],
) -> (StatusCode, Option<String>, Vec<u8>) {
    use axum::body::Body;
    use axum::http::{Request, header};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, format!("{}.localhost", ctx.a))
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(body))
        .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let cache = res
        .headers()
        .get(header::CACHE_CONTROL)
        .map(|v| v.to_str().unwrap().to_owned());
    let bytes = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, cache, bytes)
}

pub(crate) async fn media_rows(tenant: Uuid, project: &str) -> i64 {
    let id = Uuid::parse_str(project).unwrap();
    tenancy::run(tenant, async || {
        sql::query("select count(*) from media where model_id = $1")
            .bind(id)
            .scalar_one()
            .await
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn colore_icona_e_immagine_del_progetto(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let t = tenant(&ctx).await;

    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/projects",
        Some(json!({"name": "X", "color": "#FFF"})),
    )
    .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{}", bad.body);
    assert_eq!(bad.body["error"]["code"], "project.color_invalid");
    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/projects",
        Some(json!({"name": "X", "icon": "nope"})),
    )
    .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{}", bad.body);
    assert_eq!(bad.body["error"]["code"], "project.icon_invalid");

    let p = call(
        &ctx,
        &c,
        "POST",
        "/api/projects",
        Some(json!({"name": "Festa", "color": "#1a2b3c", "icon": "drum"})),
    )
    .await;
    assert_eq!(p.status, StatusCode::CREATED, "{}", p.body);
    let p = p.body["id"].as_str().unwrap().to_owned();
    let list = call(&ctx, &c, "GET", "/api/projects", None).await;
    let row = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == p.as_str())
        .unwrap();
    assert_eq!(
        (row["color"].as_str(), row["icon"].as_str()),
        (Some("#1a2b3c"), Some("drum"))
    );
    assert!(row["image_url"].is_null());
    let detail = call(&ctx, &c, "GET", &format!("/api/projects/{p}"), None).await;
    assert_eq!(detail.body["color"], "#1a2b3c");
    assert_eq!(detail.body["icon"], "drum");

    let bad = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/projects/{p}"),
        Some(json!({"name": "Festa", "archived": false, "color": "red"})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "project.color_invalid");

    let path = format!("/api/projects/{p}/image");
    let (st, _, _) = image_call(&ctx, &c, "GET", &path, b"").await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let (st, _, body) = image_call(&ctx, &c, "PUT", &path, b"<svg></svg>").await;
    assert_eq!(
        (st, media_rows(t, &p).await),
        (StatusCode::BAD_REQUEST, 0),
        "{body:?}"
    );
    let (st, _, _) = image_call(&ctx, &c, "PUT", &path, PNG).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let detail = call(&ctx, &c, "GET", &format!("/api/projects/{p}"), None).await;
    let first = detail.body["image_url"].as_str().unwrap().to_owned();
    assert!(
        first.starts_with(&format!("/api/projects/{p}/image?v=")),
        "{first}"
    );
    let list = call(&ctx, &c, "GET", "/api/projects", None).await;
    let row = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == p.as_str())
        .unwrap();
    assert_eq!(row["image_url"], first.as_str());
    let (st, cache, body) = image_call(&ctx, &c, "GET", &path, b"").await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(body, PNG);
    assert_eq!(
        cache.as_deref(),
        Some("private, max-age=31536000, immutable")
    );

    let (st, _, _) = image_call(&ctx, &c, "PUT", &path, PNG).await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let detail = call(&ctx, &c, "GET", &format!("/api/projects/{p}"), None).await;
    assert_ne!(detail.body["image_url"].as_str().unwrap(), first);
    assert_eq!(media_rows(t, &p).await, 1);

    // la modifica senza colore e icona li toglie
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/projects/{p}"),
        Some(json!({"name": "Festa", "archived": false})),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.body);
    let detail = call(&ctx, &c, "GET", &format!("/api/projects/{p}"), None).await;
    assert!(detail.body["color"].is_null() && detail.body["icon"].is_null());

    let (st, _, _) = image_call(&ctx, &c, "DELETE", &path, b"").await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let detail = call(&ctx, &c, "GET", &format!("/api/projects/{p}"), None).await;
    assert!(detail.body["image_url"].is_null());
    assert_eq!(media_rows(t, &p).await, 0);

    let missing = format!("/api/projects/{}/image", Uuid::new_v4());
    for m in ["GET", "PUT", "DELETE"] {
        let (st, _, _) = image_call(&ctx, &c, m, &missing, PNG).await;
        assert_eq!(st, StatusCode::NOT_FOUND, "{m}");
    }
}

#[laravel::test]
async fn immagine_del_progetto_senza_permesso(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (p, _) = new_project(&ctx, &a, "Festa").await;
    let (_, c) = account(&ctx, &a, "Lia", &["project.read"]).await;
    let path = format!("/api/projects/{p}/image");
    for m in ["PUT", "DELETE"] {
        let (st, _, _) = image_call(&ctx, &c, m, &path, PNG).await;
        assert_eq!(st, StatusCode::FORBIDDEN, "{m}");
    }
}
