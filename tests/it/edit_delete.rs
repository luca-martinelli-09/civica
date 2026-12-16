//! Ciò che si crea si modifica e si elimina: si toglie solo ciò che niente altro usa, e un 409 dice
//! cosa lo tiene. Un test per area; ogni voce ha la sua modifica, il blocco e l'eliminazione.

use crate::common::{Ctx, login, setup};
use crate::offers::{call, ok, person, structure};
use app::sql::{self, Fetch as _};
use serde_json::{Value, json};

/// L'ente di prova con la sessione di chi amministra.
struct Desk {
    ctx: Ctx,
    cookie: String,
}

impl Desk {
    async fn open(app: &laravel::Application) -> Self {
        let ctx = setup(app).await;
        let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
            .await
            .session_cookie
            .unwrap();
        Self { ctx, cookie }
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> crate::common::Resp {
        let path = format!("/api{path}");
        call(&self.ctx, &self.cookie, method, &path, body).await
    }

    async fn get(&self, path: &str) -> Value {
        ok(self.call("GET", path, None).await)
    }

    /// Crea e dà l'id.
    #[track_caller]
    fn create<'a>(&'a self, path: &'a str, body: Value) -> impl Future<Output = String> + 'a {
        let at = std::panic::Location::caller();
        async move {
            let r = self.call("POST", path, Some(body)).await;
            assert!(r.status.is_success(), "{at}: {} {}", r.status, r.body);
            r.body["id"].as_str().unwrap_or_default().to_owned()
        }
    }

    #[track_caller]
    fn edit<'a>(&'a self, path: String, body: Value) -> impl Future<Output = Value> + 'a {
        let at = std::panic::Location::caller();
        async move {
            let r = self.call("PUT", &path, Some(body)).await;
            assert!(r.status.is_success(), "{at}: {} {}", r.status, r.body);
            r.body
        }
    }

    /// Elimina: la seconda volta non c'è più.
    #[track_caller]
    fn remove(&self, path: String) -> impl Future<Output = ()> + '_ {
        let at = std::panic::Location::caller();
        async move {
            let r = self.call("DELETE", &path, None).await;
            assert_eq!(r.status, 204, "{at}: {}", r.body);
            let r = self.call("DELETE", &path, None).await;
            assert_eq!(r.status, 404, "{at}: {}", r.body);
        }
    }

    /// Il rifiuto di `method` su `path`: 409 con il codice.
    #[track_caller]
    fn blocked<'a>(
        &'a self,
        method: &'a str,
        path: String,
        body: Option<Value>,
        code: &'a str,
    ) -> impl Future<Output = ()> + 'a {
        let at = std::panic::Location::caller();
        async move {
            let r = self.call(method, &path, body).await;
            assert_eq!(
                (r.status.as_u16(), r.body["error"]["code"].as_str()),
                (409, Some(code)),
                "{at}: {}",
                r.body
            );
        }
    }

    async fn entity(&self) -> String {
        self.get("/structure").await["legal_entities"][0]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

/// L'elemento con quell'id, o null.
fn find(list: &Value, id: &str) -> Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == id)
        .cloned()
        .unwrap_or_default()
}

