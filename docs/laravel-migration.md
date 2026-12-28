# Migrazione del backend su Laravel Rust

Diario del passaggio dal backend axum (`gestionale-asd/backend`, che resta intatto) a
[Laravel Rust](https://laravel.com/rust/docs) 0.1.4 (crate `laravel-rust`, in beta). Il frontend
SvelteKit (`web/`) è lo stesso: parla con l'API JSON sotto `/api`, niente Inertia.

## Come è fatto

| Pezzo | Prima (axum) | Ora (Laravel Rust) |
|---|---|---|
| Avvio | `main.rs` con i sottocomandi a mano | `app::configure().run()` (`src/app.rs`): `serve` senza argomenti, gli altri come comandi Laravel |
| Rotte | `OpenApiRouter` di utoipa-axum, annidato in `/api` | file di rotte API di Laravel (`src/routes.rs`, prefisso `/api`), `route:list` |
| Contratto OpenAPI | utoipa, `cargo run -- openapi` | uguale: lo stesso `routes!(…)` registra l'handler in Laravel e nel contratto. Il file generato è identico byte per byte a `web/src/lib/api/openapi.json` |
| Handler | handler axum | gli stessi handler axum, montati nel router di Laravel con l'adattatore `routes::Axum` (Laravel accetta qualsiasi estrattore axum) |
| Stato | `State<AppState>` di axum | `crate::State<AppState>`: lo stesso estrattore, che prende lo stato dal container di Laravel (`with_services` → singleton; nei test `app.swap(state)`) |
| Ente e RLS | middleware `resolve_tenant` + `tenancy::begin` | uguale: `resolve_tenant` è un layer sul gruppo delle rotte dell'ente; ogni query passa da `tenancy::begin*`, che apre la transazione con `app.tenant_id`, `app.reach`… |
| Database | sqlx 0.8, pool `app_user` | uguale (`RLS_DATABASE_URL`). Laravel ha la sua connessione (`DATABASE_URL`, `app_owner`) solo per le migrazioni e i comandi |
| Migrazioni | `sqlx::migrate!("../db/migrations")` | migrazioni di Laravel in `database/migrations`, dal 6/12/2026 solo `.rs` con lo schema builder e l'SQL della sicurezza in `tx.query(..).statement()` (prima ogni `.rs` eseguiva il suo `.sql`) |
| Worker | `tokio::spawn` di tre cicli | tick di Laravel nel processo che serve l'API: `lavori` (2 s), `prenotazioni-trattenute` (1 min), `posti-offerti` (5 min), `scadenze-e-avvisi` (1 h), `incassi-online` (2 min) |
| Email | `lettre` diretto | `laravel::mail` con un trasporto SMTP nostro (`src/smtp.rs`, su lettre), `MAIL_MAILER=smtp`; `log` nei test |
| Test | `#[tokio::test]` + `app(state).oneshot` | `#[laravel::test]` con l'`Application` del test; le richieste passano da `Application::into_router()` (kernel, middleware e rotte veri) |
| Rust | stabile | 1.99 (richiesto da Laravel Rust), nel container `gestionale-rust-tools`: `ops/cargo.sh …` |

### Cosa non dà il framework (e come è coperto)

1. **RLS con FORCE**: nessun aggancio nel framework. Resta il nostro codice (`tenancy.rs`): il
   layer `resolve_tenant` sul gruppo delle rotte dell'ente e `tenancy::begin*` per ogni
   transazione. Il database di Laravel non si usa per i dati: la sua transazione dei test
   (`refresh_database`) non sarebbe vista dal pool `app_user`, quindi i test si isolano come
   prima, con enti nuovi a ogni test, in un database a parte (`gestionale_test`).
2. **OpenAPI**: utoipa, con la macro `routes!` nostra (`src/routes.rs`) che usa quella di
   utoipa-axum e in più registra l'handler in Laravel col percorso e i metodi di `#[utoipa::path]`.
3. **MCP e OAuth**: portati così come sono; i tool MCP chiamano le rotte dell'ente dentro il
   processo con un router axum uguale (`routes::tenant_router`).
4. **SMTP**: `src/smtp.rs` implementa `laravel::mail::Transport` su lettre.
5. **Webhook con HMAC e corpo grezzo**: invariati (handler axum con `Bytes`).
6. **Modelli MiniJinja dal database con versioni**: invariati (`templates.rs`, `layouts.rs`,
   `document_templates.rs`, `emails.rs`); le viste di Laravel non servono.
7. **Cifratura con `MASTER_KEY`, passkey, 2FA, SSO**: il framework non li copre; portati invariati.

### Differenze di comportamento da sapere

- **serde_json**: Laravel accende `arbitrary_precision` e `preserve_order`. Con la prima un numero
  passato a MiniJinja o a un altro serializzatore (YAML) diventava una mappa: `templates::jinja`
  e `config_api::yaml` convertono i valori. Con la seconda gli oggetti JSON tengono l'ordine
  d'inserimento invece di quello alfabetico (nelle risposte cambia solo l'ordine delle chiavi);
  dove l'ordine conta (query dei tool MCP, YAML, dati dei modelli) si ordina a mano.
- **Middleware di Laravel tolti** perché cambiavano l'API: `SecurityHeaders` (le nostre
  intestazioni sono in `guard.rs`), `TrustHosts` (i domini propri degli enti), `TrimStrings` e
  `ConvertEmptyStringsToNull` (il JSON arriva com'è), `HandleCors` (prima non c'era).
  `Timeout::none()` come prima. `X-Forwarded-For` vale solo dai proxy di `TRUST_PROXY` (dal
  6/12/2026 indirizzi o reti, prima `true`/`false`), e `client_ip` è `request.ip()` di Laravel.
- **Percorsi**: dentro gli handler il percorso ora ha `/api` davanti; i due controlli che lo
  leggono (2FA obbligatoria, ente in sola lettura) lo tolgono.
- **Salute**: `GET /health` è la rotta di salute di Laravel.
- **Porte e database di sviluppo**: Postgres su 5434 (database `gestionale` e `gestionale_test`),
  API su 3110, pagine su 5180, PDF su 3201, così il progetto vecchio può restare acceso.

## Stato (2/12/2026)

Tutto il codice del backend è portato: 450 rotte documentate più OAuth, MCP, SSO di sviluppo,
documentazione e contratto; i comandi (`migrate`, `seed-dev`, `seed-examples` — dal 6/12/2026 i seeder `db:seed dev` ed `examples` —, `openapi`,
`operator-add`, `tenant-backup`, `tenant-restore`, `backup-all`); il worker (job, email, webhook,
esportazioni, promemoria, solleciti, credito scaduto, recuperi, sessioni di pagamento, cestino,
incassi online) come tick.

| Verifica | Esito |
|---|---|
| Test unitari | 97 verdi |
| Test d'integrazione (`#[laravel::test]`, tutte le aree: accesso e tenancy, persone, soci, offerte, economia, prenotazioni, registro, organi e staff, inventario, comunicazioni, MCP, webhook, esportazioni…) | 181 verdi, 1 ignorato come prima (`confronto_civicrm`, vuole un'estrazione) |
| `clippy --all-targets -D warnings`, `fmt` | puliti |
| Contratto OpenAPI | identico a `web/src/lib/api/openapi.json` |
| Browser su `esempio-sport` (API Laravel + web invariato) | accesso col fornitore di sviluppo, home, persone, libro soci; nessun errore 5xx; IP del client nelle sessioni |

Da fare:
- prova nel browser delle altre aree e degli altri enti d'esempio (`esempio-banda`, `-aps`,
  `-oratorio`), e `npm run demo` per riempirli;
- web: `check:i18n` (3120 chiavi, nessuna mancante), `check` (0 errori, 0 avvisi) e `build` passano
  (3/12/2026);
- la CI (`.github/workflows/ci.yml`) è aggiornata ma mai eseguita;
- i test SQL sono passati in Rust (`tests/it/schema.rs`, 6/12/2026), sullo schema vero di `migrate`;
  `ops/schema-dump.sh` scarica lo schema per confrontarlo.

## Seconda fase: il backend nello stile di Laravel (dal 2/12/2026)

Richiesta: tutto su Laravel, test e ORM compresi, dove il framework offre lo strumento: modelli e
query builder al posto dell'SQL a mano, `#[laravel::input]`/`Valid<T>`, `#[policy]`, autenticazione,
code e scheduler, filesystem, mailable, test con factory e fake. Si procede per aree, ognuna verde
(test, clippy, contratto identico) e provata nel browser sugli enti `esempio-*` prima della successiva.

### Fondamenta

- **Connessioni**: la predefinita di Laravel è `app_user` (`DATABASE_URL`, soggetta alla RLS): la
  usano modelli, query builder e il modulo `sql`; `AppState` non ha più un pool suo (i test e gli
  script ne aprono uno per preparare i dati, con `tenancy::begin`). `app_owner`
  (`OWNER_DATABASE_URL`) è la connessione `owner`, solo per migrazioni (`migrate --database owner`)
  e comandi della piattaforma. `RLS_DATABASE_URL` non c'è più.
- **Gancio della RLS**: Laravel non ha un aggancio "a ogni transazione"; ha però le transazioni a
  cui si uniscono tutte le query del contesto (modelli, `db::query!`, regole `exists`/`unique`). Il
  middleware dell'ente (`tenancy::resolve_tenant`) apre una transazione di Laravel per tutta la
  richiesta con `app.tenant_id` e `app.ip` (il fuso resta UTC, vedi «Date in UTC»), e la conferma solo se la risposta non è un
  errore (come il `?` sulle transazioni a mano di prima). `CurrentAccount` aggiunge `app.account_id`,
  `app.operator_id` e `app.reach` (`tenancy::act_as`). Fuori da lì una query non vede né scrive
  nulla: lo verificano i test `isolamento_orm`. Job, task e comandi: `tenancy::run(ente, …)`.
- **Errori**: le risposte d'errore di Laravel passano da `error::laravel_response`
  (`with_errors(...respond)`), che le porta al formato dell'API: `AppError` com'era; input non
  valido → 400 col codice del primo messaggio (le regole hanno il codice per messaggio, es.
  `required.message("person.name_required")`); rifiuto di una policy → 403 col codice del rifiuto
  (`Access::deny("auth.forbidden")`); modello non trovato → `not_found`.
- **Permessi come policy**: `CurrentAccount` è `Authorizable`; ogni `current.require(PERMESSO)`
  passa da `authorize(PermissionPolicy::grant, …)` (backoffice + ruoli); le policy dei modelli
  (`PersonPolicy`…) usano `account.permits(PERMESSO)`.
- **Date**: modelli e input di Laravel usano `laravel::time` (jiff); il contratto resta in chrono
  (o con `#[schema(value_type = …)]`), convertito con `support::time`. I commenti `///` sui tipi del
  contratto finiscono nell'OpenAPI: le note per chi sviluppa vanno in `//`.
- **Tutte le query sulla connessione di Laravel** (3/12/2026): le ~1300 query sqlx sono passate,
  con un convertitore meccanico, al modulo `sql` (`sql::query(...).bind(...).all()/one()/exec()…`),
  che usa la connessione predefinita di Laravel e quindi la transazione dell'ente. sqlx è alla 0.9,
  la stessa di Laravel. Niente più `tx` passati di funzione in funzione né `begin/commit` a mano:
  - la transazione della richiesta si annulla se la risposta viene da un errore (`AppError` o
    errore di Laravel, segnati con `error::Failed`), non per uno stato d'errore scelto
    dall'handler (es. 409 di un biglietto già usato), come il `?` di prima;
  - savepoint (`sql::savepoint`) per le righe che possono fallire da sole (occorrenze in conflitto,
    righe di un import) e per le prove a vuoto e le anteprime, che si annullano tenendo il risultato;
  - `tenancy::run` / `run_by` aprono una transazione propria su un'altra connessione: lavoro
    periodico ente per ente, job, rete fra enti, console, SSO, e le scritture che devono restare
    anche se la richiesta fallisce (tentativi d'accesso, token OAuth revocati, codici 2FA consumati,
    registro delle chiamate MCP, traccia di un import non valido);
  - `sql::query_outside` per i contatori dei limiti di frequenza.
  Restavano su sqlx diretto i comandi della piattaforma con la connessione `owner` (seed, esempi,
  backup) e alcuni test che preparano i dati; dal 6/12/2026 usano la connessione `owner` di Laravel
  (`sql::owner()`), i seeder e le factory.
- **Stack dei test**: una richiesta in memoria sta tutta sullo stack del thread del test; con le
  query di Laravel il test MCP superava i 2 MB: `RUST_MIN_STACK=8388608` in `.env.testing` e nella CI.
  In produzione ogni connessione è un task sull'heap.
- **Test e `refresh_database`**: non adottato, per scelta. `refresh_database` tiene ogni test in una
  transazione mai confermata, ma l'applicazione deve scrivere anche fuori dalla transazione della
  richiesta, su un'altra connessione (`tenancy::run`): tentativi d'accesso, token OAuth revocati,
  codici 2FA consumati, registro delle chiamate MCP, lavoro ente per ente dei task e dei job.
  Quella connessione non vedrebbe le righe del test (chiavi esterne che falliscono) e le sue
  scritture resterebbero per davvero. I test restano isolati con due enti nuovi e casuali a ogni
  test, nel database `gestionale_test`; per il resto sono in stile Laravel dove serve (client di
  test, factory, `tenancy::run` per preparare e leggere i dati, lavoro dei job chiamato direttamente).

### Cosa resta codice nostro (il framework non lo dà)

- RLS con FORCE e il gancio sopra; il contratto OpenAPI con utoipa; MCP e server OAuth; modelli
  MiniJinja nel database con versioni.
- **Cifratura**: `Encrypted<T>` di Laravel cifra con `APP_KEY`, una chiave sola; i nostri segreti sono
  cifrati con la chiave dati di ogni ente, a sua volta cifrata con `MASTER_KEY` (una copia del
  database non basta a leggerli, e un ente si esporta con le sue chiavi). Non è compatibile: resta
  `crypto.rs`.

### Aree

