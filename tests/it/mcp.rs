//! Server MCP con OAuth 2.1: registrazione del client, codice con PKCE, token, tool. Lo scope
//! `read` non scrive, il token non dà permessi che l'account non ha e vale solo su `/api/mcp`.

use crate::common::{Ctx, login, send, setup};
use app::sql::{self, Fetch as _};
use app::tenancy;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tower::ServiceExt;
use uuid::Uuid;

const REDIRECT: &str = "http://localhost:33418/callback";

/// Richiesta con un corpo già pronto e intestazioni a scelta; restituisce stato, intestazioni e JSON.
async fn raw(
    ctx: &Ctx,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: String,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, format!("{}.localhost:5173", ctx.a));
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let res = ctx
        .app
        .clone()
        .oneshot(req.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    let (status, headers) = (res.status(), res.headers().clone());
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        headers,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn form(ctx: &Ctx, path: &str, fields: &[(&str, &str)]) -> (StatusCode, Value) {
    let body = fields
        .iter()
        .map(|(k, v)| format!("{k}={}", v.replace(':', "%3A").replace('/', "%2F")))
        .collect::<Vec<_>>()
        .join("&");
    let (status, _, value) = raw(
        ctx,
        "POST",
        path,
        &[("content-type", "application/x-www-form-urlencoded")],
        body,
    )
    .await;
    (status, value)
}

async fn rpc(
    ctx: &Ctx,
    token: &str,
    method: &str,
    params: Value,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let auth = format!("Bearer {token}");
    raw(
        ctx,
        "POST",
        "/api/mcp",
        &[
            ("authorization", &auth),
            ("content-type", "application/json"),
        ],
        json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string(),
    )
    .await
}

async fn tool(ctx: &Ctx, token: &str, name: &str, arguments: Value) -> Value {
    let (status, _, body) = rpc(
        ctx,
        token,
        "tools/call",
        json!({ "name": name, "arguments": arguments }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["result"].clone()
}

/// Consenso dalla pagina di autorizzazione: restituisce il codice e il verificatore PKCE.
async fn authorize(ctx: &Ctx, cookie: &str, client: &str, scope: &str) -> (String, String) {
    let verifier = format!("{:064x}", rand::random::<u128>());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let res = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/oauth/authorize",
        Some(cookie),
        Some(json!({
            "response_type": "code", "client_id": client, "redirect_uri": REDIRECT,
            "code_challenge": challenge, "code_challenge_method": "S256", "scope": scope,
            "state": "xyz", "approve": true,
        })),
    )
    .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    let to = res.body["redirect_to"].as_str().unwrap();
    assert!(to.starts_with(&format!("{REDIRECT}?code=")), "{to}");
    assert!(to.contains("&state=xyz&iss="), "{to}");
    let code = to
        .split("code=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_owned();
    (code, verifier)
}

async fn exchange(ctx: &Ctx, client: &str, code: &str, verifier: &str) -> (StatusCode, Value) {
    form(
        ctx,
        "/api/oauth/token",
        &[
            ("grant_type", "authorization_code"),
            ("client_id", client),
            ("code", code),
            ("redirect_uri", REDIRECT),
            ("code_verifier", verifier),
        ],
    )
    .await
}

async fn tokens(ctx: &Ctx, cookie: &str, client: &str, scope: &str) -> (String, String) {
    let (code, verifier) = authorize(ctx, cookie, client, scope).await;
    let (status, body) = exchange(ctx, client, &code, &verifier).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    (
        body["access_token"].as_str().unwrap().to_owned(),
        body["refresh_token"].as_str().unwrap().to_owned(),
    )
}

#[laravel::test]
async fn mcp_con_oauth(app: laravel::Application) {
    let ctx = setup(&app).await;
    // il router per le chiamate interne, come in `main` (l'applicazione del test resta viva)
    app.swap(app::routes::InProcess(app.clone().into_router()));
    let anna = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();

    // metadati e 401 che li indica
    let (_, _, meta) = raw(
        &ctx,
        "GET",
        "/api/.well-known/oauth-protected-resource",
        &[],
        String::new(),
    )
    .await;
    let issuer = format!("http://{}.localhost:5173", ctx.a);
    assert_eq!(meta["resource"], format!("{issuer}/api/mcp"));
    let (_, _, server) = raw(
        &ctx,
        "GET",
        "/api/.well-known/oauth-authorization-server",
        &[],
        String::new(),
    )
    .await;
    assert_eq!(server["issuer"], issuer);
    assert_eq!(server["code_challenge_methods_supported"], json!(["S256"]));
    let (status, headers, _) = raw(&ctx, "POST", "/api/mcp", &[], "{}".into()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let challenge = headers[header::WWW_AUTHENTICATE].to_str().unwrap();
    assert!(
        challenge.contains(&format!("{issuer}/.well-known/oauth-protected-resource")),
        "{challenge}"
    );

    // registrazione: solo indirizzi di ritorno sicuri
    let (status, _, _) = raw(
        &ctx,
        "POST",
        "/api/oauth/register",
        &[("content-type", "application/json")],
        json!({ "client_name": "X", "redirect_uris": ["http://esempio.it/cb"] }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, client) = raw(
        &ctx,
        "POST",
        "/api/oauth/register",
        &[("content-type", "application/json")],
        json!({ "client_name": "Claude", "redirect_uris": [REDIRECT] }).to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{client}");
    let client = client["client_id"].as_str().unwrap().to_owned();

    // la pagina di consenso vede chi chiede e che cosa; un ritorno diverso è rifiutato
    let q = format!(
        "/api/oauth/authorize?response_type=code&client_id={client}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&scope=read%20write",
        "http%3A%2F%2Flocalhost%3A33418%2Fcallback", "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    let preview = send(&ctx.app, "GET", &ctx.a, &q, Some(&anna), None).await;
    assert_eq!(preview.status, StatusCode::OK, "{}", preview.body);
    assert_eq!(preview.body["client_name"], "Claude");
    assert_eq!(preview.body["scope"], "write");
    let other = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &q.replace("33418", "9999"),
        Some(&anna),
        None,
    )
    .await;
    assert_eq!(other.status, StatusCode::BAD_REQUEST);
    let denied = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/oauth/authorize",
        Some(&anna),
        Some(json!({
            "response_type": "code", "client_id": client, "redirect_uri": REDIRECT,
            "code_challenge": "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM",
            "code_challenge_method": "S256", "approve": false,
        })),
    )
    .await;
    assert!(
        denied.body["redirect_to"]
            .as_str()
            .unwrap()
            .contains("error=access_denied")
    );

    // PKCE obbligatorio; un codice riusato revoca l'autorizzazione
    let (code, verifier) = authorize(&ctx, &anna, &client, "write").await;
    let (status, _) = exchange(&ctx, &client, &code, &format!("{verifier}0")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, first) = exchange(&ctx, &client, &code, &verifier).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["scope"], "read write");
    let stolen = first["access_token"].as_str().unwrap();
    let (status, body) = exchange(&ctx, &client, &code, &verifier).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("invalid_grant"))
    );
    let (status, _, _) = rpc(&ctx, stolen, "tools/list", json!({})).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "codice riusato: autorizzazione revocata"
    );

    // scrittura: elenco dei tool, scorciatoie e operazioni generiche
    let (write, refresh) = tokens(&ctx, &anna, &client, "write").await;
    let (_, _, init) = rpc(
        &ctx,
        &write,
        "initialize",
        json!({ "protocolVersion": "2025-06-18" }),
    )
    .await;
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    let (_, _, list) = rpc(&ctx, &write, "tools/list", json!({})).await;
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"read_operation")
            && names.contains(&"write_operation")
            && !names.contains(&"call_operation")
            && names.contains(&"search_persons"),
        "{names:?}"
    );
    let created = tool(
        &ctx,
        &write,
        "call_operation",
        json!({ "method": "POST", "path": "/persons", "body": { "first_name": "Mario", "last_name": "Rossi" } }),
    )
    .await;
    assert_eq!(created["isError"], false, "{created}");
    let found = tool(&ctx, &write, "search_persons", json!({ "q": "rossi" })).await;
    assert!(
        found["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Mario"),
        "{found}"
    );
    // l'interrogazione OData, con lo stesso catalogo della pagina
    let data = tool(
        &ctx,
        &write,
        "query_data",
        json!({ "q": "persons?$select=lastName,firstName&$filter=contains(lastName,'Rossi')" }),
    )
    .await;
    let text = data["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("Mario") && text.contains("Cognome"), "{data}");
    let bad = tool(
        &ctx,
        &write,
        "query_data",
        json!({ "q": "persons?$filter=age lt 'x'" }),
    )
    .await;
    assert_eq!(bad["isError"], true, "{bad}");
    // un CSV com'è, col tool e con call_operation: righe e colonne, accenti e virgole compresi
    let csv = "Cognome;Nome;Indirizzo\nRossì;Lucia;Via Roma 1, Verona\nBianchi;Ugo;Via Po 2, Sona\nVerdi;Ada;Piazza Erbe, Verona\n";
    let upload = |r: Value| -> Value {
        assert_eq!(r["isError"], false, "{r}");
        serde_json::from_str(r["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    for r in [
        tool(
            &ctx,
            &write,
            "import_file",
            json!({ "kind": "members", "file_name": "soci.csv", "content": csv }),
        )
        .await,
        tool(
            &ctx,
            &write,
            "call_operation",
            json!({ "method": "POST", "path": "/imports",
            "query": { "kind": "members", "file_name": "soci.csv" }, "body": csv }),
        )
        .await,
    ] {
        let u = upload(r);
        assert_eq!(u["headers"], json!(["Cognome", "Nome", "Indirizzo"]), "{u}");
        assert_eq!(u["rows"], 3, "{u}");
        assert_eq!(u["sample"][0][0], "Rossì", "{u}");
        assert_eq!(u["sample"][2][2], "Piazza Erbe, Verona", "{u}");
        // il file mai importato si vede fra gli import e si elimina
        let path = format!("/imports/{}", u["id"].as_str().unwrap());
        let listed = tool(
            &ctx,
            &write,
            "read_operation",
            json!({ "path": "/imports" }),
        )
        .await;
        assert!(
            listed["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains(u["id"].as_str().unwrap()),
            "{listed}"
        );
        let gone = tool(
            &ctx,
            &write,
            "write_operation",
            json!({ "method": "DELETE", "path": path }),
        )
        .await;
        assert_eq!(gone["isError"], false, "{gone}");
    }
    // le letture da read_operation, le scritture da write_operation
    let read_op = tool(
        &ctx,
        &write,
        "read_operation",
        json!({ "path": "/persons", "query": { "q": "rossi" } }),
    )
    .await;
    assert_eq!(read_op["isError"], false, "{read_op}");
    let (_, _, get_write) = rpc(
        &ctx,
        &write,
        "tools/call",
        json!({ "name": "write_operation", "arguments": { "method": "GET", "path": "/persons" } }),
    )
    .await;
    assert!(
        get_write["error"]["message"]
            .as_str()
            .unwrap()
            .contains("read_operation"),
        "{get_write}"
    );
    // più scritture insieme: una fallisce e le altre vanno; con la chiave una riuscita non si ripete
    let batch = json!({ "calls": [
        { "method": "POST", "path": "/persons", "key": "p-lotto",
          "body": { "first_name": "Lotto", "last_name": "Uno" } },
        { "method": "POST", "path": "/persons", "body": { "last_name": "" } },
    ] });
    let first = tool(&ctx, &write, "write_operations", batch.clone()).await;
    let first: Value = serde_json::from_str(first["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        (first["ok"].as_i64(), first["failed"].as_i64()),
        (Some(1), Some(1)),
        "{first}"
    );
    assert_eq!(first["results"][1]["status"], 400, "{first}");
    let again = tool(&ctx, &write, "write_operations", batch).await;
    let again: Value = serde_json::from_str(again["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(again["results"][0]["replayed"], true, "{again}");
    assert_eq!(
        again["results"][0]["result"]["id"], first["results"][0]["result"]["id"],
        "la stessa risposta, nessuna seconda persona"
    );
    assert!(
        again["results"][1].get("replayed").is_none(),
        "senza chiave si riprova"
    );

    // metodo e parametri che il contratto non prevede si dicono, non si ignorano
    let wrong = tool(
        &ctx,
        &write,
        "call_operation",
        json!({ "method": "GET", "path": format!("/memberships/{}/periods", Uuid::nil()) }),
    )
    .await;
    assert!(
        wrong["content"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("HTTP 405"),
        "{wrong}"
    );
    let unknown = tool(
        &ctx,
        &write,
        "call_operation",
        json!({ "method": "GET", "path": "/memberships", "query": { "per_page": 100 } }),
    )
    .await;
    assert_eq!(unknown["isError"], true);
    assert!(
        unknown["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("per_page"),
        "{unknown}"
    );
    // la descrizione dà i codici d'errore, non lo schema ripetuto
    let fees = tool(
        &ctx,
        &write,
        "describe_operation",
        json!({ "method": "POST", "path": "/memberships/{membership}/fees" }),
    )
    .await;
    let fees: Value = serde_json::from_str(fees["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(
        fees["responses"]["409"], "`membership.period_charged`",
        "{fees}"
    );
    let catalog = tool(&ctx, &write, "query_catalog", json!({})).await;
    assert!(
        catalog["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("enrollments"),
        "{catalog}"
    );
    let members = tool(
        &ctx,
        &write,
        "query_catalog",
        json!({ "entity": "memberships" }),
    )
    .await;
    let members: Value =
        serde_json::from_str(members["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(members[0]["fields"][0]["name"], "id", "{members}");
    let ops = tool(
        &ctx,
        &write,
        "list_operations",
        json!({ "query": "movements" }),
    )
    .await;
    assert!(
        ops["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("/movements")
    );
    let blocked = tool(
        &ctx,
        &write,
        "call_operation",
        json!({ "method": "GET", "path": "/oauth/grants" }),
    )
    .await;
    assert!(
        blocked.is_null(),
        "i percorsi dell'accesso non si raggiungono"
    );

    // il token non vale fuori da /api/mcp
    let (status, _, _) = raw(
        &ctx,
        "GET",
        "/api/persons",
        &[("authorization", &format!("Bearer {write}"))],
        String::new(),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // sola lettura: le GET sì, le scritture no
    let (read, _) = tokens(&ctx, &anna, &client, "read").await;
    let listed = tool(
        &ctx,
        &read,
        "call_operation",
        json!({ "method": "GET", "path": "/persons", "query": { "q": "rossi" } }),
    )
    .await;
    assert_eq!(listed["isError"], false, "{listed}");
    let (status, headers, body) = rpc(
        &ctx,
        &read,
        "tools/call",
        json!({ "name": "call_operation", "arguments": { "method": "POST", "path": "/persons", "body": { "first_name": "A", "last_name": "B" } } }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(
        headers[header::WWW_AUTHENTICATE]
            .to_str()
            .unwrap()
            .contains("insufficient_scope")
    );
    // il client chiede tutto, chi accede concede solo la lettura
    let verifier = format!("{:064x}", rand::random::<u128>());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let res = send(&ctx.app, "POST", &ctx.a, "/api/oauth/authorize", Some(&anna), Some(json!({
        "response_type": "code", "client_id": client, "redirect_uri": REDIRECT, "code_challenge": challenge,
        "code_challenge_method": "S256", "scope": "read write", "approve": true,
        "levels": { "registry": "read", "membership": "read", "activities": "read", "bookings": "read",
                    "accounting": "read", "documents": "read", "exports": "read", "settings": "read" },
    }))).await;
    let to = res.body["redirect_to"].as_str().unwrap();
    let code = to.split("code=").nth(1).unwrap().split('&').next().unwrap();
    let (status, granted) = exchange(&ctx, &client, code, &verifier).await;
    assert_eq!(
        (status, granted["scope"].as_str()),
        (StatusCode::OK, Some("read")),
        "{granted}"
    );
    let ops = tool(
        &ctx,
        &read,
        "list_operations",
        json!({ "query": "/persons" }),
    )
    .await;
    assert!(
        !ops["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("\"POST\"")
    );

    // un account senza ledger.manage non legge la prima nota nemmeno via MCP
    let carla = carla(&ctx, &anna).await;
    let (carla_token, _) = tokens(&ctx, &carla, &client, "write").await;
    let persons = tool(
        &ctx,
        &carla_token,
        "call_operation",
        json!({ "method": "GET", "path": "/persons" }),
    )
    .await;
    assert_eq!(persons["isError"], false, "{persons}");
    let ledger = tool(
        &ctx,
        &carla_token,
        "call_operation",
        json!({ "method": "GET", "path": "/movements" }),
    )
    .await;
    assert_eq!(ledger["isError"], true, "{ledger}");
    assert!(
        ledger["content"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("HTTP 403")
    );

    // refresh a rotazione: il vecchio riusato revoca tutto
    let refreshed = form(
        &ctx,
        "/api/oauth/token",
        &[
            ("grant_type", "refresh_token"),
            ("client_id", &client),
            ("refresh_token", &refresh),
        ],
    )
    .await;
    assert_eq!(refreshed.0, StatusCode::OK, "{}", refreshed.1);
    let renewed = refreshed.1["access_token"].as_str().unwrap().to_owned();
    let (status, _, _) = rpc(&ctx, &renewed, "ping", json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let again = form(
        &ctx,
        "/api/oauth/token",
        &[
            ("grant_type", "refresh_token"),
            ("client_id", &client),
            ("refresh_token", &refresh),
        ],
    )
    .await;
    assert_eq!(again.0, StatusCode::BAD_REQUEST);
    let (status, _, _) = rpc(&ctx, &renewed, "ping", json!({})).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // app collegate: si vedono e si revocano
    let apps = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/oauth/grants",
        Some(&anna),
        None,
    )
    .await;
    // le app in sola lettura (anche quella ridotta dal consenso) si revocano tutte
    for g in apps
        .body
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["scope"] == "read")
    {
        let path = format!("/api/oauth/grants/{}", g["id"].as_str().unwrap());
        let gone = send(&ctx.app, "DELETE", &ctx.a, &path, Some(&anna), None).await;
        assert_eq!(gone.status, StatusCode::NO_CONTENT);
    }
    let (status, _, _) = rpc(&ctx, &read, "ping", json!({})).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // ogni chiamata a un tool è nel registro; la persona creata ha Anna come autrice
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        let calls: i64 = sql::query("select count(*) from audit_log where action = 'mcp'")
            .scalar_one()
            .await?;
        assert!(calls >= 8, "{calls}");
        let author: Option<Uuid> = sql::query(
            "select account_id from audit_log where action = 'create' and entity = 'person'
               and after ->> 'last_name' = 'Rossi'",
        )
        .scalar_one()
        .await?;
        assert!(author.is_some());
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

/// Token con i livelli per area scelti nel consenso.
async fn token_with(ctx: &Ctx, cookie: &str, client: &str, levels: Value) -> String {
    let verifier = format!("{:064x}", rand::random::<u128>());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let res = send(&ctx.app, "POST", &ctx.a, "/api/oauth/authorize", Some(cookie), Some(json!({
        "response_type": "code", "client_id": client, "redirect_uri": REDIRECT, "code_challenge": challenge,
        "code_challenge_method": "S256", "scope": "read write", "approve": true, "levels": levels,
    }))).await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    let to = res.body["redirect_to"].as_str().unwrap();
    let code = to.split("code=").nth(1).unwrap().split('&').next().unwrap();
    let (status, body) = exchange(ctx, client, code, &verifier).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["access_token"].as_str().unwrap().to_owned()
}

/// Stato HTTP della risposta MCP a `call_operation`: 403 se il consenso non copre l'area.
async fn operation(ctx: &Ctx, token: &str, method: &str, path: &str) -> StatusCode {
    let body = (method != "GET").then(|| json!({}));
    rpc(
        ctx,
        token,
        "tools/call",
        json!({ "name": "call_operation",
        "arguments": { "method": method, "path": path, "body": body } }),
    )
    .await
    .0
}

#[laravel::test]
async fn livelli_per_area_del_consenso(app: laravel::Application) {
    let ctx = setup(&app).await;
    app.swap(app::routes::InProcess(app.clone().into_router()));
    let anna = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (_, _, client) = raw(
        &ctx,
        "POST",
        "/api/oauth/register",
        &[("content-type", "application/json")],
        json!({ "client_name": "Claude", "redirect_uris": [REDIRECT] }).to_string(),
    )
    .await;
    let client = client["client_id"].as_str().unwrap().to_owned();
    let q = format!(
        "/api/oauth/authorize?response_type=code&client_id={client}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&scope=write",
        "http%3A%2F%2Flocalhost%3A33418%2Fcallback", "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    let preview = send(&ctx.app, "GET", &ctx.a, &q, Some(&anna), None).await;
    let areas: Vec<String> = serde_json::from_value(preview.body["areas"].clone()).unwrap();
    assert_eq!(areas.len(), 8, "{}", preview.body);

    // per ogni area: in lettura la GET passa e la scrittura no, le altre aree (nessuno) nemmeno in GET
    let paths = [
        ("registry", "/persons"),
        ("membership", "/memberships"),
        ("activities", "/offers"),
        ("bookings", "/bookings"),
        ("accounting", "/movements"),
        ("documents", "/document-types"),
        ("exports", "/export-templates"),
        ("settings", "/roles"),
    ];
    for (area, path) in paths {
        let token = token_with(&ctx, &anna, &client, json!({ area: "read" })).await;
        assert_eq!(
            operation(&ctx, &token, "GET", path).await,
            StatusCode::OK,
            "{area}"
        );
        assert_eq!(
            operation(&ctx, &token, "POST", path).await,
            StatusCode::FORBIDDEN,
            "{area}"
        );
        for (other, other_path) in paths.iter().filter(|(a, _)| *a != area) {
            assert_eq!(
                operation(&ctx, &token, "GET", other_path).await,
                StatusCode::FORBIDDEN,
                "{area} non apre {other}"
            );
        }
    }

    // gli elenchi pronti seguono le esportazioni: si leggono e si eseguono con quella sola area, e
    // l'anagrafica non apre quelli della contabilità
    let exports = token_with(&ctx, &anna, &client, json!({ "exports": "read" })).await;
    let lists = tool(
        &ctx,
        &exports,
        "call_operation",
        json!({ "method": "GET", "path": "/lists" }),
    )
    .await;
    assert_eq!(lists["isError"], false, "{lists}");
    let lists: Vec<Value> =
        serde_json::from_str(lists["content"][0]["text"].as_str().unwrap()).unwrap();
    let people = lists.iter().find(|l| l["code"] == "people").unwrap();
    let rows = tool(&ctx, &exports, "query_data", json!({ "q": people["q"] })).await;
    assert_eq!(rows["isError"], false, "{rows}");
    let registry = token_with(&ctx, &anna, &client, json!({ "registry": "read" })).await;
    for path in ["/lists", "/lists/movements/preview"] {
        assert_eq!(
            operation(&ctx, &registry, "GET", path).await,
            StatusCode::FORBIDDEN,
            "{path}"
        );
    }

    // anagrafica in scrittura, contabilità a nessuno: anche le rate di una persona e i tool comodi
    let token = token_with(&ctx, &anna, &client, json!({ "registry": "write" })).await;
    let created = tool(
        &ctx,
        &token,
        "call_operation",
        json!({ "method": "POST", "path": "/persons",
        "body": { "first_name": "Mario", "last_name": "Rossi" } }),
    )
    .await;
    assert_eq!(created["isError"], false, "{created}");
    let id = serde_json::from_str::<Value>(created["content"][0]["text"].as_str().unwrap())
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let charges = format!("/persons/{id}/charges");
    assert_eq!(
        operation(&ctx, &token, "GET", &charges).await,
        StatusCode::FORBIDDEN
    );
    let person = tool(&ctx, &token, "get_person", json!({ "id": id })).await;
    let text: Value = serde_json::from_str(person["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(
        text["charges"].is_null() && text["person"]["last_name"] == "Rossi",
        "{text}"
    );
    let (status, _, _) = rpc(
        &ctx,
        &token,
        "tools/call",
        json!({ "name": "overdue_installments", "arguments": {} }),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // un livello sconosciuto o un'area che non c'è sono rifiutati
    let bad = send(&ctx.app, "POST", &ctx.a, "/api/oauth/authorize", Some(&anna), Some(json!({
        "response_type": "code", "client_id": client, "redirect_uri": REDIRECT,
        "code_challenge": "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM", "code_challenge_method": "S256",
        "approve": true, "levels": { "altro": "read" } }))).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);

    // list_operations mostra solo ciò che il consenso permette
    let areas = tool(&ctx, &token, "list_operations", json!({})).await;
    let areas: Value = serde_json::from_str(areas["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(
        areas["areas"]["persons"].as_u64().unwrap() > 0,
        "senza filtri solo le aree: {areas}"
    );
    let ops = tool(&ctx, &token, "list_operations", json!({ "query": "/" })).await;
    let ops: Vec<Value> =
        serde_json::from_str(ops["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(
        ops.iter()
            .any(|o| o["method"] == "POST" && o["path"] == "/persons")
    );
    assert!(
        ops.iter()
            .all(|o| !o["path"].as_str().unwrap().starts_with("/movements"))
    );
    assert!(ops.iter().all(|o| o["path"] != "/persons/{person}/charges"));

    // le autorizzazioni date prima dei livelli valgono col loro scope in ogni area
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let old_read = token_with(&ctx, &anna, &client, json!({})).await;
    let old_write = token_with(&ctx, &anna, &client, json!({})).await;
    tenancy::run(tenant, async || {
        sql::query(
            "update oauth_grant g set levels = null,
                    scope = case when g.id = (select grant_id from oauth_token where token_hash = $1) then 'read' else 'write' end
             where g.id in (select grant_id from oauth_token where token_hash in ($1, $2))",
        )
        .bind(Sha256::digest(old_read.as_bytes()).to_vec())
        .bind(Sha256::digest(old_write.as_bytes()).to_vec())
        .exec()
        .await
    })
    .await
    .unwrap();
    for (_, path) in paths {
        assert_eq!(
            operation(&ctx, &old_read, "GET", path).await,
            StatusCode::OK,
            "{path}"
        );
    }
    assert_eq!(
        operation(&ctx, &old_read, "POST", "/persons").await,
        StatusCode::FORBIDDEN
    );
    let written = tool(
        &ctx,
        &old_write,
        "call_operation",
        json!({ "method": "POST", "path": "/persons",
        "body": { "first_name": "Ada", "last_name": "Verdi" } }),
    )
    .await;
    assert_eq!(written["isError"], false, "{written}");
    let apps = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/oauth/grants",
        Some(&anna),
        None,
    )
    .await;
    let old = apps
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["scope"] == "read" && g["levels"]["settings"] == "read");
    assert!(
        old.is_some_and(|g| g["levels"]["registry"] == "read"),
        "{}",
        apps.body
    );
}

/// Chi gestisce le integrazioni vede e revoca gli assistenti di tutti; gli altri solo i propri.
#[laravel::test]
async fn assistenti_di_tutto_l_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    app.swap(app::routes::InProcess(app.clone().into_router()));
    let anna = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let carla = carla(&ctx, &anna).await;
    let (_, _, client) = raw(
        &ctx,
        "POST",
        "/api/oauth/register",
        &[("content-type", "application/json")],
        json!({ "client_name": "Claude", "redirect_uris": [REDIRECT] }).to_string(),
    )
    .await;
    let client = client["client_id"].as_str().unwrap().to_owned();
    let (token, _) = tokens(&ctx, &carla, &client, "read").await;

    let call = |method: &'static str, path: String, cookie: String| {
        let ctx = &ctx;
        async move { send(&ctx.app, method, &ctx.a, &path, Some(&cookie), None).await }
    };
    let list = "/api/oauth/connections".to_owned();
    let all = call("GET", list.clone(), anna.clone()).await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.body);
    assert_eq!(all.body.as_array().unwrap().len(), 1, "{}", all.body);
    assert_eq!(all.body[0]["client_name"], "Claude");
    assert_eq!(all.body[0]["account_name"], "Carla Neri");
    assert_eq!(all.body[0]["levels"]["registry"], "read");
    let one = format!("{list}/{}", all.body[0]["id"].as_str().unwrap());

    // senza il permesso non si elenca né si revoca
    for (method, path) in [("GET", &list), ("DELETE", &one)] {
        let refused = call(method, path.clone(), carla.clone()).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{method}");
    }
    let (status, _, _) = rpc(&ctx, &token, "ping", json!({})).await;
    assert_eq!(status, StatusCode::OK);

    let gone = call("DELETE", one.clone(), anna.clone()).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    let (status, _, _) = rpc(&ctx, &token, "ping", json!({})).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let again = call("DELETE", one, anna.clone()).await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
    let none = call("GET", list, anna).await;
    assert_eq!(none.body, json!([]));
}

/// Carla, con un ruolo che legge solo le persone; restituisce il suo cookie.
async fn carla(ctx: &Ctx, admin: &str) -> String {
    let post = |path: &'static str, body: Value| async move {
        send(&ctx.app, "POST", &ctx.a, path, Some(admin), Some(body))
            .await
            .body
    };
    let role = post(
        "/api/roles",
        json!({ "key": "lettura", "name": "Lettura", "permissions": ["person.read"] }),
    )
    .await;
    let person = post(
        "/api/persons",
        json!({ "first_name": "Carla", "last_name": "Neri", "email": "carla@example.org" }),
    )
    .await;
    let account = post(
        "/api/accounts/invitations",
        json!({ "person_id": person["id"] }),
    )
    .await;
    let account = Uuid::parse_str(account["account_id"].as_str().unwrap()).unwrap();
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    crate::common::activate(tenant, account, "password-di-carla").await;
    post(
        "/api/role-assignments",
        json!({ "account_id": account, "role_id": role["id"] }),
    )
    .await;
    login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
        .await
        .session_cookie
        .unwrap()
}
