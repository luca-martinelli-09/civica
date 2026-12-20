//! Esportazione completa dell'ente in formato aperto: un file JSON Lines per tabella con i dati
//! dell'ente e un manifesto; niente password né dati di altri enti.

use std::io::Read;

use crate::common::{login, setup};
use crate::offers::{call, person, structure};
use serde_json::Value;

#[laravel::test]
async fn export_completo_dell_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    structure(&ctx, &c).await;
    let who = person(&ctx, &c, "Portabile", "2010-10-10").await;
    let tenant = ctx.tenant(&ctx.a).await;
    app::tenancy::run(tenant,async || {
        use app::sql::Fetch as _;
        app::sql::query("insert into message(person_id,recipient,template,locale,status,payload,error)
            select $1,'test@example.org','auth-magic-link','it',s,
            jsonb_build_object('secret_link','SEGRETO-TEST','secret_attachment','ALLEGATO-TEST'),'ERRORE-TEST'
            from unnest(array['queued','failed','sent']) s")
            .bind(who.parse::<uuid::Uuid>().unwrap()).exec().await
    }).await.unwrap();
    let single = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{who}/data-export"),
        None,
    )
    .await;
    assert_eq!(single.status, 200);
    let check = |body: &str| {
        for marker in ["SEGRETO-TEST", "ALLEGATO-TEST", "ERRORE-TEST"] {
            assert!(!body.contains(marker));
        }
    };
    check(std::str::from_utf8(&single.raw).unwrap());
    // l'ente B esiste con il suo account (bruno@example.org): non deve comparire

    let file = call(&ctx, &c, "GET", "/api/tenant-export", None).await;
    assert_eq!(file.status, 200);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file.raw)).unwrap();
    let mut read = |name: &str| {
        let mut text = String::new();
        zip.by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        text
    };
    let messages = read("message.jsonl");
    assert!(messages.contains("auth-magic-link"));
    check(&messages);
    let manifest: Value = serde_json::from_str(&read("manifest.json")).unwrap();
    assert!(
        manifest["rows"]["person"].as_i64().unwrap() >= 2,
        "{manifest}"
    );
    assert!(
        manifest["excluded_columns"]["account"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "password_hash")
    );
    let people = read("person.jsonl");
    assert!(people.contains("Portabile"));
    let accounts = read("account.jsonl");
    assert!(
        accounts.contains("anna@example.org") && !accounts.contains("argon2"),
        "niente password"
    );
    assert!(
        !accounts.contains("bruno@example.org"),
        "niente dati di altri enti"
    );
    for line in people.lines() {
        serde_json::from_str::<Value>(line).expect("ogni riga è JSON");
    }
}
