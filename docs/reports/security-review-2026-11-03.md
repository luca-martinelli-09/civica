# Revisione di sicurezza — 03/11/2026

> Piano F14, «Sicurezza (OWASP ASVS L2, requisiti del §16.9)». Revisione del codice e dei test, non un test di intrusione: quello si fa sull'ambiente di produzione prima dei dati reali (DPIA §5). Criterio: nessun problema critico o alto aperto.

## Esito

Nessun problema critico o alto. Quattro problemi bassi, tutti corretti; restano i punti che dipendono dalla produzione (sotto).

## Requisiti del §16.9

| Requisito | Esito | Dove si vede |
|---|---|---|
| Query sempre parametrizzate | ✓ | Rilettura di tutte le 156 istruzioni SQL costruite con `format!`: interpolano solo costanti, liste chiuse (`match` che restituiscono letterali, `COLUMNS`, `SECTIONS`) o nomi dal catalogo del database; i valori passano da `.bind`. Chiavi dei campi personalizzati e grammatica delle condizioni non diventano mai SQL. Nessun `raw_sql`, `QueryBuilder` o SQL costruito con `push_str`. |
| File e documenti privati con URL firmati a scadenza | ✓ | I documenti si scaricano solo con una sessione e i permessi dell'ente; i link che escono per email (esportazioni, disiscrizione, accessi, opposizione al recupero) portano un token casuale di cui si salva solo l'hash, con scadenza. |
| Password con argon2 | ✓ | `auth::hash_password` (argon2id, sale casuale); verifica in due passaggi obbligatoria per chi ha un ruolo (`due_passaggi.rs`) e per gli operatori della console (`console_due_passaggi.rs`, dal 12/12/2026), passkey. |
| Nessun reset a valori noti | ✓ | Il recupero passa solo da link monouso a scadenza (`accesso.rs`); gli operatori nascono con la password data al comando `operator-add` e attivano la verifica in due passaggi (obbligatoria) al primo accesso; rilanciare il comando non la toglie, solo `--reset-2fa` (`console_due_passaggi.rs`); il recupero dell'accesso di un ente manda un invito a scegliere la password, dopo attesa e avviso (`recupero_accesso.rs`). |
| Impersonazione solo con audit | ✓ | Console: motivo obbligatorio, link monouso a tempo, operatore in ogni riga dell'audit, accessi visibili all'ente (`console.rs`). |
| Nessuna console SQL via web | ✓ | Nessuna rotta esegue SQL dato dall'utente; il contratto OpenAPI non ha percorsi del genere. Backup e ripristino sono comandi da riga di comando con l'utente proprietario. |
| Nessun dato personale di minori su pagine pubbliche | ✓ | Le 20 rotte `/public/*` e `/v1/*`: verifica di tessere e biglietti con codice non indovinabile mostra al massimo nome e iniziale del cognome; documenti verificati senza dati della persona; offerte, eventi e trasparenza senza iscritti; l'API pubblica vuole una chiave con permessi. |
| Segreti fuori dal codice | ✓ | Nessuna chiave nel codice (ricerca di chiavi Stripe, chiavi private, password letterali); `.env` escluso da git; segreti da variabili d'ambiente; segreti degli enti cifrati con la chiave dell'ente. |

## OWASP ASVS 4.0 livello 2, per capitolo

