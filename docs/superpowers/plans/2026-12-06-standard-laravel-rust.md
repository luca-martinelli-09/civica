# Standard di Laravel Rust — piano di realizzazione

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bring the codebase to the Laravel Rust standard:
- no `.sql` migration files;
- the schema builder everywhere, with SQL inside the `.rs` files only for database security and the constraints the user chose to keep;
- standard column types;
- seeders, factories, and SQL tests ported to Rust.

**Architecture:** Two phases, so meaning changes and mechanical rewrites never happen in the same task.
- **Phase A** changes the column types while they still live in the `.sql` files, and adapts the code. The full suite is the safety net.
- **Phase B** rewrites one migration at a time with the builder. The schema built from scratch must match the Phase A baseline, checked with `ops/schema-dump.sh`.
- Seeders, factories, and cleanup come after.
- The dev DB `gestionale` gets one conversion script at the end, applied with the user's approval.

**Tech Stack:** Laravel Rust 0.1.4 (`tx.schema()`, `#[seeder]`, `#[factory]`), PostgreSQL 18 with FORCE RLS, sqlx 0.9 only where it remains, SvelteKit (unchanged).

**Spec:** `docs/superpowers/specs/2026-12-06-standard-laravel-rust-design.md` (inventory: `docs/audit-standard-laravel-rust.md`).

## Global Constraints

- **Contract.** `ops/cargo.sh run -q -- openapi` must stay byte-identical to `web/src/lib/api/openapi.json`. There is one exception: the format field of exported files (Task 5), if it shows up in the contract. In that case run `npm --prefix web run gen:api`.
- **What stays SQL.** Inside the `.rs` files, as `tx.query(..).statement()`, only these stay SQL:
  - schema `platform`, extensions, default privileges;
  - the functions used by RLS, policies, and audit, and the `do` blocks for RLS/`tenant_isolation`/`reach`/`audit`;
  - `grant`/`revoke`;
  - partial unique indexes and `nulls not distinct`;
  - exclusion constraints (`tsrange`);
  - constraint triggers;
  - the `installment_status` view;
  - foreign keys with `on delete set null (column)`.

  Everything else uses the builder.
- **Names.**
  - Constraint and index names do not change: pass `.name(..)` and the `check` name every time.
  - The one exception is the 4 primary keys `activity*_pkey` on the `offer*` tables. The builder cannot name primary keys.
  - Migration file names (`0001_piattaforma.rs` …) do not change.
- **Types.** Instants become `timestamp` holding UTC. Columns in Italian local time become the builder's `date_time` (`dtstart` in 0004/0007; `exdates` becomes `jsonb`). Arrays become `jsonb`. `inet` becomes text (`ip_address`). `interval` becomes integers with the unit in the name. `tstzrange` becomes `starts_at`/`ends_at`.
- **No `timestamps()` from the builder** where `created_at` is `not null`.
- **Time zone.** The tenant transaction no longer sets `timezone = 'Europe/Rome'`. The Italian day is computed explicitly, with `tenancy::today()` or `(now() at time zone 'Europe/Rome')::date`. On a `timestamp` column, the Italian local time is `(col at time zone 'UTC') at time zone 'Europe/Rome'`.
- **Databases.**
  - Never touch `gestionale` (real data from `banda-sona`). Tasks 1–13 work only on `gestionale_test` and `gestionale_schema`, which are disposable.
  - Recreate `gestionale_test` as before: drop/create, `grant create on database … to app_owner`, `alter schema public owner to app_owner`.
- **Migrations are edited in place**, with no removal migrations.
- **Conventions.**
  - Read the docs for the installed version before using a framework API (`.agents/skills/writing-laravel-rust-apps/scripts/docs-path.sh`), and the rules in `AGENTS.md`.
  - Comments and commits in Italian, conventional commits.
- **Checks for every task:**
  - `ENV_FILE=.env.testing ops/cargo.sh test`, the full suite;
  - `ops/cargo.sh clippy --all-targets -- -D warnings`;
  - `ops/cargo.sh fmt --check`;
  - the contract diff;
  - `npm --prefix web run check` when the web changes.

