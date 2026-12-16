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
        &format!("/api/parties/{b}/notes"),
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
        &format!("/api/merges/{merge_id}/reversal"),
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
        &format!("/api/merges/{merge_id}/reversal"),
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
    let undo = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/merges/{id}/reversal"),
        None,
    )
    .await;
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
    let undo = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/merges/{id}/reversal"),
        None,
    )
    .await;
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
const PNG2: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0";

async fn photos(p: &str) -> Vec<String> {
    sql::query("select path from media where model_id = $1::uuid and collection = 'photo'")
        .bind(p)
        .scalar_all()
        .await
        .unwrap()
}

async fn total_photos(t: uuid::Uuid) -> (i64, i64) {
    tenancy::run(t, async || {
        let all: i64 = sql::query(
            "select count(*) from media where collection = 'photo' and model_type = 'party'",
        )
        .scalar_one()
        .await?;
        let tagged: i64 =
            sql::query("select count(*) from media where custom_properties ? 'merge_id'")
                .scalar_one()
                .await?;
        Ok::<_, laravel::Error>((all, tagged))
    })
    .await
    .unwrap()
}

async fn photos_of(t: uuid::Uuid, p: &str) -> Vec<String> {
    tenancy::run(t, async || Ok::<_, laravel::Error>(photos(p).await))
        .await
        .unwrap()
}

async fn add_photo(t: uuid::Uuid, p: &str) {
    let owner: uuid::Uuid = p.parse().unwrap();
    tenancy::run(t, async || {
        app::actions::media::add(
            app::actions::media::Collection::PartyPhoto,
            owner,
            "f.png",
            PNG,
            false,
            None,
        )
        .await
    })
    .await
    .unwrap();
}

async fn pair(ctx: &Ctx, c: &str, name: &str) -> (String, String) {
    let a = person(ctx, c, json!({"first_name": name, "last_name": "Neri"})).await;
    let b = person(
        ctx,
        c,
        json!({"first_name": name, "last_name": "Neri", "city": "Sona"}),
    )
    .await;
    (a, b)
}

async fn merge(ctx: &Ctx, c: &str, a: &str, b: &str) -> String {
    let m = call(
        ctx,
        c,
        "POST",
        "/api/persons/merge",
        Some(json!({"kept_id": a, "merged_id": b})),
    )
    .await;
    assert_eq!(m.status, StatusCode::OK, "{}", m.body);
    m.body["id"].as_str().unwrap().to_owned()
}

async fn undo(ctx: &Ctx, c: &str, id: &str) {
    let u = call(ctx, c, "POST", &format!("/api/merges/{id}/reversal"), None).await;
    assert_eq!(u.status, StatusCode::NO_CONTENT, "{}", u.body);
}

async fn login_a(ctx: &Ctx) -> String {
    login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap()
}

#[laravel::test]
async fn la_foto_nella_fusione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login_a(&ctx).await;
    let t = ctx.tenant(&ctx.a).await;
    // tenuta senza foto, unita con foto: ne prende una copia
    let (a, b) = pair(&ctx, &c, "Ada").await;
    add_photo(t, &b).await;
    let id = merge(&ctx, &c, &a, &b).await;
    let (pa, pb) = (photos_of(t, &a).await, photos_of(t, &b).await);
    assert_eq!((pa.len(), pb.len()), (1, 1));
    assert_ne!(pa[0], pb[0], "ognuna il suo file");
    undo(&ctx, &c, &id).await;
    assert!(photos_of(t, &a).await.is_empty(), "la copia non c'è più");
    assert_eq!(photos_of(t, &b).await, pb);
    assert!(
        !laravel::storage::exists(&pa[0]).await.unwrap(),
        "il file della copia è tolto"
    );
    assert!(
        laravel::storage::exists(&pb[0]).await.unwrap(),
        "quello dell'unita resta"
    );

    // con la foto già, non cambia niente
    let (x, y) = pair(&ctx, &c, "Eva").await;
    add_photo(t, &x).await;
    add_photo(t, &y).await;
    let (before, tagged0) = total_photos(t).await;
    let px = photos_of(t, &x).await;
    merge(&ctx, &c, &x, &y).await;
    assert_eq!(photos_of(t, &x).await, px);
    assert_eq!(
        total_photos(t).await,
        (before, tagged0),
        "nessuna copia, nessun merge_id"
    );
}

#[laravel::test]
async fn fusione_senza_foto_da_nessuna_parte(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login_a(&ctx).await;
    let t = ctx.tenant(&ctx.a).await;
    let (a, b) = pair(&ctx, &c, "Noa").await;
    let id = merge(&ctx, &c, &a, &b).await;
    undo(&ctx, &c, &id).await;
    assert_eq!(total_photos(t).await, (0, 0));
}

