# Correzioni dopo la revisione del 19 dicembre 2026

Base verificata il 20 dicembre, `main` e `origin/main` su `d049f02e`. Il lavoro precedente su `feat/migliorie-consensi-trasparenza` è rimasto separato. Gli import duplicati e i tipi Telegram mancanti segnalati nella vecchia copia erano già a posto su `main`. Prima delle modifiche sono passati il formato Rust, il confronto OpenAPI, i 10 test di isolamento, Svelte, le 16 suite web e il controllo delle traduzioni.

## Interventi e prove di regressione

| Rilievo | Modifica | Prova principale |
|---|---|---|
| A1 | Entrambe le esportazioni di portabilità limitano i messaggi ai metadati e omettono le colonne sensibili. | `tests/it/tenant_export.rs` cerca segreti, allegati ed errori sintetici nel JSON e nei file dello ZIP. |
| A2 | Coda manuale e storico sono personali. Il job, gli invii pianificati e il ritiro controllano modello, account, portata e permessi. I link pubblici valgono solo per gli invii pianificati. | `tests/it/exports.rs` confronta segreteria e amministrazione sullo stesso modello e verifica la modifica del modello dopo il salvataggio del file. |
| A3 | Anche `/v1` applica account attivo, gestione delle chiavi, permessi della risorsa e portata RLS. | `tests/it/public_api.rs` verifica la revoca dei permessi e la disattivazione del titolare sulle due API. |
| B1 e B3 | I comandi cifrano e autenticano l'intero archivio, lo rileggono e lo pubblicano con una rinomina. La rotazione accetta solo durate non negative e nomi previsti dello stesso ente. | `src/backup.rs` verifica riapertura, copia alterata, errore di pubblicazione e file da conservare. |
| B2 | Prima delle cancellazioni si controllano formato, ente, manifesto, percorsi e conteggi. Un errore di scrittura o commit attiva il recupero dei file precedenti. | `tests/it/backup.rs` confronta le impronte degli enti e rifiuta JSONL mancanti, vuoti o privi di ente. Verifica le colonne aggiunte dopo il backup e il recupero del primo file quando la seconda scrittura fallisce. |
| B4 e B5 | Credenziali separate, servizi dedicati e opzioni di sviluppo bloccate all'avvio. | Test di configurazione in `src/lib.rs`, verifica dei servizi Compose, inizializzazione con `db-init` e verifica di entrambe le configurazioni Caddy. |
| T1 e T2 | Errori Telegram privi dei dettagli del client. Il registro email esclude gli altri canali. Il portale verifica la chat privata con codice monouso di otto cifre valido dieci minuti, legato a persona, account, bot ed ente. Gli avvisi di sicurezza restano email. | `tests/it/notification_channels.rs` usa un servizio locale per verificare chat non privata, codice, cambio di bot e comunicazioni di sicurezza. |
| T3 e T4 | La rinuncia alla categoria prevale sulla sospensione dell'indirizzo e si ricontrolla alla consegna. L'audit dei canali memorizza solo canale e abilitazione. La migrazione oscura lo storico. | Prova dei canali e simulazione della migrazione con due indirizzi sintetici nello storico, seguita da rollback. |
| C1 e C2 | Una chiave di coda per ente, account e lezione. Si elimina solo la versione confermata. Gli errori temporanei hanno attesa progressiva, i rifiuti definitivi si possono correggere. La cache cambia con la sessione e scade dopo otto ore. | `register-outbox.test.ts` e `register-cache.test.ts` simulano errori di rete, HTTP, concorrenza, dispositivo condiviso, spazio esaurito e scadenza. `tests/it/register.rs` verifica il controllo server dell'autore. |
| C3 | Le scansioni offline rispettano abilitazione, intervallo di validità e giorno italiano della scansione. La lista è separata dai passaggi da caricare. Gli esiti sono individuali e i rifiuti restano visibili. | `checkin-offline.test.ts` e `tests/it/bookings.rs` coprono il cambio giorno, l'accesso scaduto, il periodo di sincronizzazione e gli esiti misti. |
| C4 | OData distingue `status` e `granted` dell'ultimo atto da `effectiveStatus` ed `effectiveGranted`. | `tests/it/consents.rs` controlla il caso della firma ancora mancante. |
| C5 | Plugin inlang installati localmente e bloccati nel lockfile. La build controlla ogni funzione di traduzione generata. | Build a rete limitata con cache dei plugin e output Paraglide inizialmente assenti. |