## Review Focus

1. **An event at 23:30 Italian time on 31 December, and on the daylight-saving change days.** Deadlines, the day's attendance, and invoices fall on the Italian day, not the UTC day. A test with "now" fixed at 23:30 Rome time in Task 2.
2. **Weekly lessons across the daylight-saving change.** The lesson keeps 18:00 Italian time on both sides. A test in Task 2.
3. **A backup file or config export in the old format.** It fails with a clear error and never shifts the times. A test in Task 5.
4. **A constraint violation after the builder rewrite** (duplicate, broken foreign key, failed check). It returns the same API error code as before. Covered by the existing suite. Task 6 adds a test that counts the constraint names `sql::constraint` expects and finds them in the catalog.
5. **A tenant table created by the builder without RLS or audit.** The catalog test in Task 1 fails on any table with `tenant_id` that lacks FORCE RLS, the `tenant_isolation` policy, or the `audit` trigger. The only exceptions are the tables listed in 0011.

---

### Task 1: I test SQL in Rust e lo strumento di confronto dello schema

**Files:**
- Create: `tests/it/schema.rs`, which ports the checks of `db/tests/rls_test.sql`, `nucleo_test.sql`, and `audit_test.sql` by reading `pg_class`, `pg_policy`, `pg_trigger`, and `pg_proc` through `crate::common`.
- Create: `ops/schema-dump.sh`.
- Modify: `tests/it/main.rs`, `.github/workflows/ci.yml` (remove the `db` job).
- Delete: `db/test.sh`, `db/tests/`.

**Interfaces:**
- Produces: `ops/schema-dump.sh`. It recreates the `gestionale_schema` database the same way as `gestionale_test`, runs `migrate --force --database owner` on it with an env file derived from `.env.testing`, and prints `pg_dump --schema-only` to stdout. Comments, blank lines, and the `\restrict` lines are stripped; the order is kept. Phase B and Task 13 depend on it.

- [ ] **Step 1:** Port every check from the three `.sql` files into `#[laravel::test]` tests in `tests/it/schema.rs`, one test per group:
  - FORCE RLS plus `tenant_isolation` on every table with `tenant_id`, except those listed in 0011;
  - `reach` on the tables in the 0011 list;
  - an `audit` trigger on every tenant table except the excluded ones;
  - the core functions;
  - `audit_forget_person`.

  Each check must say *which* table fails.
- [ ] **Step 2:** Make one check go red on purpose: temporarily remove a table from the 0011 loop and see the test fail with its name. Restore it.
- [ ] **Step 3:** Write `ops/schema-dump.sh`, then save `ops/schema-dump.sh > .superpowers/sdd/schema/baseline-0.sql` (git-ignored).
- [ ] **Step 4:** Remove `db/test.sh`, `db/tests/`, and the CI `db` job. Run the global checks.
- [ ] **Step 5: commit** `test: controlli dello schema in Rust e confronto dello schema`

### Task 2: Date in UTC

**Files:**
- Modify:
  - the `timestamptz` columns in `database/migrations/0001…0011.sql`;
  - `src/tenancy.rs`, removing `set_config('timezone', 'Europe/Rome', true)` in both places;
  - the SQL in `src/` that works with dates;
  - the 38 row structs that decode `DateTime<Utc>` with sqlx/`sql::query`;
  - `src/support/time.rs`.
- Test: `tests/it/registro.rs`, `tests/it/soci.rs`, a new `tests/it/fuso.rs`.

**Interfaces:**
- Produces: `support::time::utc(NaiveDateTime) -> DateTime<Utc>`, or whatever name you choose, used by the row structs. Defaults become `db::raw!`-equivalent in SQL: `(now() at time zone 'utc')`.

- [ ] **Step 1: tests first.** Create `tests/it/fuso.rs`:
  - (a) a deadline due "today" with now fixed at 23:30 Rome time on 31/12 (22:30 UTC): it is still on the 31st;
  - (b) a weekly lesson at 18:00 created on 20/03 and generated on 03/04, after the daylight-saving change: it stays at 18:00 Italian time;
  - (c) a `created_at` written by `now()` and one written by Laravel: they compare in the same zone.

  Use the existing way of freezing time, or explain in the report if there is none. Run the tests: (c) must fail before the change if the current setup already shows it; otherwise note that they are regression guards.