#[laravel::test]
async fn la_foto_sostituita_dopo_la_fusione_resta(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login_a(&ctx).await;
    let t = ctx.tenant(&ctx.a).await;
    let (a, b) = pair(&ctx, &c, "Ida").await;
    add_photo(t, &b).await;
    let pb = photos_of(t, &b).await;
    let id = merge(&ctx, &c, &a, &b).await;
    let (st, _, _) =
        crate::projects::image_call(&ctx, &c, "PUT", &format!("/api/persons/{a}/photo"), PNG2)
            .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    let new = photos_of(t, &a).await;
    undo(&ctx, &c, &id).await;
    assert_eq!(
        photos_of(t, &a).await,
        new,
        "la foto nuova dell'utente resta"
    );
    assert!(laravel::storage::exists(&new[0]).await.unwrap());
    assert_eq!(photos_of(t, &b).await, pb, "l'unita ha ancora la sua");
}

#[laravel::test]
async fn doppioni_senza_famiglie(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let casa = json!({"email": "casa.rossi@esempio.it", "phone": "+393331234567"});
    let with = |extra: Value| {
        let mut body = casa.clone();
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        body
    };
    // genitore e figlio con la stessa email e lo stesso telefono, senza legami registrati
    let papa = person(
        &ctx,
        &c,
        with(json!({"first_name": "Mario", "last_name": "Rossi"})),
    )
    .await;
    let figlio = person(
        &ctx,
        &c,
        with(json!({"first_name": "Luca", "last_name": "Rossi"})),
    )
    .await;
    // stesso nome scritto con nome e cognome invertiti e un accento
    let doppio = person(
        &ctx,
        &c,
        json!({"first_name": "Rossi", "last_name": "Màrio"}),
    )
    .await;
    // nome simile e stessa data di nascita
    let anna = person(
        &ctx,
        &c,
        json!({"first_name": "Anna Maria", "last_name": "Verdi", "birth_date": "1980-03-01"}),
    )
    .await;
    let anna2 = person(
        &ctx,
        &c,
        json!({"first_name": "Anna", "last_name": "Verdi", "birth_date": "1980-03-01"}),
    )
    .await;
    // nonna e nipote omonime, legate da una relazione
    let nonna = person(
        &ctx,
        &c,
        json!({"first_name": "Giulia", "last_name": "Neri"}),
    )
    .await;
    let nipote = person(
        &ctx,
        &c,
        json!({"first_name": "Giulia", "last_name": "Neri"}),
    )
    .await;
    let tipo = call(
        &ctx,
        &c,
        "POST",
        "/api/relation-types",
        Some(json!({"code": "nonna", "name": "Nonna", "target": "person", "active": true})),
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let rel = call(
        &ctx,
        &c,
        "POST",
        "/api/person-relations",
        Some(json!({"relation_type_id": tipo, "person_id": nonna, "related_person_id": nipote})),
    )
    .await;
    assert_eq!(rel.status, StatusCode::CREATED, "{}", rel.body);
    // omonimi legati da una tutela
    let mamma = person(
        &ctx,
        &c,
        json!({"first_name": "Sara", "last_name": "Galli"}),
    )
    .await;
    let bimba = person(
        &ctx,
        &c,
        json!({"first_name": "Sara", "last_name": "Galli"}),
    )
    .await;
    call(
        &ctx,
        &c,
        "POST",
        "/api/guardianships",
        Some(link(&mamma, &bimba)),
    )
    .await;

    // un altro ente con un omonimo
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let res = send(
        &ctx.app,
        "POST",
        &ctx.b,
        "/api/persons",
        Some(&bruno),
        Some(json!({"first_name": "Mario", "last_name": "Rossi"})),
    )
    .await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    let altro = res.body["id"].as_str().unwrap().to_owned();

    let dups = call(&ctx, &c, "GET", "/api/persons/duplicates", None).await;
    let pairs = dups.body.as_array().unwrap();
    let find = |x: &str, y: &str| {
        pairs.iter().find(|p| {
            let (pa, pb) = (
                p["a"]["id"].as_str().unwrap(),
                p["b"]["id"].as_str().unwrap(),
            );
            (pa == x && pb == y) || (pa == y && pb == x)
        })
    };
    assert!(
        find(&papa, &figlio).is_none(),
        "famiglia con email e telefono: {}",
        dups.body
    );
    assert_eq!(find(&papa, &doppio).unwrap()["reasons"], json!(["name"]));
    assert_eq!(
        find(&anna, &anna2).unwrap()["reasons"],
        json!(["name_birth"])
    );
    assert!(find(&nonna, &nipote).is_none(), "legate da una relazione");
    assert!(find(&mamma, &bimba).is_none(), "legate da una tutela");
    assert!(!dups.body.to_string().contains(&altro), "altro ente");
    let theirs = send(
        &ctx.app,
        "GET",
        &ctx.b,
        "/api/persons/duplicates",
        Some(&bruno),
        None,
    )
    .await;
    assert_eq!(theirs.body, json!([]), "nessun doppione dall'altro ente");

    let res = call(
        &ctx,
        &c,
        "POST",
        "/api/persons/not-duplicates",
        Some(json!({"person_id": anna2, "other_person_id": anna})),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let dups = call(&ctx, &c, "GET", "/api/persons/duplicates", None).await;
    assert!(
        !dups.body.to_string().contains(&anna2),
        "segnate come diverse"
    );
}
