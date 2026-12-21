//! Cestino, doppioni e unione delle organizzazioni.

use crate::common::{Ctx, login, send, setup};
use app::sql::{self, Fetch as _};
use app::tenancy;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

async fn call(
    ctx: &Ctx,
    slug: &str,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, slug, path, Some(cookie), body).await
}

async fn org(ctx: &Ctx, cookie: &str, body: Value) -> String {
    let res = call(
        ctx,
        &ctx.a,
        cookie,
        "POST",
        "/api/organizations",
        Some(body),
    )
    .await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    res.body["id"].as_str().unwrap().to_owned()
}

async fn cookies(ctx: &Ctx) -> (String, String) {
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    (a, b)
}

fn ids(body: &Value, path: &str) -> Vec<String> {
    body.pointer(path)
        .and_then(Value::as_array)
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test]
async fn cestino_e_ripristino(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, cb) = cookies(&ctx).await;
    let a = org(
        &ctx,
        &c,
        json!({"name": "Comune di Sona", "tax_code": "00000000001"}),
    )
    .await;
    let other = org(&ctx, &c, json!({"name": "Parrocchia"})).await;

    let gone = call(
        &ctx,
        &ctx.a,
        &c,
        "DELETE",
        &format!("/api/organizations/{a}"),
        None,
    )
    .await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT, "{}", gone.body);
    // sparisce da elenchi e ricerche
    let list = call(&ctx, &ctx.a, &c, "GET", "/api/organizations", None).await;
    assert_eq!(ids(&list.body, "/items"), vec![other.clone()]);
    let parties = call(&ctx, &ctx.a, &c, "GET", "/api/parties?q=Sona", None).await;
    assert!(ids(&parties.body, "/items").is_empty(), "{}", parties.body);
    // la scheda si legge, ma non si modifica né si elimina di nuovo
    let card = call(
        &ctx,
        &ctx.a,
        &c,
        "GET",
        &format!("/api/organizations/{a}"),
        None,
    )
    .await;
    assert_eq!(card.status, StatusCode::OK);
    assert!(card.body["deleted_at"].is_string(), "{}", card.body);
    let put = call(
        &ctx,
        &ctx.a,
        &c,
        "PUT",
        &format!("/api/organizations/{a}"),
        Some(json!({"name": "Altro"})),
    )
    .await;
    assert_eq!(put.status, StatusCode::NOT_FOUND);
    let again = call(
        &ctx,
        &ctx.a,
        &c,
        "DELETE",
        &format!("/api/organizations/{a}"),
        None,
    )
    .await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
    // niente documenti nuovi per un'organizzazione nel cestino
    let charge = call(
        &ctx,
        &ctx.a,
        &c,
        "POST",
        &format!("/api/organizations/{a}/charges"),
        Some(
            json!({"legal_entity_id": Uuid::nil(), "description": "Affitto", "amount_cents": 1000}),
        ),
    )
    .await;
    assert_eq!(charge.status, StatusCode::NOT_FOUND, "{}", charge.body);

    let trash = call(&ctx, &ctx.a, &c, "GET", "/api/trash/organizations", None).await;
    assert_eq!(trash.status, StatusCode::OK, "{}", trash.body);
    assert_eq!(ids(&trash.body, ""), vec![a.clone()]);
    assert!(trash.body[0]["restorable_until"].is_string());
    // l'altro ente non la vede né la ripristina
    let theirs = call(&ctx, &ctx.b, &cb, "GET", "/api/trash/organizations", None).await;
    assert_eq!(theirs.body, json!([]));
    let foreign = call(
        &ctx,
        &ctx.b,
        &cb,
        "POST",
        &format!("/api/organizations/{a}/restoration"),
        None,
    )
    .await;
    assert_eq!(foreign.status, StatusCode::NOT_FOUND);

    // anche in blocco l'altro ente non la ripristina
    let restore = json!({"organization_ids": [a, Uuid::nil()]});
    let foreign = call(
        &ctx,
        &ctx.b,
        &cb,
        "POST",
        "/api/trash/restorations",
        Some(restore.clone()),
    )
    .await;
    assert_eq!(foreign.body["done"], json!([]), "{}", foreign.body);

    // in blocco: chi non è nel cestino si salta
    let back = call(
        &ctx,
        &ctx.a,
        &c,
        "POST",
        "/api/trash/restorations",
        Some(restore),
    )
    .await;
    assert_eq!(back.status, StatusCode::OK, "{}", back.body);
    assert_eq!(back.body["done"], json!([a]));
    assert_eq!(
        back.body["skipped"],
        json!([{"id": Uuid::nil(), "reason": "not_found"}])
    );
    let list = call(&ctx, &ctx.a, &c, "GET", "/api/organizations", None).await;
    assert_eq!(ids(&list.body, "/items").len(), 2);
    let parties = call(&ctx, &ctx.a, &c, "GET", "/api/parties?q=Sona", None).await;
    assert_eq!(ids(&parties.body, "/items"), vec![a]);
}

