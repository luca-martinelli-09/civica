//! Modelli di esportazione: l'elenco per l'assicurazione (iscritti con il posto) si scarica,
//! si prepara in background e arriva per email nel giorno scelto con un link che non chiede
//! l'accesso; una sola volta al giorno.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, structure};
use app::models::Enrollment;
use app::sql::{self, Fetch as _};
use app::tenancy;
use chrono::Datelike;
use laravel::db::values;
use serde_json::{Value, json};
use uuid::Uuid;

#[laravel::test]
async fn elenco_per_l_assicurazione_ogni_mese(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "nuoto", "name": "Nuoto",
        "offer_type_id": kind, "section_id": unit, "status": "published",
        "starts_on": "2026-01-01", "ends_on": "2026-12-31"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut enrollments = vec![];
    for name in ["Aldo", "Bruna", "Carlo"] {
        let p = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(
                json!({"first_name": name, "last_name": "Assicurati", "birth_date": "2014-05-05"}),
            ),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let e = ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await);
        enrollments.push(e["id"].as_str().unwrap().to_owned());
    }
    // due col posto, uno ritirato
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        for (e, status) in enrollments.iter().zip(["active", "trial", "withdrawn"]) {
            Enrollment::query()
                .filter(Enrollment::id.eq(e.parse::<Uuid>().unwrap()))
                .update_values(values! { status: status })
                .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    let today = app::tenancy::today_offline();
    // il giorno dell'invio va da 1 a 28: negli ultimi giorni del mese si prova senza l'invio
    let day = (today.day() <= 28).then_some(today.day());
    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/export-templates",
        Some(json!({"name": "x", "dataset": "nonesiste",
        "columns": ["Cognome"], "format": "xlsx"})),
    )
    .await;
    assert_eq!(bad.status, 400);
    let no_one = call(
        &ctx,
        &c,
        "POST",
        "/api/export-templates",
        Some(json!({"name": "x", "dataset": "enrolled",
        "columns": ["Cognome"], "format": "xlsx", "schedule_day": 1})),
    )
    .await;
    assert_eq!(
        no_one.status, 400,
        "l'invio programmato vuole un destinatario"
    );
    let template = ok(call(&ctx, &c, "POST", "/api/export-templates", Some(json!({
        "name": "Elenco per l'assicurazione", "dataset": "enrolled",
        "columns": ["Cognome", "Nome", "Nascita", "Attività"], "filters": {"section_id": unit, "sort": "-Nome"},
        "format": "xlsx", "schedule_day": day, "recipients": ["Polizze@Assicurazione.example"]}))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let rows = |bytes: &[u8]| app::tabular::read(bytes).unwrap();
    let now = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/export-templates/{template}/file"),
        None,
    )
    .await;
    assert_eq!(now.status, 200);
    let table = rows(&now.raw);
    assert_eq!(table.len(), 3, "intestazione e due iscritti col posto");
    let text = |c: &app::tabular::Cell| match c {
        app::tabular::Cell::Text(t) => t.clone(),
        other => format!("{other:?}"),
    };
    assert_eq!(
        table[0].iter().map(text).collect::<Vec<_>>(),
        ["Cognome", "Nome", "Nascita", "Attività"]
    );
    assert_eq!(
        text(&table[1][1]),
        "Bruna",
        "in ordine di nome, al contrario"
    );

    // in background: il worker prepara il file
    let run = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/export-templates/{template}/runs"),
        None,
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // il job accodato, eseguito qui
    app::tenancy::run(tenant, async || {
        app::actions::exports::build_run(run.parse().unwrap()).await
    })
    .await
    .unwrap();
    let overview = ok(call(&ctx, &c, "GET", "/api/exports", None).await);
    let done = overview["runs"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == run.as_str())
        .unwrap()
        .clone();
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(done["rows"], 2);
    let file = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/export-runs/{run}/file"),
        None,
    )
    .await;
    assert_eq!(rows(&file.raw).len(), 3);

    let Some(_) = day else { return };
    // l'invio del giorno: un'email con il link, una volta sola
    assert_eq!(app::actions::exports::send_scheduled().await.unwrap(), 1);
    assert_eq!(app::actions::exports::send_scheduled().await.unwrap(), 0);
    let payload = tenancy::run(tenant, async || {
        let payload: Value = sql::query(
            "select payload from message where template = 'export-ready' and recipient = 'polizze@assicurazione.example'",
        )
        .scalar_one().await?;
        Ok::<_, laravel::Error>(payload)
    })
    .await
    .unwrap();
    assert_eq!(payload["rows"], "2");
    let link = payload["secret_link"]
        .as_str()
        .unwrap_or_else(|| panic!("{payload}"));
    let path = &link[link.find("/api/").unwrap()..];
    let public = send(&ctx.app, "GET", &ctx.a, path, None, None).await;
    assert_eq!(public.status, 200, "il link funziona senza accesso");
    assert_eq!(rows(&public.raw).len(), 3);
    let wrong = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/public/exports/sbagliato",
        None,
        None,
    )
    .await;
    assert_eq!(wrong.status, 404);
}

