//! Console: permessi delle nuove rotte, creazione di un ente col primo amministratore invitato,
//! archiviazione, ripristino, esportazione ed eliminazione definitiva, e il registro delle azioni.

use crate::common::{Ctx, send, setup};
use crate::console::{console_call, new_operator, operator_session};
use serde_json::{Value, json};
use uuid::Uuid;

pub(crate) const PASSWORD: &str = "password-dell-operatore";

/// Un operatore con la sessione completa: email, cookie `psid` e segreto della verifica.
pub(crate) async fn operator(ctx: &Ctx) -> (String, String, String) {
    let email = new_operator(ctx, PASSWORD).await;
    let (psid, secret) = operator_session(ctx, &email, PASSWORD).await;
    (email, psid, secret)
}

/// Le azioni registrate dall'operatore, in ordine.
pub(crate) async fn actions(ctx: &Ctx, email: &str) -> Vec<String> {
    sqlx::query_scalar(
        "select a.action from platform.operator_action a join platform.operator o on o.id = a.operator_id
         where o.email = $1 order by a.at, a.id",
    )
    .bind(email)
    .fetch_all(&ctx.owner)
    .await
    .unwrap()
}

fn new_tenant(slug: &str) -> Value {
    json!({"name": "Polisportiva Nuova", "slug": slug, "legal_form": "asd", "tax_code": "01234567890",
           "first_name": "Ada", "last_name": "Prima", "email": format!("ada@{slug}.example")})
}

/// Crea un ente dalla console; restituisce l'id.
async fn create(ctx: &Ctx, psid: &str, slug: &str) -> Uuid {
    let (status, body, _) = console_call(
        ctx,
        "POST",
        "/api/platform/tenants",
        Some(psid),
        Some(new_tenant(slug)),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    body["id"].as_str().unwrap().parse().unwrap()
}

fn slug() -> String {
    format!("test-n-{:08x}", rand::random::<u32>())
}

/// Lo stato di un accesso sbagliato sull'ente: 401 se l'ente si apre, 404 se no.
async fn reachable(ctx: &Ctx, slug: &str) -> u16 {
    send(
        &ctx.app,
        "POST",
        slug,
        "/api/auth/login",
        None,
        Some(json!({"email": "nessuno@example.org", "password": "sbagliata-di-sicuro"})),
    )
    .await
    .status
    .as_u16()
}

#[laravel::test]
async fn rotte_nuove_solo_con_la_sessione_completa(app: laravel::Application) {
    let ctx = setup(&app).await;
    let email = new_operator(&ctx, PASSWORD).await;
    let (_, _, setup) = console_call(
        &ctx,
        "POST",
        "/api/platform/login",
        None,
        Some(json!({"email": email, "password": PASSWORD})),
    )
    .await;
    let setup = setup.unwrap();
    let id = Uuid::new_v4();
    let calls: [(&str, String); 7] = [
        ("GET", "/api/platform/operators".into()),
        ("GET", "/api/platform/profile".into()),
        ("GET", "/api/platform/operator-actions".into()),
        ("GET", format!("/api/platform/tenants/{id}")),
        ("POST", format!("/api/platform/tenants/{id}/archive")),
        ("POST", format!("/api/platform/operators/{id}/2fa-reset")),
        ("DELETE", "/api/platform/profile/sessions".into()),
    ];
    for (method, path) in &calls {
        let (status, _, _) = console_call(&ctx, method, path, None, None).await;
        assert_eq!(status, 401, "{method} {path} senza sessione");
        let (status, body, _) = console_call(&ctx, method, path, Some(&setup), None).await;
        assert_eq!(status, 403, "{method} {path} con la sessione ristretta");
        assert_eq!(body["error"]["code"], "platform.two_factor_required");
    }
    // il corpo solo JSON anche nella console
    let (_, psid, _) = operator(&ctx).await;
    let res = {
        use axum::body::Body;
        use axum::http::{Request, header};
        use tower::ServiceExt;
        let req = Request::post("/api/platform/operators")
            .header(header::HOST, format!("{}.localhost:5173", ctx.a))
            .header(header::COOKIE, &psid)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("name=x&email=x%40example.org"))
            .unwrap();
        ctx.app.clone().oneshot(req).await.unwrap()
    };
    assert_eq!(res.status(), 415);
}