- [ ] **Step 2:**
  - `timestamptz` → `timestamp`.
  - `dtstart` → `timestamp` with the comment "ora locale Europe/Rome", as it is now. It will become `date_time` in phase B.
  - Defaults `now()` → `(now() at time zone 'utc')`.
- [ ] **Step 3:**
  - Remove the Rome timezone from `tenancy`.
  - Review every date expression in the SQL of `src/`: `now()`, `current_date`, `::date`, `at time zone`, `date_trunc`, `extract`, `make_interval`. Start from `checkin.rs:33`, `register.rs:183/236`, `holidays.rs:22`, `booking_flow.rs:643`, the trigger at `0005:552`, `membership.rs:96`, `price_rules.rs:160`, `asset_loans.rs:380`.
  - List in the report every file you touched.
- [ ] **Step 4:** Move the row structs from `DateTime<Utc>` to the decoding of `timestamp`.
- [ ] **Step 5:** Run the global checks. The contract must not change: the JSON stays UTC with a `Z`.
- [ ] **Step 6: commit** `refactor: date in UTC come lo standard di Laravel`

### Task 3: Array in jsonb

**Files:**
- Modify: the array columns in the 27 tables of the `.sql` files; the models with `Vec<T>` fields on those columns (`db::Json<Vec<T>>`); the SQL in `src/` that uses those columns with `any`, `unnest`, `@>`, `array_agg` into columns, `array_length`, `cardinality`.

  Bound parameters (`= any($1)` with a Rust array) stay as they are: they are not columns.
- Test: the existing suite. Add a test only where a column had no test reading or writing it; list them in the report.

- [ ] **Step 1:** Inventory the array columns and the code that uses them, in the report.
- [ ] **Step 2:** Columns become `jsonb` with the same default, e.g. `'{}'` → `'[]'::jsonb`. Constraints on the arrays (cardinality, values) become `check` constraints on `jsonb`.
- [ ] **Step 3:** Adapt the models and the SQL. Run the global checks.
- [ ] **Step 4: commit** `refactor: array come jsonb`

### Task 4: Intervalli, range e indirizzi IP

**Files:**
- Modify:
  - `membership_type.duration` → `duration_months integer` (0004:14). The API already exposes `duration_months`.
  - The offsets of `membership_status_rule` → `…_months` + `…_days`.
  - `assignment.duration` → `duration_minutes` (0007:88).
  - The `tstzrange` columns in 0006 → `starts_at`/`ends_at`, and the exclusion constraint of 0007:35 → `tsrange`.
  - `inet` → `text`.
  - `config_io.rs` (`start_offset`/`end_offset`, 673 and 1163); `membership.rs:108`; `membership_types.rs`; `membership_status_rules.rs`.
- Test: the existing tests for memberships, status rules, assignments, and bookings. Add one for overlapping bookings refused after the range change, if missing.

- [ ] **Step 1:** Write the missing test, or confirm the existing one.
- [ ] **Step 2:** Change the columns and the code. Run the global checks.
- [ ] **Step 3: commit** `refactor: intervalli in interi, range in due colonne, IP come testo`

### Task 5: Formato dei file esportati

**Files:**
- Modify: `src/backup.rs` (export 100, restore 184/224), `src/http/handlers/person_data_exports.rs:25`, `tenant_exports.rs:23`, `src/config_io.rs` (export/import), `src/error.rs`, `web/messages/*.json`.
- Test: `tests/it/backup.rs`, `tests/it/import_export.rs`.

**Interfaces:**
- Produces: a top-level `"format": 2` field in tenant backup files and in config exports. Import and restore reject a missing field or a different value with the error codes `backup.format_obsolete` and `config.format_obsolete`, with it/en/de texts.