#[laravel::test]
async fn elenchi_con_filtri_colonne_e_ordine(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    structure(&ctx, &c).await;
    for (first, last) in [
        ("Zeno", "Alberti Elenco"),
        ("Ada", "Bruni Elenco"),
        ("Bice", "Conti Elenco"),
    ] {
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(json!({"first_name": first, "last_name": last})),
        )
        .await);
    }
    let lists = ok(call(&ctx, &c, "GET", "/api/lists", None).await);
    let codes: Vec<&str> = lists
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["code"].as_str().unwrap())
        .collect();
    assert!(
        codes.contains(&"people") && codes.contains(&"movements"),
        "{codes:?}"
    );

    // ricerca in tutte le colonne, ordine per nome e solo due colonne, nell'ordine scelto
    let preview = ok(call(
        &ctx,
        &c,
        "GET",
        "/api/lists/people/preview?columns=Nome%7CCognome&sort=Nome&q=elenco",
        None,
    )
    .await);
    assert_eq!(preview["headers"], json!(["Nome", "Cognome"]));
    assert!(preview["all_headers"].as_array().unwrap().len() > 2);
    let names: Vec<&str> = preview["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r[0].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Ada", "Bice", "Zeno"]);
    // l'anteprima a pagine: la seconda riga sola, col totale di tutte
    let second = ok(call(
        &ctx,
        &c,
        "GET",
        "/api/lists/people/preview?columns=Nome&sort=Nome&q=elenco&page=2&per_page=1",
        None,
    )
    .await);
    assert_eq!(second["rows"], json!([["Bice"]]));
    assert_eq!(
        (second["total"].as_u64(), second["per_page"].as_u64()),
        (Some(3), Some(1))
    );

    // un filtro obbligatorio che manca, poi il file in Excel
    let missing = call(&ctx, &c, "GET", "/api/lists/section_revenue/preview", None).await;
    assert_eq!(missing.body["error"]["code"], "export.invalid");
    let file = call(
        &ctx,
        &c,
        "GET",
        "/api/lists/people/file?sort=-Cognome&columns=Cognome&q=elenco&format=xlsx",
        None,
    )
    .await;
    assert_eq!(file.status, 200);
    let rows = app::tabular::read(&file.raw).unwrap();
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[1][0], app::tabular::Cell::Text("Conti Elenco".into()));
}