I lockfile risolvono Vite 8.4.4, cross-spawn 7.1.2, minimatch 11.0.19, semver 7.8.6, Hickory 0.26.4, cookie 0.18.3 e rsa 0.10.0. Il controllo riguarda le dipendenze segnalate il 19 dicembre. La revisione automatica aveva bloccato `npm audit` con accesso alla rete per evitare l'invio dell'inventario delle dipendenze. Non è stato inviato.

## Verifiche dell'ambiente

- Verificato il Compose risolto con valori fittizi, incluso un ambiente esterno con impostazioni di sviluppo. Le credenziali del proprietario raggiungono solo il database e i servizi amministrativi previsti. Entrambi i Caddyfile hanno superato `caddy validate`.
- Avvio isolato di PostgreSQL 18 con lo script di produzione. Nessuno dei due ruoli applicativi è superutente o esente dalla RLS. Solo il proprietario può impostare `session_replication_role`.
- Il primo giro completo ha rilevato che il servizio PDF locale era spento. Cinque test hanno restituito 503. Per la ripetizione è stato avviato Gotenberg 8 su localhost, con un nuovo database di test vuoto. Nel secondo giro sono passati tutti i 156 test unitari e 403 test di integrazione, inclusi i cinque PDF. È rimasto escluso il confronto che richiede l’estrazione esterna da CiviCRM.
- Sono passati `cargo fmt --check` e `cargo clippy --all-targets -- -D warnings` nel container del progetto. Il JSON generato da `openapi` coincide byte per byte con quello versionato per il frontend.
- Prova dei comandi `tenant-backup` e `tenant-restore` sullo stesso ente sintetico. La copia cifrata ha permessi `0600` e il ripristino ha reinserito tutte le 129 righe delle 12 tabelle presenti nell’archivio.
- I tipi prodotti da `npm --prefix web run gen:api` coincidono con quelli prodotti dal generatore locale 7.13.0. Il controllo della build ha verificato tutte le funzioni dei messaggi. Prettier, ESLint, Svelte, le 19 suite web e le 5.543 chiavi di traduzione sono passati. Un indice generato vuoto ha fatto fallire il controllo come previsto.

## Prima dell'aggiornamento

- Seguire [la guida di produzione](../production.md) per la rotazione delle credenziali sui volumi esistenti, i servizi dedicati e il recupero dei vecchi archivi. Eseguire la migrazione `0139` nel normale rilascio, dopo un backup verificato. I vecchi file delle esportazioni asincrone devono essere rigenerati e le chat confermate dal portale.
- Sincronizzare le registrazioni offline prima di aggiornare i dispositivi. La vecchia coda `register-queue` non contiene l'autore. Rimane locale, senza invio automatico con un altro account. Le registrazioni nuove in attesa di conferma restano sul dispositivo fino all'invio. Usare dispositivi protetti. Per l'ingresso la sincronizzazione delle scansioni è possibile fino a 24 ore dalla scadenza.
- Verificare le integrazioni storiche con ambiti espliciti e senza titolare. Sono ancora ammesse su `/v1` come spiegato in [MCP e chiavi API](../mcp-areas.md).
- Se in passato sono stati condivisi archivi contenenti segreti, verificare destinatari e validità dei link. Se errori storici contenevano token reali, ruotarli. Il codice non può revocare le copie già consegnate.

Le verifiche usano PostgreSQL temporaneo, dati sintetici e servizi simulati. Non sono stati modificati database esistenti, segreti reali o installazioni di produzione. Non sono state eseguite prove di intrusione né simulazioni di interruzione fisica durante il commit dei file.
