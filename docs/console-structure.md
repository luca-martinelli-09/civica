# Struttura della console della piattaforma

La console (`web/src/routes/console/`) è il back-office di chi gestisce la piattaforma: enti,
operatori, recuperi dell'accesso, accessi falliti e il registro delle azioni. Ha l'aspetto del
back-office di un ente: stessa barra laterale, testata sticky (`PageHeader`), tabelle
(`DataTable`, `FilterBar`, `Pagination`, menu ⋯), moduli centrati (`FormPage`), stati vuoti e
dialoghi di conferma (`docs/interface-conventions.md`). Testi in it, en, de.

## Pagine e barra laterale

| Voce | Pagina | Cosa |
|---|---|---|
| — | `/console/accesso` | Email e password, poi attivazione o codice della verifica in due passaggi |
| — | `/console/invito?token=` | Il nuovo operatore sceglie la password; poi attiva la verifica |
| Enti | `/console` | Elenco: ricerca, filtro Stato, ordine per nome e data, pagine, ⋯ |
| | `/console/enti/nuovo` | Nuovo ente col primo amministratore invitato per email |
| | `/console/enti/[id]` | Dati, numeri, amministratori, archiviazione, azioni degli operatori |
| | `/console/enti/[id]/modifica` | Il nome |
| Recuperi dell'accesso | `/console/recuperi` | Le pratiche aperte e concluse |
| Accessi falliti | `/console/accessi-falliti` | Per indirizzo IP e per ente, ultime 24 ore |
| Operatori | `/console/operatori` | Elenco, invito, modifica, disattivazione, azzera verifica, elimina |
| Registro | `/console/registro` | Le azioni degli operatori, con i filtri |
| (menu dell'account) | `/console/profilo` | Dati, password, verifica in due passaggi, passkey, sessioni |

In fondo alla barra il menu dell'operatore: Profilo, Lingua, Tema, Esci, come nell'ente.

## API (`/api/platform`, sessione `active` salvo dove detto)

- Enti: `GET /tenants` (ora a pagine: `q`, `status`, `sort`, `page`, `per_page`), `POST /tenants`,
  `GET|PUT /tenants/{id}`, `POST /tenants/{id}/status` (c'è), `POST /tenants/{id}/archive`,
  `POST /tenants/{id}/restore`, `POST|GET /tenants/{id}/export`, `DELETE /tenants/{id}` (`{slug}`).
- Operatori: `GET|POST /operators`, `PUT|DELETE /operators/{id}`, `POST /operators/{id}/status`,
  `POST /operators/{id}/reset-2fa`, `POST /operators/{id}/invitation` (rinvia),
  `POST /invitation/accept` (pubblica, limite per IP).
- Profilo: `GET|PUT /profile`, `POST /profile/password`, `POST /profile/recovery-codes`,
  `DELETE /profile/sessions/{id}`, `DELETE /profile/sessions` (le altre).
- Passkey: `GET /passkeys`, `PUT|DELETE /passkeys/{id}`, `POST /passkeys/register/challenge` e
  `/register/finish`; l'accesso (`POST /passkeys/login/challenge` e `/login/finish`) è pubblico, con
  limite per IP.
- Registro: `GET /operator-actions` (`operator`, `action`, `target_type`, `target_id`, `from`, `to`).

## Dati (migrazione 0029)

- `platform.tenant`: stato anche `archived`; `archived_at`, `export_path`, `exported_at`,
  `export_downloaded_at`.
- `platform.operator`: `password_hash` facoltativa (invitato), `deleted_at`, `last_login_at`.
- `platform.operator_session`: `ip`, `user_agent`.
- `platform.operator_invite`: token monouso (solo hash), scadenza 48 ore.
- `platform.operator_action`: operatore, azione, tipo e id dell'oggetto, dettagli `jsonb` senza
  segreti, IP, istante. Lo scrive ogni scrittura della console.

Migrazione 0124: `platform.operator_passkey` (come `account_passkey`) e
`platform.operator_passkey_challenge` (cerimonie in corso, 5 minuti, si consumano all'uso).

## Scelte

- **Nuovo ente** = la stessa creazione dell'attivazione dal sito (`actions::signups`), ma il primo
  amministratore riceve l'invito dell'ente (link di 7 giorni) invece di scegliere qui la password.
  Non c'è una coda di «richieste di nuovi enti»: l'attivazione dal sito crea l'ente subito; i nuovi
  si vedono in cima all'elenco (ordine per data).
- **L'indirizzo non si cambia**: è il dominio di accesso, delle passkey e dei link già inviati.
- **Archiviato**: l'ente non si apre più dal suo dominio (404), i lavori notturni lo saltano, dati
  e file restano. Si ripristina entro 30 giorni (torna attivo). Nessuna eliminazione automatica:
  dopo 30 giorni l'elenco lo segna «da eliminare» e lo elimina un operatore.
- **Eliminazione definitiva**: solo da archiviato, scrivendo l'indirizzo, e solo dopo aver
  scaricato l'esportazione fatta dopo l'archiviazione (il backup dell'ente, `backup::dump`, cifrato
  con la chiave della piattaforma sul disco). Toglie le righe come il ripristino, la cartella dei
  file e l'esportazione stessa; nel registro restano nome, indirizzo e righe tolte.
- **Operatore eliminato** = riga che resta per lo storico (sessioni, recuperi, registro), senza
  accesso, email liberata. Nessuno agisce su sé stesso (disattiva, elimina, azzera verifica): così
  resta sempre almeno un operatore attivo; un lucchetto della transazione evita le corse.
- **Passkey dell'operatore**: apre subito la sessione `active`, senza il codice dell'app (il
  dispositivo chiede già impronta, volto o PIN). Si crea solo dalla sessione completa. Azzerare la
  verifica in due passaggi (anche con `operator-add --reset-2fa`) ed eliminare l'operatore tolgono
  anche le sue passkey: chi ha perso il telefono può averle lì.
- L'invito dell'operatore parte con un job della piattaforma (gli operatori non hanno un ente né
  il registro delle email dell'ente). Cambiare la password chiude le altre sessioni; nuovi codici
  di recupero vogliono un codice dell'app.