/// La richiesta OData nella query string.
fn q(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[laravel::test]
async fn richieste_odata_con_collegamenti_e_permessi(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "nuoto", "name": "Nuoto",
        "offer_type_id": kind, "section_id": unit, "status": "published",
        "starts_on": "2026-01-01", "ends_on": "2026-12-31"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (first, birth) in [("Aldo", "2015-05-05"), ("Bruna", "1980-01-01")] {
        let p = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(json!({"first_name": first, "last_name": "Rossi Odata", "birth_date": birth})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        if first == "Aldo" {
            ok(call(
                &ctx,
                &c,
                "POST",
                &format!("/api/offers/{offer}/enrollments"),
                Some(json!({"person_id": p})),
            )
            .await);
        }
    }
    let get = async |cookie: &str, text: &str| {
        call(
            &ctx,
            cookie,
            "GET",
            &format!("/api/queries/preview?q={}", q(text)),
            None,
        )
        .await
    };

    let all = ok(get(&c, "persons?$select=firstName,age&$filter=endswith(lastName, 'Odata')&$compute=enrollments/$count as corsi&$orderby=firstName desc").await);
    assert_eq!(all["headers"], json!(["Nome", "Età", "corsi"]));
    assert_eq!(all["total"], 2);
    assert_eq!(
        all["rows"][0][0], "Bruna",
        "in ordine di nome, al contrario"
    );
    assert_eq!(all["rows"][1][2], "1", "Aldo ha un corso");
    assert_eq!(
        all["query"]["entity"], "persons",
        "la richiesta letta, per il costruttore"
    );

    let minors = ok(get(&c, "persons?$select=firstName&$filter=age lt 18 and enrollments/any(e: e/offer/code eq 'nuoto' and e/offer/section/code ne null)").await);
    assert_eq!(minors["rows"], json!([["Aldo"]]));
    let from_enrollments = ok(get(
        &c,
        "enrollments?$select=person/firstName,offer/name,status&$filter=person/lastName eq 'Rossi Odata'",
    )
    .await);
    assert_eq!(
        from_enrollments["headers"],
        json!(["Persona · Nome", "Attività · Nome", "Stato"])
    );
    assert_eq!(from_enrollments["rows"][0][0], "Aldo");
    assert_eq!(from_enrollments["rows"][0][1], "Nuoto");
    // il codice dello stato esce con la sua etichetta
    let status = from_enrollments["rows"][0][2].as_str().unwrap();
    assert!(
        !status.contains('_') && status.chars().next().unwrap().is_uppercase(),
        "{status}"
    );

    let wrong = get(&c, "persons?$select=nome").await;
    assert_eq!(wrong.status, 400);
    assert_eq!(wrong.body["error"]["code"], "query.field_unknown");
    assert!(
        wrong.body["error"]["detail"]
            .as_str()
            .unwrap()
            .contains("nome"),
        "{}",
        wrong.body
    );
    assert_eq!(get(&c, "installments?$top=5").await.status, 200);

    let file = call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/queries/file?format=xlsx&q={}",
            q("persons?$select=lastName,birthDate&$filter=firstName eq 'Aldo'")
        ),
        None,
    )
    .await;
    assert_eq!(file.status, 200);
    let rows = app::tabular::read(&file.raw).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        matches!(rows[1][1], app::tabular::Cell::Date(_)),
        "{:?}",
        rows[1]
    );

    // un modello salvato con la richiesta, le colonne sono le sue
    let saved = ok(call(&ctx, &c, "POST", "/api/export-templates", Some(json!({
        "name": "Minori", "dataset": "query", "columns": [], "format": "xlsx",
        "filters": {"q": "persons?$select=firstName&$filter=age lt 18 and endswith(lastName, 'Odata')"}}))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let file = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/export-templates/{saved}/file"),
        None,
    )
    .await;
    assert_eq!(file.status, 200);
    assert_eq!(app::tabular::read(&file.raw).unwrap().len(), 2);
    let overview = ok(call(&ctx, &c, "GET", "/api/exports", None).await);
    let template = overview["templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == saved.as_str())
        .unwrap();
    assert_eq!(template["columns"], json!(["Nome"]));

    // la segreteria vede le persone ma non i soldi: né in anteprima, né salvando un modello
    let role = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/roles",
        Some(json!({"key": "segreteria", "name": "Segreteria",
        "permissions": ["person.read", "export.manage"]})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let carla = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Carla", "last_name": "Neri", "email": "carla@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let account = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": carla})),
    )
    .await)["account_id"]
        .as_str()
        .unwrap()
        .to_owned();
    crate::common::activate(
        ctx.tenant(&ctx.a).await,
        account.parse().unwrap(),
        "password-di-carla",
    )
    .await;
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/role-assignments",
        Some(json!({"account_id": account, "role_id": role})),
    )
    .await);
    let carla = login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
        .await
        .session_cookie
        .unwrap();
    assert_eq!(
        get(
            &carla,
            "persons?$select=firstName&$filter=firstName eq 'Aldo'"
        )
        .await
        .status,
        200
    );
    assert_eq!(
        get(
            &carla,
            "persons?$compute=installments/aggregate(open with sum) as due"
        )
        .await
        .status,
        403
    );
    let catalog = ok(call(&ctx, &carla, "GET", "/api/queries/catalog", None).await);
    let names: Vec<&str> = catalog
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"persons") && !names.contains(&"payments"),
        "{names:?}"
    );
    let money = call(
        &ctx,
        &carla,
        "POST",
        "/api/export-templates",
        Some(json!({
        "name": "Rate", "dataset": "query", "columns": [], "format": "xlsx",
        "filters": {"q": "installments?$select=amount"}})),
    )
    .await;
    assert_eq!(money.status, 403);
    let model = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/export-templates",
        Some(json!({
            "name":"Solo contabilità","dataset":"query","columns":[],"format":"xlsx",
            "filters":{"q":"installments?$select=amount"}
        })),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/api/export-templates/{model}/runs");
    assert_eq!(call(&ctx, &carla, "POST", &path, None).await.status, 403);
    let run = ok(call(&ctx, &c, "POST", &path, None).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    app::tenancy::run(ctx.tenant(&ctx.a).await, async || {
        app::actions::exports::build_run(run.parse().unwrap()).await
    })
    .await
    .unwrap();
    let file = format!("/api/export-runs/{run}/file");
    assert_eq!(call(&ctx, &c, "GET", &file, None).await.status, 200);
    assert_eq!(call(&ctx, &carla, "GET", &file, None).await.status, 404);
    assert!(
        !ok(call(&ctx, &carla, "GET", "/api/exports", None).await)["runs"]
            .to_string()
            .contains(&run)
    );
    let changed = call(&ctx,&c,"PUT",&format!("/api/export-templates/{model}"),Some(json!({
        "name":"Modificato","dataset":"query","columns":[],"format":"xlsx","filters":{"q":"installments?$select=amount"}
    }))).await;
    assert!(changed.status.is_success(), "{}", changed.body);
    assert_eq!(call(&ctx, &c, "GET", &file, None).await.status, 403);
    let ledger = call(
        &ctx,
        &carla,
        "POST",
        "/api/export-templates",
        Some(json!({
        "name": "Prima nota", "dataset": "movements", "columns": ["Data"], "format": "xlsx"})),
    )
    .await;
    assert_eq!(ledger.status, 403, "un elenco di cui non ha il permesso");
}

