//! Note e cronologia della persona, ricerca globale, cestino.

use crate::common::{Ctx, login, send, setup};
use app::models::Person;
use app::sql::{self, Fetch as _};
use app::tenancy;
use axum::http::StatusCode;
use laravel::db::{self, values};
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

/// Secondo operatore dell'ente A con un ruolo che vede e modifica le persone.
async fn second_operator(ctx: &Ctx, admin: &str) -> String {
    let person = call(
        ctx,
        admin,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Carla", "last_name": "Neri", "email": "carla@example.org"})),
    )
    .await;
    let person = person.body["id"].as_str().unwrap().to_owned();
    let account = call(
        ctx,
        admin,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": person})),
    )
    .await;
    let account = account.body["account_id"].as_str().unwrap().to_owned();
    let role = call(ctx, admin, "POST", "/api/roles",
        Some(json!({"key": "segreteria", "name": "Segreteria", "permissions": ["person.read", "person.write"]}))).await;
    call(
        ctx,
        admin,
        "POST",
        "/api/role-assignments",
        Some(json!({"account_id": account, "role_id": role.body["id"]})),
    )
    .await;
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    crate::common::activate(
        tenant,
        Uuid::parse_str(&account).unwrap(),
        "password-di-carla",
    )
    .await;
    login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
        .await
        .session_cookie
        .unwrap()
}