#[laravel::test]
async fn struttura(app: laravel::Application) {
    let d = Desk::open(&app).await;
    let (unit, offer_type) = structure(&d.ctx, &d.cookie).await;
    let entity = d.entity().await;

    // tipi di unità
    let kind = d
        .create("/unit-types", json!({"code": "gruppo", "name": "Gruppo"}))
        .await;
    d.edit(
        format!("/unit-types/{kind}"),
        json!({"code": "settore", "name": "Settore"}),
    )
    .await;
    let section = json!({"code": "judo", "name": "Judo", "legal_entity_id": entity,
        "unit_type_id": kind, "active": true});
    let judo = d.create("/units", section).await;
    d.blocked(
        "DELETE",
        format!("/unit-types/{kind}"),
        None,
        "unit_type.in_use",
    )
    .await;
    d.remove(format!("/units/{judo}")).await;
    d.remove(format!("/unit-types/{kind}")).await;
    d.blocked(
        "DELETE",
        format!("/legal-entities/{entity}"),
        None,
        "legal_entity.in_use",
    )
    .await;

    // stagioni, tipi di attività, spazi, attività
    let season = d
        .create(
            "/seasons",
            json!({"code": "2026/27", "starts_on": "2026-09-01", "ends_on": "2027-08-31", "status": "open"}),
        )
        .await;
    let offer = d
        .create(
            "/offers",
            json!({"code": "judo", "name": "Judo", "offer_type_id": offer_type, "section_id": unit,
                "season_id": season, "status": "published", "starts_on": "2026-12-01", "ends_on": "2027-01-31"}),
        )
        .await;
    d.blocked("DELETE", format!("/units/{unit}"), None, "unit.in_use")
        .await;
    d.blocked(
        "DELETE",
        format!("/seasons/{season}"),
        None,
        "season.in_use",
    )
    .await;
    d.blocked(
        "DELETE",
        format!("/offer-types/{offer_type}"),
        None,
        "offer_type.in_use",
    )
    .await;
    let space = d
        .create(
            "/spaces",
            json!({"section_id": unit, "code": "sala", "name": "Sala"}),
        )
        .await;
    let schedule = d
        .create(
            &format!("/offers/{offer}/schedules"),
            json!({"dtstart": "2026-12-01T17:00:00", "duration_minutes": 60, "space_id": space}),
        )
        .await;
    d.blocked("DELETE", format!("/spaces/{space}"), None, "space.in_use")
        .await;
    d.remove(format!("/offer-schedules/{schedule}")).await;

    // chiusure: cambia il periodo e lo spazio torna libero fuori
    let closures = format!("/spaces/{space}/closures");
    let period = |day: u8| {
        json!({"starts_at": format!("2027-03-{day:02}T00:00:00+01:00"),
            "ends_at": format!("2027-03-{:02}T00:00:00+01:00", day + 1), "reason": "Lavori"})
    };
    let closure = d.create(&closures, period(8)).await;
    d.edit(format!("/space-closures/{closure}"), period(10))
        .await;
    d.create(&closures, period(8)).await;
    let r = d.call("POST", &closures, Some(period(10))).await;
    assert_eq!(r.body["error"]["code"], "space.busy");

    // con iscritti l'attività resta, senza si toglie
    let ada = person(&d.ctx, &d.cookie, "Ada", "2000-01-01").await;
    d.create(
        &format!("/offers/{offer}/enrollments"),
        json!({"person_id": ada}),
    )
    .await;
    d.blocked("DELETE", format!("/offers/{offer}"), None, "offer.in_use")
        .await;
    let empty = d
        .create(
            "/offers",
            json!({"code": "vuota", "name": "Vuota", "offer_type_id": offer_type, "section_id": unit, "status": "draft"}),
        )
        .await;
    d.remove(format!("/offers/{empty}")).await;

    // festività
    let holiday = d
        .create(
            "/holidays",
            json!({"starts_on": "2026-12-08", "name": "Immacolata"}),
        )
        .await;
    d.edit(
        format!("/holidays/{holiday}"),
        json!({"starts_on": "2026-12-24", "ends_on": "2026-12-26", "name": "Natale"}),
    )
    .await;
    let holidays = d.get("/holidays?year=2026").await;
    assert_eq!(find(&holidays, &holiday)["ends_on"], "2026-12-26");
}

