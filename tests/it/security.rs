//! Difese che attraversano più aree: portata dei ruoli limitati, accessi dopo un cambio di
//! credenziali, segreti nel database, tutele e dati dopo fusioni e anonimizzazioni.

use crate::common::{Ctx, login, setup};
use crate::offers::{call, ok, person, structure};
use app::sql::{self, Fetch as _};
use app::tenancy;
use laravel::time::ToSpan as _;
use serde_json::{Value, json};

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_owned()
}

async fn admin(ctx: &Ctx) -> String {
    login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap()
}

/// Un testo letto dal database dell'ente, come lo vede l'applicazione.
async fn text(ctx: &Ctx, query: &'static str, key: &str) -> Option<String> {
    let tenant = ctx.tenant(&ctx.a).await;
    let key = key.to_owned();
    tenancy::run(tenant, async || {
        sql::query(query).bind(&key).scalar_one().await
    })
    .await
    .unwrap()
}

async fn run(ctx: &Ctx, query: &'static str, key: &str) {
    let tenant = ctx.tenant(&ctx.a).await;
    let key = key.to_owned();
    tenancy::run(tenant, async || sql::query(query).bind(&key).exec().await)
        .await
        .unwrap();
}

/// Un account con un ruolo che arriva solo a chi segue.
async fn limited(ctx: &Ctx, c: &str, first: &str, permissions: Value) -> String {
    let email = format!("{}@limitati.example.org", first.to_lowercase());
    let p = ok(call(
        ctx,
        c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": first, "last_name": "Limitato", "birth_date": "1980-01-01", "email": email})),
    )
    .await);
    let cookie = crate::portal::account_for(ctx, c, &id(&p), &email).await;
    let me = ok(call(ctx, &cookie, "GET", "/api/me", None).await);
    let role = ok(call(
        ctx,
        c,
        "POST",
        "/api/roles",
        Some(json!({"key": first.to_lowercase(), "name": first, "reach": "own", "permissions": permissions})),
    )
    .await);
    ok(call(
        ctx,
        c,
        "POST",
        "/api/role-assignments",
        Some(json!({"account_id": me["account_id"], "role_id": id(&role)})),
    )
    .await);
    cookie
}

#[laravel::test]
async fn un_ruolo_limitato_non_arriva_oltre_chi_segue(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let (unit, _) = structure(&ctx, &c).await;
    let entity = text(
        &ctx,
        "select legal_entity_id::text from section where id = $1::uuid",
        &unit,
    )
    .await;
    let stranger = person(&ctx, &c, "Estranea", "1990-01-01").await;
    let charge = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{stranger}/charges"),
        Some(
            json!({"legal_entity_id": entity, "description": "Quota", "amount_cents": 5000,
            "revenue_nature": "specific_consideration",
            "due_on": "2027-01-31"}),
        ),
    )
    .await);
    let installment = text(
        &ctx,
        "select id::text from installment where charge_id = $1::uuid",
        &id(&charge),
    )
    .await
    .unwrap();
    let org = id(&ok(call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Comune di Prova"})),
    )
    .await));

    let l = limited(
        &ctx,
        &c,
        "Lino",
        json!(["person.read", "person.write", "payment.record"]),
    )
    .await;
    let due = call(
        &ctx,
        &l,
        "PUT",
        &format!("/api/installments/{installment}/due-date"),
        Some(json!({"due_date": "2028-01-31"})),
    )
    .await;
    assert_eq!(due.status, 404, "{}", due.body);
    for path in [
        format!("/api/organizations/{org}/charges"),
        format!("/api/organizations/{org}/payments"),
        "/api/compensations".to_owned(),
    ] {
        let r = call(&ctx, &l, "GET", &path, None).await;
        assert_eq!(r.status, 403, "{path}: {}", r.body);
        assert_eq!(
            call(&ctx, &c, "GET", &path, None).await.status,
            200,
            "{path}"
        );
    }
}

#[laravel::test]
async fn la_nuova_password_annulla_il_cambio_di_email_in_sospeso(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let asked = call(
        &ctx,
        &c,
        "POST",
        "/api/me/email-change",
        Some(json!({"email": "intruso@example.org"})),
    )
    .await;
    assert!(asked.status.is_success(), "{}", asked.body);
    let link = |payload: Value| {
        let link = payload["secret_link"].as_str().unwrap().to_owned();
        link.split("token=").nth(1).unwrap().to_owned()
    };
    let (_, change) = crate::access::last_message(&ctx, &ctx.a, "intruso@example.org")
        .await
        .unwrap();
    let post = |path: &'static str, body: Value| {
        let ctx = &ctx;
        async move { crate::common::send(&ctx.app, "POST", &ctx.a, path, None, Some(body)).await }
    };
    let asked = post(
        "/api/auth/password-reset",
        json!({"email": "anna@example.org"}),
    )
    .await;
    assert_eq!(asked.status, 204);
    let (_, reset) = crate::access::last_message(&ctx, &ctx.a, "anna@example.org")
        .await
        .unwrap();
    let done = post(
        "/api/auth/password-reset/confirmation",
        json!({"token": link(reset), "password": "nuova-password-1"}),
    )
    .await;
    assert_eq!(done.status, 204, "{}", done.body);
    let late = post(
        "/api/auth/email-change/confirmation",
        json!({"token": link(change)}),
    )
    .await;
    assert_eq!(late.body["error"]["code"], "auth.token_invalid");
}