/// Le tabelle con una chiave esterna verso l'organizzazione (o un collegamento diretto al
/// soggetto) che l'unione sposta: una nuova tabella va aggiunta qui e al test qui sotto.
const MOVED: &[&str] = &[
    "asset_loan.organization_id",
    "charge.organization_id",
    "contact_log_party.organization_id",
    "contact_point.organization_id",
    "document_email.party_id",
    "estimate.organization_id",
    "expense.organization_id",
    "invoice_draft.organization_id",
    "membership.organization_id",
    "membership_application.organization_id",
    "organization_relation.organization_id",
    "organization_relation.related_organization_id",
    "payment.payer_organization_id",
    "person_note.organization_id",
    "person_relation.related_organization_id",
    "practice.organization_id",
    "task_contact.organization_id",
];

/// Le colonne che la funzione del database sposta, con la stessa scelta che fa lei.
async fn moved_columns(ctx: &Ctx) -> Vec<(String, String)> {
    sqlx::query_as(
        "select c.conrelid::regclass::text, a.attname::text
           from pg_constraint c
           join pg_attribute a on a.attrelid = c.conrelid and a.attnum = c.conkey[2]
          where c.contype = 'f' and array_length(c.conkey, 1) = 2 and a.attgenerated = ''
            and (c.confrelid = 'organization'::regclass
                 or (c.confrelid = 'party'::regclass
                     and c.conrelid::regclass::text not in ('fiscal_document', 'person', 'organization')))
            and c.conrelid::regclass::text <> 'organization'
          order by 1, 2",
    )
    .fetch_all(&ctx.owner)
    .await
    .unwrap()
}

