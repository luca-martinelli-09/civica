//! Controlli dello schema (portati da db/tests/*.sql): isolamento per ente, portata dei ruoli
//! limitati, audit, funzioni del nucleo e vincoli sui soldi. Le tabelle che sbagliano sono
//! sempre nominate nel messaggio. Le liste di eccezioni sono copie indipendenti di quelle delle
//! migrazioni: una migrazione sbagliata non può correggere il proprio controllo.

use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

/// Tabelle con `tenant_id` senza trigger `audit` generico: deve coincidere con l'elenco di 0011.
const SENZA_AUDIT: &[&str] = &[
    "announcement_recipient",
    "audit_log",
    "auth_token",
    "brand_asset",
    "config_snapshot",
    // file di passaggio, come le esportazioni: durano un giorno
    "document_bundle",
    "document_reminder",
    "domain_event",
    "export_run",
    "import_row",
    "import_run",
    "login_attempt",
    "media",
    "membership_status_change",
    "message",
    "notification_digest",
    "oauth_client",
    "oauth_token",
    // chiavi delle scritture in blocco dell'MCP: le scritture hanno il loro audit
    "mcp_call_key",
    // copia di persone e organizzazioni, già registrate (anagrafica unica, fase 1)
    "party",
    "person_merge",
    "person_not_duplicate",
    "recovery_code",
    "safeguarding_report",
    "tenant_profile",
    "unsubscribe_token",
    "webauthn_challenge",
    "webhook_delivery",
    "account_passkey",
    "cash_closing",
    "dunning_log",
    "guardian_signature",
    "oauth_grant",
    "widget_origin",
];

/// Fra quelle sopra, le tabelle che hanno comunque un trigger `audit` ridotto (0011).
const AUDIT_RIDOTTO: &[&str] = &[
    "account_passkey",
    "guardian_signature",
    "dunning_log",
    "cash_closing",
    "widget_origin",
    "oauth_grant",
];

/// Tabella e colonna della persona con la policy `reach` (0011); `contact_log` è a parte.
const REACH: &[(&str, &str)] = &[
    ("absence_notice", "person_id"),
    ("account", "person_id"),
    ("announcement_recipient", "person_id"),
    ("asset_loan", "person_id"),
    ("attendance", "person_id"),
    ("card", "person_id"),
    ("compensation_declaration", "person_id"),
    ("conduct_acceptance", "person_id"),
    ("consent", "person_id"),
    ("contact_log_party", "person_id"),
    ("contact_point", "person_id"),
    ("document_request", "person_id"),
    ("engagement", "person_id"),
    ("enrollment", "person_id"),
    ("expense_claim", "person_id"),
    ("family_signup_request", "person_id"),
    ("guardian_signature", "person_id"),
    ("injury", "person_id"),
    ("issued_document", "person_id"),
    ("loan_request", "person_id"),
    ("membership", "person_id"),
    ("membership_application", "person_id"),
    ("message", "person_id"),
    ("pass", "person_id"),
    ("payee_bank_account", "person_id"),
    ("person", "id"),
    ("person_document", "person_id"),
    ("person_note", "person_id"),
    ("person_relation", "person_id"),
    ("person_relationship", "person_id"),
    ("prepaid_account", "person_id"),
    ("standing_group_membership", "person_id"),
];

/// Funzioni del nucleo che le policy, l'audit e l'applicazione danno per esistenti.
const FUNZIONI: &[&str] = &[
    "app_tenant",
    "app_setting_uuid",
    "app_reach",
    "app_visible",
    "reach_new_person",
    "contact_log_reachable",
    "audit_redact",
    "audit_row",
    "undo_operation",
    "audit_forget_person",
    "next_document_number",
    "merge_person_refs",
];

async fn pool() -> PgPool {
    PgPool::connect(&crate::common::env("DATABASE_URL"))
        .await
        .unwrap()
}

async fn names(pool: &PgPool, sql: &str) -> Vec<String> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_all(pool)
        .await
        .unwrap()
}

/// Le tabelle di un ente: quelle con la colonna `tenant_id`.
const TABELLE_ENTE: &str = "select c.relname::text from pg_class c
    join pg_attribute a on a.attrelid = c.oid and a.attname = 'tenant_id' and not a.attisdropped
    where c.relnamespace = 'public'::regnamespace and c.relkind = 'r'";

async fn tabelle_ente(pool: &PgPool) -> Vec<String> {
    let t = names(pool, &format!("{TABELLE_ENTE} order by 1")).await;
    assert!(t.len() > 50, "poche tabelle di un ente: {t:?}");
    t
}