/// Ogni elenco è una richiesta che il motore esegue, con le stesse colonne dell'elenco, e ogni
/// insieme del catalogo si interroga con tutti i suoi campi.
#[laravel::test]
async fn elenchi_e_insiemi_si_eseguono(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    structure(&ctx, &c).await;
    let run = async |text: &str| {
        let r = call(
            &ctx,
            &c,
            "GET",
            &format!("/api/queries/preview?q={}", q(text)),
            None,
        )
        .await;
        assert_eq!(r.status, 200, "{text}: {}", r.body);
        r.body
    };
    let lists = ok(call(&ctx, &c, "GET", "/api/lists", None).await);
    assert_eq!(
        lists.as_array().unwrap().len(),
        17,
        "chi amministra li ha tutti"
    );
    for l in lists.as_array().unwrap() {
        let code = l["code"].as_str().unwrap();
        let ready = run(l["q"].as_str().unwrap()).await;
        if !l["required"].as_array().unwrap().is_empty() {
            continue;
        }
        let path = format!("/api/lists/{code}/preview");
        let preview = ok(call(&ctx, &c, "GET", &path, None).await);
        assert_eq!(preview["q"], l["q"], "{code}");
        assert_eq!(preview["headers"], ready["headers"], "{code}");
        assert_eq!(preview["total"], ready["total"], "{code}");
    }
    let catalog = ok(call(&ctx, &c, "GET", "/api/queries/catalog", None).await);
    for e in catalog
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["root"] == true)
    {
        let fields: Vec<&str> = e["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["name"].as_str().unwrap())
            .collect();
        let name = e["name"].as_str().unwrap();
        run(&format!("{name}?$select={}&$search='x'", fields.join(","))).await;
    }
    // i soci coperti senza quota, con gli id per agire, in una sola richiesta
    let periods = run("membershipPeriods?$select=id,membership/id,membership/coveredUntil,membership/canVote,charge/paid,charge/paymentId&$filter=hasCharge eq false").await;
    assert_eq!(periods["headers"].as_array().unwrap().len(), 6, "{periods}");
}

/// Un'esportazione salvata col codice di un elenco diventa la richiesta che le corrisponde; chi
/// non è convertita si scarica lo stesso.
#[laravel::test]
async fn esportazioni_di_prima_diventano_richieste(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/export-templates",
        Some(
            json!({"name": "Persone", "dataset": "people", "columns": ["Email", "Cognome"],
            "filters": {"q": "x", "sort": "-Cognome"}, "format": "csv"}),
        ),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let expected = "persons?$select=email,lastName&$filter=archived eq false&$search='x'&$orderby=lastName desc,firstName";
    let saved = async || {
        let all = ok(call(&ctx, &c, "GET", "/api/exports", None).await);
        all["templates"][0].clone()
    };
    let t = saved().await;
    assert_eq!(
        (&t["dataset"], &t["filters"]["q"]),
        (&json!("query"), &json!(expected))
    );

    // com'era salvata prima
    let tenant = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        sql::query("update export_template set dataset = 'people', filters = $1")
            .bind(json!({"q": "x", "sort": "-Cognome"}))
            .exec()
            .await?;
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
    let path = format!("/api/export-templates/{id}/file");
    let before = call(&ctx, &c, "GET", &path, None).await;
    assert_eq!(before.status, 200);
    let (done, left) = tenancy::run(tenant, app::actions::exports::to_queries)
        .await
        .unwrap();
    assert_eq!((done, left.len()), (1, 0));
    let t = saved().await;
    assert_eq!(t["filters"]["q"], expected);
    assert_eq!(t["filters"]["before"]["dataset"], "people");
    let after = call(&ctx, &c, "GET", &path, None).await;
    assert_eq!(after.raw, before.raw, "lo stesso file");
}