| Capitolo | Copertura | Note |
|---|---|---|
| V1 Architettura | ✓ | Isolamento fra enti con RLS forzata su ogni tabella e ruolo applicativo senza privilegi di proprietario; test di isolamento (`isolamento_api.rs`). |
| V2 Autenticazione | ✓ | argon2id, limite ai tentativi falliti, 2FA TOTP con codici di recupero, passkey, link magici monouso, SSO OIDC per gli enti che lo usano. |
| V3 Sessioni | ✓ | Cookie `HttpOnly`, `Secure` in produzione, `SameSite`; sessione legata all'ente; logout che invalida sul server; sessioni di supporto a tempo. |
| V4 Controllo degli accessi | ✓ | Permessi per ruolo controllati a ogni rotta (`require`), ambiti per entità/sezione, dati particolari dietro permessi dedicati. |
| V5 Validazione e codifica | ✓ | Input validati ai confini (schemi, liste chiuse, controlli del codice fiscale); SQL parametrizzato; HTML dei modelli in sandbox MiniJinja senza script; SVG dei loghi senza script. |
| V6 Crittografia | ✓ | Chiave per ente cifrata con la chiave della piattaforma; campi particolari e segreti cifrati; token salvati come hash. |
| V7 Errori e log | ✓ | Errori con codici, senza dettagli interni verso l'utente; audit delle modifiche e delle letture dei dati particolari. |
| V8 Protezione dei dati | ✓ | Esportazione completa, sola lettura per insoluto senza bloccare l'export, cancellazione per ente; dati particolari mai nelle email (segnalazioni). |
| V9 Comunicazioni | ✓ (TLS da produzione) | HSTS su API e pagine quando si serve in HTTPS; TLS al proxy; certificati dei domini propri con verifica `tls_ask`. |
| V10 Codice malevolo | ✓ | Dipendenze da registri pubblici con lockfile; nessun codice eseguito dai contenuti degli enti. |
| V11 Logica | ✓ | Numerazioni senza buchi sotto lock, idempotenza di import e pagamenti, sola lettura per insoluto. |
| V12 File | ✓ | Dimensioni massime, tipi controllati, documenti nel database o dietro sessione; nessun percorso di file dall'utente. |
| V13 API | ✓ | API pubblica con chiavi, permessi, revoca e limite di 120 richieste al minuto per chiave; webhook firmati HMAC e senza indirizzi privati (SSRF). |
| V14 Configurazione | ✓ (proxy da produzione) | Intestazioni su ogni risposta (`guard.rs`, `hooks.server.ts`): `nosniff`, incorniciamento solo dallo stesso sito (i widget dai siti dell'ente), referrer ridotto, `no-store` sui dati; limiti per indirizzo IP su attivazione, prenotazioni pubbliche, recupero della password e link di accesso. |

## Problemi trovati

| # | Gravità | Problema | Stato |
|---|---|---|---|
| 1 | bassa | Alcune funzioni che compongono SQL accettavano un frammento `&str`: oggi ricevono solo letterali, ma nulla impediva a un chiamante futuro di passare testo della richiesta (`exports::done_file`, `admissions::members_where`, `fiscal::summary`, `dunning`). | Corretto: il parametro è `&'static str`, il compilatore rifiuta testo dinamico. |
| 2 | bassa | Ricerca dei beni e degli enti nella console: `%` e `_` dell'utente valevano come jolly (non è un'iniezione, il valore è legato). | Corretto: `persons::like_escape` comune a tutte le ricerche. |
| 3 | bassa | Il ripristino di un ente nella prima versione spegneva i trigger con `alter table`, bloccando tutte le tabelle della piattaforma per la sua durata. | Corretto: `session_replication_role = replica` solo nella sessione del ripristino. |
| 4 | bassa | API pubblica senza limite di frequenza per chiave. | Corretto: 120 richieste al minuto per chiave, poi 429 (`api_v1::RATE_PER_MINUTE`). |
| 5 | info | `backup.rs` e `gdpr.rs` citano i nomi di tabella fra virgolette senza raddoppiarle: vengono dal catalogo, quindi sicuro finché nessuno crea tabelle con `"` nel nome. | Accettato. |

## Da fare con la produzione

Test di intrusione esterno; proxy con TLS; copia fuori sede della cartella dei backup notturni (`backup-all`) e loro cifratura; avvisi del monitoraggio degli accessi falliti (oggi nella console) verso chi è di turno; aggiornamento periodico delle dipendenze (`cargo audit`, `npm audit`).