#[laravel::test]
async fn crea_ente_col_primo_amministratore_invitato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (email, psid, _) = operator(&ctx).await;
    let slug = slug();
    let id = create(&ctx, &psid, &slug).await;

    // indirizzo già preso, non valido o riservato; dati mancanti
    let (status, body, _) = console_call(
        &ctx,
        "POST",
        "/api/platform/tenants",
        Some(&psid),
        Some(new_tenant(&slug)),
    )
    .await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (409, &json!("signup.slug_taken"))
    );
    assert_eq!(body["error"]["fields"]["slug"], "signup.slug_taken");
    for bad in ["Ab", "console", "-trattino", &ctx.a] {
        let (status, _, _) = console_call(
            &ctx,
            "POST",
            "/api/platform/tenants",
            Some(&psid),
            Some(new_tenant(bad)),
        )
        .await;
        assert!(matches!(status, 400 | 409), "{bad}: {status}");
    }

    // l'amministratore ha l'invito dell'ente, valido per scegliere la password
    let admin = format!("ada@{slug}.example");
    let (template, payload) = crate::accesso::last_message(&ctx, &slug, &admin)
        .await
        .expect("invito accodato");
    assert_eq!(template, "auth-invite");
    let link = payload["secret_link"].as_str().unwrap();
    assert!(
        link.contains(&format!("{slug}.")) && link.contains("/invito?token="),
        "{link}"
    );

    let (status, detail, _) = console_call(
        &ctx,
        "GET",
        &format!("/api/platform/tenants/{id}"),
        Some(&psid),
        None,
    )
    .await;
    assert_eq!(status, 200, "{detail}");
    assert_eq!(detail["slug"], slug.as_str());
    assert_eq!(detail["status"], "active");
    assert_eq!(detail["tax_code"], "01234567890");
    assert_eq!(detail["persons"], 1);
    assert_eq!(detail["admins"][0]["email"], admin.as_str());
    assert_eq!(detail["admins"][0]["status"], "invited");
    assert_eq!(detail["actions"][0]["action"], "tenant.create");

    // l'elenco cerca, filtra e ordina
    let (status, list, _) = console_call(
        &ctx,
        "GET",
        &format!("/api/platform/tenants?q={slug}&status=active&sort=name"),
        Some(&psid),
        None,
    )
    .await;
    assert_eq!(status, 200, "{list}");
    assert_eq!(list["total"], 1);
    assert_eq!(list["items"][0]["id"], id.to_string());
    for bad in ["status=sospeso", "sort=slug"] {
        let (status, _, _) = console_call(
            &ctx,
            "GET",
            &format!("/api/platform/tenants?{bad}"),
            Some(&psid),
            None,
        )
        .await;
        assert_eq!(status, 400, "{bad}");
    }

    // il nome cambia, l'indirizzo no
    let (status, _, _) = console_call(
        &ctx,
        "PUT",
        &format!("/api/platform/tenants/{id}"),
        Some(&psid),
        Some(json!({"name": "Polisportiva Rinominata"})),
    )
    .await;
    assert_eq!(status, 204);
    assert_eq!(
        actions(&ctx, &email).await,
        ["tenant.create", "tenant.update"]
    );
}