#[laravel::test]
async fn calendario_modificato(app: laravel::Application) {
    let d = Desk::open(&app).await;
    let (unit, kind) = structure(&d.ctx, &d.cookie).await;
    let today = app::tenancy::today_offline();
    let day = |n: i64| today + chrono::Duration::days(n);
    let offer = d
        .create(
            "/offers",
            json!({"code": "yoga", "name": "Yoga", "offer_type_id": kind, "section_id": unit,
                "status": "published", "starts_on": today, "ends_on": day(40)}),
        )
        .await;
    let schedule = |hour: u8| json!({"dtstart": format!("{}T{hour}:00:00", day(2)), "duration_minutes": 60, "rrule": "FREQ=DAILY;COUNT=5"});
    let id = d
        .create(&format!("/offers/{offer}/schedules"), schedule(17))
        .await;
    d.create(
        &format!("/offers/{offer}/occurrences/generation"),
        json!({}),
    )
    .await;
    let tenant = d.ctx.tenant(&d.ctx.a).await;
    let hours = || async {
        app::tenancy::run(tenant, async || {
            sql::query(
                "select extract(hour from (starts_at at time zone 'UTC') at time zone 'Europe/Rome')::int
                 from occurrence order by starts_at",
            )
            .scalar_all::<i32>()
            .await
        })
        .await
        .unwrap()
    };
    assert_eq!(hours().await, [17; 5]);
    // la prima è già registrata: resta dov'è, le altre si spostano
    app::tenancy::run(tenant, async || {
        sql::query(
            "update occurrence set state = 'held' where starts_at = (select min(starts_at) from occurrence)",
        )
        .exec()
        .await
    })
    .await
    .unwrap();
    let made = d.edit(format!("/offer-schedules/{id}"), schedule(19)).await;
    assert_eq!(made["skipped"], json!([]), "{made}");
    let after = hours().await;
    assert_eq!(after.iter().filter(|h| **h == 17).count(), 1, "{after:?}");
    assert!(after.iter().filter(|h| **h == 19).count() >= 4, "{after:?}");
}

#[laravel::test]
async fn elenchi_campi_e_ruoli(app: laravel::Application) {
    let d = Desk::open(&app).await;
    structure(&d.ctx, &d.cookie).await;
    let ada = person(&d.ctx, &d.cookie, "Ada", "2000-01-01").await;

    // un elenco usato da un campo resta, uno di sistema sempre
    let list = d
        .create(
            "/option-lists",
            json!({"code": "cinture", "name": "Cinture", "items": [{"code": "nera", "label": "Nera", "active": true}]}),
        )
        .await;
    let group = d
        .create(
            "/custom-field-groups",
            json!({"code": "sport", "name": "Sport"}),
        )
        .await;
    d.edit(
        format!("/custom-field-groups/{group}/name"),
        json!({"name": "Scheda sportiva"}),
    )
    .await;
    let field = d
        .create(
            "/custom-fields",
            json!({"group_id": group, "key": "cintura", "label": "Cintura", "type": "choice",
                "privacy_class": "common", "read_roles": [], "option_list_id": list}),
        )
        .await;
    d.blocked(
        "DELETE",
        format!("/option-lists/{list}"),
        None,
        "option_list.in_use",
    )
    .await;
    d.blocked(
        "DELETE",
        format!("/custom-field-groups/{group}"),
        None,
        "custom_field_group.in_use",
    )
    .await;

    // il campo: prima un controllo che lo nomina, poi un valore
    let check = d
        .create(
            "/consistency-checks",
            json!({"code": "cintura", "name": "Cintura", "condition":
                {"field": "custom.cintura", "op": "eq", "value": "nera"}, "params": {}}),
        )
        .await;
    d.blocked(
        "DELETE",
        format!("/custom-fields/{field}"),
        None,
        "custom_field.in_use",
    )
    .await;
    d.remove(format!("/consistency-checks/{check}")).await;
    let tenant = d.ctx.tenant(&d.ctx.a).await;
    let set = |value: Value| async move {
        app::tenancy::run(tenant, async || {
            sql::query("update person set custom = $1 where first_name = 'Ada'")
                .bind(value.clone())
                .exec()
                .await
        })
        .await
        .unwrap()
    };
    set(json!({"cintura": "nera"})).await;
    d.blocked(
        "DELETE",
        format!("/custom-fields/{field}"),
        None,
        "custom_field.in_use",
    )
    .await;
    set(json!({"cintura": null})).await;
    d.remove(format!("/custom-fields/{field}")).await;
    d.remove(format!("/custom-field-groups/{group}")).await;
    d.remove(format!("/option-lists/{list}")).await;

    // tipi di documento
    let kind = d
        .create(
            "/document-types",
            json!({"code": "patente", "name": "Patente", "has_expiry": false, "privacy_class": "common",
                "reminder_days": [], "active": true}),
        )
        .await;
    let document = d
        .create(
            &format!("/persons/{ada}/documents"),
            json!({"document_type_id": kind}),
        )
        .await;
    d.blocked(
        "DELETE",
        format!("/document-types/{kind}"),
        None,
        "document_type.in_use",
    )
    .await;
    d.call("DELETE", &format!("/documents/{document}"), None)
        .await;

    // ruoli: quello di sistema e uno assegnato restano
    let roles = d.get("/roles").await;
    let roles = roles
        .as_array()
        .cloned()
        .unwrap_or_else(|| roles["roles"].as_array().unwrap().clone());
    let system = roles.iter().find(|r| r["is_system"] == true).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = d.call("DELETE", &format!("/roles/{system}"), None).await;
    assert_eq!(r.body["error"]["code"], "role.system");
    let role = d
        .create(
            "/roles",
            json!({"key": "cassiere", "name": "Cassiere", "permissions": ["ledger.manage"]}),
        )
        .await;
    d.remove(format!("/roles/{role}")).await;
}