| Area | Stato |
|---|---|
| Fondamenta (connessioni, gancio RLS, errori, policy) | fatta |
| Tutte le query sulla connessione e nella transazione di Laravel | fatta; browser: giro di tutte le rotte GET sui quattro enti `esempio-*` (118 a 200, nessun 5xx), accesso SSO, cestino |
| Code e scheduler di Laravel al posto di `platform.job` e dei tick | fatta; browser: email di reimpostazione della password su `esempio-sport` passata dal job `messages.send` e arrivata in Mailpit |
| Autenticazione di Laravel: password in bcrypt (le argon2 di prima si rifanno al primo accesso), guardia di sessione con `Account` | fatta; browser: accesso con password, uscita e SSO su `esempio-banda` (hash diventato `$2y$`, sessione in `sessions`) |
| File sul filesystem di Laravel, cifrati, nei backup | fatta; browser: esportazione in background su `esempio-sport` (job `exports.build`, file cifrato sul disco, scaricato decifrato) |
| Tutele (`Guardianship`), note (`PersonNote`, `Valid<NoteInput>`), organizzazioni (`Organization`), con le loro policy | fatta; browser su `esempio-sport`: organizzazione "Comune di Lago Blu" creata e cercata (codice SDI in maiuscolo), nota nella cronologia di Luca Bassi (poi tolte, con l'esportazione "Prova Laravel file") |
| Persone (elenco, scheda, creazione, modifica, ricerca) | fatta: modello `Person` con policy e factory, `PersonInput` con `Valid<T>`, query builder (anche la ricerca per similarità con `db::raw!`), test in stile Laravel (client di test, factory, `tenancy::run`); browser su `esempio-sport` |
| Relazioni, rapporti, famiglie, campi personalizzati, documenti (e file e richieste), consensi, firme, fusione e decesso, import/export delle persone, GDPR, gruppi stabili, cestino | fatta: un modello per tabella con la sua policy (`RelationType`, `PersonRelationship`, `OptionList`/`OptionItem`, `CustomFieldGroup`, `PersonDocument`, `DocumentRequest`, `Notice`, `Consent`, `GuardianSignature`, `PersonMerge`, `StandingGroup`…), query builder per join e conteggi; restano in `sql::query`, ognuna con `// SQL: perché`, CTE, funzioni di finestra, `distinct on`, `to_jsonb`, catalogo, upsert che fondono jsonb, funzioni del database; test, clippy e contratto verdi; browser: vedi "Prova nel browser dei modelli" |
| Struttura (entità, registri, tipi di unità, unità, stagioni), vocabolario, lingue, festività, ruoli e assegnazioni, identità visiva, domini propri e passaggio fra domini, template e modelli di documento ed email, documenti emessi, profili, widget, controlli, condizioni, import/export della configurazione | fatta: modelli `LegalEntity` (con `registrations` e `branding`), `LegalEntityRegistration`, `LegalForm` (`platform.legal_form`), `UnitType`, `Section`, `Season`, `TermLabel`, `Holiday`, `Role`, `RoleAssignment`, `Branding`, `BrandAsset` (chiave `sha256`), `TenantDomain` (`platform.tenant_domain`, chiave `host`), `AuthToken`, `DocumentTemplate` (con `issued`), `IssuedDocument`, `TenantProfile`, `Widget`, `WidgetOrigin`; policy `LegalEntityPolicy`, `SectionPolicy`, `SeasonPolicy`, `TermLabelPolicy`, `HolidayPolicy`, `RolePolicy`, `TenantDomainPolicy`, `DocumentTemplatePolicy`, `WidgetPolicy`; restano 21 `sql::query`, ognuna con `// SQL: perché`; test, clippy e contratto verdi; browser: vedi "Prova nel browser dei modelli" |
| Soci (tipi di tessera, regole di stato, libro soci, quote, stati manuali), stato dei soci, tessera inclusa nell'iscrizione, ammissioni e strumenti del consiglio, affiliazioni e tessere, tipi di offerta, offerte (opzioni, scelte, requisiti), iscrizioni (anche in blocco, regole scritte, riepilogo), add-on, lista d'attesa, sospensioni, trasferimenti, listini, tariffari, regole di prezzo | fatta: modelli `Membership` (con `person`, `periods`, `status_changes`), `MembershipPeriod`, `MembershipStatusChange`, `MembershipApplication`, `AffiliationBody`, `Card`, `OfferType`, `Offer`, `OfferOption`, `OfferOptionChoice`, `RequirementRule`, `Enrollment` (con `person`), `EnrollmentSuspension`, `OfferAddon`, `OfferPrice`, `PriceList` (con `items`), `PriceListItem`, `PriceRule`; policy `MembershipPolicy`, `AffiliationBodyPolicy`, `CardPolicy`, `OfferTypePolicy`, `OfferPolicy`, `EnrollmentPolicy`, `PricePolicy`; restano 62 `sql::query` (erano 181), ognuna con `// SQL: perché`; test, clippy e contratto verdi; browser: vedi "Prova nel browser dei modelli" |
| Economia: addebiti e piani rate, incassi e annulli, cassa, prima nota (conti, giroconti, movimenti, spese, tag, centri di costo), estratto conto e righe assegnate a mano, ritiri, rimborsi e credito, solleciti, ricevute, note di credito e riepilogo per il 730, fatture, preventivi, erogazioni liberali, incassi per sezione, incassi online e Stripe | fatta: modelli `Charge`, `ChargeAdjustment`, `Installment`, `InstallmentPlan`, `Payment`, `Refund`, `CashClosing`, `PrepaidAccount`, `PrepaidEntry`, `FiscalDocument`, `BankTransaction`, `CashEntry`, `CashTransfer`, `Expense`, `ExpenseAttachment`, `Tag`, `CostCenter`, `Estimate`; policy `PaymentPolicy` (lettura, incassi, annulli, rimborsi, credito) e `LedgerPolicy`; anche la quota registrata come incasso (soci) scrive coi modelli; restano 68 `sql::query` (erano 180), ognuna con `// SQL: perché`; test, clippy e contratto verdi; browser: vedi "Prova nel browser dei modelli" |
| Prenotazioni: spazi e chiusure, periodi di apertura, tariffe degli spazi, impostazioni e orari, percorso della prenotazione (trattenuta, attesa, lista d'attesa, conferma, annullo, cambi), quote divise, prenotazioni senza accesso e link firmati, carnet e abbonamenti, liste d'ingresso e passaggi (anche senza rete), webhook in entrata | fatta: modelli `Space`, `SpacePeriod`, `Booking`, `BookingParticipant`, `BookingPass`, `PassUse`, `CheckinList`, `CheckinAccess`, `Checkin`, `InboundHook`; policy `SpacePolicy` (lettura, configurazione), `BookingPolicy` (segreteria), `InboundHookPolicy`; gli addebiti delle prenotazioni e dei prestiti con `Charge` e `Installment`; restano 35 `sql::query` (erano 123), ognuna con `// SQL: perché`; test, clippy e contratto verdi; browser: vedi "Prova nel browser dei modelli" |
| Registro: calendari delle offerte e generazione delle lezioni, lezioni fuori calendario, registrazione con presenze e contenuti, recuperi (programmati, per assenza avvisata, concessi), assegnazioni delle lezioni individuali, insegnanti dei corsi e "i miei allievi", modifica delle scelte di un'iscrizione pagata | fatta: modelli `Occurrence`, `RecoveryCredit`, `Assignment`; policy `OccurrencePolicy` (l'insegnante della lezione, o `occurrence.record` / `person.read`; per gli altri 404), `OfferPolicy` ed `EnrollmentPolicy` dove bastava un permesso; `Enrollment::ATTENDING` (attiva, in prova, sospesa) è l'elenco che anche l'SQL del registro lega come array; restano 21 `sql::query` (erano 64), ognuna con `// SQL: perché`; test, clippy e contratto verdi; browser: vedi "Prova nel browser dei modelli" |
| Staff (incarichi, lettere, compensi, IBAN, distinte SEPA), rimborsi spese, polizze e soglie, organi e cariche con le consegne, pratiche e trasparenza, safeguarding (responsabili, codice di condotta, segnalazioni), home | fatta: modelli `Engagement`, `Compensation`, `PayeeBankAccount`, `PayoutBatch`, `ExpenseClaim` (con `person`), `Body`, `Office`, `Task`, `Practice`, `SafeguardingOfficer` (con `person`), `ConductCode`, `ConductAcceptance`, `SafeguardingReport`; policy `StaffPolicy` (con `edit_person`: lo staff o la persona stessa), `GovernancePolicy`, `PracticePolicy`, `SafeguardingPolicy` (solo `safeguarding.manage`, come prima: le segnalazioni restano filtrate sul responsabile in carica nella query); restano 39 `sql::query` (erano 97), ognuna con `// SQL: perché`; test, clippy e contratto verdi; browser: vedi "Prova nel browser dei modelli" |
| Inventario (categorie, beni, articoli a quantità, manutenzioni e promemoria, etichette), consegne (cauzioni, restituzioni, passaggi, danni, verbale), kit dell'iscrizione, richieste dal portale, giri di inventario, file dei beni, messaggi in uscita e loro invio, notifiche (preferenze, disiscrizione, rimbalzi, riepilogo serale, centro notifiche), esportazioni, import guidato, elenchi, webhook | fatta: modelli `AssetCategory`, `Asset`, `AssetStock`, `AssetMaintenance`, `AssetFile`, `AssetLoan`, `LoanRequest`, `InventorySession`, `InventoryCheck`, `Message`, `ExportRun`, `ImportRun`, `WebhookSubscription`, `WebhookDelivery`; policy `InventoryPolicy` (lettura, gestione, consegne), `ExportPolicy`, `ImportPolicy`, `WebhookPolicy`; gli stati di chi frequenta legati da `Enrollment::ATTENDING` anche in consegne, kit, elenchi e richieste di documenti; restano 41 `sql::query` (erano 161), ognuna con `// SQL: perché`; test, clippy e contratto verdi; browser: vedi "Prova nel browser dei modelli" |
| Accesso (password, verifica in due passaggi, passkey, reimpostazione, link di accesso, inviti), recupero dell'accesso, SSO, OAuth e MCP, API pubblica e chiavi, console della piattaforma, rete fra enti, attivazione di un ente, portale, gancio dell'ente e limiti, cifratura, eventi, permessi, comandi; persone, tutele e note completate | fatta: modelli nuovi `AccountPasskey`, `WebauthnChallenge`, `OauthGrant`, `Account` con `totp_secret_enc`; l'attivazione crea ente, persona, account (password in bcrypt da `create!`), ruolo e entità coi modelli; i token e i codici monouso restano consumati in una sola istruzione (`update … returning`/`delete … returning` in SQL, o `update` filtrato su `used_at is null` col conteggio); il token della sfida del secondo passaggio ora si consuma così (prima letto e poi segnato); restano 54 `sql::query` (erano 168), ognuna con `// SQL: perché`; in tutto `src/` ne restano 381; test, clippy e contratto verdi; browser: vedi "Prova nel browser dei modelli" |

Prova nel browser dei modelli (2/12/2026, istanza privata su 3111/5181, solo enti `esempio-*`):
- giro di tutte le rotte GET del contratto, anche con l'id preso dagli elenchi e i parametri
  obbligatori, sui quattro enti `esempio-*` (da 149 a 164 risposte 200 per ente, nessun 5xx; i 400
  rimasti sono parametri di prova sbagliati, i 401 la console e l'API v1 senza chiave);
- scritture dalle pagine su `esempio-sport`: persona nuova, addebito a mano, incasso con ricevuta
  (numero 2026/0002, PDF scaricato), annullo dell'incasso con nota di credito 2026/0001,
  iscrizione a un'offerta (email d'iscrizione passata dal job), sospensione e ripresa, nota,
  ritiro, persona nel cestino, esportazione in coda (job `exports.build`, file scaricato), email di
  reimpostazione della password in Mailpit;
- non provate nel browser: prenotazioni, liste d'ingresso e inventario (negli enti `esempio-*` non
  ci sono spazi né beni, e spazi e beni non si cancellano dall'API), staff, organi e
  configurazione in scrittura; le coprono i test d'integrazione.

Note dell'area persone: `nulls last` non c'è nel query builder (solo `asc`/`desc`): si ordina prima
su `colonna is null`. Le funzioni `persons::insert`/`overwrite`/`validate` restano in sqlx per
famiglie, fusione e import finché non si convertono.

### Code e scheduler (3/12/2026)

- **Job** (`src/jobs.rs`, driver `database`, tabelle di Laravel `jobs`/`failed_jobs`): `SendMessage`
  (email in coda, 5 tentativi con attesa crescente; al fallimento definitivo il messaggio diventa
  `failed`), `DeliverWebhook`, `BuildExport` (col middleware `in_tenant`, che ripristina l'ente).
  Ogni job porta il suo ente; dispatch dentro la transazione della richiesta: il job parte solo se
  la transazione si conferma. `platform.job` e il ciclo del worker non ci sono più.
- **Email**: `delivery::TenantEmail` è un `Mailable` (composto dai modelli MiniJinja dell'ente, con
  la disiscrizione in un clic); il trasporto resta il nostro SMTP su lettre.
- **Webhook**: le consegne le crea il database (trigger su eventi e prenotazioni), che non può
  accodare un job di Laravel. Il trigger segna l'ente in `platform.webhook_pending`; il task
  `webhook-in-scadenza` (ogni 5 secondi) accoda le consegne entro il minuto con il ritardo giusto
  e toglie l'ente quando non ne ha più. Una consegna riprogrammata torna da accodare
  (`queued_at` vuoto) e il job dell'orario vecchio non manda nulla.
- **Scheduler** (`src/schedule.rs`): i compiti periodici con nome e `without_overlapping`
  (lucchetti nella cache `database`, tabelle `cache`/`cache_locks`). In produzione `schedule:run`
  ogni minuto da cron, o `schedule:work`; il worker con `queue:work`. `ops/dev.sh` avvia API,
  worker, scheduler e pagine.
- **Test**: `QUEUE_CONNECTION=database` anche nei test (i job restano in tabella, come prima);
  i test che vogliono l'invio chiamano il lavoro del job (`delivery::send_message`,
  `exports::build_run`, `webhooks::deliver`), come consiglia la guida dei test di Laravel.
- **Database di sviluppo**: migrazioni 0012–0014 nuove; le modifiche sul posto a 0001/0010/0011
  (via `platform.job`, `queued_at`, `platform.webhook_pending`) applicate a mano. Le eventuali
  consegne di webhook in attesa di prima non si riaccodano da sole.

### Autenticazione (3/12/2026)

- **Password**: hash di Laravel (bcrypt, `BCRYPT_ROUNDS`). Gli hash argon2 di prima valgono ancora
  (`auth::check_password`) e al primo accesso riuscito si riscrivono in bcrypt, per gli account
  degli enti e per gli operatori della piattaforma: nessuno deve reimpostare la password. Un
  accesso con un'email inesistente controlla comunque un hash, per non rivelare chi è registrato.
- **Sessione**: la guardia di sessione di Laravel con `models::Account` (`#[derive(Authenticatable)]`,
  colonna `remember_token` aggiunta ad `account`), tabella `sessions` con `user_id` uuid e cookie
  `sid` (il nome del contratto). Accesso (`auth::log_in` → `Auth::login`), uscita (`Auth::logout`),
  password reimpostata o persona anonimizzata o unita (via le righe di `sessions`); l'accesso di
  supporto di un operatore sta nella sessione (`support`: operatore e scadenza). La tabella
  `session` di prima non c'è più.
- **Dove parte la sessione**: solo sulle rotte che il contratto vuole con la sessione e su
  `/auth/…`; le pubbliche (widget nei siti degli enti, biglietti, webhook, chiavi API, MCP) non
  mettono cookie né scrivono in `sessions` (test `le_rotte_pubbliche_non_aprono_sessioni`).
  `StartSession` sta prima della transazione dell'ente (che ora si apre rotta per rotta), così la
  sessione si salva anche quando un errore ha annullato la transazione.
- **Differenze per chi usa il gestionale**: dopo il passaggio tutti rientrano una volta; la
  sessione dura 30 giorni dall'ultimo uso (`SESSION_LIFETIME`) invece che dall'accesso; dopo un
  tentativo d'accesso fallito c'è un cookie `sid` di sessione vuota (non dà accesso). L'IP
  dell'accesso sta nella riga di audit `login`.
- **Non adottati**: `Passwords<User>` (reimpostazione) e la verifica dell'email di Laravel mandano
  email loro, non quelle dei modelli dell'ente in italiano/inglese, e un account per ente: restano
  i nostri flussi con i token (`recovery.rs`), sopra la sessione di Laravel. Gli operatori della
  piattaforma hanno la loro sessione (`platform.operator_session`): Laravel ha una sola guardia di
  sessione per un tipo di utente.
- **Sviluppo**: serve `APP_KEY` (`ops/cargo.sh run -- key:generate`): la guardia lo usa. Nel
  database di sviluppo la vecchia tabella `session` resta, non più usata.

### File (3/12/2026)

- I contenuti dei file (documenti delle persone, file dei beni, allegati delle spese, esportazioni,
  file da importare, loghi e firme) escono dal database: stanno sul disco di Laravel
  (`laravel::storage`, disco `local`, `storage/app/private/enti/<ente>/<tipo>/<nome casuale>`),
  e nel database resta il percorso (`path`). `src/files.rs` è l'unico punto che li scrive e li
  legge: sul disco sono sempre cifrati con la chiave dati dell'ente (prima solo i documenti
  sanitari), quindi una copia del disco senza `MASTER_KEY` non si legge.
- Un file sostituito o tolto esce dal disco a transazione confermata (`files::forget`, con
  `db::after_commit`); l'anonimizzazione di una persona (anche dal cestino) toglie i file dei suoi
  documenti. Shortcut: i file di un bene cancellato (cascata) restano sul disco.
- **Backup di un ente** (`"format": 2` nel manifesto: istanti in UTC senza fuso): lo zip ha anche `files/…`, i file
  così come sono sul disco (cifrati con la chiave dell'ente, che è nel backup); il ripristino li
  riscrive. I backup senza `format: 2` si rifiutano (`backup.format_obsolete`, 400, prima di scrivere):
  niente convertitore. Stesso campo, e stesso rifiuto (`config.format_obsolete`), nella configurazione.
- Database che avevano file nelle colonne `bytea`: `ops/cargo.sh run -- files:from-database` li
  copia sul disco e scrive il percorso, senza togliere le vecchie colonne. Quello di sviluppo non
  ne aveva: ha le colonne `path` nuove e le vecchie, vuote.

### Come si converte un'area ai modelli (schema usato per persone, tutele, note)

1. Modello in `src/models/<tabella>.rs` (`#[model(table = "…")]`): `tenant_id` e le colonne con
   un valore predefinito `#[default]`, chiave `id`; date con `laravel::time` (jiff); niente campo
   `updated_at` se la tabella non lo riempie da sé (Laravel lo scriverebbe anche alla creazione:
   rinominarlo con `#[column("updated_at")]`). Enum delle colonne con `Enum` (+ `sqlx::Type` se
   servono ancora a una query SQL). Esportarlo in `models/mod.rs`.
2. Policy nello stesso file (`#[policy]` su `CurrentAccount`): `account.permits(PERMESSO)`, e
   `Access::deny_as_not_found()` dove prima una condizione nella `where` dava 404.
3. Handler: `create!`/`update!`/`find_or_fail`/`Model::query().filter(…)` al posto delle query di
   una tabella sola; le letture con join, CTE o `jsonb` restano `sql::query` (modulo `sql`). Gli
   errori di vincolo con `sql::constraint(&e)` / `laravel::db::is_foreign_key_violation(&e)`.
4. Input: `#[laravel::input] #[validate(anyone)] #[derive(utoipa::ToSchema)]` e `Valid<T>`, con
   `required.message("codice.errore")` dove una regola basta; date con jiff e
   `#[schema(value_type = …)]`. I commenti `///` dei tipi del contratto non si toccano.
5. Verifica: test dell'area, `openapi` identico, clippy, browser sull'area.

Note delle aree convertite il 2/12/2026:
- le colonne array (`read_roles text[]`, `reminder_days integer[]`, `hidden_modules text[]`; dal
  6/12/2026 `jsonb`) non hanno un tipo nei modelli né nei valori del query builder: `custom_field_def` e `document_type`
  restano tabelle senza modello, scritte in SQL;
- il nome nella lingua dell'ente: `models::name_in(locale)` (per `select`/`order_by` del builder)
  e `models::localized(&json, locale)` (in Rust, stesso risultato: i jsonb arrivano con le chiavi
  nel loro ordine);
- in `db::raw!` gli interi si legano come `bigint`: `make_interval(days => {days}::int)`;
- le date "oggi" restano del database, col giorno italiano esplicito
  (`(now() at time zone 'Europe/Rome')::date`); il query builder non legge i tipi chrono del
  contratto, quindi le strutture con `DateTime<Utc>` si riempiono dai modelli (`support::time`).

Note delle aree della configurazione (2/12/2026):
- tabelle senza `id` (`role_permission`, `widget_origin`, `brand_asset`, `tenant_profile`): modello
  con `#[key]` sulla colonna che identifica la riga nell'ente (la RLS fa il resto), o query builder
  (`role_permission`, che è solo una lista);
- `upsert` dei modelli per gli upsert semplici (`branding`, `tenant_profile`, `term_label`
  dall'import): le colonne del conflitto comprendono `tenant_id`, che prende il predefinito;
  restano in SQL quelli che fondono jsonb (`term_label` dalla pagina) o con una `where`
  (`tenant_domain`);
- restano senza modello le tabelle con colonne `text[]` (dal 6/12/2026 `jsonb`): `consistency_check` (`enforce_on`),
  `config_snapshot` (`sections`), `platform.tenant` (`locales`, `hidden_modules`); le letture senza
  array passano dal query builder;
- l'import/export della configurazione resta SQL generico per tabella (`jsonb_populate_record`,
  oggetti jsonb per riga); le sezioni con un modello (registri, identità, vocabolario, ruoli,
  modelli di documento) scrivono coi modelli;
- `#[has_many]`/`#[has_one]` ed eager loading dove la risposta mette insieme più tabelle
  (registri e identità delle entità, conteggi dei documenti emessi con `with_count`);
- `laravel::now()` è uno `Zoned`: per le colonne `Timestamp` serve `.timestamp()`; `plus` vuole
  `laravel::time::Dates` in scope; `support::time::from_utc` porta un istante chrono del contratto
  nel query builder.

Note delle aree di soci, offerte e iscrizioni (2/12/2026):
- `membership_type` e `membership_status_rule` restano senza modello: colonne `text[]` (categorie) e
  `interval` (durata, scarti delle regole; dal 6/12/2026 `jsonb` e interi in mesi e giorni), che i modelli non hanno; si leggono col query builder
  dove non servono quelle colonne, in SQL dove servono (`make_interval`, `extract`);
- le tabelle dell'economia (`charge`, `installment`, `payment`, `payment_allocation`,
  `charge_adjustment`) sono di un'altra area: qui col query builder (`db::table`), e in SQL dove
  serve l'id uuid di una riga nuova (`insert_get_id` dà solo chiavi intere) o un `insert … select`;
- il nome nella lingua che si fonde col jsonb delle altre lingue in un `update`: `update_values` con
  `db::raw!("name_i18n || jsonb_build_object({locale}::text, {name}::text)")` (tipi di offerta,
  offerte); negli upsert resta SQL;
- restano in SQL gli `update … returning` che restituiscono altro dall'esito (iscrizioni in blocco,
  offerte scadute della lista d'attesa, ripresa di una sospensione, trasferimento) e gli
  `insert … where not exists` (periodi coperti dalla quota); dove serviva solo l'esito,
  `update!` su una query filtrata e il conteggio (ritiro, approvazione, ratifica, numero socio);