#[laravel::test]
async fn ogni_tabella_dell_ente_ha_rls_forzata_e_policy(app: laravel::Application) {
    crate::common::migrate(&app).await;
    let missing = names(
        &pool().await,
        &format!(
            "{TABELLE_ENTE} and not (c.relrowsecurity and c.relforcerowsecurity
               and exists (select 1 from pg_policy p where p.polrelid = c.oid and p.polname = 'tenant_isolation'))
             order by 1"
        ),
    )
    .await;
    assert!(
        missing.is_empty(),
        "tabelle di un ente senza isolamento: {missing:?}"
    );
}

#[laravel::test]
async fn le_tabelle_dei_ruoli_limitati_hanno_la_policy_reach(app: laravel::Application) {
    crate::common::migrate(&app).await;
    let pool = pool().await;
    let mut missing = vec![];
    let mut cases: Vec<(&str, String)> = REACH
        .iter()
        .map(|(t, c)| (*t, format!("app_visible({c})")))
        .collect();
    cases.push(("contact_log", "contact_log_reachable(id)".into()));
    // 0147: con condizioni loro, qui basta che la policy ci sia
    let own = names(
        &pool,
        "select t from unnest(array['charge', 'installment', 'payment', 'fiscal_document', 'invoice_draft',
             'estimate', 'document_email', 'guardianship', 'bulk_change']) t
         where not exists (select 1 from pg_policy where polrelid = ('public.' || t)::regclass
                           and polname = 'reach' and not polpermissive)",
    )
    .await;
    assert!(own.is_empty(), "tabelle senza la policy reach: {own:?}");
    for (table, expr) in cases {
        // restrictive (polpermissive falso) e con la colonna giusta
        let ok: bool = sqlx::query_scalar(
            "select exists (select 1 from pg_policy where polrelid = ('public.' || $1)::regclass
               and polname = 'reach' and not polpermissive
               and pg_get_expr(polqual, polrelid) = $2 and pg_get_expr(polwithcheck, polrelid) = $2)",
        )
        .bind(table)
        .bind(&expr)
        .fetch_one(&pool)
        .await
        .unwrap();
        if !ok {
            missing.push(format!("{table} ({expr})"));
        }
    }
    assert!(
        missing.is_empty(),
        "tabelle senza la policy reach attesa: {missing:?}"
    );
    let trigger: i64 = sqlx::query_scalar(
        "select count(*) from pg_trigger where tgrelid = 'public.person'::regclass and tgname = 'reach_new_person'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(trigger, 1, "person senza il trigger reach_new_person");
}

#[laravel::test]
async fn le_tabelle_dell_ente_hanno_il_trigger_audit(app: laravel::Application) {
    crate::common::migrate(&app).await;
    let pool = pool().await;
    let con_trigger = names(
        &pool,
        "select c.relname::text from pg_trigger t join pg_class c on c.oid = t.tgrelid
         where t.tgname = 'audit' and not t.tgisinternal and c.relnamespace = 'public'::regnamespace",
    )
    .await;
    let tutte = tabelle_ente(&pool).await;
    let missing: Vec<_> = tutte
        .iter()
        .filter(|t| !SENZA_AUDIT.contains(&t.as_str()) && !con_trigger.contains(t))
        .collect();
    assert!(
        missing.is_empty(),
        "tabelle di un ente senza trigger audit: {missing:?}"
    );
    let ridotto: Vec<_> = AUDIT_RIDOTTO
        .iter()
        .filter(|t| !con_trigger.contains(&t.to_string()))
        .collect();
    assert!(
        ridotto.is_empty(),
        "tabelle senza il trigger audit ridotto: {ridotto:?}"
    );
    // la lista delle esclusioni non deve nominare tabelle che non esistono più
    let stale: Vec<_> = SENZA_AUDIT
        .iter()
        .filter(|t| !tutte.contains(&t.to_string()))
        .collect();
    assert!(
        stale.is_empty(),
        "esclusioni dall'audit di tabelle inesistenti: {stale:?}"
    );
    // il registro e gli eventi non si modificano né si cancellano: nessun privilegio
    let privilegi = names(
        &pool,
        "select t || ':' || p from unnest(array['audit_log','domain_event']) t,
           unnest(array['UPDATE','DELETE']) p where has_table_privilege('app_user', 'public.' || t, p)",
    )
    .await;
    assert!(
        privilegi.is_empty(),
        "privilegi che non devono esserci: {privilegi:?}"
    );
}