#[laravel::test]
async fn comunicazioni_e_modelli(app: laravel::Application) {
    let d = Desk::open(&app).await;
    structure(&d.ctx, &d.cookie).await;
    let entity = d.entity().await;

    // tipi di consenso e informative
    d.create(
        "/consent-kinds",
        json!({"code": "giornali", "name": "Giornali", "required": false}),
    )
    .await;
    let notice = |version: &str| {
        json!({"legal_entity_id": entity, "kind": "giornali", "version": version, "locale": "it",
            "title": "Foto", "body": "Testo", "guardian_signature_rule": "one"})
    };
    let draft = d.create("/notices", notice("1")).await;
    d.blocked(
        "DELETE",
        "/consent-kinds/giornali".into(),
        None,
        "consent_kind.in_use",
    )
    .await;
    d.remove(format!("/notices/{draft}")).await;
    d.remove("/consent-kinds/giornali".into()).await;
    d.blocked(
        "DELETE",
        "/consent-kinds/privacy".into(),
        None,
        "consent_kind.in_use",
    )
    .await;

    // modelli: quelli di partenza restano
    let template = json!({"code": "invito", "kind": "letter", "name": "Invito", "paper": "a4", "html": "<p>Ciao</p>"});
    ok(d.call("POST", "/document-templates", Some(template)).await);
    d.remove("/document-templates/invito".into()).await;
    d.get("/document-templates").await;
    d.blocked(
        "DELETE",
        "/document-templates/ricevuta".into(),
        None,
        "document_template.in_use",
    )
    .await;

    // esportazioni
    let export = d
        .create(
            "/export-templates",
            json!({"name": "Elenco", "dataset": "enrolled", "columns": ["Cognome"], "format": "xlsx"}),
        )
        .await;
    d.remove(format!("/export-templates/{export}")).await;

    // codice di condotta: si corregge finché nessuno l'ha accettato
    let code =
        |title: &str| json!({"title": title, "body": "Rispetto e ascolto.", "renew_months": 12});
    let conduct = d
        .create(
            &format!("/legal-entities/{entity}/conduct-codes"),
            code("Codice"),
        )
        .await;
    d.edit(format!("/conduct-codes/{conduct}"), code("Codice etico"))
        .await;
    let ada = person(&d.ctx, &d.cookie, "Ada", "2000-01-01").await;
    ok(d.call(
        "POST",
        &format!("/persons/{ada}/conduct-acceptance"),
        Some(json!({"conduct_code_id": conduct})),
    )
    .await);
    for (method, body) in [("PUT", Some(code("Tardi"))), ("DELETE", None)] {
        d.blocked(
            method,
            format!("/conduct-codes/{conduct}"),
            body,
            "conduct_code.in_use",
        )
        .await;
    }
}

