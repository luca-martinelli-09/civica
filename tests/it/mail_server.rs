//! Il server di posta e il mittente dell'ente: si provano prima di salvarli, la password è cifrata e
//! non si rilegge, le email dell'ente partono da lì e quelle degli altri dal server
//! dell'installazione. Il server di posta è un finto in locale.

use std::sync::{Arc, Mutex};

use crate::common::{Ctx, login, setup};
use crate::offers::call;
use app::messages::{NewEmail, enqueue_logged};
use app::sql::{self, Fetch as _};
use app::tenancy;
use base64::Engine as _;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// Accetta un solo utente e tiene tutto ciò che riceve; restituisce la porta.
async fn fake_smtp(user: &str, password: &str) -> (u16, Arc<Mutex<String>>) {
    let login = base64::engine::general_purpose::STANDARD.encode(format!("\0{user}\0{password}"));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let received = Arc::new(Mutex::new(String::new()));
    let log = received.clone();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let (login, log) = (login.clone(), log.clone());
            tokio::spawn(async move {
                let (read, mut write) = socket.into_split();
                let mut lines = BufReader::new(read).lines();
                let mut data = false;
                write.write_all(b"220 finto\r\n").await.unwrap();
                while let Ok(Some(line)) = lines.next_line().await {
                    log.lock().unwrap().push_str(&format!("{line}\n"));
                    let reply = if data {
                        if line != "." {
                            continue;
                        }
                        data = false;
                        "250 presa"
                    } else if line.starts_with("EHLO") {
                        "250-finto\r\n250 AUTH PLAIN"
                    } else if let Some(given) = line.strip_prefix("AUTH PLAIN ") {
                        if given == login {
                            "235 ok"
                        } else {
                            "535 credenziali sbagliate"
                        }
                    } else if line == "DATA" {
                        data = true;
                        "354 avanti"
                    } else {
                        "250 ok"
                    };
                    let reply = format!("{reply}\r\n");
                    if write.write_all(reply.as_bytes()).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    (port, received)
}

fn input(port: u16, password: Option<&str>) -> Value {
    json!({"host": "127.0.0.1", "port": port, "encryption": "none", "username": "posta",
        "password": password, "from_address": "Segreteria@banda.example", "from_name": "Società \"Però\", APS"})
}

async fn put(ctx: &Ctx, c: &str, body: Value) -> (u16, Value) {
    let r = call(ctx, c, "PUT", "/api/mail-server", Some(body)).await;
    (r.status.as_u16(), r.body)
}

/// Accoda e manda un'email dell'ente; restituisce lo stato del messaggio.
async fn deliver(tenant: uuid::Uuid, to: &str) -> String {
    deliver_logged(tenant, to).await.0
}

/// Come `deliver`, con l'id nel registro.
async fn deliver_logged(tenant: uuid::Uuid, to: &str) -> (String, uuid::Uuid) {
    let to = to.to_owned();
    let payload = json!({"name": "Ugo", "tenant": "Ente", "description": "Quota", "amount": "10,00 €", "date": "1/1"});
    let (id, _) = tenancy::run(tenant, async || {
        enqueue_logged(NewEmail {
            person_id: None,
            recipient: &to,
            template: "installment-due",
            locale: "it",
            payload: payload.clone(),
            source: None,
        })
        .await
    })
    .await
    .unwrap();
    app::delivery::send_message(tenant, id).await.unwrap();
    let status = tenancy::run(tenant, async || {
        sql::query("select status from message where id = $1")
            .bind(id)
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    (status, id)
}

#[laravel::test]
async fn le_email_partono_dal_server_dell_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (a, b) = (ctx.tenant(&ctx.a).await, ctx.tenant(&ctx.b).await);
    let (port, received) = fake_smtp("posta", "segreta-1").await;

    // di serie niente: vale il mittente dell'installazione
    let shown = call(&ctx, &c, "GET", "/api/mail-server", None).await.body;
    assert_eq!(shown["server"], Value::Null);
    assert!(
        shown["default_from"].as_str().unwrap().contains('@'),
        "{shown}"
    );

    // dati sbagliati, password mancante o rifiutata: non si salva niente
    for (key, value) in [
        ("host", json!("smtp://x")),
        ("port", json!(0)),
        ("encryption", json!("ssl")),
        ("from_name", json!(" ")),
        ("from_address", json!("segreteria")),
    ] {
        let mut body = input(port, Some("segreta-1"));
        body[key] = value;
        assert_eq!(put(&ctx, &c, body).await.0, 400, "{key}");
    }
    assert_eq!(put(&ctx, &c, input(port, None)).await.0, 400);
    let (status, refused) = put(&ctx, &c, input(port, Some("sbagliata"))).await;
    assert_eq!(
        (status, &refused["error"]["code"]),
        (400, &json!("mail_server.invalid"))
    );
    assert!(
        refused["error"]["detail"].as_str().unwrap().contains("535"),
        "{refused}"
    );
    let shown = call(&ctx, &c, "GET", "/api/mail-server", None).await.body;
    assert_eq!(shown["server"], Value::Null);

    // giusti: si salvano, la password resta se non la si riscrive, ma non per un altro server
    assert_eq!(put(&ctx, &c, input(port, Some("segreta-1"))).await.0, 204);
    assert_eq!(put(&ctx, &c, input(port, None)).await.0, 204);
    let mut elsewhere = input(port, None);
    elsewhere["host"] = json!("localhost");
    assert_eq!(put(&ctx, &c, elsewhere).await.0, 400);
    let shown = call(&ctx, &c, "GET", "/api/mail-server", None).await.body;
    assert_eq!(
        shown["server"],
        json!({"host": "127.0.0.1", "port": port, "encryption": "none", "username": "posta",
            "from_address": "segreteria@banda.example", "from_name": "Società \"Però\", APS"})
    );
    let leaked: i64 = tenancy::run(a, async || {
        sql::query(
            "select (select count(*) from audit_log where after::text like '%segreta-1%')
                  + (select count(*) from mail_server where position('segreta-1'::bytea in secret_enc) > 0)",
        )
        .scalar_one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(leaked, 0, "la password è cifrata, anche nel registro");

    // l'ente manda dal suo server col suo mittente, l'altro no
    received.lock().unwrap().clear();
    assert_eq!(deliver(a, "ugo@example.org").await, "sent");
    let mail = received.lock().unwrap().clone();
    assert!(
        mail.contains("MAIL FROM:<segreteria@banda.example>"),
        "{mail}"
    );
    assert!(mail.contains("RCPT TO:<ugo@example.org>"), "{mail}");
    assert!(mail.contains("<segreteria@banda.example>\n"), "{mail}");
    received.lock().unwrap().clear();
    assert_eq!(deliver(b, "ugo@example.org").await, "sent");
    assert_eq!(*received.lock().unwrap(), "", "l'altro ente non ci passa");

    // l'email di prova va a chi la chiede
    let sent = call(&ctx, &c, "POST", "/api/mail-server/tests", None).await;
    assert_eq!(
        (sent.status.as_u16(), &sent.body["recipient"]),
        (200, &json!("anna@example.org"))
    );
    assert!(
        received
            .lock()
            .unwrap()
            .contains("RCPT TO:<anna@example.org>")
    );

    // tolto, si torna al server dell'installazione
    let gone = call(&ctx, &c, "DELETE", "/api/mail-server", None).await;
    assert_eq!(gone.status, 204);
    received.lock().unwrap().clear();
    assert_eq!(deliver(a, "ugo@example.org").await, "sent");
    assert_eq!(*received.lock().unwrap(), "");
}

/// Da lì passano i link di accesso di tutti: non basta gestire la struttura.
#[laravel::test]
async fn solo_chi_gestisce_i_ruoli(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let c = crate::members::limited(&ctx, &admin, "struttura", &["structure.manage"]).await;
    for (method, path) in [
        ("GET", "/api/mail-server"),
        ("DELETE", "/api/mail-server"),
        ("POST", "/api/mail-server/tests"),
    ] {
        let r = call(&ctx, &c, method, path, None).await;
        assert_eq!(r.status, 403, "{method} {path}");
    }
    assert_eq!(put(&ctx, &c, input(25, Some("x"))).await.0, 403);
    let body = Some(json!({"address": "altro@example.org"}));
    let r = call(&ctx, &c, "PUT", "/api/mail-server/reply-to", body).await;
    assert_eq!(r.status, 403);
}

/// Le risposte vanno dove dice l'ente; gli header dicono da quale riga del registro viene l'email.
#[laravel::test]
async fn risposte_e_header_di_tracciamento(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let a = ctx.tenant(&ctx.a).await;
    let slug = ctx.a.split('.').next().unwrap();
    let (port, received) = fake_smtp("posta", "segreta-1").await;
    assert_eq!(put(&ctx, &c, input(port, Some("segreta-1"))).await.0, 204);
    let reply = async |address: Value| {
        let body = Some(json!({ "address": address }));
        let r = call(&ctx, &c, "PUT", "/api/mail-server/reply-to", body).await;
        r.status.as_u16()
    };
    let shown = async || {
        let r = call(&ctx, &c, "GET", "/api/mail-server", None).await;
        r.body["reply_to"].clone()
    };

    // di serie le risposte vanno al mittente
    assert_eq!(shown().await, Value::Null);
    received.lock().unwrap().clear();
    let (status, id) = deliver_logged(a, "ugo@example.org").await;
    assert_eq!(status, "sent");
    let mail = received.lock().unwrap().clone();
    assert!(!mail.contains("Reply-To:"), "{mail}");
    for line in [
        format!("Message-ID: <{id}@banda.example>\n"),
        format!("X-Civica-Tenant: {slug}\n"),
        format!("X-Civica-Email-Id: {id}\n"),
        "X-Civica-Template: installment-due\n".to_owned(),
    ] {
        assert!(mail.contains(&line), "{line} in {mail}");
    }

    assert_eq!(reply(json!("segreteria")).await, 400);
    assert_eq!(reply(json!("a>b@c.it")).await, 400);
    assert_eq!(reply(json!("a@b.it\r\nBcc: x@y.it")).await, 400);
    assert_eq!(reply(json!(" Info@banda.example ")).await, 204);
    assert_eq!(shown().await, json!("info@banda.example"));
    received.lock().unwrap().clear();
    assert_eq!(deliver(a, "ugo@example.org").await, "sent");
    let sent = call(&ctx, &c, "POST", "/api/mail-server/tests", None).await;
    assert_eq!(sent.status, 200, "{}", sent.body);
    let mail = received.lock().unwrap().clone();
    assert_eq!(mail.matches("Reply-To: info@banda.example\n").count(), 2);
    assert_eq!(mail.matches("@banda.example>\nFrom:").count(), 2, "{mail}");

    // resta anche senza un server dell'ente, e si toglie
    call(&ctx, &c, "DELETE", "/api/mail-server", None).await;
    assert_eq!(shown().await, json!("info@banda.example"));
    assert_eq!(reply(Value::Null).await, 204);
    assert_eq!(shown().await, Value::Null);
}
