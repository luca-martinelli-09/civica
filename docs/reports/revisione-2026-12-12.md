# Revisione della notte fra l'11 e il 12 dicembre 2026

Code review di backend e frontend, audit di sicurezza, semplificazioni e prove delle pagine nel
browser (solo enti `esempio-*`, a 1440 e 390 px). Tutto è su `integrazione`, salvo il ramo
`organizzazioni-cestino`, che ha una migrazione e aspetta la decisione di Luca.

## Lavori finiti stanotte

- `f802d24` prenotazioni, pratiche, staff e registro a pagine dall'API. Il calendario del registro
  (mese, settimana, giorno) resta intero: una griglia deve mostrare tutte le lezioni del periodo.
- Ramo `organizzazioni-cestino` (`0602e01`, **non unito**): cestino e ripristino delle
  organizzazioni, doppioni per codice fiscale o partita IVA e unione con lo spostamento dei
  collegamenti (17 tabelle, con un test che confronta l'elenco con il database), avviso sotto la
  sede legale se manca la provincia. Migrazione `0021_cestino_delle_organizzazioni`, provata su una
  copia del database: applicata, la seconda esecuzione non trova nulla da fare.

## Correzioni fatte

Backend:

| Commit | Correzione |
|---|---|
| `4f5ae8e` | Elenchi a pagine: oltre l'ultima pagina il totale era 0. Ora resta quello vero (helper `PageQuery::fetch`, usato da tutti gli elenchi). |
| `3c0a608` | Fattura: il numero si prende prima del controllo sulla data, così due emissioni contemporanee non danno numeri fuori ordine di data. |
| `abff2cb` | Ricerca a parole con `%` e `_` presi alla lettera (prima nota, inventario, chiusure di cassa, banca); prima nota ed esportazione danno gli stessi risultati. `source` della prima nota validato (400 se sconosciuto). |
| `746739c` | Numeri dei documenti oltre 9999 non più tagliati (`lpad`). |
| `fd38162` | Iscrizioni: `?status=` vuoto non svuota più l'elenco. |
| `9638570` | Contratto: la prima nota documenta anche la risposta come file; 400 documentati sui filtri. |
| `1f08887` | Sicurezza: giustificativi delle spese controllati dai byte con limite di 10 MB; limiti per IP all'ingresso con check-in; avvio rifiutato con la chiave d'esempio se i cookie sono sicuri. |
| `9ed2fee` | `MemberFilters` con `Default`. |

Frontend:

| Commit | Correzione |
|---|---|
| `edc6ecd` | Le date proposte usavano il giorno UTC: fra mezzanotte e l'una/le due davano ieri (17 punti). Ora `today()` in `lib/format.ts`. |
| `90eba11` | Errori di caricamento mostrati invece di perdersi (seleziona tutti, dialoghi, ricerca globale). |
| `cb96bab` | Le risposte arrivate tardi non sovrascrivono quelle nuove. |
| `5fbe06c` | Pagina oltre la fine con il collegamento all'ultima. |
| `af5080c` | Errori per campo nei controlli di coerenza; attesa e pulsante disattivato sulle regole del tesseramento. |
| `9b8b302` | Stati vuoti, tabella dell'import, larghezze, segnaposti tradotti, importi nella lingua dell'utente. |
| `843d648` | `sortParam` e `clearFilters` al posto di 12 e 22 copie; tolti due file inutilizzati. Inventario e contabilità ora usano chiavi italiane in `?ordine=` (un vecchio collegamento con le chiavi inglesi torna all'ordine predefinito). |

Le correzioni dalle prove nel browser sono nella sezione «Prove delle pagine».

## Sicurezza

Nessun problema critico o alto. Isolamento fra enti (FORCE RLS su ogni tabella con `tenant_id`),
autorizzazioni, input, upload, token pubblici, segreti nel repository e intestazioni sono a posto.

| Problema | Gravità | Stato |
|---|---|---|
| Giustificativi delle spese senza controllo del tipo né limite di dimensione | bassa | corretto (`1f08887`) |
| Limite per IP su una rotta inesistente; check-in senza limite | info | corretto (`1f08887`) |
| Chiave d'esempio accettata in produzione | info | corretto (`1f08887`) |
| Nessuna Content-Security-Policy sulle pagine | bassa | corretto (`9407bdb`): nonce di SvelteKit, stili `unsafe-inline`; solo nella build, da provare nel browser |
| Blocco del login per sola email: chi conosce un indirizzo può tenere bloccato l'utente | bassa | corretto (`dbcaa22`): 5 per email e IP, 50 per email in 15 minuti |
| `GET /auth/handoff?token=` fa entrare chi apre il link (login CSRF) | bassa | corretto (`f9b43d0`): pagina `/passaggio` con conferma, `POST /auth/handoff/redeem` |
| `POST /portal/children` senza limite di numero | bassa | corretto (`2817951`): 10 figli per account, 20 richieste l'ora per IP |
| Funzioni `SECURITY DEFINER` eseguibili da `PUBLIC` (RLS comunque attiva) | info | corretto (`3e2df39`): migrazione `0022` |
| Ricerca enti della console senza escape di `%`/`_` | info | da correggere |
| Rigenerazione della sessione al login e `SameSite` del cookie | da verificare | il codice del framework non è sull'host |

Non controllati: circa 107 handler senza un controllo dei permessi evidente letti uno per uno
(i 35 letti usano tutti un helper), le vulnerabilità note delle dipendenze (`cargo audit` e
`npm audit` richiedono la rete).

## Semplificazioni

Fatte: `sortParam`, `clearFilters`, `today()`, `PageQuery::fetch`, `MemberFilters::default()`,
tolti `card-list.svelte` e `lib/index.ts`, tolto il parametro `declared_type` inutilizzato dei media.

Proposte, non fatte:

- `contabilita/+page.svelte` (1002 righe) e `charges-card.svelte` (907): estrarre i dialoghi.
- La proiezione dei documenti fiscali è scritta due volte (`billing_documents.rs`, `invoices.rs`),
  ma con colonne diverse: unirla non è banale.
- Due elenchi paralleli degli ordinamenti delle persone (`actions/persons.rs`, `handlers/persons.rs`),
  il primo senza `id` come ultimo criterio.
- `/expenses` si carica intero per trovare una spesa: serve `GET /expenses/{id}`.
- Offerte e cestino delle persone filtrati nel browser, senza paginazione.

## Prove delle pagine

53 pagine, sottopagine delle impostazioni, moduli e dettagli con dati, su esempio-sport, ripetute
su esempio-banda ed esempio-aps, a 1440 e 390 px.

Bene ovunque: nessun errore in console né risposta 4xx/5xx, nessuno scorrimento orizzontale,
filtri nell'URL e «Cancella filtri», ordinamento dalle intestazioni, circa 30 dialoghi che stanno
nello schermo con «Annulla» a sinistra, percorsi di navigazione, testi tutti in italiano, contrasto
del tema scuro (testo secondario da 5,6 a 8,6:1).

La casella di ricerca non si svuota più mentre la pagina ricarica. Restava un difetto: uno spazio
finale spariva dopo una pausa e la parola seguente si incollava («LucaBassi»).

| Pagina | Problema | Stato |
|---|---|---|
| Tutte le caselle di ricerca | Spazio finale tolto durante la digitazione | corretto (vedi sotto) |
| Elenchi con `?pagina=999` | Stato «vuoto» grande sopra il messaggio «oltre la fine» | corretto (vedi sotto) |
| Gruppi, prenotazioni, spazi, tariffari, widget | Due pulsanti primari | corretto (vedi sotto) |
| Scheda persona/organizzazione a 390 px | Nome tagliato senza modo di leggerlo intero | corretto (vedi sotto) |
| Tema scuro | Segnaposto di calendario e combobox a 4,26:1 | corretto (vedi sotto) |
| Tutela | Testi vuoti scritti a mano nelle schede | corretto (vedi sotto) |
| Anagrafica | Segnaposto della ricerca tagliato | corretto (vedi sotto) |
| Filtri attivi, selettore delle righe, caselle di spunta a 390 px | Bersagli da 16–32 px, sotto i 44 consigliati | da decidere: cambia l'aspetto di componenti condivisi |
| Anagrafica | La ricerca usa `?q=`, le altre liste `?cerca=` | lasciato: cambiarlo rompe i collegamenti salvati |

Non provati: la pagina 2 (nessun elenco di prova supera 25 righe), i dettagli di prenotazioni,
registro, banca e inventario (nessun dato), l'ente esempio-oratorio.

## Decisioni che servono da Luca

1. **Dati della banda su `gestionale`**: migrazione 0020, quote 2025/26, «compresa nel corso»,
   consensi e divise. Pronto e provato su copia; serve una riga che lo nomini.
2. **Organizzazioni** (ramo `organizzazioni-cestino`, migrazione 0021): unirlo e migrare
   `gestionale`? Mancano annullamento dell'unione e «sono diverse», come per le persone; le fatture
   già emesse restano sulla scheda unita.
3. **Sicurezza**: CSP, blocco del login, conferma del passaggio di sessione, limite ai figli dal
   portale, migrazione per revocare le funzioni `SECURITY DEFINER` da `PUBLIC`.
4. **Bersagli piccoli su telefono** (filtri, caselle di spunta).
5. **Remote** per il push di `main`.
6. **Disco**: le cartelle di compilazione Rust occupano 9–32 GB l'una; si possono togliere a fine
   lavoro.