#[laravel::test]
async fn le_funzioni_del_nucleo_esistono(app: laravel::Application) {
    crate::common::migrate(&app).await;
    let pool = pool().await;
    let present = names(
        &pool,
        "select proname::text from pg_proc where pronamespace = 'public'::regnamespace",
    )
    .await;
    let missing: Vec<_> = FUNZIONI
        .iter()
        .filter(|f| !present.contains(&f.to_string()))
        .collect();
    assert!(
        missing.is_empty(),
        "funzioni del nucleo mancanti: {missing:?}"
    );
    // le due che scavalcano la RLS sono del proprietario e con percorso fisso
    for f in ["undo_operation", "audit_forget_person"] {
        let ok: bool = sqlx::query_scalar(
            "select prosecdef and proconfig @> array['search_path=public, pg_temp'] from pg_proc
             where proname = $1 and pronamespace = 'public'::regnamespace",
        )
        .bind(f)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(ok, "{f} non è security definer con search_path fisso");
        let exec: bool = sqlx::query_scalar(
            "select has_function_privilege('app_user', ('public.' || $1)::regproc, 'execute')",
        )
        .bind(f)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(exec, "app_user non può eseguire {f}");
    }
}

/// Le funzioni `security definer` scavalcano la RLS: le esegue `app_user`, non `public`.
#[laravel::test]
async fn le_funzioni_privilegiate_non_sono_di_tutti(app: laravel::Application) {
    crate::common::migrate(&app).await;
    let pool = pool().await;
    let definer = names(
        &pool,
        "select proname::text from pg_proc
         where pronamespace = 'public'::regnamespace and prosecdef order by 1",
    )
    .await;
    assert!(
        definer.len() >= 4,
        "poche funzioni security definer: {definer:?}"
    );
    let di_tutti = names(
        &pool,
        "select p.proname::text from pg_proc p,
             aclexplode(coalesce(p.proacl, acldefault('f', p.proowner))) a
         where p.pronamespace = 'public'::regnamespace and p.prosecdef
           and a.grantee = 0 and a.privilege_type = 'EXECUTE'",
    )
    .await;
    assert!(di_tutti.is_empty(), "eseguibili da public: {di_tutti:?}");
    let negate = names(
        &pool,
        "select proname::text from pg_proc
         where pronamespace = 'public'::regnamespace and prosecdef
           and not has_function_privilege('app_user', oid, 'execute')",
    )
    .await;
    assert!(negate.is_empty(), "app_user non può eseguire: {negate:?}");
}

/// Intervalli e range: durate in interi, periodi in due colonne, IP come testo; i vincoli tengono
/// il nome di prima, e l'esclusione delle occupazioni lavora su `tsrange(starts_at, ends_at)`.
#[laravel::test]
async fn intervalli_range_e_ip_senza_tipi_speciali(app: laravel::Application) {
    crate::common::migrate(&app).await;
    let pool = pool().await;
    let special = names(
        &pool,
        "select c.relname || '.' || a.attname || ' ' || format_type(a.atttypid, a.atttypmod)
         from pg_attribute a join pg_class c on c.oid = a.attrelid
         where c.relnamespace in ('public'::regnamespace, 'platform'::regnamespace) and c.relkind = 'r' and a.attnum > 0
           and not a.attisdropped and (format_type(a.atttypid, null) in ('interval', 'inet', 'tstzrange', 'tsrange')
                                       or a.atttypid::regtype::text like '%range')",
    )
    .await;
    assert!(special.is_empty(), "colonne con tipi speciali: {special:?}");
    let constraints = names(
        &pool,
        "select conname::text from pg_constraint where conname in ('membership_type_duration_check',
            'activity_schedule_duration_check', 'assignment_duration_check', 'space_closure_period_check',
            'space_occupation_period_check', 'space_occupation_tenant_id_space_id_period_excl') order by 1",
    )
    .await;
    assert_eq!(constraints.len(), 6, "{constraints:?}");
    let excl: String = sqlx::query_scalar(
        "select pg_get_constraintdef(oid) from pg_constraint where conname = 'space_occupation_tenant_id_space_id_period_excl'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(excl.contains("tsrange(starts_at, ends_at)"), "{excl}");
}

// ── Comportamento: transazione di app_user, annullata alla fine ──