- `models::Enrollment::ALIVE`/`ENDED` sono gli stati di `offers::ALIVE` (ancora usato dall'SQL)
  come elenco per `is_in`: vanno tenuti uguali;
- i tipi di contratto con lo stesso nome di un modello (`OfferType`, `Enrollment`, `PriceList`,
  `PriceRule`, `AffiliationBody`, `OfferPrice`) restano negli handler: il modello si chiama con
  `models::…`;
- i `Vec<&str>` si passano a `is_in`/`is_not_in` per valore (`codes.clone()`), non per riferimento.

Note delle aree dell'economia (2/12/2026):
- gli importi restano in centesimi interi (`i64`); le somme del query builder (`sum`) di colonne
  `bigint` arrivano come `numeric` e Laravel le decodifica in `i64` intero;
- le chiavi uuid nuove le genera `create!` (v7, come `uuidv7()` del database): niente più SQL solo
  per avere l'id di un addebito, una rata o un incasso; `payment_allocation`,
  `installment_plan_line`, `cost_center_link`, `tag_link` e `dunning_log` (chiavi composte o solo
  inserimenti) passano dal query builder; `payments::allocate_to` scrive le ripartizioni;
- restano SQL, perché sono una sola istruzione che non va spezzata: i numeri dei documenti
  (`next_document_number`, upsert atomico), i lucchetti sulle rate col residuo (`for update of i`
  insieme alla somma degli incassi validi), il conto di credito (upsert che restituisce l'id),
  l'abbinamento automatico dell'estratto (`update … from` con ordine e limite), l'impronta delle
  righe importate (`on conflict do nothing returning id`), la rata della mora (`insert … select`
  col numero successivo), i tag sul nome in minuscolo (indice parziale), le operazioni da array
  (`unnest`); le letture con lucchetto su una riga sola passano dal modello con `lock_for_update`;
- `cash_account` (`methods text[]`) e `platform.tax_rule` (`requires_registration text[]`; dal
  6/12/2026 `jsonb`) restano
  senza modello: si leggono col query builder dove non servono gli array;
- la rettifica fatta da un ritiro o da un annullo prende l'account della richiesta dal database
  (`db::raw!("nullif(current_setting('app.account_id', true), '')::uuid")`), come prima;
- `now()` del database nelle scritture è diventato `laravel::now()` (`voided_at`, `matched_at`,
  `cancelled_at` delle rate, `processed_at` dei webhook): l'ora del server invece dell'inizio della
  transazione.

Note delle aree delle prenotazioni (2/12/2026):
- `space.tags` e `booking.tags` (text[], dal 6/12/2026 `jsonb`) non sono nei modelli (il modello legge `*` e ignora le
  colonne in più): si scrivono in SQL; l'elenco degli spazi li legge col query builder come
  `to_jsonb(tags)` in un campo `#[db(json)]`. `pass` (`space_ids uuid[]`), `space_rate` (`days
  text[]`), `space_closure` e `space_occupation` (`period tstzrange`, dal 6/12/2026 `starts_at`/`ends_at`)
  restano senza modello;
- le scritture concorrenti restano com'erano: le occupazioni (vincolo di esclusione, `unnest`,
  `on conflict do nothing`) in SQL; i posti contati sotto il lucchetto dello spazio
  (`lock_for_update` del modello, poi la somma dei posti col query builder); i passaggi d'ingresso
  (`on conflict … do nothing returning` sugli indici parziali) in SQL; l'ingresso del carnet
  sotto il lucchetto del titolo (`for update of t`, SQL). Annullo, rifiuto, cambio di stato e
  modifica bloccano prima la prenotazione (`booking_flow::locked`) e poi scrivono con `update!`:
  quello che prima tornava da `update … returning` si legge dalla riga bloccata;
- `now()` del database resta dove conta l'ora: trattenute (`now() + make_interval`), limite
  delle prenotazioni aperte, finestra dei codici d'accesso, scadenza dei pagamenti, giorno
  dell'ingresso; `laravel::now()` solo per `synced_at` dei passaggi doppi caricati dopo;
- l'ora e il giorno locali di un istante (`at time zone 'Europe/Rome'`) si calcolano in Rust con
  `chrono_tz` (`booking_flow::day_of`), senza andare al database;
- `Booking::ACTIVE` sono gli stati di `booking_flow::ACTIVE` (ancora usato dall'SQL): vanno
  tenuti uguali; `Booking::total_cents()` legge `rate_applied.total_cents`.

Note delle aree del registro e dello staff (2/12/2026):
- restano senza modello le tabelle con colonne `interval` o array (dal 6/12/2026 interi e `jsonb`): `offer_schedule` (`duration`,
  `exdates timestamp[]`), `insurance_policy` (`covers text[]`), `practice_type` (`states text[]`),
  `account.home_widgets`; `assignment` ha il modello senza `duration`, che si scrive in SQL
  (`make_interval`); `offer_teacher`, `attendance`, `absence_notice`, `enrollment_option`,
  `body_type`, `compensation_declaration` (chiavi composte o solo liste) passano dal query builder;
- le liste che finiscono in tipi chrono del contratto con nomi da altre tabelle (righe del registro,
  incarichi, cariche, compensi, segnalazioni) restano SQL; dove bastava una tabella con la persona,
  modello con `#[belongs_to] person` ed eager loading (`ExpenseClaim`, `SafeguardingOfficer`);
- la mezzanotte locale di un giorno (inizio e fine della generazione delle lezioni) si calcola in
  Rust (`register::midnight`, `chrono_tz`); l'inizio e la fine di una lezione fuori calendario
  dall'ora locale restano del database (`at time zone`), anche la notte del cambio d'ora;
- restano SQL perché atomici: le occorrenze generate (`on conflict … do nothing returning id`),
  i `delete … returning` delle lezioni tolte (liberano poi lo spazio), i diritti al recupero che si
  riaprono solo se annullati (upsert con `where`), la versione successiva del codice di condotta,
  l'organo per codice (upsert da `insert … select`), gli elenchi `staff_roles`/`office_roles`
  creati una volta (`on conflict do nothing returning id`); i `select … for update of c` della
  distinta; le altre scritture condizionate sono `update!` su una query filtrata (anche lo stato di
  una segnalazione, con la sottoquery del responsabile in carica nella stessa istruzione);
- `now()` del database resta nelle finestre (lezioni da registrare negli ultimi 30 giorni, chi
  insegna in ±60 giorni, scadenza dei recuperi, tolte le lezioni future di un calendario); è
  diventato `laravel::now()` solo dove è un'ora scritta: `removed_at` delle scelte tolte,
  `recorded_at` del registro, `decided_at` dei rimborsi, `letter_acknowledged_at`, `verified_at`
  degli IBAN, `done_at` delle consegne;
- l'accettazione del codice di condotta è un `create!`: un codice (o una persona) che non c'è lo
  rifiuta la chiave esterna e la risposta resta `not_found` (prima un `insert … where exists`).

Note delle aree dell'inventario, delle comunicazioni e dei dati (2/12/2026):
- restano senza modello le tabelle con colonne array (dal 6/12/2026 `jsonb`): `export_template` (`columns`, `recipients`
  text[]), `membership_type` (letta dall'import); `import_row`, `import_mapping`,
  `notification_preference`, `notification_digest`, `unsubscribe_token`, `audit_log` e
  `platform.email_suppression` passano dal query builder. La chiave di `import_row` la dà il
  database (uuidv7): l'annullo di un import cancella in ordine inverso di creazione, quindi niente
  `create!` (la chiave v7 di Laravel non è ordinata dentro lo stesso millisecondo);
- `Enrollment::ATTENDING` è legato come array (`= any($n)`, o `{...attending}` in `db::raw!`)
  negli avvisi delle consegne, nei kit, negli elenchi per l'assicurazione e nelle richieste di
  documenti: nessuna copia a mano dell'elenco;
- restano SQL perché atomici o non esprimibili: gli elenchi creati una volta (`on conflict do
  nothing returning id`), l'upsert della categoria che fonde il nome jsonb, l'upsert dei rimbalzi
  che somma e restituisce l'esito, l'`update … returning` che accoda le consegne dei webhook,
  i `delete … returning` (file dei beni, consegne annullate dall'import), gli `insert … select`
  (mancanti alla chiusura di un giro, consegna di prova di un webhook), l'`update … from` dei beni
  cambiati, la funzione `webhook_enqueue`; le letture con sottoquery ordinate, CTE, `jsonb` o date
  del contratto (elenco e scheda dei beni, consegne con gli avvisi, giri, richieste, esportazioni,
  centro notifiche, storico degli import);
- le scritture condizionate restano una sola istruzione: restituzione di una consegna, firma del
  verbale, decisione su una richiesta, campi personalizzati del bene fusi in `update_values`
  (`jsonb_strip_nulls(custom || …)`), tentativi dei webhook (`attempts + 1`), segreti tolti dal
  payload dei messaggi; dove serviva una riga bloccata (`for update`) si blocca col modello
  (`lock_for_update`) e si scrive con `update!`: bene e articolo da consegnare (i pezzi fuori si
  contano dopo il lucchetto), consegna da passare o con accessori rientrati, giro da chiudere,
  import da eseguire o annullare;
- `now()` del database resta dove si confronta (scadenza dei link delle esportazioni, finestre dei
  webhook, `delivered_at`/`sent_at` di consegne e messaggi, `notifications_seen_at` confrontato con
  `queued_at`, `updated_at` delle preferenze); è diventato `laravel::now()` dove è un'ora scritta:
  `decided_at` delle richieste, `closed_at` dei giri e `at` delle letture, `imported_at` e
  `undone_at` degli import, `expires_at` dei link (ora + 7 giorni);
- l'ora e il giorno italiani del riepilogo serale si calcolano in Rust (`chrono_tz`), senza andare
  al database; l'ente di un messaggio o di un'esportazione viene dal `tenant_id` del modello invece
  di `select app_tenant()`.

Note delle aree dell'accesso, della piattaforma e del gancio dell'ente (2/12/2026):
- il gancio della RLS non cambia: restano SQL le `set_config` (`app.tenant_id`, `app.account_id`,
  `app.operation_id`), `app_tenant()`, l'ora del database, la risoluzione dell'ente dal dominio e le
  letture dell'ente per id o per account Stripe; il permesso (`permissions::has`, join a sinistra
  con il ruolo admin di sistema) resta SQL; la chiave dati dell'ente (`crypto`) passa dal query
  builder (`insert_or_ignore` al posto di `on conflict do nothing`), sulla stessa connessione;
- restano SQL, perché consumano in una sola istruzione: i token di `recovery`
  (`update … returning account_id`), le sfide WebAuthn e gli stati SSO (`delete … returning`),
  l'ingresso di supporto (`update … returning`), il token OAuth bloccato (`for update of t`) e il
  token d'accesso MCP (`update … from … returning`); i codici di recupero si consumano con un
  `update` filtrato su una sottoquery con `limit 1` (una sola istruzione, conteggio = 1);
- i contatori restano fuori dalla transazione della richiesta: `guard::hit` con
  `sql::query_outside`, i tentativi falliti con `tenancy::run`. Il secondo passaggio scriveva il
  codice sbagliato dentro la richiesta, che lo annullava: ora anche lui con `tenancy::run` (fix
  con test), così dopo 5 codici sbagliati risponde `auth.too_many_attempts`;
- restano senza modello, o in SQL dove servono, le colonne `text[]` (dal 6/12/2026 `jsonb`):
  `oauth_client.redirect_uris`,
  `api_key.scopes`, `platform.tenant` (`hidden_modules`);
- `now()` del database resta in tutte le scadenze e finestre (token, sessioni degli operatori,
  sfide, tentativi, `used_at`/`revoked_at`/`last_login_at` scritti con `db::raw!("now()")`).

Restano su `sql::query` (connessione e transazione di Laravel, ma SQL scritto a mano) 381 query in
tutto `src/`, ognuna con il suo `// SQL: perché`: `grep -c 'crate::sql::query' src/*.rs` dà la mappa.

### Handler e input in stile Laravel (dal 2/12/2026)

Gli handler passano da `src/<area>.rs` a `src/http/handlers/<risorsa>.rs` (un file per risorsa,
azioni `index`/`show`/`store`/`update`/`destroy` o verbi chiari), la logica usata da altri moduli
in `src/actions/<dominio>.rs`; corpi con `Valid<T>`, query con `#[laravel::query]`, stato con
`Inject<AppState>`, risposte `laravel::Result` con `Json`/`Created`/`NoContent`. Pilota: persone
(`099b08e`).

- Persone e configurazione (gruppo 1): note, tutele, organizzazioni e relazioni, rapporti,
  famiglie, campi personalizzati, documenti e file, richieste di documenti, consensi, firme,
  fusione e decesso, import/export delle persone, GDPR, gruppi stabili, cestino; struttura,
  vocabolario, lingue, festività, ruoli, identità visiva, domini, profili, widget, controlli,
  condizioni, modelli di documento, email, API della configurazione. Risorse: `timeline`, `notes`,
  `guardianships`, `organizations`, `relation_types`, `person_relations`, `relationship_types`,
  `person_relationships`, `family_signups`, `tenant_modules`, `children`, `co_guardians`,
  `option_lists`, `custom_fields`, `custom_field_groups`, `person_custom_values`,
  `document_types`, `person_documents`, `documents`, `document_files`, `portal_document_files`,
  `document_requests`, `portal_document_requests`, `notices`, `person_consents`,
  `issued_document_signatures`, `duplicates`, `not_duplicates`, `merges`, `deceased`,
  `person_exports`, `person_labels`, `person_imports`, `tenant_exports`, `person_data_exports`,
  `person_anonymizations`, `standing_groups`, `standing_group_members`, `person_standing_groups`,
  `trashed_persons` (e `persons::destroy`), `structure`, `legal_entities`, `unit_types`, `units`,
  `seasons`, `terms`, `resolved_terms`, `tenant_language`, `my_locale`, `holidays`,
  `national_holidays`, `roles`, `person_access`, `role_assignments`, `branding`, `branding_logos`,
  `branding_signatures`, `domains`, `site`, `tls_ask`, `handoffs`, `profiles`, `widget_origins`,
  `public_widget_origins`, `widgets`, `public_widgets`, `consistency_checks`,
  `consistency_check_people`, `person_checks`, `person_conditions`, `email_notices`,
  `config_exports`, `config_imports`, `config_schema`, `document_templates`,
  `document_template_versions`, `person_issued_documents`, `issued_documents`; azioni
  `relationships`, `families`, `custom_fields`, `documents`, `document_files`, `consents`,
  `signatures`, `person_io`, `gdpr`, `trash`, `holidays`, `branding`, `domains`, `profiles`,
  `checks`, `conditions`, `emails`, `config`, `document_templates`. Note: binding del modello dove
  l'handler dava già 404 per un id inesistente (prima del 403, ora); `Params<Uuid>` dove l'id
  serve solo a filtrare una lista (una persona di un altro ente resta una lista vuota), dove il
  parametro non ha il nome del modello (`{note}`, `{document}`, `{unit}`…) o dove la riga si legge
  bloccata e filtrata (`for update`: decisione su una richiesta, pubblicazione di
  un'informativa, annullo di una fusione, decesso, anonimizzazione, periodi dei gruppi, fine di
  un'assegnazione); `flatten` non c'è negli input (nuova tutela letta da `request.json()`), un
  corpo che è una mappa libera si legge con `request.json()`; una query senza
  `into_params(parameter_in = Query)` prima va con `#[param(nullable)]` sugli `Option` per tenere
  il contratto; gli enum dentro un input derivano `Enum` (`FileFormat`, tipi di campo, `Pick`),
  `db::Json` dà già `Project` (`WidgetStyle`); gli enum delle colonne passano nel modello
  (`Visibility`, `SeasonStatus`, `WidgetStyle`); `include_str!` spostati in `actions/` vogliono un
  `../` in più; `error::laravel_response` apre un `AppError::Laravel` annidato (un errore di
  `detached` tornava `internal`); `layouts` e `config_io` restano dove sono (non sono handler).
- Soci, offerte, iscrizioni e listini (gruppo 2): soci e tessere, ammissioni e strumenti del
  consiglio, tessere di affiliazione, tipi di offerta, offerte, iscrizioni, regole d'iscrizione,
  iscrizioni in blocco, add-on, lista d'attesa, trasferimenti, sospensioni, listini e voci
  d'entrata, tariffari, regole di prezzo. Risorse: `membership_types`, `membership_status_rules`,
  `memberships`, `membership_periods`, `membership_fees`, `membership_applications`,
  `membership_ratifications`, `lapsing_memberships`, `membership_book`, `coming_of_age`,
  `membership_categories`, `membership_renewals`, `affiliation_bodies`, `cards`, `person_cards`,
  `offer_types`, `offers`, `offer_options`, `offer_requirements`, `offer_type_requirements`,
  `offer_enrollments`, `enrollment_withdrawals`, `enrollment_approvals`, `enrollment_signatures`,
  `offer_rule_previews`, `offer_enrollment_bulk`, `offer_addons`, `enrollment_acceptances`,
  `enrollment_transfers`, `enrollment_suspensions` (store la sospensione, destroy la ripresa),
  `revenue_natures`, `revenue_categories`, `offer_prices`, `price_lists`, `price_rules`; azioni
  `memberships`, `affiliations`, `offer_types`, `offers`, `enrollments`, `enrollment_rules`,
  `addons`, `waitlist`, `transfers`, `suspensions`, `prices`, `price_lists`, `price_rules`. Note:
  binding del modello per la scheda, il numero e lo stato del socio, il numero della tessera, il
  tipo di offerta in modifica e il tariffario in modifica ed eliminazione (404 prima del 403 e del
  400); `Params<Uuid>` dove la riga si legge filtrata o bloccata (offerte non nel cestino,
  iscrizioni aperte, domande in attesa, soci non cessati) e per le liste sotto un padre; il listino
  di un'offerta (un elenco in cima al corpo) si legge con `request.json()`, che vuole
  `#[laravel::input]` anche sulla voce (`OfferPrice`); le date delle query vanno in jiff con
  `#[param(nullable, value_type = Option<NaiveDate>)]` (una data non valida in query diventa
  assente invece di un 400); i tipi annidati negli input (categorie, regole di stato, stati del
  registro, opzioni, scelte, requisiti, tariffe) sono `#[laravel::input]` anche se escono nelle
  risposte; `membership`, `membership_fees`, `enrollment_summary`, `levels`, `events` e `forms`
  restano dove sono (non sono handler).
- Economia (gruppo 3): addebiti e piani rate, incassi, prima nota, chiusure di cassa, estratto
  conto e righe assegnate a mano, ritiri, rimborsi e credito, scadenzario e solleciti, ricevute,
  fatture, preventivi, erogazioni liberali, note di credito e riepilogo per il 730, incassi per
  sezione, pagamenti online, Stripe. Risorse: `installment_plans`, `person_charges`, `payments`,
  `payment_voids`, `person_payments`, `movements` (index, classify), `cash_accounts`,
  `cash_account_openings`, `cash_transfers`, `cash_entries`, `expenses`, `expense_attachments`,
  `tags`, `cost_centers`, `cash_closings` (index, store, pending), `bank_transactions` (index,
  import), `bank_accounts`, `bank_transaction_matches`, `bank_transaction_assignments`,
  `enrollment_withdrawal_previews`, `person_credit`, `payment_refunds`, `due_installments`,
  `dunning_policies` (show, update, update_offer), `fiscal_documents` (show il PDF, reissue),
  `payment_receipts`, `public_documents`, `tax_rules`, `invoices` (store, xml),
  `organization_invoices`, `estimates` (store, update, change_status, invoice, pdf),
  `organization_estimates`, `donations`, `fiscal_credit_notes`, `person_tax_summary` (show,
  issue), `tax_summaries` (index, export), `section_revenue` (index, export, overview),
  `online_payments`, `fake_webhooks`, `fake_checkouts`, `stripe_onboardings`, `stripe_webhooks`;
  azioni `charges`, `payments`, `ledger`, `bank`, `credit`, `dunning`, `receipts`, `invoices`,
  `fiscal`, `section_revenue`, `providers`, `stripe`. Note: niente binding del modello (tutti
  `Params<Uuid>`): gli handler dei soldi leggono la riga bloccata (`for update`) o filtrata, o
  controllano il corpo prima del 404, e così restano identici transazioni, lucchetti e ordine
  degli errori; le date di corpi e query in jiff (`to_naive`/`from_naive` dove serve chrono), una
  data o un numero non valido in un `Option` della query diventa assente (`within_days`,
  `effective_on`, `on`, `year`, i filtri della prima nota); `MovementQuery` è una
  `#[laravel::query]` con `Default` in `actions::ledger` (la usano anche gli elenchi);
  l'istante dell'evento del provider finto è un `Timestamp` jiff (un `DateTime` chrono non può
  stare in un input); `Json(..).into_response().into_http()` dove un handler risponde JSON o file
  (`movements::index`); il webhook di Stripe resta col corpo grezzo (`Bytes`) e la firma, e
  `bank_transactions::import` e `expense_attachments::update` col file nel corpo; il modello della
  ricevuta per erogazione liberale passa in `actions::receipts`; `bank_files` resta dove è (non ha
  handler).
- Prenotazioni (gruppo 4): spazi, chiusure e occupazioni, carnet e abbonamenti, liste d'ingresso e
  accessi dei volontari, webhook in entrata, prenotazioni del portale e della segreteria,
  prenotazioni senza accesso. Risorse: `spaces`, `space_closures` (store, destroy),
  `space_occupations`, `offer_pass_rules`, `person_passes`, `checkin_lists`,
  `space_checkin_lists`, `checkin_accesses` (index, store, revoke), `checkin_scans`,
  `public_checkin` (store, bookings, sync), `inbound_hooks`, `inbound_hook_calls` (show, store),
  `bookings` (index, store, update, cancel, confirm, reject, change_status),
  `space_booking_settings`, `space_slots`, `bookable_spaces`, `space_bookings` (export),
  `public_bookings` (store, show, cancel, claim, reschedule), `public_bookable_spaces`,
  `public_space_slots`, `public_booking_slots`, `public_booking_payments`; azioni `spaces`,
  `passes`, `checkin`, `bookings`. Note: niente binding del modello (tutti `Params<Uuid>` o
  `Params<String>` per codici e token): gli handler leggono la riga bloccata o filtrata, o
  controllano il corpo prima del 404; le prenotazioni pubbliche, i link firmati, l'ingresso dei
  volontari e i webhook in entrata restano senza sessione (solo `Tenant`); gli istanti di corpi e
  query sono `Timestamp` jiff con `value_type = DateTime<Utc>` (`to_utc` dove serve chrono, anche
  in `booking_flow::create` per `BookingInput::starts_at`), i giorni `civil::Date`; i tipi annidati
  delle prenotazioni sono `#[laravel::input]` (`BookingRules`, `ParticipantInput`, `TicketLine`,
  `Attendee`, `ParticipationForm`, `FormField`), mentre `Rate` e `SpacePeriod`, che hanno orari e
  date chrono usati nei calcoli, derivano `db::Json` (si validano come il JSON che diventano); la
  regola del titolo (`null` in cima) e le liste d'ingresso di uno spazio (un elenco) si leggono
  con `request.json()`; la chiamata del dispositivo al webhook resta col corpo `String` (JSON o
  testo); `booking_flow`, `booking_shares`, `space_periods` e `space_rates` restano dove sono (non
  hanno handler).
- Registro, staff e governance (gruppo 5): luoghi di nascita e codice fiscale, modifica delle scelte
  di un'iscrizione, home, recuperi, registro, insegnanti, assegnazioni, pratiche e trasparenza,
  registri dello staff, organi e cariche, safeguarding, staff e bonifici. Risorse: `places`,
  `tax_codes` (compute), `enrollment_choices`, `home` (show), `home_layout`, `recovery_grants`,
  `offer_schedules`, `offer_occurrences` (store, generate), `occurrences` (index, show, destroy,
  record), `occurrence_recoveries`, `staff_hours`, `offer_teachers`, `teaching` (show),
  `enrollment_assignments`, `practice_types`, `practices`, `public_transparency`,
  `expense_claims`, `person_expense_claims`, `expense_claim_decisions`, `insurance_policies`,
  `volunteer_coverage`, `staff_thresholds`, `compensation_declarations`, `governance_catalog`,
  `bodies` (index, upsert, update_published), `offices` (store, end), `office_tasks`, `tasks`
  (complete), `office_role_grants`, `governance_warnings`, `safeguarding` (index),
  `safeguarding_officers`, `conduct_codes`, `conduct_pending`, `conduct_acceptances`,
  `portal_conduct` (index, accept), `safeguarding_channels`, `portal_safeguarding_reports`,
  `safeguarding_reports` (index, show, update_status), `engagements`, `engagement_letters`,
  `portal_engagements` (index, acknowledge), `compensation_previews`, `engagement_compensations`,
  `compensations`, `person_payee_accounts`, `payee_accounts` (verify), `payout_batches` (index,
  store, xml), `staff_roles`; azioni `places`, `recoveries`, `register` (con `require_course`),
  `governance`, `safeguarding`, `staff`. Note: binding del modello solo per vedere e togliere
  un'occorrenza (`Occurrence`, che dava già 404 prima del 403); altrove `Params<Uuid>` (righe
  bloccate o filtrate, corpo controllato prima del 404, liste sotto un padre, nessun modello per
  `offer_schedule`) e `Params<String>` per il codice della carica; le ore locali senza fuso dei
  corpi (inizio di un calendario, di una lezione fuori calendario, di un'assegnazione) sono
  `civil::DateTime` jiff con `value_type = NaiveDateTime`, convertite con il nuovo
  `support::time::to_naive_datetime`; `PeriodQuery` (in `actions::register`) è una
  `#[laravel::query]` con `Timestamp` e la usa ancora con `Query` di axum `portal::register`
  (convertita con `to_utc`); i compensi della distinta in XML restano una risposta costruita a
  mano; `invalid()` dei vecchi moduli è sparito (`AppError::…Invalid` scritto nel punto).
- Inventario, esportazioni, import, webhook e notifiche (gruppo 6): testi modificabili dei modelli,
  catalogo degli elenchi, esportazioni salvate, notifiche, preferenze, disiscrizione e rimbalzi
  delle email, webhook dell'ente, import guidato, beni e inventario, consegne, kit delle offerte,
  richieste dal portale, giri di inventario, file dei beni. Risorse: `template_texts` (store),
  `lists` (index, preview, export), `exports` (index), `export_templates` (store, update,
  download), `export_runs` (store, download), `public_exports`, `notifications` (index,
  mark_seen), `notification_preferences`, `public_unsubscribes` (show, store), `email_bounces`,
  `webhooks` (index, store, update, test), `imports` (index, store, run, undo),
  `import_mappings`, `asset_options`, `asset_categories` (index, upsert), `assets`,
  `asset_labels`, `asset_maintenance`, `asset_stocks` (index, upsert), `asset_loans` (index,
  store, give_back, accessories_back, handover, charge_damage, mark_signed, pdf),
  `portal_asset_loans`, `offer_loan_kits` (show, update, pending), `loan_requests` (index,
  decide), `portal_loan_requests`, `portal_asset_categories`, `inventory_sessions` (index, store,
  show, scan, close, report), `asset_files`; azioni `template_texts` (campi obbligatori e
  `require_edit`), `lists`, `exports` (job e invii programmati), `notifications` (riepilogo
  serale), `webhooks` (consegna, firma, controllo degli indirizzi), `inventory` (elenchi dei beni,
  promemoria delle revisioni, `invalid`), `loans` (`LoanInput`, `insert`, `set_status`). Note:
  niente binding del modello (tutti `Params<Uuid>`, `Params<String>` per codici, token e il bene
  per id o codice): gli handler autorizzano prima del 404, controllano il corpo prima del 404 o
  leggono la riga bloccata o filtrata; `ListParams` (in `actions::lists`) è una `#[laravel::query]`
  che deriva anche `Serialize` e si legge ancora con `serde_json` dai filtri salvati, con le date
  in jiff (convertite con `to_naive` dove gli elenchi usano chrono); le date degli input di beni,
  manutenzioni e consegne sono jiff (`LoanInput` lo costruiscono anche l'import e il passaggio
  diretto, con `from_naive`); `ImportKind` deriva `Enum`; `ImportMapping`, `AssetCategory` e
  `LoanKit` sono input e risposta insieme; le query di elenchi, beni, etichette, consegne ed
  esportazioni sono tolleranti (un valore non valido in un `Option` o in un `bool` con default
  diventa assente invece di un 400); le rotte dei file dei beni passano in `api.rs`
  (`asset_file_routes`, stesso limite del corpo); il webhook dei rimbalzi resta col segreto
  nell'intestazione e il corpo letto con `Valid`; PDF, verbali e file restano risposte costruite a
  mano.
- Accesso e piattaforma (gruppo 7): accesso con password, uscita e `/me`, verifica in due
  passaggi, passkey, reimpostazione della password, link di accesso e inviti, console della
  piattaforma, recupero dell'accesso, SSO, OAuth, attivazione self-service,
  reti di enti, portale, API pubblica. Risorse: `sessions` (store, destroy), `me` (show),
  `two_factor` (show, setup, enable, disable, verify), `two_factor_recovery_codes`, `passkeys`
  (index, start, store, destroy), `passkey_logins` (start, store), `password_resets` (store,
  confirm), `magic_links` (store, confirm), `account_invitations` (store, accept),
  `platform_sessions`, `platform_tenants` (index, update_status), `login_failures`, `access_recoveries` (index, store,
  complete), `public_access_recoveries` (show, object), `sso_providers`, `sso_logins` (start,
  callback), `sso_dev` (show, authorize), `oauth` (metadati, register, token, revoke),
  `oauth_authorizations`, `oauth_grants`, `signups`, `networks`, `network_invitations`,
  `network_memberships`, `portal_family`, `portal_people`, `portal_register`, `portal_absences`,
  `portal_recoveries`, `portal_tax_summary`, `portal_fiscal_documents`, `portal_payments`,
  `portal_cards` (index, pdf), `public_cards`, `portal_offers`, `public_offers` (index,
  calendar), `portal_offer_notices`, `portal_enrollments`, `portal_person_documents`,
  `api_enrollments`, `api_offers`, `api_keys` (index, store, revoke); azioni `two_factor`,
  `passkeys`, `accounts`, `sso` (con `Sso` dello stato), `oauth` (`issuer`, `bearer`), `signups`
  (`DPA_VERSION`), `portal` (famiglia, offerte aperte, informative), `api_keys` (controllo della
  chiave, `RATE_PER_MINUTE`), `tenant_modules`. Note: `auth.rs` resta (non è più un'area): tiene
  `CurrentAccount`, password, token, `log_in` e ora anche l'estrattore `Operator` della console;
  `origin` passa in `tenancy`; niente binding del modello (`Params<Uuid>` filtrati per account,
  ente o famiglia, `Params<String>` per token e codici); controlli, limiti di frequenza (scritti
  fuori dalla transazione), cookie e ordine dei controlli di accesso, 2FA, passkey e SSO sono gli
  stessi; gli ingressi senza sessione che aprono una sessione, cambiano una password o creano un
  ente (accesso, secondo passaggio, link di accesso, reimpostazione, invito, passkey, console,
  attivazione) leggono il corpo con `Json` di Laravel e non con `Valid`, che accetta anche i
  moduli di un altro sito: restano solo JSON (415), come con axum; le credenziali WebAuthn si leggono come `Value` nell'input e si convertono per prime
  nell'handler (400 `request.invalid` se malformate); la decisione OAuth (`flatten`) si legge con
  `request.json()`; le rotte RFC di OAuth restano con `Form` e `Json` di axum e `OAuthError`; il
  modulo del fornitore SSO di sviluppo si legge con `Valid` (form); le query dell'API pubblica
  restano severe (testo convertito nell'handler: un filtro non valido è ancora un 400) mentre
  `hours` degli accessi falliti e `year` del riepilogo 730 del portale sono tolleranti; nel
  riordino finale `PersonInput` passa in `actions::persons`, `MODULES` in
  `actions::tenant_modules` e `yes` in `support`, così `src/actions/` non dipende più dagli
  handler; `mcp.rs` resta dov'è.
- Corpo solo JSON (`a47d0ee`): il `Valid` di Laravel accetta anche moduli HTML, testo e corpo
  vuoto, cioè richieste che una pagina di un altro sottodominio dello stesso sito (cookie Lax)
  può inviare senza permesso CORS; con `Json` di axum erano un 415. `crate::http::Valid` avvolge
  quello di Laravel e vuole un `Content-Type` JSON (415 `request.invalid` altrimenti); chi legge
  `request.json()` chiama `crate::http::require_json`. Tolto anche `SpoofMethods`, che Laravel
  mette fra i middleware globali: un POST con `_method=DELETE` diventava un DELETE. Restano col
  `Valid` di Laravel solo il fornitore SSO finto (riceve un modulo) e, con `Form` di axum, le rotte
  RFC di OAuth. Test: `access::le_scritture_vogliono_il_json_e_niente_method`.
- Comportamenti cambiati nella fase, tutti piccoli: un id inesistente dà 404 prima del 403/400
  dove c'è il binding del modello; un corpo malformato è un 400 `request.invalid` in JSON invece
  del rifiuto in testo di axum; nelle query di Laravel un valore non valido in un campo facoltativo
  diventava assente invece di un 400, finché `crate::http::Query` non è tornata severa (vedi sotto); con le regole `required` sui nomi, a
  più errori insieme vince quello della regola; le ore locali senza secondi sono accettate.
- Dopo la revisione (3/12/2026): `crate::http::Query<T>` legge la query in modo severo come faceva
  `Query` di axum (400 `request.invalid` se un valore non si legge) e poi passa a quella di
  Laravel per le regole. Quella di Laravel scartava in silenzio i valori non validi dei campi
  facoltativi: `/movements?from=2026-1-5&format=xlsx` esportava tutta la prima nota. Test:
  `ledger::filtro_non_valido_e_un_errore`. I limiti per IP di `guard.rs` confrontavano il
  percorso esatto, ma il router di Laravel ignora le barre finali: `POST /api/auth/login/`
  arrivava al login senza contare. Ora le barre finali si tolgono prima del confronto (test in
  `guard.rs`, provato dal vivo: 30 tentativi e poi 429 con e senza barra).

### Contatti e progetti (5/12/2026)

Branch `feat/contatti-e-progetti` (da 6eb3897); spec in
`docs/superpowers/specs/2026-12-05-contacts-and-projects-design.md`.

- **Contatti**: punti di contatto di persone e organizzazioni (`contact_point`), relazioni fra
  organizzazioni (`organization_relation`) e `role` sulle relazioni fra persone
  (`person_relation.role`, più `relation_type.source`), storico dei contatti (`contact_log` con le
  parti in `contact_log_party`) anche nella cronologia della persona. Tutte in `0003_persone` (allora `.sql`).
  Nel web: scheda dell'organizzazione con punti di contatto e storico.
- **Progetti**: `project` con stati propri (`task_status`, copiati da quelli dell'ente alla
  creazione), colonne e ordine nelle colonne. `task` rifatta per i progetti, con `task_assignee`,
  `task_contact` (contatti citati) e `task_file` (allegati). Tutte in `0008_organi_e_staff` (allora `.sql`).
  Nel web: progetti, colonne e "Le mie cose da fare" per scadenza e progetto.
- **Permessi**: `project.read` e `project.manage`, modulo `projects`. Codici d'errore con prefisso
  `contact.*`, `project.*`, `task.*`.
- **Anonimizzazione e fusione**: le nuove tabelle seguono GDPR e fusione delle persone; in
  `0011` le voci di `reach`, le esclusioni dell'audit e `audit_forget_person(p, rewritten uuid[])`.
  L'audit delle cose da fare non conserva il nome.
- **Tolto**: il "passaggio di consegne" dell'ufficio (le cose da fare di consegna); l'avviso
  all'invito ora si calcola.
- **Database di sviluppo**: `gestionale` NON ha ancora il nuovo schema (migrazioni 0003, 0008 e 0011
  corrette sul posto): lo applica il coordinatore con l'utente, a mano, dopo questo branch. Le
  prove nel browser sono state fatte su un database usa e getta, `gestionale_web`.
- **Verifiche**: test d'integrazione, clippy, fmt, `check` e `check:i18n` del web verdi; contratto
  OpenAPI identico a `web/src/lib/api/openapi.json`.
- **Revisione finale**: `task_assignee` ha ora una colonna `id` (chiave `(tenant_id, id)`, unico
  `(tenant_id, task_id, person_id)`): l'audit registra `entity_id` e `undo_operation`, che ritrova
  le righe per `id`, annulla anche una fusione in cui era assegnato solo il doppione. Lo stesso
  limite, da prima di questo branch, resta sulle altre tabelle senza `id` che puntano a una
  persona: `attendance`, `offer_staff`, `offer_teacher`, `notification_preference`. Inoltre: chi
  ha chiuso una cosa da fare si fissa solo alla chiusura (riordinare o rinominare gli stati non lo
  riattribuisce, e `replace_statuses` riallinea solo gli stati che cambiano categoria); le cose da
  fare spostate da uno stato tolto vanno in fondo alla colonna, rinumerata; i mezzi di contatto
  (`/contact-channels`) li legge qualsiasi account; nella cronologia l'autore di un contatto è chi
  ha contattato; il filtro `person_id` delle cose da fare comprende gli assegnati; un tipo di
  relazione che parte da un'organizzazione non si usa fra persone; gli stati di un progetto
  archiviato non si cambiano (`project.archived`); oggetto vuoto del contatto:
  `contact.subject_required`.
- **Portata dei contatti** (6/12/2026): `contact_log` ha la sua policy `reach`
  (`contact_log_reachable(id)` in `0011`): un ruolo limitato vede, modifica e cancella un
  contatto solo se tutte le persone fra le parti sono alla sua portata; prima ne leggeva oggetto
  ed esito e con `DELETE` cancellava in cascata anche le parti che non vedeva. La funzione non
  può essere `security definer` (la RLS forzata vale anche per `app_owner`) né avere
  `set app.reach` (un parametro non registrato lo imposta solo il superutente): svuota
  `app.reach` con `set_config` per leggere le parti e lo rimette. Test:
  `contacts::storico_dei_contatti_con_portata_limitata`.

## Date in UTC (6/12/2026)

- Gli istanti sono `timestamp` con l'ora UTC, come li scrive Laravel (`laravel::time::Timestamp`
  li legge così); i default sono `(now() at time zone 'utc')`. `dtstart` ed `exdates` restano
  `timestamp` in ora locale Europe/Rome.
- La transazione dell'ente non imposta più `timezone = 'Europe/Rome'`: la sessione resta in UTC
  (sqlx la apre così). Il giorno italiano è sempre esplicito: `tenancy::today()` o
  `(now() at time zone 'Europe/Rome')::date`; l'ora italiana di una colonna è
  `(col at time zone 'UTC') at time zone 'Europe/Rome'`, mai `col at time zone 'Europe/Rome'`
  (che su `timestamp` fa la conversione opposta) né `col::date`.
- sqlx legge `DateTime<Utc>` solo da `timestamptz`: i campi delle righe `FromRow` hanno
  `#[sqlx(try_from = "crate::support::time::Instant")]`; tuple e scalari leggono
  `col at time zone 'UTC'`. Il JSON dell'API resta in UTC con la `Z`.
- Gli intervalli in giorni sommati a `now()` contano giorni UTC (24 ore): attorno al cambio d'ora
  una scadenza può spostarsi di un'ora. Solo `undo_until` delle fusioni resta a giorni di
  calendario italiani, come dice il suo commento.

## Tutto allo standard di Laravel Rust (6/12/2026)

Branch `feat/standard-laravel-rust` (da main f67ed36). Spec in
`docs/superpowers/specs/2026-12-06-standard-laravel-rust-design.md`, inventario di partenza in
`docs/reports/laravel-rust-standard-audit.md` (con lo stato a fine lavoro).

- **Schema**: ogni migrazione è un `.rs` con lo schema builder, nessun `.sql`. Resta SQL, dentro lo
  stesso `.rs` come `tx.query(..).statement()` con un commento, solo ciò che il builder non sa fare
  senza cambiare lo schema: RLS, policy, audit, `grant`/`revoke`, funzioni e trigger, indici
  parziali, su espressione o con `desc`, `nulls not distinct`, i due vincoli di esclusione, i
  constraint trigger, la vista `installment_status`, le FK `on delete set null (colonna)`. Nomi di
  vincoli e indici invariati; le 4 chiavi primarie `activity*_pkey` delle tabelle `offer*` hanno ora
  il nome predefinito. `ops/schema-dump.sh` scarica lo schema delle migrazioni per confrontarlo.
- **Tipi**: istanti `timestamp` in UTC (vedi «Date in UTC»), `dtstart` in ora locale; array come
  `jsonb` (con il controllo `jsonb_typeof(…) = 'array'`); durate in interi con l'unità nel nome
  (`duration_minutes`, `duration_months`, `…_offset_months`/`…_days`); periodi in due colonne
  `starts_at`/`ends_at` (esclusioni su `tsrange`); IP come testo. Il JSON dell'API non cambia.
- **Formato dei file**: backup e esportazioni dichiarano `"format": 2`; quelli di prima si
  rifiutano con un errore chiaro, senza convertitore (decisione dell'utente).
- **Test**: i test SQL di `db/tests/` sono in `tests/it/schema.rs`, sullo schema vero di `migrate`;
  `db/test.sh` e il job `db` della CI non ci sono più. I test preparano i dati con factory e
  `tenancy::run`.
- **Dati di sviluppo**: seeder `dev` (`db:seed dev --database owner`) ed `examples`
  (`db:seed examples`) in `database/seeders/`, al posto di `seed-dev`/`seed-examples`. Comandi e
  backup usano la connessione `owner` di Laravel (`sql::owner()`).
- **Pulizia**: via `src/mail.rs` (non compilato) e i doppioni di `laravel::db::is_unique_violation`
  / `is_foreign_key_violation` in `sql.rs` (resta `sql::constraint`).
- **Backup notturno nello scheduler**: `backup-all` gira alle 01:00 UTC se c'è `BACKUP_DIR`, con
  `BACKUP_KEEP_DAYS` giorni (altrimenti i 14 del comando); senza cartella il compito non c'è e lo
  scheduler va avanti. Niente cron esterno; la cartella va ancora copiata fuori sede.
- **IP del client**: `TRUST_PROXY` non è più `true`/`false` ma l'elenco degli indirizzi o delle reti
  dei proxy (es. `172.18.0.0/16`; `false` o vuoto = nessuno; `*` e valori non validi fermano
  l'avvio). Laravel accetta `X-Forwarded-For` solo da quei proxy e prende l'ultimo indirizzo che non
  è un proxy; `tenancy::client_ip` è `request.ip()` di Laravel, quindi limiti, audit e
  `sessions.ip_address` coincidono. I test e la CI hanno `TRUST_PROXY=127.0.0.1`.
- **Database di sviluppo**: `gestionale` ha ancora lo schema di prima. `ops/dev-db-standard.sql` lo
  converte tenendo i dati (in una transazione, come `app_owner`, rilanciabile); provato su un
  database costruito dal codice di f67ed36 con `seed-dev`/`seed-examples` e righe aggiunte per ogni
  tipo: schema uguale a quello delle migrazioni salvo la posizione delle 8 colonne nuove (in fondo alla tabella), valori uguali
  (istanti UTC, elementi degli array, mesi e giorni, estremi dei periodi, IP, `dtstart`), `migrate`
  senza nulla da fare. Si applica a `gestionale` solo con l'ok dell'utente, dopo un backup e una
  prova sulla copia del backup.

## Media: allegati, avatar dei progetti e foto (7/12/2026)

Branch `feat/media`; spec in `docs/superpowers/specs/2026-12-07-avatars-and-photos-design.md`.

- **Una tabella `media`** (in `0010_comunicazioni_e_dati`) per tutti i file legati a una riga, alla
  maniera di spatie/laravel-medialibrary: `model_type`/`model_id` del proprietario, `collection`,
  nome, tipo, dimensione, `sha256`, `encrypted` (la seconda cifratura dei documenti particolari),
  `custom_properties` (oggetto JSON, `{}` se vuoto), `path` sul disco dell'ente, chi e quando.
  Prende il posto di `person_document_file` (0003), `expense_attachment` (0005), `task_file`
  (0008) e `asset_file` (0009), tolte dai loro file. Fuori dall'audit, come le quattro di prima
  (i byte non vanno nel registro); RLS `tenant_isolation` con FORCE come le altre tabelle.
- **Collezioni dichiarate nel codice** (`Collection` in `src/actions/media.rs`, come
  `registerMediaCollections`): per ognuna modello, nome, uno o più file, tipi e dimensione ammessi,
  disco. `person_document`·`file`, `asset`·`files`, `expense`·`attachment`, `task`·`files`
  (allegati di prima, stessi indirizzi e regole), `project`·`avatar`, `person`·`photo`,
  `organization`·`photo` (immagini PNG/JPEG/WebP fino a 512 KB, `image.invalid`). Il database
  tiene le coppie ammesse (`media_collection_check`) e un solo file nelle collezioni da uno:
  indice unico parziale `media_single_key` (`where collection <> 'files'`).
- **Trigger al posto delle chiavi esterne**: il proprietario è polimorfico, quindi
  `media_owner_deleted('<modello>')` dopo la cancellazione su ognuna delle sette tabelle toglie
  le sue righe. Non c'è catena: la chiave esterna `person_document_tenant_id_person_id_fkey` non è a
  cascata, quindi una persona con documenti non si cancella; la pulizia passa dall'anonimizzazione
  (lo svuotamento del cestino chiama `gdpr::anonymize`).
- **Lavoro notturno `media-orfani`** (02:30 UTC, `media::sweep_all`): per ogni ente attivo toglie
  dai dischi delle collezioni (`documenti`, `beni`, `spese`, `cose-da-fare`, `foto`) i file senza
  riga in `media` più vecchi di 24 ore (quelli più giovani possono essere di una richiesta in
  corso). Non guarda `immagini`, `esportazioni`, `import`. Copre anche il vecchio shortcut dei
  file di un bene cancellato rimasti sul disco.
  **Attenzione**: tutti i database di sviluppo condividono `storage/app/private/enti`, e la pulizia
  cancella ciò che la `media` del proprio database non elenca. Su una copia di `gestionale` (stessi
  enti) non lanciare mai `ops/dev.sh` né `schedule:work`, a meno che la copia non abbia una sua
  cartella dei file: toglierebbe i file caricati nel `gestionale` vero dopo la copia.
- **Fusione delle persone**: se la persona tenuta non ha foto prende una copia di quella del
  doppione (file suo), con `custom_properties = {"merge_id": …}`; l'annullamento della fusione
  toglie la copia ritrovandola da lì.
- **Formato 3**: `crate::support::EXPORT_FORMAT` passa a 3 (backup dell'ente e configurazione):
  le tabelle cambiano, i backup in formato 2 si rifiutano (`backup.format_obsolete`), taglio netto
  senza convertitore come per il formato 2.
- **Perché non `brand_asset`**: lì i file sono per impronta, condivisi e immutabili (restano per i
  documenti emessi), mentre una foto tolta deve sparire davvero. `brand_asset`, esportazioni e
  file da importare restano come sono: non sono file di una riga.
- **Progetti**: `project.color` (`#rrggbb` minuscolo, `project_color_check`) e `project.icon`
  (solo i nomi di `ICONS` in `src/actions/project_avatar.rs`), in `0008_organi_e_staff`.
- **Database di sviluppo**: `ops/dev-db-media.sql` converte un database delle migrazioni di main
  tenendo i dati (in una transazione, come `app_owner`, rilanciabile): crea `media` come le
  migrazioni, copia le righe delle quattro tabelle con lo stesso `id` e lo stesso `path` (i
  giustificativi delle spese, che non avevano `id`, ne prendono uno nuovo, con dimensione e
  impronta nulle), toglie le quattro tabelle e aggiunge colore e icona dei progetti. Precondizione:
  nessuna riga con i byte ancora in una colonna `bytea` (`path` nullo): altrimenti lo script si
  ferma, e va prima lanciato `files:from-database` dal codice di main (su questo branch il comando
  non conosce più le quattro tabelle). Provato su un database costruito dalle migrazioni di main
  con righe in tutte e quattro le tabelle: schema uguale a quello delle migrazioni salvo la
  posizione di `color`/`icon` (in fondo a `project`), righe uguali, RLS, FORCE, trigger e permessi
  come nel database delle migrazioni, `migrate` senza nulla da fare. Si applica a `gestionale` solo con l'ok
  dell'utente, dopo un backup e una prova sulla copia del backup.

## Tipi di consenso dell'ente (8/12/2026)

Spec `docs/superpowers/specs/2026-12-08-consent-kinds-design.md`. Ogni ente può aggiungere
tipi di consenso oltre ai cinque di sempre, rinominarli, segnarli obbligatori per l'iscrizione dal
portale e archiviarli.

- **Dati**: tabella `consent_kind` (`0010`, con RLS e audit come le altre). I cinque tipi di sempre
  (`privacy`, `images`, `regulation`, `marketing`, `code_of_conduct`) restano nel codice: la tabella
  tiene solo i tipi dell'ente e le modifiche ai cinque (nome, obbligatorio, archiviazione).
  `notice_kind_check` è tolto da `notice`: il tipo si controlla nell'applicazione.
- **API**: `GET/POST /consent-kinds`, `PUT /consent-kinds/{code}`. Errori `consent_kind.invalid` e
  `consent_kind.code_taken`.
- **Regole**: le informative accettano solo tipi non archiviati dell'elenco; la scheda della persona
  mostra i tipi archiviati solo a chi ha già risposto; il portale prende le informative obbligatorie
  dall'elenco. Le informative in vigore di un tipo archiviato restano e si esportano; l'importazione
  le accetta, ma non pubblica né modifica quelle di un tipo archiviato dai gestori.
- **Importazione**: il file non riattiva né rinomina un tipo (come per ogni colonna nulla: `strip`
  scarta `archived_at` e `name_i18n` vuoti): per riattivarlo o rinominarlo si usa `PUT /consent-kinds/{code}`.
- **Web**: card dei tipi in Impostazioni → Informative.
- **Database di sviluppo**: `ops/dev-db-consent-kinds.sql` (una transazione, come `app_owner`,
  rilanciabile) crea `consent_kind` con RLS, FORCE, policy, audit e permessi come le migrazioni e
  toglie `notice_kind_check`. Provato su un database costruito dalle migrazioni di main (applicato
  due volte): lo schema scaricato è identico a quello delle migrazioni di questo branch, senza
  differenze nemmeno d'ordine. Applicato a `gestionale` il 9/12/2026 con l'ok dell'utente, dopo
  un backup (`~/backup-gestionale/2026-12-09-consent-kinds`) e una prova su una copia (tolta):
  `consent_kind` e `notice` identiche a quelle delle migrazioni.

## Documenti delle persone come link (9/12/2026)

Spec `docs/superpowers/specs/2026-12-09-document-links-design.md`. Un documento della persona può avere un link
`https://` (es. il modulo firmato su Google Drive) al posto del file, e lo staff può nasconderlo
dal portale.

- **Dati**: `person_document.link_url` (nullo, vincolo `person_document_link_check`: `https://` con
  un host, fino a 2048 caratteri) e `portal_hidden` (falso di partenza), in `0003`.
- **API**: `PUT /documents/{document}` (`documents.update`, `person.write`) col corpo intero
  `{link_url, portal_hidden}`; il link si taglia, vuoto lo toglie, si salva normalizzato da
  `reqwest::Url`. Errori `document.link_invalid` e `document.file_or_link` (un documento ha un file
  oppure un link: rifiutati sia il link su un documento col file sia il caricamento su uno col link,
  anche dal portale). `PersonDocument` ha `link_url` e `portal_hidden`; `DocumentInput` non cambia,
  quindi il portale non registra link.
- **Particolari**: senza `health_data.read` il back-office vede `link_url` nullo, e un suo `PUT`
  non tocca il link salvato (cambia solo la spunta). Chi apre il link non resta nell'audit.
  Se prova a scrivere un link nuovo, riceve il rifiuto del permesso (403) invece di un 204 che lo ignora.
- **Esportazione GDPR**: l'esportazione della persona include `link_url` anche dei documenti
  particolari per chi ha `data.export`: è solo un indirizzo, dietro il controllo d'accesso di Drive
  (art. 15).
- **`PUT` a corpo intero**: in `PUT /documents/{document}` un `link_url` assente vale nullo e toglie
  il link; i client mandano sempre il corpo completo, come fa il web.
- **Portale**: `actions::documents::list` prende `Audience` (staff, con o senza permesso sanitario,
  o portale); il portale non vede i nascosti, e il loro file (lettura e caricamento) è 404. Il
  nascosto conta per il semaforo, le condizioni delle offerte e gli avvisi di scadenza.
- **Web**: scheda della persona (campo link, spunta, etichetta, matita per i documenti già
  registrati), portale (il link al posto del file). Il salvataggio a due passi riusa il documento
  già creato se il secondo passo fallisce.
- **Database di sviluppo**: `ops/dev-db-document-links.sql` (una transazione, come `app_owner`, non
  rilanciabile). Provato su un database costruito dalle migrazioni di main: lo schema scaricato è
  identico a quello delle migrazioni di questo branch. Applicato a `gestionale` il 9/12/2026 con
  l'ok dell'utente, dopo un backup (`~/backup-gestionale/2026-12-09-document-links`, `pg_dump -Fc`
  come `postgres`: `app_owner` non legge le tabelle con FORCE RLS) e una prova su una copia (tolta).
  `gestionale_test` è già allineato.
- **Attenzione a `target`**: la cartella principale e un worktree montano entrambi il codice in `/w`
  e condividono il volume `gestionale-laravel-target`: cargo può riusare il binario dell'altra
  cartella se i sorgenti di questa sono più vecchi. Dopo aver lavorato in un worktree, un `touch`
  dei `.rs` prima di `ops/cargo.sh` (o `ops/dev.sh`) nella cartella principale.
- **Prova nel browser**: su un database usa e getta (`gestionale_link`, tolto), ente
  `esempio-sport`: link non valido rifiutato e nuovo tentativo senza doppioni, link aperto in una
  scheda nuova con `noopener noreferrer`, documento nascosto assente nel portale della mamma (file
  404), documento visibile col link e senza caricamento.

## Anagrafica unica: persone e organizzazioni come un soggetto (10–11/12/2026)

Progetto in `docs/superpowers/specs/2026-12-10-unified-registry-design.md`, schema in
`docs/data-schema.md` (§5.3, `party`). Strada scelta: supertipo `party` con `person` e
`organization` come dettaglio, stesso `id`; i collegamenti «solo persona» restano verso `person`.

- **Fasi** (ognuna con `ops/anagrafica-unica/faseN.sql` e `faseN-ritorno.sql`, come `app_owner`, in
  una transazione; prima `ops/anagrafica-unica/backup.sh`, conteggi prima e dopo con
  `ops/anagrafica-unica/conteggi.sql`, prova su una copia):
  1. `party` riempito da persone e organizzazioni, `sync_party`, policy `reach` (le organizzazioni
     le vedono tutti gli operatori);
  2. `GET /parties`, ricerca e Ctrl K con le organizzazioni, elenco Anagrafica nel web (solo codice);
  3. colonne generate `party_id` sulle coppie (recapiti, storico, cose da fare, prestiti, relazioni,
     pagatore);
  4. spese, preventivi, pratiche (anche a persone), `fiscal_document.recipient_party_id`, foto come
     raccolta `party`·`photo`;
  5. soci enti: `legal_entity.admits_entity_members`, `organization_id` e
     `representative_person_id` su domande e rapporti, addebiti e pagamenti degli enti
     (`/organizations/{id}/charges`, `/organizations/{id}/payments`);
  6. esportazioni: elenco `parties`, enti fra i soci attivi (solo codice);
  7. contratto: solo `party_id` negli input (tolte `organization_id` di preventivi, fatture, spese e
     pratiche, `person_id` di ammissioni e domande; cambio non compatibile).
- **Su `gestionale`**: applicate le fasi 1, 3 e 4 con l'ok dell'utente; la 5 aspetta l'ok (provata
  su una copia: conteggi uguali, ritorno e riapplicazione riusciti). `gestionale_test` e
  `gestionale_ui` hanno tutte le fasi. Fino alla fase 5 l'API di sviluppo (3110) non va riavviata
  col codice di questo branch: le query sui soci usano colonne che `gestionale` non ha.
- **Cosa non fanno gli enti**: niente solleciti automatici dei loro addebiti (lo scadenzario
  guarda le persone), niente liste di invio ai soci enti (si scrivono ai loro recapiti), niente
  credito prepagato (`prepaid_account`) né tessere (`card`), che restano della persona; il
  rappresentante vota e firma, la quota la paga l'ente. Nessun controllo del limite dell'art. 35.
- **Non fatto**: le colonne doppie di `person`/`organization` (codice fiscale, email, telefono)
  restano la fonte e `party` ne è la copia tenuta dai trigger: toglierle significherebbe spostare
  la scrittura su `party` in tutti gli handler, senza un guadagno per chi usa il gestionale.
  Archivio delle organizzazioni: dopo, se serve (cestino e unione dei doppioni: vedi sotto).
- **Dati d'esempio**: i codici fiscali degli enti d'esempio hanno ora la cifra di controllo
  giusta (prima il salvataggio dell'ente dava `legal_entity.tax_code_invalid`).

## Contabilità: bozze, TD04, invio per email, movimenti liberi

- **Bozze delle fatture** (migrazione 0018, `invoice_draft`): numero e data solo all'emissione,
  che tiene lo stesso id; `fiscal_document` resta immutabile.
- **Nota di credito TD04** collegata alla fattura elettronica (sezionale `fe`, numero `NC…`), per
  tutto, un importo o alcune righe.
- **Invio del PDF per email** (migrazione 0019, `document_email`) di fatture, note di credito e
  preventivi, dalla coda dei messaggi; il testo lo scrive chi invia (`document-email` non è fra i
  modelli che l'ente personalizza).
- **Movimenti liberi** (`actions::movement_edits`, `PATCH`/`DELETE /movements/{source}/{id}`,
  `POST /movements/impact`, `DELETE /bank/transactions/{id}/match`): incassi (anche di quote e
  iscrizioni), commissioni, rimborsi, spese, movimenti a mano e giroconti si correggono e si
  tolgono. Niente più `ensure_unreconciled`: la riga della banca si scollega da sé; ricevute e
  fatture non cambiano (l'avviso lo dice); l'incasso tolto passa ad annullato senza nota di
  credito, coi suoi rimborsi; se scende o sparisce, le ripartizioni si riducono dalle rate più
  lontane, le quote non più pagate tolgono il periodo nato dal pagamento e il socio si ricalcola.
  Restano fuori compensi e rimborsi spese (da Collaboratori) e le prenotazioni già confermate da un
  incasso tolto (non tornano «trattenute»).

## Esportazioni con richieste OData (11/12/2026)

- Linguaggio: un sottoinsieme di OData v4 con nomi in inglese (`persons?$select=lastName,firstName&$filter=age lt 18 and enrollments/any(x: x/status eq 'active')&$compute=installments/$filter(status eq 'overdue')/aggregate(open with sum) as Scaduto`).
  Lo usano la pagina `/esportazioni/personalizzata` (costruttore visuale ↔ testo), i modelli salvati
  (`dataset = "query"`, `filters.q`) e il connettore MCP (via `GET /queries/preview` e `/queries/file`).
- `src/actions/odata/`: `parse` (lettura), `catalog` (insiemi, campi, collegamenti, permessi, codici
  ammessi), `compile` (SQL: collegamenti uno-a-uno come `left join`, uno-a-molti come sottoquery
  correlate, valori sempre parametri), `mod` (esecuzione nella RLS dell'account, `statement_timeout` 20 s,
  massimo 50 000 righe, oltre un file è un errore e non si taglia). Niente SQL libero, niente campi
  personalizzati con dati particolari; il registro infortuni vuole `injury.manage`.
- Permessi: ogni insieme toccato chiede il suo (`person.read`, `payment.record` per rate, incassi,
  addebiti). I modelli salvati e gli invii programmati girano come l'autore e ricontrollano i suoi
  permessi a ogni esecuzione (prima un modello su una lista girava senza controllo).
- Il tipo dei campi nel contratto si chiama `QueryKind`, per non scontrarsi con `Kind` delle condizioni.

### Gli elenchi pronti sono richieste OData (16/12/2026)

- **Un elenco è una richiesta già scritta** (`actions::lists`): insieme, colonne con la loro
  intestazione, condizioni fisse e ordine. Filtri, ricerca, ordine e colonne scelte diventano pezzi
  della stessa richiesta. `GET /lists` dà `q` (la richiesta di partenza), `GET /lists/{code}/preview`
  dà `q` con le scelte fatte; anteprima, file e modelli salvati passano tutti dal motore OData.
- **`/lists` è nell'area Esportazioni** di chiavi e connettore MCP, come `/queries` (era in Anagrafica): gli
  elenchi contengono anche contabilità e tesseramento (`docs/mcp-areas.md`).
- **In più rispetto alla specifica**: l'intestazione di una colonna (`$select=birthDate as 'Nato il'`)
  e i nomi fra apici per le colonne calcolate (`$compute=documents/$count as 'N. documenti'`), che
  `$select` e `$orderby` possono nominare. `$search='testo'` cerca, senza badare alle maiuscole,
  nelle colonne scelte come si leggono e nei campi principali dell'insieme.
- **Insiemi nuovi** (`odata::sets`): `parties`, `movements`, `taxDeductions`, `revenueSections`,
  `fiscalDocuments`, `fiscalSeries`, `bookings`, `bookingParticipants`, `relationships`,
  `engagements`, `injuries`; `offers` è anche di partenza. Quasi tutti sono sottoquery, le stesse
  delle pagine (`ledger::MOVEMENTS`, `staff::ENGAGEMENTS`). `taxDeductions` ha una riga per entità e
  una per tutte insieme: si sceglie sempre con `scope`.
- **Campi decisi dall'ente** (`odata::dynamic`): `custom/<chiave>` per persone e rapporti,
  `answers/<chiave>` per le prenotazioni; si leggono solo se la richiesta li nomina, con le regole di
  `custom_fields::readable`.
- **Modelli salvati**: si salvano sempre come `dataset = 'query'`; chi manda ancora il codice di un
  elenco salva la richiesta che gli corrisponde. Quelli di prima si convertono con
  `ops/cargo.sh run -- exports:to-queries` (si può rilanciare), che tiene in `filters.before` ciò che
  c'era; un modello non convertito si esporta lo stesso. Per tornare indietro, come proprietario del
  database:

  ```sql
  update export_template
  set dataset = filters -> 'before' ->> 'dataset', columns = filters -> 'before' -> 'columns',
      filters = filters -> 'before' -> 'filters'
  where dataset = 'query' and filters ? 'before';
  ```

## Cestino e doppioni delle organizzazioni (11/12/2026)

- **Migrazione 0021** (`0021_cestino_delle_organizzazioni`; la 0020 è di un altro branch):
  `organization.deleted_at`, `deleted_by_account_id` (FK verso `account`) e
  `merged_into_organization_id` (FK verso `organization`, `on delete set null` della sola
  colonna); `sync_party_from_organization` copia anche `deleted_at` su `party`, così `/parties` e
  chi legge `party` lasciano fuori da sé le organizzazioni nel cestino; funzione
  `merge_organization_refs(kept, merged)` (`security definer`, come `merge_person_refs`).
- **Cestino**: `DELETE /organizations/{id}`, `GET /trash/organizations`,
  `POST /organizations/{id}/restore` (permesso `trash.restore`, 30 giorni come le persone).
  Escluse da `/organizations`, `/parties`, dalle relazioni (persona e organizzazione) e dall'elenco
  dei soci; la scheda si legge (`deleted_at`, `merged_into_organization_id` nel contratto), la
  policy `update` la rifiuta come 404, e `parties::pair` rifiuta documenti nuovi (spese, preventivi,
  fatture, pratiche, movimenti) per un'organizzazione nel cestino; addebiti, incassi, fatture e
  preventivi già fatti restano e si leggono. Dopo i 30 giorni restano nel cestino senza ripristino:
  niente anonimizzazione (non sono dati di una persona) né cancellazione (i documenti le citano).
- **Doppioni**: `GET /organizations/duplicates` (stesso codice fiscale o partita IVA, senza spazi,
  maiuscole né «IT», anche incrociati), `POST /organizations/merge` (`person.merge`), azione
  `actions::organizations::merge`: chiude il socio doppio nella stessa entità (`end_reason =
  'merge'`), toglie le relazioni fra le due, sposta ogni chiave esterna verso l'organizzazione e
  `document_email.party_id` (riga doppia tolta, come per le persone); chi resta prende i campi vuoti
  e i campi personalizzati che non ha, e la foto se non ne ha; l'altra va nel cestino con il segno.
  Restano al doppione: i documenti fiscali (immutabili: `recipient_party_id` non cambia) e
  l'audit. Niente annullamento né «sono diverse» (a differenza delle persone).
- **Web**: «Sposta nel cestino» e «Doppioni» nel ⋯ della scheda, avviso e ripristino sulla scheda
  nel cestino, organizzazioni nel Cestino e nei Doppioni (unione con scelta di quale resta);
  sotto la sede un suggerimento (non un errore) se manca la provincia.
- **Test**: `organizations::cestino_e_ripristino`, `organizations::doppioni_e_unione` (un
  riferimento in ogni tabella spostata; l'elenco delle colonne è fisso nel test, una tabella nuova
  verso `organization` lo fa fallire finché non si aggiunge).

## Via l'accesso di supporto (12/12/2026)

Tolto del tutto l'ingresso di un operatore della piattaforma in un ente come un suo account: la
finestra «entra come» della console (con `platform_tenant_accounts`), `support_accesses` (store,
`/auth/support`, index), la pagina Impostazioni › Accessi di supporto, il segno `support` nella
sessione (che saltava la verifica in due passaggi e vietava l'autorizzazione OAuth),
`/me.support_operator` col suo avviso, il conteggio nella console e la riga nell'esportazione
dell'ente. La migrazione `0024_via_gli_accessi_di_supporto` toglie `platform.support_access`
(il numero `0023` è lasciato a un altro ramo in corso). Restano `audit_log.operator_id`, l'azione
`impersonate` (righe storiche) e l'argomento `operator` di `tenancy::act_as`/`run_by` (il recupero
dell'accesso scrive come operatore). Per aiutare un ente ora: un account che l'ente stesso crea per chi lo assiste (con il ruolo che serve, da togliere alla fine), oppure, se l'ente è rimasto senza amministratori, il recupero dell'accesso.

## Chiavi API con limiti e consenso MCP per area (12/12/2026)

- **Chiavi dell'API pubblica**: descrizione, scadenza (`expires_at`) e indirizzi ammessi
  (`allowed_ips`, IP o reti CIDR confrontati col tipo `inet`, l'IP è `tenancy::request_ip`); una
  chiave scaduta è un 401, da un indirizzo fuori elenco un 403 (`api_key.ip`). L'ultimo uso si
  aggiorna al più una volta al minuto. La chiave intera si vede solo nella risposta della
  creazione; la nuova chiave si crea su una pagina sua (`/impostazioni/api/nuova`), non più in
  un dialogo. I permessi restano quelli che `/v1` serve (`enrollments.read`, `offers.read`).
- **Consenso MCP per area**: `oauth_grant.levels` (jsonb) con Nessuno/Lettura/Scrittura per area;
  aree, percorsi e regole in `docs/mcp-areas.md`. Le autorizzazioni di prima (`levels` vuoto)
  valgono col loro `scope` in ogni area.
- Migrazione `0025_chiavi_e_consensi_per_area` (0023 e 0024 sono di altri rami).
- **Test**: `public_api::scadenza_indirizzi_e_segreto_della_chiave`,
  `mcp::livelli_per_area_del_consenso`, unitari `actions::oauth` e `actions::api_keys`.

## Chiavi dell'API con livelli per area e accesso all'API interna (12/12/2026)

- **Livelli per area** sulle chiavi (`api_key.levels`), con le aree di MCP (`actions::oauth::AREAS`);
  la pagina `/impostazioni/api/nuova` ha la tabella area × livello (componente
  `area-levels.svelte`, lo stesso del consenso `/autorizza`), con i preset «Solo lettura» e
  «Nessuno». L'elenco mostra i livelli e chi ha creato la chiave; `GET /api-keys` ora risponde
  `{keys, can_write}`.
- **API interna con la chiave** (`actions::api_keys::through`, dentro `resolve_tenant`): come
  l'account che l'ha creata, sopra il livello della chiave; regole in `docs/mcp-areas.md`.
- **Scrittura** solo da chi ha `role.manage`, con scadenza entro un anno.
- `/v1` com'era per le chiavi di prima (decidono gli `scopes`); le nuove vogliono la lettura in
  Iscrizioni e attività. Le chiavi di prima non si riscrivono: i loro livelli si calcolano alla
  lettura (`key_levels`).
- Migrazione `0026_chiavi_con_livelli_per_area`: `levels`, `scopes` anche vuoto, azione `api_key`
  nel registro.
- Spaziatura dei gruppi di caselle nei moduli: le liste dentro un `FieldSet` stanno in un
  `data-slot="checkbox-group"` senza il vuoto del `FieldSet` fra una riga e l'altra (tessere,
  kit in prestito, componenti aggiuntivi, accessori mancanti, rate da abbinare in Banca).
- **Test**: `public_api::la_chiave_apre_l_api_interna_area_per_area`,
  `chiavi_in_scrittura_solo_agli_amministratori_e_con_scadenza`,
  `la_chiave_sull_api_interna_ha_il_suo_limite`, e la chiave di prima su `/v1` in
  `integrazione_legge_le_iscrizioni_con_la_chiave`.
## Email inviate (12/12/2026)

Impostazioni › Email inviate: il registro di `message` per gli amministratori, col permesso nuovo
`email_log.manage` (nel catalogo, quindi del ruolo `admin` senza migrazione, assegnabile agli altri
ruoli fra le impostazioni).

- **Migrazione `0027_registro_delle_email`** (0026 è di un altro ramo): su `message` `attempts`,
  `last_attempt_at`, `cancelled_at`, `skip_reason` (`suppressed`, `deceased`, `opt_out`),
  `source_type`/`source_id`, `resent_from_id` (con `on delete set null`), `sent_by_account_id`;
  stati in più `cancelled` e `skipped`.
- **Coda**: `enqueue_email` scrive anche i messaggi che non partono (`skipped`, payload senza
  segreti) e restituisce sempre `None` per loro; `enqueue_logged` dà l'id in ogni caso. L'oggetto
  si scrive subito (testo di sistema) e al tentativo quello composto col modello dell'ente. Ogni
  tentativo conta in `attempts`, l'errore resta sul messaggio. I segreti (`secret_*`) escono solo
  a invio riuscito e all'annullamento: un messaggio fallito li tiene per «Ritenta».
  `mark_message` tocca solo un messaggio ancora in coda (uno annullato resta annullato).
- **Rimbalzi**: il webhook segna `bounced` il messaggio (dal `provider_ref`, ora facoltativo nel
  corpo, o l'ultimo inviato all'indirizzo negli ultimi tre giorni); risponde `message_marked`.
  Il webhook non ha un ente: la funzione `message_bounce` (`security definer`, solo `app_user`)
  imposta `app.tenant_id` ente per ente, perché la RLS forzata vale anche per il proprietario.
- **API**: `GET /sent-emails` (a pagine, filtri `status`, `template`, `q`, `from`, `to`),
  `GET /sent-emails/{id}` (con l'anteprima senza segreti e i rinvii), `POST …/retry` (solo
  `failed`), `…/cancel` (solo `queued`), `…/resend` (1–10 indirizzi). Le azioni vanno in
  `audit_log` (entità `message`, la tabella non ha il trigger).
- **Cosa si rinvia** (`actions::sent_emails`): una copia senza segreti per le comunicazioni
  normali; `document-email` si rifà con `document_emails::send` (PDF rigenerato, serve anche
  `payment.record`); non si rinviano né si rimostrano le email con un link che vale una volta
  (`auth-*`, `booking`, `booking-place-free`, `booking-moved`, `export-ready`,
  `access-recovery-notice`):
  `sent_email.not_resendable`, il link nuovo si chiede dalla sua pagina. Il riepilogo serale si
  rivede ma non si rinvia.
- **Test**: `sent_emails::*` (filtri ed ente, permesso, ritenta/annulla/rinvia, non partite,
  rimbalzo, anteprima senza segreti), unitario `actions::sent_emails`.

## Verifica in due passaggi degli operatori della console (12/12/2026)

- **Migrazione 0028** (`due_passaggi_degli_operatori`): `platform.operator` ha `totp_secret_enc`
  (AES-GCM con la chiave della piattaforma, dati associati uso `platform.operator.totp` e id
  dell'operatore: gli operatori non hanno un ente, quindi niente chiave dell'ente),
  `totp_confirmed_at`, `totp_last_step` (contro il riuso di un codice) e `recovery_code_hashes`
  (`jsonb`, SHA-256 in esadecimale dei codici normalizzati). `platform.operator_session` ha
  `stage` (`setup`, `challenge`, `active`); le sessioni di prima si cancellano. Grant per colonna
  di `update` su `platform.operator` e `delete` sulle sessioni (l'uscita prima non poteva
  cancellare).
- **Accesso**: la password giusta apre una sessione ristretta: `setup` (15 minuti) se la verifica
  non c'è, `challenge` (5 minuti) se c'è; `OperatorMe.stage` lo dice al web. `GET
  /platform/2fa/setup` dà segreto, `otpauth://` e QR (lo stesso finché non è confermato), `POST
  /platform/2fa/confirm` lo conferma col primo codice e restituisce una volta i 10 codici di
  recupero, `POST /platform/2fa/verify` accetta codice dell'app o di recupero. Riuscite, la
  sessione ristretta si cancella e se ne apre una `active` di 8 ore (cookie nuovo).
  L'estrattore `Operator` rifiuta le sessioni ristrette con 403 `platform.two_factor_required`;
  `OperatorSession` (stadio qualunque) serve solo a `/platform/me` e ai passaggi della verifica.
- **Limiti**: i codici contano nello stesso limite della password (10 in 15 minuti per email,
  `operator-login|…`) e hanno il loro limite per IP in `guard.rs`.
- **`operator-add`**: un nuovo operatore parte senza verifica; rilanciato per uno che c'è già
  cambia nome e password ma la tiene. `--reset-2fa` la toglie (telefono e codici persi) e chiude
  le sue sessioni.
- **Web**: `/console` dopo la password mostra `console-two-factor.svelte` (QR, chiave, codice,
  codici di recupero da copiare o scaricare; oppure il codice), con i testi `twofa_*` già esistenti.
- **Test**: `console_two_factor::*`; gli helper di `console.rs` (`operator_session`,
  `operator_cookie`) attivano la verifica dall'API.

## Più tutori che autorizzano un rapporto (12/12/2026)

- **Migrazione 0040** (`tutori_che_autorizzano`): tabella `person_relationship_guardian_consent`
  (`relationship_id`, `guardian_id`, `consented_at`; unica per rapporto e tutore, FK al rapporto
  a cascata e alla persona), con RLS dell'ente, una policy `reach` che segue il rapporto (chi non
  vede il minore non vede chi l'ha autorizzato), trigger d'audit e grant ad `app_user`. Le colonne
  `guardian_consent_person_id` e `guardian_consent_at` di `person_relationship` sono tolte da 0003;
  se un database le ha ancora, la 0040 copia i valori ente per ente (la RLS forzata vale anche per
  il proprietario: `set_config('app.tenant_id', …)` nel ciclo, prima del trigger d'audit) e poi le
  toglie. Provata su una copia migrata col programma di `integrazione`.
- **API**: `NewRelationship.guardian_consent_person_ids` (lista, doppioni tolti; ognuno con tutela
  in corso e `can_sign`, altrimenti `relationship.guardian_consent_required`, anche se vuota quando
  serve); `PersonRelationship.guardian_consents` è la lista `{id, name, consented_at}`.
- **Lettori**: fusione (`merge_person_refs`), esportazione GDPR e anonimizzazione (`person_links`)
  passano dal catalogo, quindi la nuova chiave verso `person` è già compresa: alla fusione
  l'autorizzazione doppia si toglie, all'anonimizzazione resta (conteggiata in `retained`). Il
  registro della scheda (`party_activity`) mostra le autorizzazioni sia sul minore sia sul tutore.
- **Portale**: `PortalPerson.other_guardian` dice se il minore ha oggi un altro tutore che può
  firmare; la dichiarazione sull'altro genitore si chiede solo allora. Allo sportello la casella
  della dichiarazione nella firma di un'iscrizione compare solo con più tutori.
- **Limite noto**: l'annullamento di una fusione fatta prima della 0040 che aveva spostato un
  `guardian_consent_person_id` fallisce (la colonna non c'è più); riguarda solo il database di
  sviluppo.
- **Test**: `engagements::*`.
## Console della piattaforma rifatta (12/12/2026)

La struttura (pagine, API, scelte) è in `docs/console-structure.md`.

- **Migrazione 0029** (`console_della_piattaforma`): `platform.tenant` ha lo stato `archived`
  (vincolo `tenant_archived_check`: archiviato ⇔ `archived_at`), `export_path`, `exported_at`,
  `export_downloaded_at`; `platform.operator` ha `password_hash` facoltativa (invitato),
  `deleted_at`, `last_login_at`; `platform.operator_session` ha `ip` e `user_agent`. Tabelle
  nuove `platform.operator_invite` (hash del token, 48 ore, monouso) e `platform.operator_action`
  (il registro; indici SQL su `at desc` e sull'oggetto). Grant per colonna.
- **Rotte** (tutte con `Operator`, sessione completa): enti `GET|POST /platform/tenants`
  (ricerca `q`, `status`, `sort`, pagine), `GET|PUT|DELETE /platform/tenants/{id}`,
  `POST …/archive`, `…/restore`, `POST|GET …/export`; operatori `GET|POST /platform/operators`,
  `PUT|DELETE /platform/operators/{id}`, `POST …/status`, `…/reset-2fa`, `…/invitation`;
  `POST /platform/invitation/accept` (pubblica, limite per IP); profilo `GET|PUT
  /platform/profile`, `POST …/password`, `…/recovery-codes`, `DELETE …/sessions[/{id}]`;
  registro `GET /platform/operator-actions`.
- **Codice**: `actions::console` (registro, lucchetto degli operatori, `purge` dell'ente con la
  connessione `owner`, `app.tenant_id` e `session_replication_role = replica`),
  `actions::signups` (creazione dell'ente condivisa con l'attivazione dal sito), estrattore
  `auth::Client` (IP e user agent), job `platform.email` (`SendPlatformEmail`) per l'invito
  dell'operatore. `tenancy::resolve_tenant` non trova gli enti archiviati; i lavori periodici
  già prendevano solo gli enti `active`.
- **Errori nuovi**: `console.self`, `console.not_archived`, `console.archived`,
  `console.archive_expired`, `console.export_required`, `console.slug_mismatch` (campo `slug`),
  `console.email_taken` (campo `email`), `console.wrong_password` (campo `current_password`);
  `signup.slug_taken` ora segna il campo `slug`.
- **Web**: `/console/accesso`, `/console/invito`, e sotto `console/(area)` (barra laterale come
  il back-office dell'ente, testata sticky) enti, scheda, nuovo, modifica, recuperi, accessi
  falliti, operatori, registro, profilo.
- **Test**: `console_tenants::*`, `console_operators::*`, `console_profile::*`.
## Date singole degli spazi e scelta del giorno (12/12/2026)

Uno spazio (di solito un evento) si prenota in date precise: ogni data è un periodo di apertura di
un giorno (`space_period`, codice `data-aaaa-mm-gg`, stessa fascia in ogni giorno della
settimana) e l'orario normale resta vuoto, così gli altri giorni sono chiusi. Nessuna migrazione.
Una fascia può essere `{"all_day": true}`: un turno solo dalla mezzanotte alla mezzanotte
italiana (23 o 25 ore nei giorni del cambio d'ora, `space_periods::day_minutes`); da sola nel
suo giorno, con la sua capienza se lo spazio è condiviso. Prenotazioni, posti, lista d'attesa e
tariffe restano quelli dei turni.

`space_periods::Schedule` legge spazio, periodi e festività una volta e dà le fasce di ogni
giorno; `day_plan` lo usa per un giorno solo. `GET /spaces/{id}/days` e `/public/spaces/{id}/days`
(`actions::bookings::days_of`) danno i giorni con orari che si prenotano adesso (anticipo minimo e
massimo, al più un anno), coi turni, quelli liberi, i posti rimasti e se il giorno è intero.

Nel web: in «Prenotabilità» dello spazio la scelta «Orario settimanale e periodi» / «Date
singole» con l'elenco delle date; nelle pagine di prenotazione (pubblica, widget, portale)
`DayChoice` mostra la data unica come un fatto, fino a dieci date come elenco coi posti
(«Completo» o lista d'attesa), oltre un calendario coi giorni prenotabili; il giorno intero non
chiede l'orario (`SlotPicker`).

## Stati liberi delle prenotazioni per la segreteria e pagina della prenotazione (12/12/2026)

`POST /bookings/{id}/status` porta una prenotazione da qualunque stato a `confirmed`, `pending`,
`no_show`, `waitlist`, `cancelled` o `rejected` (`booking_flow::set_status`). Chiudere (annullata,
rifiutata, in lista d'attesa) passa da `close` (libera lo spazio, annulla gli addebiti); riaprire
occupa di nuovo lo spazio e rifà l'addebito di chi prenota. Se i posti dello spazio condiviso non
bastano risponde 409 `booking.over_capacity`; con `allow_over_capacity: true` va oltre
(`Room::Force` in `place_with`, che salta anche i posti per tariffa). Lo spazio esclusivo già
preso resta `space.busy` (vincolo di esclusione). `GET /bookings/{id}/activity` dà il registro
(audit di `booking`, dei partecipanti e degli addebiti).

Nel web la pagina della prenotazione ha lo stato e il menu per cambiarlo nella testata, i dati e
le risposte con le etichette del modulo, i partecipanti in tabella, il pagamento, la modifica e
il registro (`enrollment-activity.svelte` con `statusPrefix`, `format` e `hidden`).

Nella prenotabilità dello spazio la sezione «Posti» sceglie fra risorsa esclusiva ed evento con
posti (`shared_capacity` vuoto o no: nessuna colonna nuova), con capienza, persone per
prenotazione, prenotazioni aperte per persona e lista d'attesa; nelle date singole i posti liberi
di ogni data.

## Regole dei tutori su rapporti e domande di ammissione (12/12/2026)

- **Migrazione 0060** (`regole_dei_tutori`): `relationship_type.guardian_consent_rule` e
  `membership_type.guardian_signature_rule` (testo, default `one`, vincolo su `one`,
  `one_with_declaration`, `both`, gli stessi valori di `guardian_signature_rule` di modelli,
  offerte e tipi di offerta); `person_relationship_guardian_consent.declaration` (booleano, default
  falso); il vincolo `guardian_signature_subject_table_check` si ricrea con
  `membership_application`. Si può rilanciare (colonne solo se mancano, vincolo ricreato).
- **Rapporti**: `RelationshipTypeInput.guardian_consent_rule` (assente = `one`; altro valore:
  `relationship.guardian_rule_invalid`), `RelationshipType.guardian_consent_rule`;
  `NewRelationship.guardian_declaration`. Dopo i controlli di prima, la lista dei tutori deve
  soddisfare la regola con `signatures::complete` sui tutori che oggi possono firmare
  (`signatures::signing_guardians`): `both` li vuole tutti, `one_with_declaration` tutti o la
  dichiarazione; altrimenti `relationship.guardians_missing`. La dichiarazione si scrive sulle
  righe dell'autorizzazione e torna in `RelationshipConsent.declaration`. Il tipo si chiamava
  `GuardianConsent` come quello dei consensi (`person_consents`): nel contratto c'era solo l'altro
  (`{id, name, given}`), quindi `PersonRelationship.guardian_consents` era descritto male; ora ha
  il suo nome.
- **Domande di ammissione**: le firme dei tutori di un minore stanno in `guardian_signature` con
  `subject_table = 'membership_application'`, come iscrizioni e documenti. `ApplicationInput`
  accetta `signatures` (le firme presenti allo sportello; per un ente: `membership.invalid`);
  `POST /membership-applications/{id}/signatures` (`membership_applications::sign`, permesso
  `person.write`, solo domande in attesa di una persona) aggiunge una firma e restituisce
  `DocumentSignatures`; `Application.signatures` è lo stesso oggetto (regola solo se chi chiede è
  minorenne oggi, età dal database come per i documenti). Approvazione e pagamento rifiutano con
  `membership.signatures_missing` finché le firme non bastano; il rifiuto della domanda no.
  `signatures::of_document` diventa `of_subject(tabella, …)`.
- **`representative_person_id` resta**: è il rappresentante di un ente socio (chi vota e firma per
  l'organizzazione), non il tutore di un minore; passa a `membership` all'ammissione. Le firme dei
  tutori sono un'altra cosa e non lo toccano.
- **Configurazione**: le due regole entrano in esportazione e importazione (`config_io`).
- **Web**: Impostazioni → Organizzazione → Tipi di rapporto, campo «Tutori che devono
  autorizzare»; pagina del tipo di tessera, campo «Firme dei tutori per i minori» (nel `value` di
  `FormPage`); dialogo «Aggiungi un rapporto» con il suggerimento secondo la regola e la casella
  della dichiarazione quando serve; domande in Soci con la colonna Firme e «Firma {nome}» per chi
  manca, come i documenti emessi.
- **Test**: `engagements::regola_dei_tutori_del_tipo_di_rapporto`,
  `signatures::domanda_di_un_minore_firmata_dai_tutori`.

## Pagamento e note nella pagina della prenotazione (12/12/2026)

- **Dovuto dell'addebito a mano**: `PUT /charges/{charge}/amount` (`charge_amounts::update`,
  permesso `payment.record`), `ChargeAmountInput {amount_cents, kind, reason}` con `kind`
  `modification` (importo nuovo), `discount` (meno di prima) o `write_off` (gratis, 0). Vale per
  ogni addebito (prenotazione, iscrizione, a mano…), quindi anche dalla scheda della persona. È
  una rettifica `charge_adjustment` (i tipi c'erano già nel vincolo) con autore e motivo, che
  l'audit registra; le rate seguono in `charges::change_total`: la riduzione toglie dalle ultime
  rate aperte (annulla quelle che si azzerano), l'aumento va sull'ultima rata o su una nuova dovuta
  oggi. Rifiuti: `charge.documented` (409) se un incasso valido ripartito sulle sue rate ha una
  ricevuta o una fattura, `charge.paid_beyond` (409) se il nuovo importo è sotto il già ripartito
  (incassi non falliti né annullati), `payment.invalid` per l'addebito annullato (anche con la sua
  prenotazione) o un importo che non torna col tipo. `Charge.free` dice «gratis» (azzerato con un
  `write_off`).
- **Totale della prenotazione**: `booking_shares::TOTAL` è il listino più le rettifiche tranne
  quelle dell'annullo; `PAID`, `amount_cents` e le quote dei partecipanti lo usano. Prima era il
  solo listino: uno sconto lasciava la prenotazione «da pagare» per sempre. Una prenotazione chiusa
  tiene il suo prezzo (le rettifiche `cancellation` non contano).
- **Link del pagamento per email**: `CheckoutInput.send_email` su `POST /payments/online`; dopo
  l'avvio accoda la notifica `payment-link` (testi Fluent `payment-link-*` e
  `notice-payment-link-*` nelle tre lingue) a chi paga, con origine la prenotazione se l'addebito
  è suo. Senza email `person.without_email` e non parte nemmeno il pagamento (stessa transazione).
  Il link è in `secret_link`: come le altre email con un link che vale una volta, non si rinvia né
  si rimostra (`sent_emails::ONE_TIME`). Pagamento online spento: lo rifiuta `providers::start`
  come prima (`payment.invalid`).
- **Note della prenotazione**: migrazione `0070_note_della_prenotazione` (`person_note.booking_id`
  con chiave composta verso `booking`, `on delete cascade`, e indice parziale). Una nota della
  prenotazione è una nota della persona che ha prenotato: stessa RLS, audit, visibilità e
  permessi. `GET`/`POST /bookings/{booking}/notes` (`booking_notes`, `person.read` / `person.write`);
  modifica e rimozione da `/notes/{note}`. `notes::visible_notes` e `notes::write` sono condivisi.
- **Riaprire una prenotazione annullata**: `booking_flow::reactivate` riprende l'addebito di chi
  prenota invece di farne uno nuovo: una rettifica `cancellation` al contrario e una rata con la
  scadenza dell'ultima, con sconti e cambi d'importo di prima. Ne fa uno nuovo (a prezzo pieno)
  se l'addebito è annullato a mano o se un incasso che lo pagava, liberato dall'annullo, è stato
  rimborsato (anche a credito): le ripartizioni tolte si leggono dall'audit di
  `payment_allocation`, che è l'unico posto che le ricorda.
- **Registro della prenotazione**: comprende le rettifiche degli addebiti (`charge_adjustment`).
- **Web**: `ChargesCard` ha nel menu dell'addebito «Cambia importo», «Sconto» (in euro o in
  percentuale) e «Gratis» (`accounting/charge-amount-dialog.svelte`), lo stato «Gratis» e, col
  metodo online, «Manda il link per email a chi paga». `NotesCard` prende `path` al posto di
  `partyId`; la pagina della prenotazione ha la card delle note.
- **Test**: `pagamenti_prenotazione::{importo_sconto_e_gratis_finche_non_c_e_la_ricevuta,
  link_del_pagamento_per_email, note_della_prenotazione,
  riaperta_riprende_l_addebito_se_non_e_rimborsato}`.

## Presenze dell'iscrizione (12/12/2026)

- **Lezioni dell'iscrizione**: `GET /enrollments/{enrollment}/attendance`
  (`enrollment_attendance::index`, permesso `person.read` come la scheda dell'iscrizione),
  `EnrollmentLessons {states, lessons}`: gli stati di presenza del tipo di offerta (o i predefiniti)
  e tutte le lezioni dell'iscrizione dalla più vecchia, passate, future e non svolte, con insegnante,
  aula, stato della lezione, presenza, nota, avviso d'assenza della famiglia e `can_record`
  (insegna la lezione o ha `occurrence.record`, come `OccurrencePolicy::records`). Le lezioni sono
  quelle in cui la persona è nell'elenco con questa iscrizione (`register::enrollment_in`, la CTE
  `ENROLLED` del registro: viva e non sospesa quel giorno, formula con le collettive, recupero
  usato) più quelle dell'offerta in cui ha già una presenza (`register::lessons_of_enrollment`).
  shortcut: una query dell'elenco per lezione, come `lessons_of`.
- **Presenza dall'iscrizione**: `PUT /enrollments/{enrollment}/attendance`
  (`enrollment_attendance::update`), `AttendanceChanges {items: [{occurrence_id, status, note}]}`,
  da 1 a 500 lezioni, tutto o niente (la transazione della richiesta). `register::mark` per ogni
  lezione: stessa policy della registrazione (`OccurrencePolicy::record`, 404 a chi non registra),
  stato fra quelli di presenza dell'offerta, la persona dell'iscrizione in quella lezione; `status`
  null toglie la presenza. Rifiuta con `occurrence.invalid` la lezione non ancora iniziata e quella
  registrata con uno stato che non conta come svolta (il registro in quel caso toglie le
  presenze). Una lezione da registrare prende il primo stato che conta come svolta, con
  `recorded_at` e chi l'ha registrata. Scrive solo la riga `attendance` della persona (upsert): le
  presenze degli altri, i contenuti, la nota privata e i recuperi della lezione non si toccano.
  L'audit è quello automatico della tabella `attendance`.
- **Registro**: salvando una lezione la pagina rimanda anche la nota di ogni presenza, che prima
  si perdeva a ogni salvataggio (`record` riscrive tutte le presenze).
- **Contratto**: tolto `EnrollmentDetail.attendance` (i conteggi per stato, `AttendanceCount`): la
  scheda Presenze li calcola dalle lezioni.
- **Web**: scheda Presenze dell'iscrizione (`iscrizioni/[id]/attendance-tab.svelte`,
  `attendance-calendar.svelte`, `lib/attendance.ts` con i test): riepilogo, tabella o calendario
  del mese (`?vista=calendario`, `?mese=AAAA-MM`, filtri `?dal=&al=&stato=`). `toast` accetta
  un'azione («Annulla»).
- **Test**: `enrollment_attendance::lezioni_e_presenze_dall_iscrizione`.

## Tutori e consensi nelle prenotazioni dei minori (13/12/2026)

- **Migrazione 0080** (`firme_delle_prenotazioni`): il vincolo `guardian_signature_subject_table_check`
  si ricrea con `booking` (la firma per la persona della prenotazione) e `booking_participant` (per
  un partecipante minore, una riga di `booking_participant`). Si può rilanciare.
- **Regola**: `BookingRules.guardian_signature_rule` (`one` di partenza, `one_with_declaration`,
  `both`; altro valore: `space.invalid` «firme dei tutori»), nelle regole dello spazio (eredita dallo
  spazio padre come le altre regole: è jsonb, niente colonna). Le regole dei tutori esistenti sono
  per tipo di offerta, offerta, modello, tipo di tessera, tipo di rapporto e informativa, non per
  ente: lo spazio ha la sua, con gli stessi valori e `signatures::complete`.
- **Portale** (`POST /bookings` senza `payment.record`): i minori sono la persona della prenotazione
  e i partecipanti della famiglia (`actions::booking_guardians`). Per ognuno chi prenota dev'essere
  un tutore con `can_sign` (`booking.guardian_required`, campo `person_id`), dà i consensi
  obbligatori dell'entità dello spazio che il minore non ha (`BookingInput.consents`
  `[{person_id, notice_id}]`; `booking.consent_required` col titolo in `detail`, campo `consents`) e
  la dichiarazione se la regola dello spazio o di un'informativa accettata è `one_with_declaration`
  e c'è un altro tutore (`BookingInput.declaration`, `booking.declaration_required`, campo
  `declaration`). Poi si registrano la firma (`online`) e i consensi (`record_act`, dati dal tutore).
  Con `both` e un altro tutore la prenotazione nasce con `needs_approval` (`Via.awaiting_signature`):
  in attesa, o trattenuta e poi in attesa dopo il pagamento; l'altro tutore riceve l'email
  `booking-signature-needed`. Un minore che prenota per sé dal portale riceve `booking.guardian_required`.
- **Fuori**: la prenotazione pubblica resta solo per adulti (chi prenota è la persona della
  prenotazione, i partecipanti sono nomi senza data di nascita, e non c'è un'iscrizione pubblica di
  minori da imitare: creare un minore e una tutela da una pagina anonima darebbe a chiunque un
  legame con le persone ritrovate per nome ed email). La segreteria prenota come prima. I
  partecipanti indicati col numero di tessera (altre famiglie) non si controllano.
- **Segreteria**: `GET /bookings/{id}/signatures` (`booking_signatures::index`, `MinorSigning`:
  minore, `DocumentSignatures` con la regola di oggi dello spazio, titoli dei consensi obbligatori
  mancanti) e `POST /bookings/{id}/signatures` (`BookingSignatureInput {person_id, guardian_id,
  declaration}`, canale `desk`). `POST /bookings/{id}/confirm` rifiuta con
  `booking.signatures_missing` una prenotazione con le firme iniziate ma incomplete (non tocca quelle
  senza firme, nate prima o dalla segreteria, né il cambio di stato libero).
- **Portale, lettura**: `GET /portal/spaces/{space}/booking-needs` (`BookingNeeds`: regola,
  informative obbligatorie, per ogni minore della famiglia `can_sign`, `other_guardian`,
  `missing_notices`).
- **Web**: nel portale il passo «Altre informazioni» compare anche quando per i minori ci sono
  consensi, dichiarazione o l'attesa dell'altro tutore (`guardianAsk` e `issuesOf` in
  `lib/booking-steps.ts`, con i test); la card «Firme dei tutori e consensi» nella pagina della
  prenotazione; la regola in «Prenotabilità» dello spazio.
- **Test**: `minor_bookings::minori_tutori_e_consensi_nella_prenotazione_del_portale`.

## Accesso da «I miei dati»: password, email di accesso, testo delle informative (13/12/2026)

- **Password da dentro**: `PUT /me/password` (`account_passwords::update`,
  `AccountPasswordChange {current_password, password}`): la password attuale sbagliata è
  `auth.wrong_password` sul campo, la nuova ha le regole della reimpostazione (10–200 caratteri);
  10 tentativi in 15 minuti per account (`guard::hit`, `auth.too_many_attempts`). Cambia con
  `Auth::update_password` di Laravel: questa sessione resta con un id nuovo, le altre dello stesso
  account si cancellano. Avviso `account-password-changed` all'email di accesso. Senza password
  (passkey, SSO, link) `auth.no_password`: si sceglie dalla reimpostazione via email.
- **Email di accesso**: `POST /me/email-change` (`EmailChangeRequest {email}`) controlla formato
  (`person.email_invalid`), che non sia la stessa (`auth.email_unchanged`) né di un altro account
  dell'ente (`auth.email_taken`), crea un token `auth_token` con `purpose = 'email_change'` e
  l'email nuova (24 ore, al massimo 3 in 15 minuti, `actions::accounts::issue_to`), manda
  `auth-email-change` col link `/conferma-email?token=` alla nuova e `account-email-change` alla
  vecchia. `POST /auth/email-change/confirm` (`TokenRequest`) consuma il token, ricontrolla che
  l'email sia libera e la scrive sull'account (trigger d'audit di `account`, con
  `app.account_id`). `GET /me` ha `has_password` e `pending_email`.
- **Migrazione** `0090_cambio_email_di_accesso`: colonna `auth_token.email`, `email_change` nel
  vincolo dei tipi, `auth_token_email_check`.
- **Informative dal portale**: `GET /portal/people/{person}/notices/{notice}` (`Notice`) per una
  persona della famiglia, se l'informativa è in vigore o la persona ha un atto di consenso su di
  lei (anche ritirata); 404 altrimenti. Il PDF delle informative non esiste: non c'è.
- **Web**: in «I miei dati» la card «Accesso» (`access-card.svelte`: email di accesso, stato in
  attesa, «Usa questa email anche per accedere» quando la principale è un'altra, cambio della
  password); in «Consensi» «Leggi l'informativa» (`notice-dialog.svelte`, con la versione accettata
  se è un'altra); la pagina `/conferma-email`.
- **Test**: `portale_accesso`.

## Spostare le prenotazioni dal calendario (13/12/2026)

- **Un solo percorso**: trascinare nel calendario e «Sposta» (pagina della prenotazione, menu della
  riga nella tabella) usano `PUT /bookings/{booking}` → `booking_flow::change`, come la correzione
  di prima e il cambio data dal link di chi ha prenotato. `BookingChange` ha in più `space_id`,
  `notify` (assente = sì) e `confirm_price`. Nessuna migrazione.
- **Controlli**: quelli di una prenotazione nuova della segreteria: spazio prenotabile, persone
  ammesse dallo spazio, turni di fila nelle fasce e al massimo `max_slots`, anticipo massimo,
  orario libero e posti (`place`: `space.busy`), tariffe a posti contati. Il limite per persona e
  l'anticipo minimo non valgono per la segreteria, come prenotando. Si sposta solo prima
  dell'inizio e da aperta (`held`, `pending`, `confirmed`, `waitlist`); i dati di una iniziata si
  correggono ancora. Chi era in lista d'attesa sul vecchio orario riceve `booking-place-free`.
- **Prezzo**: solo l'orario → resta quello pattuito (come prima). Altro spazio o altri turni →
  si ricalcola con le tariffe (`run_price`, o col tariffario le stesse tariffe scelte con
  `list_price`); se cambia, `409 booking.price_change` con `detail` «vecchio nuovo» in centesimi,
  e con `confirm_price` l'addebito di chi prenota passa alla differenza con una rettifica
  `modification` (`charges::change_total`, gli sconti restano), anche già pagato: la differenza si
  incassa o si rimborsa dalla pagina (`charge.documented`, `charge.paid_beyond` come altrove).
  Senza addebito e con un prezzo nuovo se ne fa uno. Si chiede conferma anche se l'addebito non è
  pagato: una regola sola. Il `detail` di `booking.price_change` è un JSON: `before`, `after`,
  `shares` (quote divise), `pass` (ingressi del titolo).
- **Carnet e abbonamento**: a ogni spostamento (anche solo di giorno) il titolo si ricontrolla con
  le regole di `passes::spend` (della persona, attivo, valido quel giorno e sullo spazio, ingressi
  rimasti senza contare i suoi): se non copre, `booking.pass_invalid` col perché. Il prezzo resta
  zero; con altri turni gli ingressi diventano uno per turno (`passes::respend`, la riga di
  `pass_use` si rifà perché non si aggiorna), e per un carnet si conferma come il prezzo («2
  ingressi invece di 1 dal carnet X»). L'abbonamento non chiede conferma.
- **Quote divise**: il nuovo totale si ridivide con `booking_shares::shares` (il resto a chi
  prenota) e ogni addebito, di chi prenota e dei partecipanti, cambia della differenza fra la quota
  nuova e la vecchia con `charges::change_total`; un partecipante senza quota che ne riceve una ha
  il suo addebito (la riga si rifà, `booking_participant` non si aggiorna). La conferma elenca ogni
  quota prima → dopo e se è già pagata: nessuna cambia senza conferma.
- **Email**: `booking-moved` (it/en/de, con `before_space` e `before_when`), solo se `notify`;
  prima lo spostamento mandava l'email `booking` dello stato.
- **Registro**: l'audit della tabella ha già prima e dopo; `space_id` ora si mostra col nome dello
  spazio (`party_activity::REFERENCES`). Il registro della prenotazione mostra anche gli ingressi
  del titolo (`pass_use`) e gli addebiti delle quote con le loro rettifiche.
- **Web**: `TimeGrid` (giorno: colonne per spazio; settimana: per giorno) e `SpaceWeek` (per
  spazio: casella = spazio e giorno, stesso orario) trascinano col mouse (`lib/pointer-drag.ts`, non
  col dito); il bordo in basso allunga o accorcia di turni. L'arrivo si vede, segnato se passato,
  chiuso o occupato (`booking-calendar.ts`: `moveTo`, `resizeTo`, `dropProblem`, con test); il server
  ricontrolla. I turni coi posti (eventi) non si trascinano. Nel mese si trascina su un altro
  giorno, stesso spazio e stesso orario (`landingAt`, condiviso con `SpaceWeek`; il giorno
  d'arrivo è segnato da `MonthGrid` con `mark`). Rilasciando, `move-dialog.svelte`
  mostra prima → dopo e «Avvisa per email il prenotante»; dal menu sceglie spazio, giorno e turni.
  La scheda «Orario e dati» della prenotazione è ora «Persone e dati»: l'orario si cambia con
  «Sposta».
- **Test**: `booking_moves::la_segreteria_sposta_orario_e_spazio`,
  `col_carnet_si_spostano_gli_ingressi`, `a_quote_divise_si_ridivide_il_prezzo`.

## Punti aperti: incassi, fatture, solleciti, commercialista (15/12/2026)

- **Incasso di una prenotazione annullata**: la scheda della prenotazione, in segreteria e nel
  portale (`PortalBooking.payments`), legge gli incassi dell'addebito con `payments::of_charge`
  anche quando l'annullo ha tolto la ripartizione: prima il pagamento spariva.
- **Numerazione delle fatture**: `legal_entity.invoice_prefix` e
  `PUT /legal-entities/{id}/invoice-counter`, come per le ricevute (`receipts::start_at` e
  `next_number` prendono il tipo). Prefisso fino a 8 caratteri: con anno e numero la FatturaPA ne
  ammette 20. Migrazione `0112`.
- **Promemoria e solleciti**: una pagina sola (Impostazioni → Promemoria e solleciti) per le rate
  (politica dell'entità) e i documenti a scadenza (giorni del tipo). Spento = nessun giorno, senza
  un interruttore a parte nel database. I giorni di `document_type.reminder_days` possono essere
  negativi: dopo la scadenza, col modello `document-expired`, finché non c'è un documento nuovo.
  Se il worker resta fermo l'avviso di un documento si recupera entro 3 giorni
  (`documents::CATCH_UP_DAYS`); oltre no, così accendere gli avvisi non scrive a chi ha documenti
  scaduti da anni. Le rate invece mandano l'ultima soglia raggiunta anche a chi è in ritardo da
  mesi: per questo la finestra ha «Prova: chi li riceverebbe» prima di salvare.
- **Anteprima**: `POST /reminders/preview` (`actions/reminders.rs`) usa le stesse funzioni
  dell'invio (`dunning::due_notice`, `documents::reminder_due`, i due `recipients`), con le regole
  salvate o con quelle passate nel corpo; non scrive nulla. Non considera gli incassi futuri né la
  mora. Il registro è quello delle email: il filtro `template` di `/sent-emails` accetta più tipi
  separati da virgola.
- **Per il commercialista** (Contabilità): `GET /fiscal/series` dà le serie con documenti nel
  periodo, i totali, i numeri mancanti e le date fuori ordine; il controllo guarda tutta la serie
  dell'anno, non solo il periodo. I file sono due elenchi del catalogo, `fiscal_documents` (un
  documento per riga, con imponibile e IVA delle fatture) e `fiscal_series`: così valgono anche
  Excel, CSV, PDF, modelli salvati e invio mensile. Il titolo del PDF di un elenco porta il periodo.
- **Test lenti**: i lavori periodici girano su tutti gli enti attivi, e `gestionale_test` ne
  accumula uno o più a ogni test. Con decine di migliaia di enti i test di solleciti e avvisi
  durano minuti; su un database appena creato, secondi. Conviene ricrearlo ogni tanto.

## Metodi di pagamento e PayPal (15/12/2026)

- **Metodi**: `card` (Stripe), `paypal`, `card_test` (carta simulata), `bank_transfer`, `cash`, in
  `actions/payment_methods.rs`. L'entità li accende (`legal_entity.payment_methods`; il bonifico
  nasce spento, perché mostra l'IBAN); l'offerta (`offer.payment_methods`) e lo spazio
  (`booking_rules.payment_methods`) possono tenerne solo alcuni, lista vuota = come l'entità. Si
  vede solo un metodo acceso **e** pronto (provider collegato, IBAN presente). I nomi di prima
  valgono ancora: `online` = carta, PayPal e carta di prova, `on_site` = contanti, insieme = tutti. Migrazione `0113`.
- **Prenotazione**: `booking.payment_method` resta `online`, `on_site` o `bank_transfer`: il
  provider si sceglie quando si paga. Trattenuta, si paga solo online.
- **Dove**: Impostazioni → Metodi di pagamento (`GET /payment-methods`,
  `PUT /legal-entities/{id}/payment-methods`), con Stripe, IBAN e istruzioni che prima stavano in
  Struttura. Chi paga vede tutto insieme in `pay-dialog.svelte`, con i dati di
  `GET /portal/payment-options` o di `ManagedBooking.payment`. Un provider nuovo: un codice in
  `payment_methods::ALL`, un `PaymentProvider` e una riga della pagina.
- **PayPal**: API Orders v2 diretta, conto Business e chiavi di ogni entità in
  `payment_provider_account` (secret cifrato, provato su PayPal prima di salvarlo). Niente webhook:
  si incassa al ritorno (`GET /paypal/return`) o, se la pagina si chiude, col controllo periodico
  `poll_pending`, e l'esito si chiede sempre a PayPal. Se la prenotazione è stata annullata prima
  del ritorno, l'ordine non si incassa. I rimborsi si fanno a mano su PayPal e qui si registrano.
  `PAYPAL_API_BASE` sostituisce l'indirizzo solo per le prove con un finto.
- **Stripe** (stessa sera): via Stripe Connect con account, onboarding e webhook della piattaforma;
  ogni entità scrive la sua chiave, meglio se con restrizioni (`rk_…`), nella stessa tabella di
  PayPal (`provider_accounts.rs`, migrazione `0114`). L'ambiente lo dice il prefisso della chiave, e
  per provarla si apre e si chiude una sessione da un euro. Checkout Session solo con carta, esito
  al ritorno (`GET /stripe/return`) o dal controllo periodico. Una sessione resta pagabile su Stripe
  anche se qui l'incasso è stato annullato: il controllo la guarda finché Stripe non la chiude.
  `platform.stripe_account` è tolta dalle migrazioni; nel database di sviluppo resta, vuota.
- **Carta (test)**: `card_test`, provider `fake`, è un metodo a parte e c'è solo con
  `FAKE_PAYMENTS=true`; prima la carta era simulata al posto di Stripe.

## Funzioni per le associazioni (15/12/2026)

- **Rendiconti**: `actions/statement_lines.rs` ha le voci del modello D e quella proposta per ogni
  natura o origine; vince la voce del tag (`tag.report_line`). `statements.rs` compone il modello,
  `fund_statements.rs` il 5 per mille e le raccolte (un centro di costo `fundraising`). In
  `financial_statement` sta solo ciò che si scrive a mano: gli importi si ricalcolano sempre dalla
  prima nota, e chi non ha voce resta fuori dai totali e si vede. Migrazione `0115`.
- **RASD**: `actions/rasd.rs`. Il portale non importa file: si scaricano gli elenchi `rasd_*` e si
  segna la data di comunicazione su tessera, offerta o incarico. Chi non ha una stagione rientra in
  quella scelta se le date si sovrappongono. Migrazione `0116`.
- **Cruscotto**: i riquadri nuovi sono voci di `home::CATALOG`; si calcolano solo se scelti e
  permessi (`actions/dashboard.rs`).
- **Infortuni**: `models/injury.rs`, permesso `injury.manage`, allegati cifrati. Migrazione `0117`.
- **Presenze col QR**: il codice è firmato e cambia nel tempo (`actions/lesson_checkins.rs`), vale da
  mezz'ora prima alla fine della lezione. `attendance.checked_in_at` resta finché chi insegna non
  salva il registro: una lezione da registrare ora si salva anche senza modifiche. Migrazione `0118`.
- **Avvisi**: `actions/announcements.rs`, solo email, una per indirizzo, categoria facoltativa
  `news`, permesso `communication.send`. Migrazione `0119`.
  Dalla `0120` anche solo nell'area riservata (`send_email` falso: niente email né destinatari, il
  pubblico si valuta in `received`) e in primo piano, come attività e spazi (`featured`, assente
  negli input = non cambia): `docs/reports/work-2026-12-16-portal-announcements.md`.
- **Test**: `tests/it/statements.rs`, `tests/it/associations.rs`.

## Verifica completa (16/12/2026)

Report in `docs/reports/verification-2026-12-16.md`. Nessuna migrazione.

- **Famiglia in una chiamata**: `GET /portal/people`, `/portal/documents`, `/portal/lessons` e
  `/portal/bookings` danno i dati di tutte le persone che l'account vede; le rotte per singola
  persona restano. Una pagina nuova del portale usa queste, non un giro di chiamate sui figli.
- **Query per riga**: negli elenchi i dati collegati si leggono con una query sola per tutte le righe
  (`= any(..)`), anche per condizioni e controlli (`conditions.rs`), addebiti e banca.
- **Dati dimostrativi**: `ops/demo.mjs` scrive dall'API; quando cambia il contratto va riprovato.
- **PDF**: Gotenberg ogni tanto riavvia Chromium e risponde 500 a chi arriva in quel momento;
  `pdf::render` riprova fino a due volte.
- **Compilazioni vecchie**: `ops/dev.sh` toglie all'avvio quelle del programma ferme da più di 2 giorni.
- **Script di allineamento**: quelli già applicati a `gestionale` (`ops/dev-db-*`, `anagrafica-unica`,
  `banda-sona`, `annulla`), citati sopra, sono tolti; si ritrovano con `git show 49e40c4:ops/…`.

## Registrazione a step (16/12/2026)

Report in `docs/reports/work-2026-12-16-signup.md`. Migrazione `0121`.

- **Flusso**: `actions/signup_flow.rs` ha i tipi, il flusso predefinito e i controlli. È un `jsonb`
  di enum con `type`, che `#[laravel::input]` non annida: l'input prende un `Value` e
  `signup_flow::check` lo legge, come i campi dei modelli di documento.
- **Dati in attesa**: `POST /public/family-signup` controlla tutto subito, ma scrive sulla scheda solo
  nome, cognome ed email. Il resto sta cifrato in `family_signup_request` e lo scrive
  `family_signups::apply` quando la persona sceglie la password, solo nei campi vuoti. Ogni parte ha il
  suo savepoint: un errore finisce nel log e non impedisce l'accesso.
- **Account già attivo**: `POST /public/family-signup` tiene i dati anche per lui, se è la stessa persona,
  ma `apply` non gira: `GET /portal/family-signup` mostra cosa si aggiungerebbe
  (`family_signups::additions`), `POST` lo scrive e `DELETE` lo scarta. Il `POST` porta il `sent_at` dei
  dati mostrati: se nel frattempo un'altra registrazione li ha sostituiti, risponde
  `family_signup.replaced`.
- **Dati da completare**: `GET /portal/profile-gaps`, una chiamata per tutta la famiglia. Nessuna migrazione.
- **Di chi è la scheda**: `families::is_same_person`, usata da `person_for` fra le schede con la stessa
  email e da `may_keep` quando l'email ha già un invito in attesa. Decide il codice fiscale; se manca a
  uno dei due o è `to_verify`, il nome, purché la data di nascita non sia un'altra. Mai il codice senza
  l'email: quella scheda non si tocca, e la nuova nasce senza codice (è unico nell'ente).
- **Rotte senza accesso**: `/public/places` e `/public/tax-code` hanno un limite per IP e rispondono
  404 se la registrazione è spenta. `guard.rs` ora limita anche delle letture (`READ_LIMITS`).
- **Test**: `tests/it/signup.rs`, `web/src/lib/signup.test.ts`.

## Lettere d'incarico (16/12/2026)

- `POST /engagements/{engagement}/letter/preview` compone la lettera che si emetterebbe adesso, senza
  salvare: passa da `staff::letter_data` e `document_templates::preview_with`, gli stessi dati
  dell'emissione.
- `GET /issued-documents/{issued_document}/preview` dà in HTML un documento emesso; accessi e
  composizione stanno in `document_templates::issued_page`, usata anche dal PDF.
- Compenso ed emissione in blocco chiamano dal web le rotte di sempre, un incarico alla volta. Il
  compenso in blocco salta gli importi a zero: un compenso registrato non si toglie e occupa il periodo.
- Nessuna migrazione.

## Decadenza in blocco (16/12/2026)

`POST /memberships/lapse`: i soci scelti fra gli scaduti oltre la tolleranza escono dal libro con la
delibera, il motivo e la data. Solo stati manuali che chiudono il rapporto; la scrittura è
`membership_statuses::set_manual`, la stessa della scheda del socio. Nessuna migrazione.

## Modifica ed eliminazione ovunque (16/12/2026)

Report in `docs/reports/work-2026-12-16-edit-delete.md`.

- **Eliminare**: `actions/removals.rs`. `remove` traduce il vincolo violato in `AppError::InUse(codice)`
  (409); `refuse_if_linked` guarda prima i legami che il database cancellerebbe a cascata;
  `named_in_conditions` cerca i codici nominati nelle condizioni jsonb.
- **Calendari**: `register::generate` è la generazione delle lezioni, usata anche dalla modifica di un
  calendario.
- **Binding**: il parametro del percorso deve avere il nome del modello; `{group}` e
  `{standing_group_member}` si leggono con `Params<Uuid>` e `find_or_fail`.
- **Permessi del database**: migrazione `0011` corretta sul posto; `gestionale` e `gestionale_test`
  allineati il 16/12/2026 con `ops/dev-db-edit-delete.sql`, poi tolto (`git show 4942d7f:ops/dev-db-edit-delete.sql`).

## Tema dell'ente, app installabile e tessera a schermo (16/12/2026)

- **Tema**: `platform.tenant.theme` (migrazione `0122`), letto da `GET /site` e scritto da
  `PUT /tenant/theme` e `/tenant/theme/icon` (`actions/site_theme.rs`). Il server tiene tavolozza e
  colore; i toni leggibili li ricava `web/src/lib/site-theme.ts`, le tinte delle superfici
  `layout.css` (`data-palette`). Vale per il gestionale e per l'area personale.
- **App**: `GET /site/manifest` e `GET /site/icon`, pubblici, uno per ente. L'icona è un PNG di 512
  pixel che prepara il browser; senza, un SVG con l'iniziale (iOS in quel caso fa da sé).
- **Tessera**: `actions/membership_cards.rs` compone il modello `tessera` sia per il PDF sia per
  `PortalCard.page`, che il portale mostra in un `iframe` isolato. Senza quota pagata
  `membership.valid_until` è una stringa vuota, non `null`, che il filtro `date` rifiuta.
- **Carta intestata** (prima «Identità visiva»): un'entità senza un colore suo prende quello del tema
  (`site_theme::paper_color`, scurito per la carta bianca), nei documenti nuovi e nelle email; se il
  tema ha ancora il colore di serie resta l'inchiostro. I documenti già emessi tengono il colore che
  avevano. Nessuna migrazione: «segue l'ente» è il valore predefinito della colonna.

## Via la funzionalità «Rete» (16/12/2026)

Tolta su richiesta di Luca: la rete di enti (capofila, inviti, aggregati concessi) non serviva. Via le
rotte `/network`, `/network/invitations` e `/network-memberships`, il permesso `network.manage`, il
codice `network.invalid`, la pagina Impostazioni › Rete e le tabelle `platform.network` e
`platform.network_member` (migrazioni `0001` e `0011` corrette sul posto). Il database di sviluppo è
allineato dal 17/12/2026; per un altro lo script è in git: `git show 5b5adb4:ops/dev-db-network.sql`.

Le risposte HTML di `document_templates::file` (anteprime) hanno `Content-Security-Policy: sandbox`:
un modello aperto da solo nel browser non esegue script col dominio dell'ente.

## Controlli di coerenza nelle operazioni (17/12/2026)

`checks::enforce` era chiamata solo dai test: un controllo a «Blocca» non fermava niente. Ora la chiamano:

- `enrollment`: `enrollments::enroll` (sportello, portale, trasferimenti); `approval` si decide in `settle`.
- `attendance` (solo chi risulta presente) e `register` (ogni riga che cambia): registro, scheda
  dell'iscrizione e QR del portale. Togliere una presenza è sempre ammesso.
- `booking`: `booking_flow::create`, per chi prenota e i partecipanti; `approval` mette in attesa le
  prenotazioni fatte dal portale, non quelle della segreteria.
- `payment`: incassi a mano, quote, donazioni e avvio di un pagamento online, sulla persona che paga.
  Non i movimenti della banca né le notifiche dei provider: quel denaro è già arrivato.
- `refund`: rimborsi, sulla persona che aveva pagato. `document`: emissione di un documento, non il
  caricamento (bloccherebbe proprio il certificato che manca).

Dove non c'è un'attesa, `approval` vale come avviso. Gli avvisi si vedono nella scheda della persona e,
per le iscrizioni allo sportello, nell'esito. A chi prenota o paga senza accesso il blocco non dice il
motivo: la persona si ritrova da nome ed email, che chiunque può scrivere.

## Maestro e Direttore artistico (17/12/2026)

- **Permesso `offer.read`** («vedere le attività»): offerte, calendari, lezioni e iscritti in sola
  lettura, senza anagrafica. Prezzi, articoli, kit e pagamenti restano a `person.read`: senza, gli
  iscritti escono con pagamenti, comune, tessera e documenti mancanti vuoti (`without_private`).
- **Raggio `own`** (Maestro): vede solo le attività in cui insegna e, fra gli iscritti, solo i suoi
  allievi; le altre sono un 404. Registra le sue lezioni anche senza `occurrence.record`. Un permesso
  avuto da un ruolo `own` non vale sugli altri (`permissions::beyond_own`).
- **`app_reach`** (migrazione `0011`, corretta sul posto) per `own` comprende anche i calendari e le
  lezioni di cui la persona è titolare, non solo `offer_teacher` e le assegnazioni.
- **`assignment.write`** con raggio su tutto l'ente permette anche i calendari, non le offerte;
  `GET /teachers` dà i nomi di chi insegna a chi non può cercare nell'anagrafica.
- **`GET /me`** ha `permissions`: le pagine nascondono voci e pulsanti che il server rifiuterebbe.
- **Profilo banda**: ruoli `maestro` e `direttore-artistico`. Il database di
  sviluppo è allineato dal 17/12/2026; per un altro lo script è in git:
  `git show 0c55e8e:ops/dev-db-teaching-roles.sql`.

### Menu e pagine secondo i permessi

- Ogni scheda di `web/src/lib/modules.ts` ha `needs`, i permessi senza i quali la pagina risponde con
  un rifiuto (nelle impostazioni, senza i quali non si cambia niente): menu, schede e scorciatoie della
  home mostrano solo quelle che si aprono. Una pagina nuova, o una `load` che chiede un permesso in più,
  va aggiornata lì.
- Un 403 o un 404 dell'API durante il caricamento tiene il suo stato (`hooks.client.ts`): la pagina dice
  «non hai i permessi» o «non trovata», dentro il gestionale col menu (`(app)/+error.svelte`).
- `GET /structure` si legge con `person.read` (prima `structure.manage`): la caricano inventario, staff,
  banca, organi ed esportazioni, che alla segreteria davano errore. L'IBAN resta a `structure.manage`.

## «Nessuno» nei filtri (17/12/2026)

- Un filtro a scelta su un valore che può mancare ha `nullable: true` (`web/src/lib/filters.ts`): fra le
  scelte c'è «Nessuno», nell'indirizzo `nessuno`. All'API va `empty=nome,nome` coi nomi dei suoi
  parametri (`emptyParams`); ogni elenco accetta solo i suoi (`pagination::empty_filters`), un altro è un 400.
- Per gli articoli delle iscrizioni `empty_options=<id>`; per i campi personalizzati `custom=chiave:`.
- Non ce l'hanno le colonne obbligatorie né gli intervalli di date e importi.

## Sezione Incassi ed eliminazione definitiva (17/12/2026)

- **Pagina** `/contabilita/incassi` (permessi `person.read`, `ledger.manage`): gli incassi del periodo da
  `GET /payments`; gli altri filtri, l'ordine e le pagine li fa la pagina sulle righe già caricate.
- **`DELETE /payments/{id}`** (`payment.void`, `movement_edits::delete_payment`) cancella la riga: le rate
  tornano da pagare, la riga della banca torna da abbinare, tag e centro di costo spariscono, la quota
  non più pagata toglie l'anno di tessera. Ne resta traccia solo in `audit_log`. Anche un annullato si elimina.
- Non si elimina (409 `payment.in_use`, `can_delete` nell'elenco) con un documento fiscale, anche
  stornato (`fiscal_document` è immutabile), un rimborso, un movimento di credito (`prepaid_entry` è di
  soli inserimenti), una chiusura di cassa, o se è online: si annulla o si rimborsa.
- «Elimina» in prima nota resta com'era: l'incasso passa ad annullato. Una prenotazione già confermata
  dall'incasso eliminato resta confermata.

## Familiari nelle regole di prezzo (17/12/2026)

`enrollment.siblings` contava i fratelli iscritti in qualsiasi anno (un'iscrizione a un corso finito resta
`active`) e li riconosceva solo dal tutore in comune. Ora conta chi è già iscritto nella stessa entità e
stagione (anche senza stagione, se l'offerta non ne ha) e ha un tutore in comune o la stessa residenza: stesso
CAP e stessa via col civico, senza badare a maiuscole, punteggiatura e «via» iniziale. Vale anche fra adulti;
una via senza numero non basta. Il nome del campo resta, per non rompere le regole salvate.

## Server di posta dell'ente (17/12/2026)

- **Tabella `mail_server`** (migrazione `0123`, una riga al più per ente): server SMTP, password cifrata con
  la chiave dell'ente e mittente. Senza riga valgono `SMTP_URL` e `MAIL_FROM_ADDRESS`. Server e mittente
  vanno insieme: un mittente scelto dall'ente sul server dell'installazione finirebbe nello spam, o
  spedirebbe a nome di altri.
- **Invio**: `delivery::deliver` passa dal mailer `tenant_smtp` (`smtp::TenantSmtp`), che legge il server
  dalle opzioni dell'email. Se il server dell'ente non risponde l'email si ritenta e poi resta fra le non
  partite, senza ripiegare su quello dell'installazione. Le email della console non cambiano.
- **`GET/PUT/DELETE /mail-server`, `POST /mail-server/tests`** con `role.manage`, non `structure.manage`: da
  lì passano i link di accesso e di recupero password di tutti. Si salva solo se il collegamento riesce;
  la password salvata non si riusa con un altro server o utente.
- L'host lo scrive l'ente: come per i webhook gli indirizzi privati si rifiutano, salvo
  `WEBHOOK_ALLOW_PRIVATE=1` (serve in sviluppo per provarlo con Mailpit).
- I rimbalzi (`/webhooks/email`) arrivano solo dal fornitore dell'installazione: quelli del server
  dell'ente tornano alla casella del mittente.

## Passkey degli operatori e codice a 6 cifre (17/12/2026)

- **Passkey della console** (migrazione `0124`, `/api/platform/passkeys…`): vedi `docs/console-structure.md`.
  Le cerimonie WebAuthn sono in comune con gli account (`actions::passkeys`); cambiano le tabelle.
- **`PUT /auth/passkeys/{id}`** e **`PUT /platform/passkeys/{id}`** cambiano il nome di una passkey.
- **Codice dell'app**: ogni campo è `lib/components/auth/code-input.svelte` (Input OTP di shadcn-svelte,
  sole cifre); dove vale anche un codice di recupero, un collegamento passa al campo libero.

## Assistenti AI (MCP) nelle impostazioni (17/12/2026)

- **Pagina Impostazioni › Assistenti AI (MCP)** con `api_key.manage`: indirizzo del server, istruzioni per
  i client e assistenti collegati da tutti gli account. Niente chiavi da creare: si entra con OAuth.
- **`GET /oauth/connections`, `DELETE /oauth/connections/{grant}`**: come `/oauth/grants`, ma di tutto
  l'ente. Stanno sotto `/oauth` apposta, che è chiuso agli assistenti e alle chiavi dell'API.
  `ConnectedApp` ha in più `account_name`.

## Testi formattati (17/12/2026)

- **`notice.body` e `announcement.body`** sono HTML ridotto ai tag dell'editor (`src/rich_text.rs`: titoli `h2` e
  `h3`, grassetto, corsivo, sottolineato, elenchi, link, tabelle), ripulito con `ammonia` quando si salva e di
  nuovo quando esce dall'API. Nessuna migrazione: i testi di prima restano testo semplice nel database e
  `rich_text::html` li mostra coi loro paragrafi e a capo. Un testo è formattato se comincia con uno dei
  tag di blocco.
- **Pagine**: `app/rich-text-editor.svelte` (Tiptap) per scrivere, `app/rich-text.svelte` per leggere; solo lì
  c'è `{@html}`, e solo con HTML uscito da `rich_text`. Un formato nuovo va messo nell'editor e nel server.
- **Email degli avvisi**: il messaggio porta `body` (testo semplice) e `body_html`; `emails::compose` mette il
  secondo al posto di `{{ body }}`, anche nei modelli dell'ente, con gli stili scritti sui tag.
- **Informative**: si scrivono in `/impostazioni/informative/nuova` e `/impostazioni/informative/{id}`, non più in
  una finestra; quelle pubblicate si rileggono lì.

## Risposte e header delle email (17/12/2026)

- **Risposte**: `platform.tenant.reply_to` (migrazione `0126`), con `PUT /mail-server/reply-to`, sta sull'ente e
  non in `mail_server` perché serve soprattutto a chi usa il server dell'installazione, il cui mittente
  spesso non si legge. Vuoto = niente `Reply-To`, le risposte vanno al mittente.
- **Header**: ogni email ha un `Message-ID` col dominio del mittente; quelle degli enti anche
  `X-Civica-Tenant` (slug), `X-Civica-Template` e `X-Civica-Email-Id`, la riga del registro
  (`/impostazioni/email-inviate/<id>`), che è pure la prima parte del `Message-ID`. Niente dati personali.

## Revisione di sicurezza del 20/12/2026

- Le due esportazioni di portabilità condividono il filtro delle colonne. Per i messaggi escono solo metadati. I file in coda hanno un richiedente e un'impronta di modello, query e portata RLS controllata anche al ritiro. Ogni pianificazione usa l'account che la salva. `tenancy::act_as` azzera la portata precedente prima di ricalcolarla. Le chiavi personali su `/v1` seguono i diritti correnti dell'account.
- La migrazione `0139` aggiunge il vincolo alle esportazioni e la verifica delle chat private. Il portale invia un codice monouso. Le preferenze si ricontrollano alla consegna e l'audit dei canali conserva soltanto canale e abilitazione. Telegram è riservato ad avvisi e riepiloghi.
- `tenant-backup` e `backup-all` pubblicano copie autenticate. `tenant-restore` controlla il contenuto prima delle scritture e tenta il recupero dei file se la transazione fallisce. In produzione la connessione `owner` è facoltativa per i processi ordinari. Per i volumi esistenti seguire [la guida di aggiornamento](production.md).
- Il registro invia `recorded_by` per le presenze offline. L'ingresso verifica l'orario di ciascuna scansione e restituisce gli esiti in ordine. Gli insiemi OData espongono anche lo stato effettivo del consenso. Contratto e tipi Svelte sono rigenerati insieme.
- Dettagli operativi e prove nel [resoconto della revisione](reports/security-fixes-2026-12-20.md).

## Date modificabili (20/12/2026)

- Giorno d'iscrizione allo sportello e dopo, scadenze delle rate, inizio di tutele e maestri,
  quota collegata all'iscrizione che la comprende, storico degli stati del socio correggibile
  (audit anche su modifiche ed eliminazioni, migrazione `0141`). Dettagli nel
  [resoconto](reports/work-2026-12-20-editable-dates.md).

## Ordine degli elenchi (22/12/2026)

- Gli storici si aprono dal più recente: addebiti e incassi della scheda, prima nota, prenotazioni della
  persona, incassi aperti della cassa, movimenti dei rendiconti e delle raccolte, passkey, contributi della
  trasparenza, storico dei consensi, rate pagate del portale. `GET /movements` senza `sort` resta
  cronologico, quindi anche l'esportazione della prima nota quando non si sceglie un ordine.

## Ordine e prezzo delle attività, storico da socio (22/12/2026)

- La migrazione `0145` aggiunge a `offer` `sort`, `price_label` e `price_hidden`. `PUT /offer-order` salva
  l'ordine; le offerte non elencate tengono il loro posto. I tre campi viaggiano con l'esportazione della configurazione.
- `base_cents` del catalogo comprende la scelta obbligatoria meno cara (`least_choices`).
- `GET /portal/people/{person}/memberships`: rapporti, quote e stati nel tempo, senza motivi né delibere.
- L'importo della quota di un periodo è al netto degli sconti, anche in `feeStatus` di OData: una quota
  scontata e saldata non risulta più da pagare.
- La tessera dice «Tesseramento fino al»: la fine del periodo non prova che la quota sia pagata.

## Date delle iscrizioni online (22/12/2026)

- Il modulo dell'offerta ha apertura e chiusura delle iscrizioni online, distinte dal periodo, che serve a lezioni,
  calendario e chiusura automatica. Sono `offer.enrollment_windows`: nessuna migrazione. `from` o `to` può
  mancare (aperta da quel lato), non tutti e due.
- I giorni valgono in ora italiana, l'ultimo compreso (`lib/enrollment-window.ts`). Più finestre, o una con
  condizione, dal modulo non si toccano: restano come sono.

## Regole aggiunte con la revisione di sicurezza (26/12/2026)

- Migrazioni `0147` (portata nei ruoli), `0148` (audit senza dati riservati), `0149` (un dominio è di un
  ente solo), `0150` (fusione delle schede). Si possono rilanciare.
- **Tempo e memoria**: formule, condizioni e modelli girano in `src/sandbox.rs` (filtri ammessi, passi e
  dimensioni limitati); il lavoro pesante prende un turno con `guard::slow_turn()`; `guard::at_most` è il
  limite per chiave. Un file YAML passa da `support/yaml.rs`.
- **Accesso recente**: ciò che apre un altro modo di entrare (email, passkey, 2FA, chiavi API) vuole
  l'estrattore `RecentLogin`, 15 minuti. Reset della password e cambio di email chiudono sessioni e link in sospeso.
- **Portata**: un dato di tutto l'ente si controlla con `permissions::everywhere` o `PaymentPolicy::whole`,
  mai col solo permesso; chi dà un ruolo deve averne i permessi (`may_give`, `may_give_roles`). In OData
  l'insieme `offers` segue `app.offers`.
- **Domini col back-office chiuso**: i ruoli lì non contano (`tenancy::portal_only`). La console risponde solo
  sul dominio principale, nei due Caddyfile.
- **Sessioni**: fuori da `/api/auth/` una richiesta senza cookie non ne apre.
- **Segreti**: quelli dei webhook sono cifrati (`enc:`; i vecchi si cifrano alla prima consegna), come le email
  della piattaforma in coda.
- Verificare un documento manda `?file=` col file guardato: se è cambiato, 409 `document.file_changed`.
- In produzione la rete Docker ha IPv6: la prima volta serve `docker compose down` (`docs/production.md`).

## JIT di PostgreSQL spento nell'ente (28/12/2026)

- `tenancy::settings` mette `jit = off` in ogni transazione dell'ente. L'elenco degli incassi di una persona
  ha un costo stimato di 1,9 milioni (tre condizioni in `or`, più la RLS): PostgreSQL passava più di un
  secondo a compilarlo per poi eseguirlo in 2 ms. Vale per richieste, job e comandi, senza toccare il server.

## Documenti di più record in un solo PDF (28/12/2026)

- `POST /document-bundles` prende fino a 500 record (`kind` e `id`) e mette in coda `BuildDocumentBundle`; il web
  segue l'avanzamento e scarica il file. Migrazione `0151` (`document_bundle`); la riga e il file durano un giorno.
- **Non emette, non numera, non invia e non cambia stato.** Chi non ha un documento si salta col motivo
  (`bundle.*`). Il riepilogo dell'iscrizione si compone con le rate di adesso, anche se nessuno l'ha mai
  generato, senza salvarlo né dargli un codice di verifica.
- L'unica scrittura è il codice della tessera dei soci che non l'hanno ancora (`portal_cards::ensure_codes`, la
  stessa del portale); chi è cessato e le organizzazioni si saltano.
- Permessi e RLS sono quelli del documento scaricato da solo, con l'account di chi chiede; il job li ricontrolla.
- Un tipo nuovo: una variante di `BundleKind`, il suo permesso in `authorize` e la sua pagina in `page`.
- Il file unito è una copia da stampare, non un PDF/A.

## Emissione in blocco (28/12/2026)

- `POST /document-issuances` (`kind`: `receipt`, `invoice`, `tax_summary`) emette fino a 500 documenti con le stesse
  funzioni dell'emissione singola, ognuno nel suo savepoint: chi si salta non consuma numeri. Ricevute per giorno
  dell'incasso, fatture dalle bozze più vecchie. Niente email né SDI.
- `preview: true` fa la stessa emissione e la annulla: numeri e motivi sono quelli veri.
- Il riepilogo per il 730 si emette una volta per persona e anno (`issuance.tax_exists`); rifarlo si fa dalla scheda.
- `receipts::issue` blocca la riga dell'incasso: due emissioni insieme danno `receipt.exists`, non un errore interno.
- `POST /payments/receipts` resta per chi lo usa dall'API; il web usa la nuova. Le lettere d'incarico in blocco
  restano nella loro finestra, che ha già anteprima e salto di quelle emesse.