- [ ] **Step 1: test first.** Restoring an old-format backup (a `timestamptz` timestamp with an offset, no `format`) and importing an old config give 400 with the code above, and change nothing. Run it red.
- [ ] **Step 2:** Implement. Run the global checks. Regenerate the contract if the field shows up there.
- [ ] **Step 3:** `ops/schema-dump.sh > .superpowers/sdd/schema/baseline-A.sql`. This is the schema Phase B must reproduce.
- [ ] **Step 4: commit** `feat: versione del formato nei backup e nelle esportazioni, rifiuto dei file vecchi`

### Task 6: Builder — 0001 piattaforma e 0002 ente e accessi

**Files:**
- Modify: `database/migrations/0001_piattaforma.rs`, `0002_ente_e_accessi.rs`.
- Delete: `0001_piattaforma.sql`, `0002_ente_e_accessi.sql`.
- Test: create `tests/it/vincoli.rs`. It collects the constraint names that `src/sql.rs` and `src/error.rs` map to API codes, and checks that each exists in `pg_constraint`/`pg_indexes`. It covers review focus 4 for every later task.

**Interfaces:**
- Produces the pattern every later Phase B task follows:
  - a `migrate(tx)` that calls `tx.schema().create(..)` with `.name(..)` on every index, FK, and check;
  - `tx.query(SQL).statement()` only for what the Global Constraints allow;
  - the Italian comments as Rust comments.
- The reference data of 0001 (20 rows) stays in the migration, through the query builder (`db::table(..).insert`), which is standard per seeding.md.

- [ ] **Step 1:** Write `tests/it/vincoli.rs` and run it green on the current schema.
- [ ] **Step 2:** Confirm that the builder creates `platform.*` tables with the schema in the name. The inventory says it works but is undocumented. If it doesn't, stop and report.
- [ ] **Step 3:** Rewrite 0001 and 0002.
- [ ] **Step 4:** `diff <(ops/schema-dump.sh) .superpowers/sdd/schema/baseline-A.sql`. Expect no differences except column order inside a table, and write down any other difference with its reason. Run the global checks.
- [ ] **Step 5: commit** `refactor: migrazioni 0001 e 0002 con lo schema builder`

### Task 7: Builder — 0003 persone

Same as Task 6 for `0003_persone.rs`: delete `.sql`, run the schema diff against `baseline-A`, run the global checks. Commit `refactor: migrazione 0003 con lo schema builder`.

### Task 8: Builder — 0004 soci e offerte

Same as Task 6.
- `dtstart` becomes `date_time` (local time). Update baseline-A for that column only, and state it in the report.
- The 4 `activity*_pkey` keys take the default name. Accept the difference in the diff.

Commit `refactor: migrazione 0004 con lo schema builder`.

### Task 9: Builder — 0005 economia

Same as Task 6. The constraint triggers and the `installment_status` view stay SQL. Commit `refactor: migrazione 0005 con lo schema builder`.

### Task 10: Builder — 0006 spazi e 0007 attività

Same as Task 6. In 0007, `dtstart` becomes `date_time`; the exclusion constraints stay SQL. Commit `refactor: migrazioni 0006 e 0007 con lo schema builder`.

### Task 11: Builder — 0008, 0009, 0010

Same as Task 6. Commit `refactor: migrazioni 0008, 0009 e 0010 con lo schema builder`.

### Task 12: Builder — 0011 isolamento e audit, 0014 permessi

**Files:** `0011_isolamento_e_audit.rs`, `0014_permessi_laravel.rs`; delete both `.sql` files.

- [ ] **Step 1:** Move everything into the `.rs` files. Tables (e.g. `audit_log`) use the builder. Functions, `do` blocks, policies, triggers, and grants stay `tx.query(..).statement()`, one statement per call or one block per call.
- [ ] **Step 2:** Run the schema diff against baseline-A, `tests/it/schema.rs`, and the global checks. `git ls-files 'database/**/*.sql'` must be empty.
- [ ] **Step 3: commit** `refactor: migrazioni 0011 e 0014 nei file Rust, nessun file .sql`

### Task 13: Seeder e connessione owner