#[laravel::test]
async fn archivia_ripristina_esporta_ed_elimina(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (email, psid, _) = operator(&ctx).await;
    let slug = slug();
    let id = create(&ctx, &psid, &slug).await;
    let path = |p: &str| format!("/api/platform/tenants/{id}{p}");
    let call = |method: &'static str, p: &'static str, body: Option<Value>| {
        let (ctx, psid, url) = (&ctx, psid.clone(), path(p));
        async move { console_call(ctx, method, &url, Some(&psid), body).await }
    };
    let code = |r: &(u16, Value, Option<String>)| (r.0, r.1["error"]["code"].clone());

    // da attivo non si elimina né si esporta
    let confirm = || Some(json!({ "slug": slug }));
    assert_eq!(
        code(&call("DELETE", "", confirm()).await),
        (409, json!("console.not_archived"))
    );
    assert_eq!(
        code(&call("POST", "/export", None).await),
        (409, json!("console.not_archived"))
    );
    assert_eq!(reachable(&ctx, &slug).await, 401);

    // archiviato non si apre, non cambia stato; si ripristina
    assert_eq!(call("POST", "/archive", None).await.0, 204);
    assert_eq!(
        code(&call("POST", "/archive", None).await),
        (409, json!("console.archived"))
    );
    assert_eq!(reachable(&ctx, &slug).await, 404);
    assert_eq!(
        code(&call("POST", "/status", Some(json!({"status": "active"}))).await),
        (409, json!("console.archived"))
    );
    assert_eq!(call("POST", "/restoration", None).await.0, 204);
    assert_eq!(reachable(&ctx, &slug).await, 401);
    assert_eq!(
        code(&call("POST", "/restoration", None).await),
        (409, json!("console.not_archived"))
    );

    // oltre i 30 giorni non si ripristina più
    assert_eq!(call("POST", "/archive", None).await.0, 204);
    sqlx::query(
        "update platform.tenant set archived_at = archived_at - interval '31 days' where id = $1",
    )
    .bind(id)
    .execute(&ctx.owner)
    .await
    .unwrap();
    assert_eq!(
        code(&call("POST", "/restoration", None).await),
        (409, json!("console.archive_expired"))
    );

    // l'eliminazione vuole l'indirizzo giusto e l'esportazione scaricata
    assert_eq!(
        code(&call("DELETE", "", Some(json!({"slug": "altro"}))).await),
        (400, json!("console.slug_mismatch"))
    );
    assert_eq!(
        code(&call("DELETE", "", confirm()).await),
        (409, json!("console.export_required"))
    );
    assert_eq!(
        call("GET", "/export", None).await.0,
        404,
        "niente da scaricare"
    );
    assert_eq!(call("POST", "/export", None).await.0, 204);
    assert_eq!(
        code(&call("DELETE", "", confirm()).await),
        (409, json!("console.export_required")),
        "fatta ma non scaricata"
    );
    let downloaded = {
        use axum::body::Body;
        use axum::http::{Request, header};
        use http_body_util::BodyExt;
        use tower::ServiceExt;
        let req = Request::get(path("/export"))
            .header(header::HOST, format!("{}.localhost:5173", ctx.a))
            .header(header::COOKIE, &psid)
            .body(Body::empty())
            .unwrap();
        let res = ctx.app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), 200);
        assert_eq!(res.headers()[header::CONTENT_TYPE], "application/zip");
        res.into_body().collect().await.unwrap().to_bytes()
    };
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(downloaded.to_vec())).unwrap();
    assert!(zip.by_name("manifest.json").is_ok());
    assert!(zip.by_name("public.person.jsonl").is_ok());

    assert_eq!(call("DELETE", "", confirm()).await.0, 204);
    let left: i64 = sqlx::query_scalar("select count(*) from platform.tenant where id = $1")
        .bind(id)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    assert_eq!(left, 0);
    let mut tx = ctx.owner.begin().await.unwrap();
    sqlx::query("select set_config('app.tenant_id', $1, true)")
        .bind(id.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let persons: i64 = sqlx::query_scalar("select count(*) from person")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(persons, 0, "via anche le righe dell'ente");
    assert_eq!(call("GET", "", None).await.0, 404);

    assert_eq!(
        actions(&ctx, &email).await,
        [
            "tenant.create",
            "tenant.archive",
            "tenant.restore",
            "tenant.archive",
            "tenant.export",
            "tenant.export_download",
            "tenant.delete"
        ]
    );
    let (status, log, _) = console_call(
        &ctx,
        "GET",
        &format!("/api/platform/operator-actions?target_type=tenant&target_id={id}&action=tenant"),
        Some(&psid),
        None,
    )
    .await;
    assert_eq!(status, 200, "{log}");
    assert_eq!(log["total"], 7);
    assert_eq!(log["items"][0]["action"], "tenant.delete");
    assert_eq!(log["items"][0]["details"]["slug"], slug.as_str());
}