#[laravel::test]
async fn un_accesso_vecchio_non_aggiunge_modi_per_entrare(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let ask = || call(&ctx, &c, "POST", "/api/auth/2fa/setup", None);
    let fresh = ask().await;
    app.travel(16.minutes());
    let old = ask().await;
    assert!(fresh.status.is_success(), "{}", fresh.body);
    assert_eq!(
        old.body["error"]["code"], "auth.login_too_old",
        "{}",
        old.body
    );
}

#[laravel::test]
async fn il_segreto_del_webhook_non_si_legge_dal_database(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let made = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/webhooks",
        Some(json!({"name": "Prova", "event_type": "booking.cancelled", "url": "https://esempio.org/hook"})),
    )
    .await);
    let secret = made["secret"].as_str().unwrap();
    let kept = text(
        &ctx,
        "select secret from webhook_subscription where id = $1::uuid",
        &id(&made),
    )
    .await
    .unwrap();
    assert!(kept.starts_with("enc:") && !kept.contains(secret));
    let audited = text(
        &ctx,
        "select string_agg(coalesce(before::text, '') || coalesce(after::text, ''), '') from audit_log
         where entity = 'webhook_subscription' and entity_id = $1::uuid",
        &id(&made),
    )
    .await
    .unwrap();
    assert!(
        !audited.contains(secret) && !audited.contains(&kept),
        "{audited}"
    );
}

#[laravel::test]
async fn annullare_una_fusione_non_rovina_iban_ne_riapre_tutele(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let kept = person(&ctx, &c, "Teresa", "1980-01-01").await;
    let double = person(&ctx, &c, "Teresa", "1980-01-01").await;
    let child = person(&ctx, &c, "Nina", "2015-01-01").await;
    let iban = |last: &'static str| json!({"iban": last, "holder_name": "Teresa Prova"});
    for (who, code) in [
        (&kept, "IT60X0542811101000000123456"),
        (&double, "IT42L1234512345123456789012"),
    ] {
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/persons/{who}/payee-account"),
            Some(iban(code)),
        )
        .await);
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/guardianships",
            Some(json!({"guardian_id": who, "ward_id": child, "kind": "parent", "can_view": true, "can_enroll": true,
                "can_pay": true, "receives_communications": true, "can_sign": true})),
        )
        .await);
    }
    let bytes = "select encode(iban_enc, 'hex') from payee_bank_account where person_id = $1::uuid";
    let before = text(&ctx, bytes, &double).await;

    let merge = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons/merge",
        Some(json!({"kept_id": kept, "merged_id": double})),
    )
    .await);
    // dopo la fusione la segreteria chiude la tutela della scheda rimasta
    let open = text(
        &ctx,
        "select id::text from guardianship where guardian_id = $1::uuid and valid_to is null",
        &kept,
    )
    .await
    .unwrap();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/guardianships/{open}/ending"),
        Some(json!({"end_reason": "other"})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/merges/{}/reversal", id(&merge)),
        None,
    )
    .await);

    assert_eq!(
        text(&ctx, bytes, &double).await,
        before,
        "l'IBAN torna com'era"
    );
    let left = text(
        &ctx,
        "select count(*)::text from guardianship where ward_id = $1::uuid and valid_to is null",
        &child,
    )
    .await;
    assert_eq!(left.as_deref(), Some("0"), "nessuna tutela riaperta");
}

#[laravel::test]
async fn l_anonimizzazione_arriva_a_modifiche_in_massa_e_prenotazioni(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let zita = id(&ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Zitella", "last_name": "Rarissimi"})),
    )
    .await));
    let other = person(&ctx, &c, "Ugo", "1980-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bulk-changes",
        Some(
            json!({"entity": "persons", "action": "add_tag", "ids": [zita, other],
            "values": {"tag": "prova"}}),
        ),
    )
    .await);
    let items = "select string_agg(items::text, '') from bulk_change where $1 <> ''";
    assert!(text(&ctx, items, "x").await.unwrap().contains("Rarissimi"));
    run(
        &ctx,
        "insert into audit_log (action, entity, entity_id, after)
         select 'create', 'booking', uuidv7(), jsonb_build_object('person_id', $1, 'answers', 'allergia rara')",
        &zita,
    )
    .await;

    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{zita}/anonymize"),
        Some(json!({"confirm_name": "Zitella Rarissimi"})),
    )
    .await);
    let kept = text(&ctx, items, "x").await.unwrap();
    assert!(
        !kept.contains("Rarissimi") && kept.contains(&other),
        "{kept}"
    );
    let audited = text(
        &ctx,
        "select string_agg(entity || ' ' || action || ' ' || coalesce(entity_id::text, '-'), ', ') from audit_log
         where (before::text || after::text) ~ $1 or after::text ~ $1 or before::text ~ $1",
        "Rarissimi|allergia rara",
    )
    .await;
    assert_eq!(audited, None);
}