#[laravel::test]
async fn note_ricerca_e_cestino(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let carla = second_operator(&ctx, &admin).await;

    let giulia = call(
        &ctx,
        &admin,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Giulia", "last_name": "Fontanella", "phone": "333 444 5566"})),
    )
    .await;
    let giulia = giulia.body["id"].as_str().unwrap().to_owned();
    call(&ctx, &admin, "PUT", &format!("/api/persons/{giulia}"),
        Some(json!({"first_name": "Giulia", "last_name": "Fontanella", "phone": "333 444 5566", "city": "Sona"}))).await;

    let res = call(
        &ctx,
        &admin,
        "POST",
        &format!("/api/parties/{giulia}/notes"),
        Some(json!({"body": "Allergica alle arachidi", "visibility": "staff", "pinned": true})),
    )
    .await;
    assert_eq!(res.status, StatusCode::CREATED);
    let private = call(
        &ctx,
        &admin,
        "POST",
        &format!("/api/parties/{giulia}/notes"),
        Some(json!({"body": "Da richiamare per la quota", "visibility": "author"})),
    )
    .await;
    let private = private.body["id"].as_str().unwrap().to_owned();
    let empty = call(
        &ctx,
        &admin,
        "POST",
        &format!("/api/parties/{giulia}/notes"),
        Some(json!({"body": "  ", "visibility": "staff"})),
    )
    .await;
    assert_eq!(empty.body["error"]["code"], "note.empty");

    let mine = call(
        &ctx,
        &admin,
        "GET",
        &format!("/api/persons/{giulia}/timeline"),
        None,
    )
    .await;
    let items = mine.body.as_array().unwrap();
    assert_eq!(
        items[0]["body"], "Allergica alle arachidi",
        "la nota fissata sta in cima"
    );
    assert!(
        items
            .iter()
            .any(|i| i["body"] == "Da richiamare per la quota")
    );
    assert!(items.iter().any(
        |i| i["event_type"] == "person.updated" && i["author"] == "Admin ".to_owned() + &ctx.a
    ));

    let theirs = call(
        &ctx,
        &carla,
        "GET",
        &format!("/api/persons/{giulia}/timeline"),
        None,
    )
    .await;
    assert!(
        !theirs
            .body
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["body"] == "Da richiamare per la quota"),
        "una nota solo dell'autore non la vedono gli altri"
    );
    let res = call(
        &ctx,
        &carla,
        "DELETE",
        &format!("/api/notes/{private}"),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::NOT_FOUND, "né la possono togliere");

    // ricerca: errore di battitura nel cognome, telefono
    let found = call(
        &ctx,
        &admin,
        "GET",
        "/api/search?q=giulia%20fontanela",
        None,
    )
    .await;
    assert_eq!(
        found.body[0]["id"],
        giulia.as_str(),
        "{} {}",
        found.status,
        found.body
    );
    let found = call(&ctx, &admin, "GET", "/api/search?q=3334445", None).await;
    assert_eq!(
        found.body[0]["id"],
        giulia.as_str(),
        "{} {}",
        found.status,
        found.body
    );

    // cestino
    let res = call(
        &ctx,
        &admin,
        "DELETE",
        &format!("/api/persons/{giulia}"),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(
        call(&ctx, &admin, "GET", "/api/search?q=fontanella", None)
            .await
            .body
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let listed = call(&ctx, &admin, "GET", "/api/persons?q=fontanella", None).await;
    assert_eq!(listed.body["total"], 0);
    let trash = call(&ctx, &admin, "GET", "/api/trash", None).await;
    assert_eq!(trash.body[0]["id"], giulia.as_str());
    let res = call(
        &ctx,
        &carla,
        "POST",
        &format!("/api/persons/{giulia}/restoration"),
        None,
    )
    .await;
    assert_eq!(
        res.status,
        StatusCode::FORBIDDEN,
        "ripristinare richiede trash.restore"
    );
    let res = call(
        &ctx,
        &admin,
        "POST",
        &format!("/api/persons/{giulia}/restoration"),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let back = call(
        &ctx,
        &admin,
        "GET",
        &format!("/api/persons/{giulia}/timeline"),
        None,
    )
    .await;
    assert!(
        back.body
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["body"] == "Allergica alle arachidi"),
        "le note tornano con la persona"
    );

    // dopo i 30 giorni del cestino la scheda si anonimizza
    let res = call(
        &ctx,
        &admin,
        "DELETE",
        &format!("/api/persons/{giulia}"),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        Person::query()
            .filter(Person::id.eq(giulia.parse::<Uuid>().unwrap()))
            .update_values(values! { deleted_at: db::raw!("now() - interval '31 days'") })
            .await
    })
    .await
    .unwrap();
    app::actions::trash::purge().await.unwrap();
    let (first, notes): (String, i64) = tenancy::run(tenant, async || {
        sql::query(
            "select p.first_name, (select count(*) from person_note n where n.person_id = p.id)
             from person p where p.id = $1::uuid",
        )
        .bind(&giulia)
        .one()
        .await
    })
    .await
    .unwrap();
    assert_eq!((first.as_str(), notes), ("Persona", 0));

    // chi ha un account attivo non va nel cestino
    let me = call(&ctx, &admin, "GET", "/api/search?q=carla%20neri", None).await;
    let res = call(
        &ctx,
        &admin,
        "DELETE",
        &format!("/api/persons/{}", me.body[0]["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(res.body["error"]["code"], "person.has_account");
}

#[laravel::test]
async fn nota_visibile_a_un_ruolo(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let carla = second_operator(&ctx, &admin).await;
    let me = call(&ctx, &carla, "GET", "/api/me", None).await;
    let segreteria = me.body["roles"][0]["id"].as_str().unwrap().to_owned();
    assert_eq!(me.body["roles"][0]["name"], "Segreteria");
    let p = call(
        &ctx,
        &admin,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ivo", "last_name": "Pace"})),
    )
    .await;
    let p = p.body["id"].as_str().unwrap().to_owned();

    let res = call(&ctx, &carla, "POST", &format!("/api/parties/{p}/notes"),
        Some(json!({"body": "Quota pagata in contanti, ricevuta da fare", "visibility": "role", "role_id": segreteria}))).await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    let admin_role = call(&ctx, &admin, "GET", "/api/me", None).await.body["roles"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let res = call(
        &ctx,
        &carla,
        "POST",
        &format!("/api/parties/{p}/notes"),
        Some(json!({"body": "x", "visibility": "role", "role_id": admin_role})),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "note.role_not_held");

    let seen = call(
        &ctx,
        &carla,
        "GET",
        &format!("/api/persons/{p}/timeline"),
        None,
    )
    .await;
    assert!(
        seen.body
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["role_name"] == "Segreteria" && i["role_id"] == segreteria.as_str()),
        "il ruolo, per modificare la nota: {}",
        seen.body
    );
    let hidden = call(
        &ctx,
        &admin,
        "GET",
        &format!("/api/persons/{p}/timeline"),
        None,
    )
    .await;
    assert!(
        !hidden
            .body
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["body"].as_str().is_some_and(|b| b.contains("contanti"))),
        "chi non ha il ruolo non la vede, nemmeno l'amministratore"
    );
}

#[laravel::test]
async fn contatto_nella_cronologia(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let bea = call(
        &ctx,
        &admin,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Bea", "last_name": "Riva"})),
    )
    .await;
    let bea = bea.body["id"].as_str().unwrap().to_owned();
    let gino = call(
        &ctx,
        &admin,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Gino", "last_name": "Volontario"})),
    )
    .await;
    let gino = gino.body["id"].as_str().unwrap().to_owned();
    // l'amministratrice registra un contatto fatto da Gino
    let log = call(
        &ctx,
        &admin,
        "POST",
        "/api/contact-logs",
        Some(json!({"channel": "phone", "subject": "Patrocinio festa", "outcome": "Richiamare a gennaio",
                    "by_person_id": gino, "persons": [bea], "organizations": []})),
    )
    .await;
    assert_eq!(log.status, 201, "{}", log.body);
    let t = call(
        &ctx,
        &admin,
        "GET",
        &format!("/api/persons/{bea}/timeline"),
        None,
    )
    .await;
    let voce = t
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["event_type"] == "contact.logged")
        .unwrap_or_else(|| panic!("{}", t.body));
    assert_eq!(voce["contact"]["subject"], "Patrocinio festa");
    assert_eq!(voce["contact"]["channel_label"], "Telefono");
    assert_eq!(voce["contact"]["outcome"], "Richiamare a gennaio");
    assert_eq!(
        voce["author"], "Gino Volontario",
        "chi ha contattato, non chi ha scritto"
    );
}

/// Le note valgono anche per le organizzazioni. L'amministratore modifica e toglie le note degli
/// altri che vede, non quelle «solo l'autore»; un altro operatore solo le sue. Tutto finisce nel
/// registro delle modifiche, col testo delle note private nascosto a chi non le ha scritte.
#[laravel::test]
async fn note_delle_organizzazioni_e_amministratori(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let carla = second_operator(&ctx, &admin).await;
    let org = call(
        &ctx,
        &admin,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Pullman Lago Srl"})),
    )
    .await;
    let org = org.body["id"].as_str().unwrap().to_owned();
    let note = |who: &str, body: &str, visibility: &str| {
        let (who, path) = (who.to_owned(), format!("/api/parties/{org}/notes"));
        let body = json!({"body": body, "visibility": visibility});
        let ctx = &ctx;
        async move {
            let res = call(ctx, &who, "POST", &path, Some(body)).await;
            assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
            res.body["id"].as_str().unwrap().to_owned()
        }
    };
    let shared = note(&carla, "Preventivo chiesto a ottobre", "staff").await;
    let private = note(&carla, "Non sono puntuali", "author").await;
    let annas = note(&admin, "Referente: Marco", "staff").await;

    let list = call(
        &ctx,
        &admin,
        "GET",
        &format!("/api/parties/{org}/notes"),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    let items = list.body.as_array().unwrap();
    assert_eq!(
        items.len(),
        2,
        "la nota privata di Carla non si vede: {}",
        list.body
    );
    let carlas = items.iter().find(|i| i["id"] == shared.as_str()).unwrap();
    assert_eq!(
        (carlas["mine"].clone(), carlas["can_edit"].clone()),
        (json!(false), json!(true))
    );

    let edit = json!({"body": "Preventivo chiesto a ottobre, accettato", "visibility": "staff", "pinned": true});
    let res = call(
        &ctx,
        &admin,
        "PUT",
        &format!("/api/notes/{shared}"),
        Some(edit.clone()),
    )
    .await;
    assert_eq!(
        res.status,
        StatusCode::NO_CONTENT,
        "l'amministratore modifica la nota di un altro"
    );
    let res = call(
        &ctx,
        &admin,
        "DELETE",
        &format!("/api/notes/{private}"),
        None,
    )
    .await;
    assert_eq!(
        res.status,
        StatusCode::NOT_FOUND,
        "ma non quella che non vede"
    );
    let res = call(
        &ctx,
        &carla,
        "PUT",
        &format!("/api/notes/{annas}"),
        Some(edit),
    )
    .await;
    assert_eq!(
        res.status,
        StatusCode::NOT_FOUND,
        "chi non è amministratore cambia solo le sue"
    );
    let res = call(
        &ctx,
        &admin,
        "DELETE",
        &format!("/api/notes/{shared}"),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);

    let log = call(
        &ctx,
        &admin,
        "GET",
        &format!("/api/parties/{org}/activity"),
        None,
    )
    .await;
    let notes: Vec<&Value> = log.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["entity"] == "person_note")
        .collect();
    let actions: Vec<&str> = notes
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert!(
        actions.contains(&"update") && actions.contains(&"delete"),
        "{actions:?}"
    );
    let text = serde_json::to_string(&notes).unwrap();
    assert!(
        text.contains("accettato"),
        "le note per tutti si leggono nel registro"
    );
    assert!(!text.contains("Non sono puntuali"), "le private no: {text}");
}