/// Quante righe puntano all'organizzazione, colonna per colonna.
async fn references(tenant: Uuid, cols: &[(String, String)], id: Uuid) -> Vec<(String, i64)> {
    let cols = cols.to_vec();
    tenancy::run(tenant, async move || {
        let mut out = vec![];
        for (t, c) in &cols {
            let n: i64 = sql::query(laravel::db::sqlx::AssertSqlSafe(format!(
                "select count(*) from {t} where {c} = $1"
            )))
            .bind(id)
            .scalar_one()
            .await?;
            out.push((format!("{t}.{c}"), n));
        }
        Ok::<_, laravel::Error>(out)
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn doppioni_e_unione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, cb) = cookies(&ctx).await;
    let tenant = ctx.tenant(&ctx.a).await;
    // la partita IVA di una è il codice fiscale dell'altra, scritta con il prefisso
    let kept = org(
        &ctx,
        &c,
        json!({"name": "Bar Sport srl", "tax_code": "01234567890"}),
    )
    .await;
    let merged = org(
        &ctx,
        &c,
        json!({"name": "Bar Sport", "vat_number": "IT 01234567890", "email": "bar@sport.it",
               "custom": {}}),
    )
    .await;
    let third = org(
        &ctx,
        &c,
        json!({"name": "Pro Loco", "tax_code": "99999999999"}),
    )
    .await;
    let rep = call(
        &ctx,
        &ctx.a,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Mario", "last_name": "Rossi"})),
    )
    .await;
    let rep: Uuid = rep.body["id"].as_str().unwrap().parse().unwrap();

    let dups = call(
        &ctx,
        &ctx.a,
        &c,
        "GET",
        "/api/organizations/duplicates",
        None,
    )
    .await;
    assert_eq!(dups.status, StatusCode::OK, "{}", dups.body);
    let pairs = dups.body.as_array().unwrap();
    assert_eq!(pairs.len(), 1, "{}", dups.body);
    assert_eq!(pairs[0]["reason"], "vat_number");
    let pair: Vec<&str> = [&pairs[0]["a"]["id"], &pairs[0]["b"]["id"]]
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(pair.contains(&kept.as_str()) && pair.contains(&merged.as_str()));
    // l'altro ente non vede doppioni
    let theirs = call(
        &ctx,
        &ctx.b,
        &cb,
        "GET",
        "/api/organizations/duplicates",
        None,
    )
    .await;
    assert_eq!(theirs.body, json!([]));

    let (k, m, t): (Uuid, Uuid, Uuid) = (
        kept.parse().unwrap(),
        merged.parse().unwrap(),
        third.parse().unwrap(),
    );
    // un riferimento al doppione in ogni tabella; dove c'è già quello di chi resta (lo stesso
    // contatto, la stessa cosa da fare, il socio nella stessa entità) anche il suo
    tenancy::run(tenant, async move || {
        let q = |s: &'static str| sql::query(s);
        let le: Uuid = q("insert into legal_entity (name, tax_code, code, legal_form)
                          values ('Banda', '00000000000', 'banda', 'aps') returning id")
        .scalar_one()
        .await?;
        for (n, o) in [(1, m), (2, k)] {
            q("insert into membership (legal_entity_id, member_number, category, admitted_on,
                                       organization_id, representative_person_id)
               values ($1, $2, 'ordinario', '2026-01-10', $3, $4)")
            .bind(le)
            .bind(n)
            .bind(o)
            .bind(rep)
            .exec()
            .await?;
        }
        q("insert into membership_application (legal_entity_id, organization_id, representative_person_id)
           values ($1, $2, $3)")
        .bind(le)
        .bind(m)
        .bind(rep)
        .exec()
        .await?;
        q("insert into charge (legal_entity_id, description, list_amount_cents, organization_id)
           values ($1, 'Affitto', 1000, $2)")
        .bind(le)
        .bind(m)
        .exec()
        .await?;
        q("insert into payment (legal_entity_id, method, amount_cents, payer_organization_id)
           values ($1, 'voucher', 1000, $2)")
        .bind(le)
        .bind(m)
        .exec()
        .await?;
        let cash: Uuid = q("insert into cash_account (legal_entity_id, kind, name)
                            values ($1, 'cash', 'Cassa') returning id")
        .bind(le)
        .scalar_one()
        .await?;
        q("insert into expense (cash_account_id, description, amount_cents, paid_on, organization_id)
           values ($1, 'Rinfresco', 500, '2026-02-01', $2)")
        .bind(cash)
        .bind(m)
        .exec()
        .await?;
        let estimate: Uuid = q(
            "insert into estimate (legal_entity_id, year, number, issued_on, lines, total_cents, organization_id)
             values ($1, 2026, 1, '2026-02-01', '[]', 0, $2) returning id",
        )
        .bind(le)
        .bind(m)
        .scalar_one()
        .await?;
        q("insert into document_email (estimate_id, party_id, document, recipient, subject)
           values ($1, $2, 'Preventivo P2026/0001', 'bar@sport.it', 'Preventivo')")
        .bind(estimate)
        .bind(m)
        .exec()
        .await?;
        q("insert into invoice_draft (legal_entity_id, lines, total_cents, organization_id)
           values ($1, '[]', 0, $2)")
        .bind(le)
        .bind(m)
        .exec()
        .await?;
        let kind: Uuid = q("insert into practice_type (code, name_i18n, states)
                            values ('patrocinio', '{\"it\": \"Patrocinio\"}', '[\"aperta\"]') returning id")
        .scalar_one()
        .await?;
        q("insert into practice (practice_type_id, legal_entity_id, title, state, organization_id)
           values ($1, $2, 'Festa', 'aperta', $3)")
        .bind(kind)
        .bind(le)
        .bind(m)
        .exec()
        .await?;
        q("insert into person_note (body, organization_id) values ('Paga in ritardo', $1)")
            .bind(m)
            .exec()
            .await?;
        q("insert into contact_point (kind, value, organization_id) values ('phone', '+390451234567', $1)")
            .bind(m)
            .exec()
            .await?;
        let to_org: Uuid = q("insert into relation_type (code, name_i18n, source, target)
                              values ('sponsor', '{\"it\": \"Sponsor\"}', 'person', 'organization') returning id")
        .scalar_one()
        .await?;
        q("insert into person_relation (relation_type_id, person_id, related_organization_id) values ($1, $2, $3)")
            .bind(to_org)
            .bind(rep)
            .bind(m)
            .exec()
            .await?;
        let between: Uuid = q("insert into relation_type (code, name_i18n, source, target)
                               values ('socio', '{\"it\": \"Socio di\"}', 'organization', 'organization') returning id")
        .scalar_one()
        .await?;
        // una verso la terza, che passa a chi resta, e una fra le due, che sparisce
        for (from, to) in [(m, t), (t, m), (k, m)] {
            q("insert into organization_relation (relation_type_id, organization_id, related_organization_id)
               values ($1, $2, $3)")
            .bind(between)
            .bind(from)
            .bind(to)
            .exec()
            .await?;
        }
        let log: Uuid = q("insert into contact_log (channel, subject) values ('phone', 'Sponsor') returning id")
            .scalar_one()
            .await?;
        let status: Uuid = q("select id from task_status where project_id is null and category = 'open' order by position limit 1")
            .scalar_one()
            .await?;
        let task: Uuid = q("insert into task (title, status_id) values ('Chiamare', $1) returning id")
            .bind(status)
            .scalar_one()
            .await?;
        for o in [m, k] {
            q("insert into contact_log_party (contact_log_id, organization_id) values ($1, $2)")
                .bind(log)
                .bind(o)
                .exec()
                .await?;
            q("insert into task_contact (task_id, organization_id) values ($1, $2)")
                .bind(task)
                .bind(o)
                .exec()
                .await?;
        }
        let section: Uuid = q("insert into section (legal_entity_id, code, name_i18n)
                               values ($1, 'banda', '{\"it\": \"Banda\"}') returning id")
        .bind(le)
        .scalar_one()
        .await?;
        let category: Uuid = q("insert into asset_category (code, name_i18n) values ('leggii', '{\"it\": \"Leggii\"}') returning id")
            .scalar_one()
            .await?;
        let asset: Uuid = q("insert into asset (asset_category_id, section_id, code, name)
                             values ($1, $2, 'L-1', 'Leggio') returning id")
        .bind(category)
        .bind(section)
        .scalar_one()
        .await?;
        q("insert into asset_loan (kind, asset_id, organization_id, starts_on) values ('loan', $1, $2, '2026-01-01')")
            .bind(asset)
            .bind(m)
            .exec()
            .await?;
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    let cols = moved_columns(&ctx).await;
    let names: Vec<String> = cols.iter().map(|(t, c)| format!("{t}.{c}")).collect();
    assert_eq!(
        names, MOVED,
        "le colonne spostate dall'unione sono cambiate"
    );
    // ogni colonna ha un riferimento al doppione
    for (col, n) in references(tenant, &cols, m).await {
        assert!(n > 0, "nessun riferimento al doppione in {col}");
    }

    let same = call(
        &ctx,
        &ctx.a,
        &c,
        "POST",
        "/api/organizations/merge",
        Some(json!({"kept_id": kept, "merged_id": kept})),
    )
    .await;
    assert_eq!(same.status, StatusCode::BAD_REQUEST);
    // l'altro ente non unisce le organizzazioni di questo
    let foreign = call(
        &ctx,
        &ctx.b,
        &cb,
        "POST",
        "/api/organizations/merge",
        Some(json!({"kept_id": kept, "merged_id": merged})),
    )
    .await;
    assert_eq!(foreign.status, StatusCode::NOT_FOUND, "{}", foreign.body);

    let done = call(
        &ctx,
        &ctx.a,
        &c,
        "POST",
        "/api/organizations/merge",
        Some(json!({"kept_id": kept, "merged_id": merged})),
    )
    .await;
    assert_eq!(done.status, StatusCode::NO_CONTENT, "{}", done.body);

    // nessun riferimento resta al doppione, tutti passano a chi resta
    for (col, n) in references(tenant, &cols, m).await {
        assert_eq!(n, 0, "{col} punta ancora al doppione");
    }
    let after: std::collections::HashMap<String, i64> =
        references(tenant, &cols, k).await.into_iter().collect();
    for col in MOVED {
        // il socio di chi resta più quello del doppione; altrove una riga sola: la riga doppia
        // (stesso contatto, stessa cosa da fare) si toglie, la relazione fra le due sparisce
        let want = if *col == "membership.organization_id" {
            2
        } else {
            1
        };
        assert_eq!(after[*col], want, "{col}");
    }
    let (ended, between): (i64, i64) = tenancy::run(tenant, async move || {
        let ended: i64 = sql::query(
            "select count(*) from membership where organization_id = $1 and end_reason = 'merge'",
        )
        .bind(k)
        .scalar_one()
        .await?;
        let between: i64 = sql::query(
            "select count(*) from organization_relation
              where organization_id = $1 and related_organization_id = $1",
        )
        .bind(k)
        .scalar_one()
        .await?;
        Ok::<_, laravel::Error>((ended, between))
    })
    .await
    .unwrap();
    assert_eq!((ended, between), (1, 0));

    // chi resta prende i dati che non aveva; il doppione è unito e nel cestino, non ripristinabile
    let card = call(
        &ctx,
        &ctx.a,
        &c,
        "GET",
        &format!("/api/organizations/{kept}"),
        None,
    )
    .await;
    assert_eq!(card.body["email"], "bar@sport.it");
    assert_eq!(card.body["vat_number"], "IT 01234567890");
    let gone = call(
        &ctx,
        &ctx.a,
        &c,
        "GET",
        &format!("/api/organizations/{merged}"),
        None,
    )
    .await;
    assert_eq!(gone.body["merged_into_organization_id"], kept.as_str());
    assert!(gone.body["deleted_at"].is_string());
    let trash = call(&ctx, &ctx.a, &c, "GET", "/api/trash/organizations", None).await;
    assert_eq!(trash.body, json!([]));
    let restore = call(
        &ctx,
        &ctx.a,
        &c,
        "POST",
        &format!("/api/organizations/{merged}/restoration"),
        None,
    )
    .await;
    assert_eq!(restore.status, StatusCode::NOT_FOUND);
    let dups = call(
        &ctx,
        &ctx.a,
        &c,
        "GET",
        "/api/organizations/duplicates",
        None,
    )
    .await;
    assert_eq!(dups.body, json!([]));
    let again = call(
        &ctx,
        &ctx.a,
        &c,
        "POST",
        "/api/organizations/merge",
        Some(json!({"kept_id": kept, "merged_id": merged})),
    )
    .await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
}

#[laravel::test]
async fn campi_delle_organizzazioni_in_massa(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, _) = cookies(&ctx).await;
    let post = |path: &'static str, body: Value| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            let res = call(ctx, &ctx.a, &c, "POST", path, Some(body)).await;
            assert!(res.status.is_success(), "{path}: {}", res.body);
            res.body
        }
    };
    let group = post(
        "/api/custom-field-groups",
        json!({"code": "convenzioni", "name": "Convenzioni", "entity": "organization"}),
    )
    .await;
    post(
        "/api/custom-fields",
        json!({"group_id": group["id"], "key": "settore", "label": "Settore", "type": "text",
               "privacy_class": "common"}),
    )
    .await;
    let a = org(&ctx, &c, json!({"name": "Comune"})).await;
    let b = org(&ctx, &c, json!({"name": "Parrocchia"})).await;
    let preview = post(
        "/api/bulk-changes",
        json!({"entity": "organizations", "action": "set_custom", "ids": [a, b],
               "values": {"settore": "pubblico"}}),
    )
    .await;
    let change = preview["id"].as_str().unwrap().to_owned();
    let path = format!("/api/bulk-changes/{change}/run");
    let done = call(&ctx, &ctx.a, &c, "POST", &path, None).await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    let shown = call(
        &ctx,
        &ctx.a,
        &c,
        "GET",
        &format!("/api/organizations/{b}"),
        None,
    )
    .await;
    assert_eq!(
        shown.body["custom"]["settore"], "pubblico",
        "{}",
        shown.body
    );
    // un campo delle persone non vale per le organizzazioni
    let wrong = call(
        &ctx,
        &ctx.a,
        &c,
        "POST",
        "/api/bulk-changes",
        Some(
            json!({"entity": "organizations", "action": "set_archived", "ids": [a],
                    "values": {"archived": true}}),
        ),
    )
    .await;
    assert_eq!(wrong.body["error"]["code"], "bulk.action_unknown");
}