**Files:**
- Create: `database/seeders/mod.rs` (the `dev` seeder, plus `examples` if a seeder can reach the application's router; otherwise it stays a command).
- Modify: `src/commands.rs`, `src/seed.rs`, `src/backup.rs`. These move to the Laravel `owner` connection (`db::connection_for::<Postgres>("owner")`) instead of their own `owner_pool()`. Also `src/app.rs` (seeder registration if the docs require it), `README.md`, `package.json`/`ops` where they call `seed-dev`.

**Interfaces:** `db:seed dev --database owner` replaces `seed-dev`. Each tenant is created and filled in its own transaction with `tenancy::run` and idempotent writes (spec §6).

- [ ] **Step 1:** Write the `dev` seeder, run it twice on `gestionale_schema`, and check that the second run adds nothing.
- [ ] **Step 2:**
  - Handle `seed-examples`: as a seeder, or as a command on the `owner` connection.
  - Move commands and backup to the `owner` connection. `backup.rs` keeps `session_replication_role` in a single transaction.
- [ ] **Step 3:** Run the global checks, update the README, and run `tests/it/esempi.rs`.
- [ ] **Step 4: commit** `refactor: seeder di Laravel e connessione owner per comandi e backup`

### Task 14: Factory nei test (prima metà)

**Files:**
- Modify: `src/models/*.rs` (a `#[factory]` in each model's file for the models the tests create most often), `tests/it/common/mod.rs`, and the test files from `accesso.rs` to `notifiche.rs` (alphabetical).

**Interfaces:** factories named after the model (`Person::factory()` exists already, follow it).
- `tenancy::begin*` in tests → `tenancy::run`.
- Direct sqlx queries that prepare data → factories or models.
- Direct sqlx queries that *check* the result through the catalog or the audit may stay if no model covers them. List them in the report.

- [ ] **Step 1:** Count, per file, the sqlx queries and `tenancy::begin*` calls before and after, in the report.
- [ ] **Step 2:** Convert, then run the global checks.
- [ ] **Step 3: commit** `test: factory e tenancy::run al posto di sqlx nei test (prima metà)`

### Task 15: Factory nei test (seconda metà)

Same as Task 14 for the test files from `offerte.rs` to `webhook.rs`. Commit `test: factory e tenancy::run al posto di sqlx nei test (seconda metà)`.

### Task 16: Pulizia dall'inventario e chiusura

**Files:**
- Delete: `src/mail.rs`.
- Modify:
  - `src/sql.rs`: `is_unique_violation`/`is_foreign_key_violation` → `laravel::db::is_*`, updating the callers;
  - `src/app.rs`: `trust_proxies` from the same `TRUST_PROXY` configuration as `tenancy::client_ip`, so `request.ip()` and `client_ip` match;
  - `src/schedule.rs`: `backup-all` in the scheduler, with the external cron removed from ops/docs;
  - `AGENTS.md` (migrations in Rust, what stays SQL, seeders);
  - `docs/migrazione-laravel.md` (a diary entry);
  - `docs/audit-standard-laravel-rust.md` (mark the done items; the high-risk items 9, 11–14 stay for the next plan).
- Create: `ops/dev-db-standard.sql`. This is the conversion script for the dev DB `gestionale`, transaction-wrapped, idempotent where possible:
  - `timestamptz` → `timestamp` with `using col at time zone 'UTC'`;
  - `dtstart` → `timestamp` without conversion;
  - arrays → `to_jsonb`;
  - intervals → integers;
  - ranges → two columns;
  - `inet` → text;
  - renaming the 4 primary keys;
  - functions and triggers replaced.

  **Do not run it on `gestionale`.**
- Test: rehearse the script on a copy restored from a dump of `gestionale_test` with seed data. The resulting schema must match `ops/schema-dump.sh`.

- [ ] **Step 1:** Make the cleanup changes and run the global checks.
- [ ] **Step 2:** Write the script and rehearse it on the copy. Compare the schemas and record the result in the report.
- [ ] **Step 3: commit** `chore: pulizia dall'inventario, script per il database di sviluppo, diario`

Coordinator, after the final review: apply `ops/dev-db-standard.sql` to `gestionale` **only with the user's approval**. Back up first, rehearse on a copy of the real backup, then apply and compare the schema.