#[laravel::test]
async fn persone_gruppi_e_organi(app: laravel::Application) {
    let d = Desk::open(&app).await;
    let (unit, _) = structure(&d.ctx, &d.cookie).await;
    let entity = d.entity().await;
    let ada = person(&d.ctx, &d.cookie, "Ada", "2012-01-01").await;
    let bea = person(&d.ctx, &d.cookie, "Bea", "1980-01-01").await;

    // relazioni e il loro tipo
    let kind = |target: &str| json!({"code": "delega", "name": "Delega", "target": target, "active": true});
    let delega = d.create("/relation-types", kind("person")).await;
    let relation = d
        .create(
            "/person-relations",
            json!({"relation_type_id": delega, "person_id": ada, "related_person_id": bea}),
        )
        .await;
    d.edit(format!("/relation-types/{delega}"), kind("person"))
        .await;
    d.blocked(
        "PUT",
        format!("/relation-types/{delega}"),
        Some(kind("organization")),
        "relation_type.in_use",
    )
    .await;
    let path = format!("/person-relations/{relation}");
    d.edit(
        path.clone(),
        json!({"role": "Zia", "valid_from": "2026-01-01", "valid_to": "2026-06-30"}),
    )
    .await;
    let bad = json!({"valid_from": "2026-02-01", "valid_to": "2026-01-01"});
    let r = d.call("PUT", &path, Some(bad)).await;
    assert_eq!(r.body["error"]["code"], "structure.dates_invalid");
    d.blocked(
        "DELETE",
        format!("/relation-types/{delega}"),
        None,
        "relation_type.in_use",
    )
    .await;
    d.remove(path).await;
    d.remove(format!("/relation-types/{delega}")).await;

    // rapporti: l'età minima vale anche anticipando l'inizio
    let atleta = d
        .create(
            "/relationship-types",
            json!({"code": "atleta", "name": "Atleta", "min_age": 14, "active": true}),
        )
        .await;
    let rapporto = d
        .create(
            "/person-relationships",
            json!({"relationship_type_id": atleta, "person_id": ada, "valid_from": "2026-03-01"}),
        )
        .await;
    let path = format!("/person-relationships/{rapporto}");
    d.edit(
        path.clone(),
        json!({"section_id": unit, "valid_from": "2026-04-01", "note": "Agonista"}),
    )
    .await;
    let r = d
        .call("PUT", &path, Some(json!({"valid_from": "2025-01-01"})))
        .await;
    assert_eq!(r.body["error"]["code"], "relationship.too_young");
    d.blocked(
        "DELETE",
        format!("/relationship-types/{atleta}"),
        None,
        "relationship_type.in_use",
    )
    .await;
    d.remove(path).await;
    d.remove(format!("/relationship-types/{atleta}")).await;

    // gruppi
    let group = d
        .create(
            "/standing-groups",
            json!({"code": "coro", "name": "Coro", "section_id": unit}),
        )
        .await;
    ok(d.call(
        "POST",
        &format!("/standing-groups/{group}/members"),
        Some(json!({"person_id": ada})),
    )
    .await);
    let tenant = d.ctx.tenant(&d.ctx.a).await;
    let member: uuid::Uuid = app::tenancy::run(tenant, async || {
        sql::query("select id from standing_group_membership")
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    d.edit(
        format!("/standing-group-members/{member}"),
        json!({"valid_from": "2026-01-10", "valid_to": "2026-02-10"}),
    )
    .await;
    d.blocked(
        "DELETE",
        format!("/standing-groups/{group}"),
        None,
        "standing_group.in_use",
    )
    .await;
    d.remove(format!("/standing-group-members/{member}")).await;
    d.remove(format!("/standing-groups/{group}")).await;

    // organi e cariche
    let board = ok(d
        .call(
            "PUT",
            "/bodies",
            Some(json!({"code": "cd", "name": "Direttivo", "body_type": "board", "legal_entity_id": entity})),
        )
        .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let office = |person: &str, role: &str| json!({"body_id": board, "person_id": person, "role": role, "starts_on": "2026-01-01"});
    let seat = d.create("/offices", office(&bea, "president")).await;
    d.edit(format!("/offices/{seat}"), office(&bea, "councillor"))
        .await;
    let bodies = d.get("/bodies").await;
    assert_eq!(bodies[0]["offices"][0]["role"], "councillor", "{bodies}");
    d.blocked("DELETE", format!("/bodies/{board}"), None, "body.in_use")
        .await;
    d.remove(format!("/offices/{seat}")).await;
    d.remove(format!("/bodies/{board}")).await;
}

#[laravel::test]
async fn organizzazioni_in_relazione(app: laravel::Application) {
    let d = Desk::open(&app).await;
    let comune = d
        .create("/organizations", json!({"name": "Comune di Sona"}))
        .await;
    let scuola = d.create("/organizations", json!({"name": "Scuola"})).await;
    let patrocinio = d
        .create(
            "/relation-types",
            json!({"code": "patrocinio", "name": "Patrocinio", "source": "organization",
                "target": "organization", "active": true}),
        )
        .await;
    let relation = d
        .create(
            "/organization-relations",
            json!({"relation_type_id": patrocinio, "organization_id": comune,
                "related_organization_id": scuola}),
        )
        .await;
    let path = format!("/organization-relations/{relation}");
    let listed = async || {
        let list = d.get(&format!("/organizations/{comune}/relations")).await;
        find(&list, &relation)
    };

    d.edit(
        path.clone(),
        json!({"role": "Assessorato", "valid_from": "2026-01-01", "valid_to": "2026-06-30",
            "note": "Delibera 4"}),
    )
    .await;
    let saved = listed().await;
    assert_eq!(saved["role"], "Assessorato");
    assert_eq!(saved["valid_to"], "2026-06-30");
    let bad = json!({"valid_from": "2026-02-01", "valid_to": "2026-01-01"});
    let r = d.call("PUT", &path, Some(bad)).await;
    assert_eq!(r.body["error"]["code"], "structure.dates_invalid");

    let kind = format!("/relation-types/{patrocinio}");
    d.blocked("DELETE", kind.clone(), None, "relation_type.in_use")
        .await;
    d.remove(path).await;
    assert!(listed().await.is_null());
    d.remove(kind).await;
}

#[laravel::test]
async fn tipi_di_socio(app: laravel::Application) {
    let d = Desk::open(&app).await;
    structure(&d.ctx, &d.cookie).await;
    let entity = d.entity().await;
    let kind = |name: &str| {
        json!({"legal_entity_id": entity, "code": "amico", "name": name, "period_kind": "rolling",
            "duration_months": 12, "admission_mode": "delegated",
            "categories": [{"code": "ordinario", "name": "Ordinario"}]})
    };
    let id = d.create("/membership-types", kind("Amico")).await;
    let path = format!("/membership-types/{id}");
    d.edit(path.clone(), kind("Sostenitore")).await;
    let listed = find(&d.get("/membership-types").await, &id);
    assert_eq!(listed["name"], "Sostenitore");

    let ada = person(&d.ctx, &d.cookie, "Ada", "1990-01-01").await;
    d.create(
        "/memberships",
        json!({"legal_entity_id": entity, "party_id": ada, "membership_type_id": id,
            "category": "ordinario", "admitted_on": "2026-01-01"}),
    )
    .await;
    d.blocked("DELETE", path, None, "membership_type.in_use")
        .await;

    let free = d
        .create("/membership-types", {
            let mut other = kind("Di prova");
            other["code"] = json!("prova");
            other
        })
        .await;
    d.remove(format!("/membership-types/{free}")).await;
    assert!(find(&d.get("/membership-types").await, &free).is_null());
}

#[laravel::test]
async fn webhook_con_le_sue_consegne(app: laravel::Application) {
    let d = Desk::open(&app).await;
    let hook = |name: &str| json!({"name": name, "event_type": "booking.cancelled", "url": "http://127.0.0.1:9/prova"});
    let id = d.create("/webhooks", hook("Luci")).await;
    let path = format!("/webhooks/{id}");
    d.edit(path.clone(), hook("Luci della palestra")).await;
    d.create(&format!("{path}/tests"), json!({})).await;
    let page = d.get("/webhooks").await;
    assert_eq!(
        find(&page["subscriptions"], &id)["name"],
        "Luci della palestra"
    );
    assert_eq!(page["deliveries"].as_array().unwrap().len(), 1);

    d.remove(path).await;
    let page = d.get("/webhooks").await;
    assert_eq!(page["subscriptions"], json!([]));
    assert_eq!(page["deliveries"], json!([]));
}

#[laravel::test]
async fn contabilita_e_pratiche(app: laravel::Application) {
    let d = Desk::open(&app).await;
    structure(&d.ctx, &d.cookie).await;
    let entity = d.entity().await;
    let bea = person(&d.ctx, &d.cookie, "Bea", "1980-01-01").await;

    let center = d
        .create("/cost-centers", json!({"kind": "event", "name": "Sagra"}))
        .await;
    let tag = d.create("/tags", json!({"name": "Sede"})).await;
    let bank = d
        .create(
            "/cash-accounts",
            json!({"legal_entity_id": entity, "kind": "bank", "name": "Banca", "methods": ["bank_transfer"]}),
        )
        .await;
    let expense = d
        .create(
            "/expenses",
            json!({"cash_account_id": bank, "supplier": "Rossi", "description": "Viti", "amount_cents": 800,
                "paid_on": "2026-03-01", "cost_center_id": center, "tag_ids": [tag]}),
        )
        .await;
    d.edit(
        format!("/cost-centers/{center}"),
        json!({"kind": "event", "name": "Sagra 2026", "closed_on": "2026-12-31"}),
    )
    .await;
    for (path, code) in [
        (format!("/cost-centers/{center}"), "cost_center.in_use"),
        (format!("/tags/{tag}"), "tag.in_use"),
        (format!("/cash-accounts/{bank}"), "cash_account.in_use"),
    ] {
        d.blocked("DELETE", path, None, code).await;
    }
    ok(d.call("DELETE", &format!("/expenses/{expense}"), None)
        .await);
    d.remove(format!("/cost-centers/{center}")).await;
    d.remove(format!("/tags/{tag}")).await;
    d.remove(format!("/cash-accounts/{bank}")).await;

    // preventivi: solo quelli aperti
    let estimate = json!({"legal_entity_id": entity, "party_id": bea, "issued_on": "2026-11-03",
        "lines": [{"description": "Corso", "unit_cents": 5000, "vat_rate": 22}]});
    let open = d.create("/estimates", estimate.clone()).await;
    d.remove(format!("/estimates/{open}")).await;
    let closed = d.create("/estimates", estimate).await;
    let tenant = d.ctx.tenant(&d.ctx.a).await;
    app::tenancy::run(tenant, async || {
        sql::query("update estimate set status = 'rejected'")
            .exec()
            .await
    })
    .await
    .unwrap();
    d.blocked(
        "DELETE",
        format!("/estimates/{closed}"),
        None,
        "estimate.in_use",
    )
    .await;

    let kind = d.get("/practice-types").await[0]["id"].clone();
    let practice = d
        .create(
            "/practices",
            json!({"practice_type_id": kind, "legal_entity_id": entity, "party_id": bea, "title": "Contributo"}),
        )
        .await;
    d.remove(format!("/practices/{practice}")).await;
    let r = d.call("GET", &format!("/practices/{practice}"), None).await;
    assert_eq!(r.status, 404);
}

#[laravel::test]
async fn progetti_e_inventario(app: laravel::Application) {
    let d = Desk::open(&app).await;
    let (unit, _) = structure(&d.ctx, &d.cookie).await;
    let bea = person(&d.ctx, &d.cookie, "Bea", "1980-01-01").await;

    let project = d.create("/projects", json!({"name": "Festa"})).await;
    d.remove(format!("/projects/{project}")).await;

    ok(d.call(
        "PUT",
        "/asset-categories",
        Some(json!({"code": "sedie", "name": "Sedie", "mode": "item"})),
    )
    .await);
    let asset = json!({"name": "Sedia", "category": "sedie", "section_id": unit, "status": "available",
        "condition": "good", "location": "Sala"});
    let chair = d.create("/assets", asset.clone()).await;
    let upkeep =
        |next: &str| json!({"done_on": "2026-01-10", "provider": "Bianchi", "next_due": next});
    let done = d
        .create(
            &format!("/assets/{chair}/maintenance"),
            upkeep("2027-01-10"),
        )
        .await;
    d.edit(format!("/asset-maintenance/{done}"), upkeep("2027-02-10"))
        .await;
    d.remove(format!("/asset-maintenance/{done}")).await;
    d.remove(format!("/assets/{chair}")).await;
    let lent = d.create("/assets", asset).await;
    d.create(
        "/asset-loans",
        json!({"asset_id": lent, "person_id": bea, "kind": "free_loan", "starts_on": "2026-01-10"}),
    )
    .await;
    d.blocked("DELETE", format!("/assets/{lent}"), None, "asset.in_use")
        .await;

    let round = |place: &str| json!({"location": place});
    let session = d.create("/inventory-sessions", round("Sala")).await;
    d.edit(format!("/inventory-sessions/{session}"), round("Palco"))
        .await;
    d.remove(format!("/inventory-sessions/{session}")).await;
}

#[laravel::test]
async fn senza_permesso_niente(app: laravel::Application) {
    let d = Desk::open(&app).await;
    structure(&d.ctx, &d.cookie).await;
    let bea = person(&d.ctx, &d.cookie, "Bea", "1980-01-01").await;
    ok(d.call(
        "PUT",
        &format!("/persons/{bea}"),
        Some(json!({"first_name": "Bea", "last_name": "Grest", "email": "bea@example.org"})),
    )
    .await);
    let guest = crate::portal::account_for(&d.ctx, &d.cookie, &bea, "bea@example.org").await;
    let id = uuid::Uuid::nil();
    for path in [
        "seasons",
        "spaces",
        "units",
        "unit-types",
        "offer-types",
        "relationship-types",
        "relation-types",
        "document-types",
        "legal-entities",
        "option-lists",
        "custom-fields",
        "custom-field-groups",
        "consistency-checks",
        "webhooks",
        "membership-types",
        "export-templates",
        "conduct-codes",
        "standing-groups",
        "standing-group-members",
        "person-relations",
        "organization-relations",
        "person-relationships",
        "bodies",
        "tags",
        "cost-centers",
        "cash-accounts",
        "practices",
        "offers",
        "projects",
        "assets",
        "asset-maintenance",
    ] {
        let path = format!("/api/{path}/{id}");
        let r = call(&d.ctx, &guest, "DELETE", &path, None).await;
        assert_eq!(r.status, 403, "{path}: {}", r.body);
    }
    for path in ["consent-kinds/privacy", "document-templates/ricevuta"] {
        let r = call(&d.ctx, &guest, "DELETE", &format!("/api/{path}"), None).await;
        assert_eq!(r.status, 403, "{path}: {}", r.body);
    }
}
