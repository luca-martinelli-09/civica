//! Recupero dell'accesso dalla console: i vecchi amministratori ricevono l'avviso con il link per
//! opporsi; l'invito al nuovo amministratore parte solo dopo l'attesa e senza opposizioni.

use crate::common::{Ctx, send, setup};
use crate::console::operator_cookie;
use app::models::Message;
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};
use uuid::Uuid;

async fn tenant_id(ctx: &Ctx) -> Uuid {
    ctx.tenant(&ctx.a).await
}

/// Il token dell'ultimo avviso accodato all'indirizzo.
async fn objection_token(tenant: Uuid, to: &str) -> String {
    let payload: Value = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>(
            Message::query()
                .filter(Message::recipient.eq(to))
                .filter(Message::template.eq("access-recovery-notice"))
                .order_by(Message::queued_at.desc())
                .first_or_fail()
                .await?
                .payload,
        )
    })
    .await
    .unwrap();
    let link = payload["secret_link"].as_str().expect("link nel payload");
    link.rsplit('/').next().unwrap().to_owned()
}

fn case(new_admin: &str) -> Value {
    json!({"representative_name": "Rita Presidente", "representative_tax_code": "PRSRTI70A41L781X",
           "document_checked": true, "minutes": "Visti carta d'identità e verbale di nomina del 2 novembre",
           "new_admin_first_name": "Nora", "new_admin_last_name": "Nuova", "new_admin_email": new_admin})
}

#[laravel::test]
async fn invito_solo_dopo_attesa_e_senza_opposizioni(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = tenant_id(&ctx).await;
    let email = format!("op-{}@piattaforma.example", Uuid::new_v4().simple());
    sqlx::query("insert into platform.operator (email, name, password_hash) values ($1, 'Olga Supporto', $2)")
        .bind(&email)
        .bind(app::auth::hash_password("password-dell-operatore").await.unwrap())
        .execute(&ctx.owner)
        .await
        .unwrap();
    let jar = operator_cookie(&ctx, &email, "password-dell-operatore").await;
    let console = |method: &'static str, path: String, body: Option<Value>| {
        let (ctx, jar) = (&ctx, jar.clone());
        async move { send(&ctx.app, method, &ctx.a, &path, Some(&jar), body).await }
    };
    let open = format!("/api/platform/tenants/{tenant}/recovery");

    let mut unchecked = case("nora@example.org");
    unchecked["document_checked"] = json!(false);
    assert_eq!(
        console("POST", open.clone(), Some(unchecked)).await.status,
        400
    );
    assert_eq!(
        send(
            &ctx.app,
            "POST",
            &ctx.a,
            &open,
            None,
            Some(case("nora@example.org"))
        )
        .await
        .status,
        401
    );

    // prima pratica: un vecchio amministratore si oppone
    let first = console("POST", open.clone(), Some(case("intruso@example.org"))).await;
    assert_eq!(first.status, 201, "{}", first.body);
    assert!(
        first.body["notified"].as_i64().unwrap() >= 1,
        "avvisata almeno anna"
    );
    let token = objection_token(tenant, "anna@example.org").await;
    let info = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/public/access-recovery/{token}"),
        None,
        None,
    )
    .await;
    assert_eq!(info.status, 200);
    assert_eq!(info.body["new_admin_email"], "intruso@example.org");
    let objected = send(
        &ctx.app,
        "POST",
        &ctx.a,
        &format!("/api/public/access-recovery/{token}/object"),
        None,
        None,
    )
    .await;
    assert_eq!(objected.status, 204);
    sqlx::query("update platform.access_recovery set wait_until = now() - interval '1 minute' where tenant_id = $1")
        .bind(tenant)
        .execute(&ctx.owner)
        .await
        .unwrap();
    let id = first.body["id"].as_str().unwrap();
    let r = console(
        "POST",
        format!("/api/platform/recoveries/{id}/completion"),
        None,
    )
    .await;
    assert_eq!(
        (r.status.as_u16(), r.body["error"]["code"].as_str()),
        (409, Some("recovery.objected"))
    );

    // seconda pratica: si conclude solo dopo l'attesa
    let second = console("POST", open, Some(case("Nora@Example.org"))).await;
    assert_eq!(second.status, 201, "{}", second.body);
    let id = second.body["id"].as_str().unwrap();
    let r = console(
        "POST",
        format!("/api/platform/recoveries/{id}/completion"),
        None,
    )
    .await;
    assert_eq!(
        (r.status.as_u16(), r.body["error"]["code"].as_str()),
        (409, Some("recovery.waiting"))
    );
    sqlx::query("update platform.access_recovery set wait_until = now() - interval '1 minute' where id = $1::uuid")
        .bind(id)
        .execute(&ctx.owner)
        .await
        .unwrap();
    assert_eq!(
        console(
            "POST",
            format!("/api/platform/recoveries/{id}/completion"),
            None
        )
        .await
        .status,
        204
    );
    assert_eq!(
        console(
            "POST",
            format!("/api/platform/recoveries/{id}/completion"),
            None
        )
        .await
        .status,
        400
    );

    let (status, admin, invites): (String, bool, u64) = tenancy::run(tenant, async || {
        let (status, admin): (String, bool) = sql::query(
            "select a.status, exists (select 1 from role_assignment ra join role r on r.id = ra.role_id
                                      where ra.account_id = a.id and r.key = 'admin')
             from account a where a.email = 'nora@example.org'",
        )
        .one()
        .await?;
        let invites = Message::query()
            .filter(Message::recipient.eq("nora@example.org"))
            .count()
            .await?;
        Ok::<_, laravel::Error>((status, admin, invites))
    })
    .await
    .unwrap();
    assert_eq!((status.as_str(), admin), ("invited", true));
    assert_eq!(invites, 1, "l'invito è accodato");

    let list = console("GET", "/api/platform/recoveries".into(), None).await;
    assert!(
        list.body
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == id && !c["completed_at"].is_null())
    );
}