struct Tx(Transaction<'static, Postgres>);

impl Tx {
    async fn begin(pool: &PgPool, tenant: Uuid) -> Tx {
        let mut tx = Tx(pool.begin().await.unwrap());
        // i vincoli differiti sui soldi devono scattare a ogni istruzione, non al commit
        tx.exec("set constraints all immediate").await;
        tx.tenant(tenant).await;
        tx
    }
    async fn tenant(&mut self, tenant: Uuid) {
        self.set("app.tenant_id", &tenant.to_string()).await;
    }
    async fn set(&mut self, name: &str, value: &str) {
        sqlx::query("select set_config($1, $2, true)")
            .bind(name)
            .bind(value)
            .execute(&mut *self.0)
            .await
            .unwrap();
    }
    async fn exec(&mut self, sql: &str) {
        sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(&mut *self.0)
            .await
            .unwrap_or_else(|e| panic!("{sql}\n{e}"));
    }
    /// Esegue una `insert ... returning id` e dà l'id come testo, da incollare nelle istruzioni dopo.
    async fn id(&mut self, sql: &str) -> String {
        sqlx::query_scalar::<_, Uuid>(sqlx::AssertSqlSafe(sql.to_owned()))
            .fetch_one(&mut *self.0)
            .await
            .unwrap_or_else(|e| panic!("{sql}\n{e}"))
            .to_string()
    }
    /// L'espressione deve dare vero.
    async fn check(&mut self, what: &str, sql: &str) {
        let ok: Option<bool> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
            .fetch_optional(&mut *self.0)
            .await
            .unwrap_or_else(|e| panic!("{what}: {sql}\n{e}"))
            .flatten();
        assert_eq!(ok, Some(true), "FALLITO: {what}\n{sql}");
    }
    /// L'istruzione deve fallire con uno degli SQLSTATE attesi (savepoint: la transazione resta valida).
    async fn fails(&mut self, sql: &str, expected: &[&str]) {
        self.exec("savepoint atteso").await;
        let r = sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(&mut *self.0)
            .await;
        match r {
            Ok(_) => panic!("nessun errore per: {sql}"),
            Err(sqlx::Error::Database(e)) => {
                let code = e.code().unwrap_or_default().to_string();
                assert!(
                    expected.contains(&code.as_str()),
                    "atteso {expected:?} per [{sql}], ottenuto {code} ({e})"
                );
            }
            Err(e) => panic!("{sql}\n{e}"),
        }
        self.exec("rollback to savepoint atteso").await;
    }
}

async fn due_enti(owner: &PgPool) -> (Uuid, Uuid) {
    let suffix = format!("{:012x}", rand::random::<u64>() >> 16);
    let mut ids = vec![];
    for k in ["a", "b"] {
        ids.push(
            sqlx::query_scalar::<_, Uuid>(
                "insert into platform.tenant (slug, name) values ($1, $1) returning id",
            )
            .bind(format!("test-schema-{k}-{suffix}"))
            .fetch_one(owner)
            .await
            .unwrap(),
        );
    }
    (ids[0], ids[1])
}

async fn ambiente(app: &laravel::Application) -> (PgPool, Uuid, Uuid) {
    crate::common::migrate(app).await;
    let owner = PgPool::connect(&crate::common::env("OWNER_DATABASE_URL"))
        .await
        .unwrap();
    let (a, b) = due_enti(&owner).await;
    (pool().await, a, b)
}

#[laravel::test]
async fn il_nucleo_isola_gli_enti_e_protegge_i_soldi(app: laravel::Application) {
    let (pool, a, b) = ambiente(&app).await;
    let mut t = Tx::begin(&pool, a).await;

    // senza ente impostato non si vede e non si scrive nulla
    t.set("app.tenant_id", "").await;
    t.check(
        "nessuna persona visibile senza ente",
        "select count(*) = 0 from person",
    )
    .await;
    t.fails(
        "insert into person (first_name, last_name) values ('X', 'Y')",
        &["23502", "42501"],
    )
    .await;

    // ── Ente A ──
    t.tenant(a).await;
    let le_a = t
        .id("insert into legal_entity (code, name, legal_form, tax_code) values ('polisportiva', 'Polisportiva A', 'asd', '01234567890') returning id")
        .await;
    let sec_a = t
        .id(&format!("insert into section (legal_entity_id, code, name_i18n) values ('{le_a}', 'calcio', '{{\"it\": \"Calcio\", \"en\": \"Football\"}}') returning id"))
        .await;
    let sea_a = t
        .id("insert into season (code, starts_on, ends_on) values ('2026/27', '2026-09-01', '2027-08-31') returning id")
        .await;
    let parent_a = t
        .id("insert into person (first_name, last_name, tax_code) values ('Anna', 'Rossi', 'RSSNNA80A41F205X') returning id")
        .await;
    let kid1_a = t
        .id("insert into person (first_name, last_name, birth_date) values ('Luca', 'Rossi', '2015-03-02') returning id")
        .await;
    let kid2_a = t
        .id("insert into person (first_name, last_name, birth_date, birth_country) values ('Sara', 'Rossi', '2017-06-10', 'RO') returning id")
        .await;

    t.exec(&format!(
        "insert into account (person_id, email) values ('{parent_a}', 'anna@example.org')"
    ))
    .await;
    t.fails(
        &format!("insert into account (person_id, email) values ('{kid1_a}', 'ANNA@example.org')"),
        &["23505"],
    )
    .await;

    // un genitore, due figli
    t.exec(&format!("insert into guardianship (guardian_id, ward_id) values ('{parent_a}', '{kid1_a}'), ('{parent_a}', '{kid2_a}')")).await;
    t.check(
        "il genitore vede due figli",
        &format!("select count(*) = 2 from guardianship where guardian_id = '{parent_a}'"),
    )
    .await;

    let act_a = t
        .id(&format!("insert into offer (section_id, season_id, name_i18n, capacity) values ('{sec_a}', '{sea_a}', '{{\"it\": \"Under 12\"}}', 20) returning id"))
        .await;
    let enr_a = t.id(&format!("insert into enrollment (offer_id, person_id) values ('{act_a}', '{kid1_a}') returning id")).await;
    t.fails(
        &format!("insert into enrollment (offer_id, person_id) values ('{act_a}', '{kid1_a}')"),
        &["23505"],
    )
    .await;

    // libro soci: un solo rapporto attivo per persona ed entità
    t.exec(&format!("insert into membership (legal_entity_id, person_id, member_number, category, admitted_on) values ('{le_a}', '{parent_a}', 1, 'ordinario', '2026-09-01')")).await;
    t.fails(&format!("insert into membership (legal_entity_id, person_id, member_number, category, admitted_on) values ('{le_a}', '{parent_a}', 2, 'ordinario', '2026-10-01')"), &["23505"]).await;
    // dai vecchi registri: basta l'anno di ammissione; senza giorno né anno no; anno e giorno coerenti
    let old = t
        .id("insert into person (first_name, last_name) values ('Socio', 'Storico') returning id")
        .await;
    t.exec(&format!("insert into membership (legal_entity_id, person_id, member_number, category, admitted_year, member_since_year) values ('{le_a}', '{old}', 3, 'ordinario', 1987, 1985)")).await;
    t.fails(&format!("insert into membership (legal_entity_id, person_id, member_number, category) values ('{le_a}', '{old}', 4, 'ordinario')"), &["23514"]).await;
    t.fails(
        &format!("update membership set admitted_on = '1990-05-01' where person_id = '{old}'"),
        &["23514"],
    )
    .await;

    // soldi: retta 200 euro in due rate da 100
    let chg = t
        .id(&format!("insert into charge (legal_entity_id, section_id, person_id, enrollment_id, kind, description, list_amount_cents) values ('{le_a}', '{sec_a}', '{kid1_a}', '{enr_a}', 'tuition', 'Retta Under 12 2026/27', 20000) returning id"))
        .await;
    let rata1 = t.id(&format!("insert into installment (charge_id, seq, due_date, amount_cents) values ('{chg}', 1, '2026-09-30', 10000) returning id")).await;
    let rata2 = t.id(&format!("insert into installment (charge_id, seq, due_date, amount_cents) values ('{chg}', 2, '2027-01-31', 10000) returning id")).await;
    let pay1 = t
        .id(&format!("insert into payment (legal_entity_id, payer_person_id, method, amount_cents, status, received_on) values ('{le_a}', '{parent_a}', 'bank_transfer', 15000, 'succeeded', '2026-09-20') returning id"))
        .await;
    t.exec(&format!("insert into payment_allocation (payment_id, installment_id, amount_cents) values ('{pay1}', '{rata1}', 10000), ('{pay1}', '{rata2}', 5000)")).await;
    t.check(
        "rata 1 pagata",
        &format!(
            "select status = 'paid' and open_cents = 0 from installment_status where id = '{rata1}'"
        ),
    )
    .await;
    t.check("rata 2 pagata a metà", &format!("select paid_cents = 5000 and open_cents = 5000 from installment_status where id = '{rata2}'")).await;

    // pagamento allocato oltre il suo importo
    let pay2 = t.id(&format!("insert into payment (legal_entity_id, method, amount_cents, status, received_on) values ('{le_a}', 'cash', 3000, 'succeeded', '2026-10-01') returning id")).await;
    t.fails(&format!("insert into payment_allocation (payment_id, installment_id, amount_cents) values ('{pay2}', '{rata2}', 4000)"), &["23514"]).await;
    // rata coperta oltre il dovuto (5.000 già allocati su 10.000)
    let pay3 = t.id(&format!("insert into payment (legal_entity_id, method, amount_cents, status, received_on) values ('{le_a}', 'cash', 10000, 'succeeded', '2026-10-01') returning id")).await;
    t.fails(&format!("insert into payment_allocation (payment_id, installment_id, amount_cents) values ('{pay3}', '{rata2}', 6000)"), &["23514"]).await;
    // rimborso oltre l'importo non allocato
    t.fails(&format!("insert into refund (payment_id, amount_cents, refunded_on, reason) values ('{pay1}', 1, '2026-10-02', 'test')"), &["23514"]).await;
    // un pagamento in attesa non conta come pagato
    let pay4 = t.id(&format!("insert into payment (legal_entity_id, method, amount_cents, status) values ('{le_a}', 'card', 5000, 'pending') returning id")).await;
    t.exec(&format!("insert into payment_allocation (payment_id, installment_id, amount_cents) values ('{pay4}', '{rata2}', 5000)")).await;
    t.check(
        "pagamento pending non chiude la rata",
        &format!("select open_cents = 5000 from installment_status where id = '{rata2}'"),
    )
    .await;
    // se il pagamento con carta fallisce, la famiglia può ripagare la stessa rata
    t.exec(&format!(
        "update payment set status = 'failed' where id = '{pay4}'"
    ))
    .await;
    let pay5 = t.id(&format!("insert into payment (legal_entity_id, method, amount_cents, status, received_on) values ('{le_a}', 'card', 5000, 'succeeded', '2026-10-03') returning id")).await;
    t.exec(&format!("insert into payment_allocation (payment_id, installment_id, amount_cents) values ('{pay5}', '{rata2}', 5000)")).await;
    t.check(
        "rata 2 pagata dopo il tentativo fallito",
        &format!("select status = 'paid' from installment_status where id = '{rata2}'"),
    )
    .await;

    // idempotenza del webhook: stesso riferimento PSP due volte
    t.exec(&format!("insert into payment (legal_entity_id, method, amount_cents, provider, provider_ref) values ('{le_a}', 'card', 100, 'stripe', 'pi_1')")).await;
    t.fails(&format!("insert into payment (legal_entity_id, method, amount_cents, provider, provider_ref) values ('{le_a}', 'card', 100, 'stripe', 'pi_1')"), &["23505"]).await;

    // documenti fiscali: numerazione progressiva, immutabilità
    t.check(
        "prima ricevuta = 1",
        &format!("select next_document_number('{le_a}', 'receipt', '', 2026::smallint) = 1"),
    )
    .await;
    t.check(
        "seconda ricevuta = 2",
        &format!("select next_document_number('{le_a}', 'receipt', '', 2026::smallint) = 2"),
    )
    .await;
    let doc = t
        .id(&format!("insert into fiscal_document (legal_entity_id, kind, year, number, issued_on, payment_id, issuer, recipient, lines, total_cents) values ('{le_a}', 'receipt', 2026, 2, '2026-09-20', '{pay1}', '{{}}', '{{}}', '[]', 15000) returning id"))
        .await;
    t.fails(
        &format!("update fiscal_document set total_cents = 1 where id = '{doc}'"),
        &["23000"],
    )
    .await;
    t.fails(
        &format!("delete from fiscal_document where id = '{doc}'"),
        &["23000"],
    )
    .await;
    t.exec(&format!(
        "update fiscal_document set pdf_key = 'a/ricevute/2026-2.pdf' where id = '{doc}'"
    ))
    .await;
    t.check(
        "pdf_key aggiornabile",
        &format!("select pdf_key is not null from fiscal_document where id = '{doc}'"),
    )
    .await;

    // consensi e audit: solo inserimenti
    let notice = t
        .id(&format!("insert into notice (legal_entity_id, kind, version, locale, title, body) values ('{le_a}', 'privacy', '2026.1', 'it', 'Informativa', '…') returning id"))
        .await;
    let con = t.id(&format!("insert into consent (person_id, notice_id, granted, channel) values ('{kid1_a}', '{notice}', true, 'online') returning id")).await;
    t.fails(
        &format!("update consent set granted = false where id = '{con}'"),
        &["42501"],
    )
    .await;
    t.exec("insert into audit_log (action, entity) values ('create', 'person')")
        .await;
    t.fails("delete from audit_log", &["42501"]).await;

    // ── Ente B ──
    t.tenant(b).await;
    t.check(
        "B non vede le persone di A",
        "select count(*) = 0 from person",
    )
    .await;
    t.check(
        "B non vede i pagamenti di A",
        "select count(*) = 0 from payment",
    )
    .await;
    t.check(
        "B non vede la vista rate di A",
        "select count(*) = 0 from installment_status",
    )
    .await;

    // stesso CF dell'ente e stessa email in un altro ente: ammessi, sono dati separati
    t.exec("insert into legal_entity (code, name, legal_form, tax_code) values ('aps-b', 'APS B', 'aps', '01234567890')").await;
    let le_b = t.id("select id from legal_entity").await;
    let parent_b = t
        .id("insert into person (first_name, last_name) values ('Anna', 'Rossi') returning id")
        .await;
    t.exec(&format!(
        "insert into account (person_id, email) values ('{parent_b}', 'anna@example.org')"
    ))
    .await;

    // scrivere una riga per conto di A
    t.fails(
        &format!("insert into person (tenant_id, first_name, last_name) values ('{a}', 'X', 'Y')"),
        &["42501"],
    )
    .await;
    // riferire una riga di A da B (FK composita)
    t.fails(
        &format!("insert into enrollment (offer_id, person_id) values ('{act_a}', '{parent_b}')"),
        &["23503"],
    )
    .await;
    // modificare o cancellare righe di A: non tocca nulla
    t.exec(&format!(
        "update person set first_name = 'Hack' where id = '{parent_a}'"
    ))
    .await;
    t.exec(&format!(
        "delete from guardianship where guardian_id = '{parent_a}'"
    ))
    .await;
    t.tenant(a).await;
    t.check(
        "A non modificato da B",
        &format!("select first_name = 'Anna' from person where id = '{parent_a}'"),
    )
    .await;
    t.check(
        "tutele di A intatte",
        "select count(*) = 2 from guardianship",
    )
    .await;

    // contatori dei documenti separati per ente
    t.tenant(b).await;
    t.check(
        "B parte da 1",
        &format!("select next_document_number('{le_b}', 'receipt', '', 2026::smallint) = 1"),
    )
    .await;
}

#[laravel::test]
async fn l_audit_registra_chi_cosa_e_quando(app: laravel::Application) {
    let (pool, a, b) = ambiente(&app).await;
    let mut t = Tx::begin(&pool, a).await;
    t.set("app.account_id", "00000000-0000-7000-8000-0000000000c1")
        .await;
    t.set("app.operation_id", "00000000-0000-7000-8000-0000000000d1")
        .await;
    t.set("app.ip", "192.0.2.10").await;

    // inserimento
    let p = t.id("insert into person (first_name, last_name, email) values ('Marta', 'Bianchi', 'marta@esempio.it') returning id").await;
    t.check("una riga create per la persona", &format!("select count(*) = 1 from audit_log where entity = 'person' and entity_id = '{p}' and action = 'create'")).await;
    t.check("create: after completo, before vuoto", &format!("select after ->> 'first_name' = 'Marta' and before is null from audit_log where entity_id = '{p}' and action = 'create'")).await;
    t.check("contesto della richiesta registrato", &format!("select account_id = '00000000-0000-7000-8000-0000000000c1' and operation_id = '00000000-0000-7000-8000-0000000000d1' and ip = '192.0.2.10' from audit_log where entity_id = '{p}' and action = 'create'")).await;

    // modifica: solo le colonne cambiate
    t.exec(&format!(
        "update person set email = 'marta.b@esempio.it', city = 'Verona' where id = '{p}'"
    ))
    .await;
    t.check("update: solo i campi cambiati, prima e dopo", &format!("select before = '{{\"email\": \"marta@esempio.it\", \"city\": null}}'::jsonb and after = '{{\"email\": \"marta.b@esempio.it\", \"city\": \"Verona\"}}'::jsonb from audit_log where entity_id = '{p}' and action = 'update'")).await;
    // una modifica che non cambia nulla non lascia righe
    t.exec(&format!(
        "update person set email = 'marta.b@esempio.it' where id = '{p}'"
    ))
    .await;
    t.check(
        "nessuna riga per una modifica senza cambiamenti",
        &format!(
            "select count(*) = 1 from audit_log where entity_id = '{p}' and action = 'update'"
        ),
    )
    .await;

    // segreti oscurati, timestamp di uso esclusi
    let acc = t.id(&format!("insert into account (person_id, email, password_hash, status) values ('{p}', 'marta.b@esempio.it', 'segreto', 'active') returning id")).await;
    t.check("hash oscurato, segreto vuoto resta vuoto", &format!("select after ->> 'password_hash' = '[redatto]' and after -> 'totp_secret_enc' = 'null' from audit_log where entity_id = '{acc}' and action = 'create'")).await;
    t.exec(&format!(
        "update account set last_login_at = now() where id = '{acc}'"
    ))
    .await;
    t.check(
        "un accesso non è una modifica",
        &format!(
            "select count(*) = 0 from audit_log where entity_id = '{acc}' and action = 'update'"
        ),
    )
    .await;
    t.exec(&format!(
        "update account set password_hash = 'altro' where id = '{acc}'"
    ))
    .await;
    t.check("il cambio password si vede, il valore no", &format!("select before = '{{\"password_hash\": \"[redatto]\"}}' and after = '{{\"password_hash\": \"[redatto]\"}}' from audit_log where entity_id = '{acc}' and action = 'update'")).await;
    t.check("nessun valore segreto nel registro", "select count(*) = 0 from audit_log where before::text ~ '(segreto|altro)' or after::text ~ '(segreto|altro)'").await;

    // cancellazione: before completo
    t.exec(&format!("delete from account where id = '{acc}'"))
        .await;
    t.check("delete: before completo", &format!("select before ->> 'email' = 'marta.b@esempio.it' and after is null from audit_log where entity_id = '{acc}' and action = 'delete'")).await;

    // il registro non si modifica né si cancella
    t.fails("update audit_log set action = 'read'", &["42501"])
        .await;
    t.fails("delete from audit_log", &["42501"]).await;

    // eventi di dominio
    t.exec(&format!("insert into domain_event (type, subject_table, subject_id, payload) values ('person.created', 'person', '{p}', '{{\"source\": \"test\"}}')")).await;
    t.check("evento con account e operazione", &format!("select account_id = '00000000-0000-7000-8000-0000000000c1' and operation_id = '00000000-0000-7000-8000-0000000000d1' from domain_event where subject_id = '{p}'")).await;
    t.fails(
        "insert into domain_event (type, subject_table) values ('Creato', 'person')",
        &["23514"],
    )
    .await;
    t.fails("update domain_event set payload = '{}'", &["42501"])
        .await;

    // l'ente B non vede audit né eventi di A
    t.tenant(b).await;
    t.check(
        "audit di A invisibile a B",
        "select count(*) = 0 from audit_log",
    )
    .await;
    t.check(
        "eventi di A invisibili a B",
        "select count(*) = 0 from domain_event",
    )
    .await;
    t.fails(&format!("insert into domain_event (tenant_id, type, subject_table) values ('{a}', 'x.y', 'person')"), &["42501"]).await;
}

#[laravel::test]
async fn audit_forget_person_svuota_prima_e_dopo(app: laravel::Application) {
    let (pool, a, _) = ambiente(&app).await;
    let mut t = Tx::begin(&pool, a).await;
    let p = t.id("insert into person (first_name, last_name, email) values ('Marta', 'Bianchi', 'marta@esempio.it') returning id").await;
    let other = t
        .id("insert into person (first_name, last_name) values ('Luigi', 'Verdi') returning id")
        .await;
    t.exec(&format!(
        "update person set city = 'Verona' where id = '{p}'"
    ))
    .await;
    let acc = t.id(&format!("insert into account (person_id, email, password_hash) values ('{p}', 'm@esempio.it', 'x') returning id")).await;
    t.check("la persona e il suo account hanno audit con contenuto", &format!("select count(*) = 3 from audit_log where (entity_id = '{p}' or entity_id = '{acc}') and (before is not null or after is not null)")).await;
    // la funzione conta le righe svuotate: create e update della persona, create dell'account
    t.check(
        "righe dimenticate",
        &format!("select audit_forget_person('{p}') = 3"),
    )
    .await;
    t.check("prima e dopo vuoti, la riga resta", &format!("select count(*) = 3 and bool_and(before is null and after is null) from audit_log where entity_id in ('{p}', '{acc}')")).await;
    t.check("le altre persone non si toccano", &format!("select after is not null from audit_log where entity_id = '{other}' and action = 'create'")).await;
}
