//! Sonda delle scritture: ogni POST/PUT/PATCH/DELETE del contratto con un id che non c'è, con un
//! corpo che non è un oggetto e con un oggetto vuoto. Nessuna risposta è un 5xx; un id che non c'è
//! non dà mai un successo.
use serde_json::{Value, json};

use crate::common::{login, send, setup};

#[laravel::test]
async fn le_scritture_non_rispondono_5xx(app: laravel::Application) {
    let ctx = setup(&app).await;
    let spec: Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/web/src/lib/api/openapi.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let mut anomalies = Vec::new();
    let mut calls = 0;
    for (path, ops) in spec["paths"].as_object().unwrap() {
        for (method, op) in ops.as_object().unwrap() {
            if !["post", "put", "patch", "delete"].contains(&method.as_str()) {
                continue;
            }
            let params = op["parameters"].as_array().cloned().unwrap_or_default();
            let mut url = path.clone();
            for p in params.iter().filter(|p| p["in"] == "path") {
                let name = p["name"].as_str().unwrap();
                let value = if p["schema"]["format"] == "uuid" {
                    uuid::Uuid::new_v4().to_string()
                } else {
                    "x".to_owned()
                };
                url = url.replace(&format!("{{{name}}}"), &value);
            }
            let has_params = url != *path;
            let has_body = op.get("requestBody").is_some();
            let url = format!("/api{url}");
            let method = method.to_uppercase();
            let mut cases: Vec<(&str, Option<Value>)> = Vec::new();
            if has_body {
                cases.push(("stringa", Some(json!("x"))));
                cases.push(("vuoto", Some(json!({}))));
            } else {
                cases.push(("senza corpo", None));
            }
            for (case, body) in cases {
                if !has_params && !has_body {
                    continue; // un'azione senza id né corpo farebbe davvero qualcosa
                }
                // una sessione nuova a ogni chiamata: qualche rotta la chiude o la cambia
                let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
                    .await
                    .session_cookie
                    .unwrap();
                let res = send(&ctx.app, &method, &ctx.a, &url, Some(&cookie), body).await;
                calls += 1;
                let bad = res.status.is_server_error()
                    || (has_params && res.status.is_success())
                    || (case == "stringa" && res.status.is_success());
                if bad {
                    anomalies.push(format!(
                        "{} {method} {path} [{case}] {}",
                        res.status.as_u16(),
                        String::from_utf8_lossy(&res.raw)
                            .chars()
                            .take(160)
                            .collect::<String>()
                    ));
                }
            }
        }
    }
    eprintln!("sonda: {calls} chiamate, {} anomalie", anomalies.len());
    for a in &anomalies {
        eprintln!("  {a}");
    }
    assert!(anomalies.is_empty(), "{} risposte anomale", anomalies.len());
}
