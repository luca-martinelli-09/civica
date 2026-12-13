# Revisione del frontend: sicurezza, prestazioni, correttezza e coerenza

Data: 13/12/2026. Cartella `gestionale-asd-laravel`, `web/`, branch `revisione-frontend` (da `integrazione`, commit af4dccb).
Revisione in sola lettura: nessun file dell'applicazione toccato, nessuna prova sul database `gestionale`.
Metro di paragone: `AGENTS.md`, `docs/convenzioni-interfaccia.md`, le revisioni del 12/12 e dei microdettagli del 13/12
(i punti già corretti lì non si ripetono qui).
Numeri: 577 file `.svelte` e 253 `.ts` (~112.000 righe con i tipi generati).

## In breve

I controlli automatici sono puliti: `svelte-check` 0 errori e 0 avvisi (2.402 file), `eslint` pulito,
`check:i18n` con 4.758 chiavi tradotte in it/en/de e nessuna chiave doppia. Niente XSS evidenti
(`{@html}` solo sugli SVG dei QR fatti dal server, editor dei modelli ripulito con una lista chiusa di tag,
anteprima in `iframe sandbox`), CSP con nonce, reindirizzamenti dopo il login limitati al sito,
cache del registro tolta all'uscita. L'accessibilità di base è curata (pulsanti a icona tutti con
etichetta, anelli di focus, `lang` della pagina).

I margini veri sono nelle **prestazioni di navigazione** (tre chiamate in fila a ogni cambio di pagina,
la scheda persona che fa 9 giri in serie e ricarica ~35 richieste dopo ogni salvataggio), in **un bug
che manda in loop le richieste** nell'abbinamento dei movimenti bancari, e in una serie di
**`catch` silenziosi** che mostrano «vuoto» al posto di un errore.

**Verdetto: da sistemare (nessun blocco critico di sicurezza), con 4 interventi ad alto rendimento.**

## Problemi da sistemare

| # | Dove | Problema | Gravità |
|---|------|----------|---------|
| 1 | `routes/(app)/banca/[id]/assign-form.svelte:86-91` | Richieste in loop: l'`$effect` chiede i soci se `members.length === 0` e poi assegna la risposta. Se l'ente giuridico non ha soci, la risposta è `[]`, l'array nuovo fa ripartire l'effetto e la richiesta si ripete senza fine finché il modulo resta aperto (tipo «Quota associativa»). Manca anche la guardia contro le risposte tardive. | 🟠 Alta |
| 2 | `routes/+layout.ts:10`, `routes/(app)/+layout.ts:7-23` | Il layout radice legge `url.pathname`, quindi SvelteKit lo rifà a **ogni navigazione**; il layout dell'app chiama `parent()` e si rifà anche lui. Risultato: a ogni cambio di pagina (e a ogni passaggio del mouse su un link, per `data-sveltekit-preload-data="hover"`) partono in fila `/api/site` → `/api/me` → `/api/terms`, e solo dopo i dati della pagina (che aspettano `parent()`). Tre giri di rete in più su ogni pagina. Rimedio: `untrack(() => url.pathname)` nel layout radice, `/me` e `/terms` in parallelo. | 🟠 Alta |
| 3 | `routes/(app)/persone/[id]/+page.ts:33-130` | La scheda persona fa un `Promise.all` di 24 richieste e poi **7 attese in serie** (tesseramento, prenotazioni, tessere a scalare, cose da fare, staff, iscrizioni, lezioni): 9 giri di rete prima di disegnare. Sono indipendenti, vanno tutte nello stesso `Promise.all`. | 🟠 Alta |
| 4 | 94 `invalidateAll()`, nessun `depends()`/`invalidate(chiave)` | Dopo ogni salvataggio in una card si ricarica tutto: layout (`/site`, `/me`, `/terms`) e, sulla scheda persona, le ~35 richieste di tutte le sezioni. Con le chiavi di `depends('app:persona')` e `invalidate` mirati si ricarica solo ciò che è cambiato. | 🟡 Media |
| 5 | `lib/csv.ts:3-6` (usato da `charges-card.svelte:360, 401` e `contabilita/+page.svelte`) | CSV per Excel senza difesa dalle formule: una descrizione o un nome che inizia con `=`, `+`, `-`, `@` diventa una formula all'apertura (CSV injection). Alcuni testi arrivano dai moduli pubblici. Inoltre `\r` non fa scattare le virgolette. Rimedio: apostrofo davanti alle celle di testo che iniziano con quei caratteri (non agli importi già formattati). | 🟡 Media |
| 6 | circa 30 `.catch(() => [])`/`null`/`{}` (es. `banca/+page.ts:15`, `banca/[id]/+page.ts:8`, `esportazioni/+page.ts:9`, `prenotazioni/[id]/+page.ts:9-13`, `staff/+page.ts:38`, `organi/+page.ts:10`, `registro/allievi/+page.ts:7`, `portale/+page.ts:34-35`, le card del portale, `pass-choice.svelte:20`, `movement-*-dialog.svelte`, `entry-dialog.svelte:33`) | Ogni errore (500, rete, sessione scaduta) diventa «nessun dato», contro la regola «mai un `catch` che svuota lo stato in silenzio: un 403 atteso si distingue e si dice». La scheda persona ha già l'helper giusto (`forbidden`, solo 403): portarlo in `lib/api.ts` e usarlo ovunque. | 🟡 Media |
| 7 | `lib/components/booking/day-choice.svelte:42-58`, `pass-choice.svelte:14-21` | Risposte tardive senza guardia: cambiando spazio o persona in fretta, la risposta vecchia può sovrascrivere la nuova (le altre card hanno già `stale`, dal commit `cb96bab`). | 🟢 Bassa |
| 8 | `impostazioni/email-inviate/+page.svelte:117`, `email-inviate/[id]/+page.svelte:171`, `console/(area)/+page.svelte:130` | Righe che si aprono solo col mouse: la riga ha `href` ma la cella principale non contiene un link, quindi da tastiera e con lo screen reader il dettaglio non si apre. Rimedio di sistema: `DataTable` avvolge da sé la cella principale in un link quando riceve `href`. | 🟢 Bassa (accessibilità) |
| 9 | `routes/pagamento-finto/[ref]/+page.svelte:17-19` (e lo stesso controllo, scritto in tre modi, in `login/+page.svelte:33`, `passaggio/+page.svelte:44`) | `back = "/\t/sito-esterno"` passa il controllo, e `location.assign` toglie la tabulazione: diventa `//sito-esterno`, cioè un reindirizzamento fuori dal sito. Solo nel fornitore di pagamento finto; login e passaggio usano `goto`, che rifiuta gli indirizzi esterni. Rimedio: un solo `localPath()` in `lib/` che confronta `new URL(x, location.origin).origin`. | 🟢 Bassa |
| 10 | `service-worker.ts:42-58` | Ogni navigazione, con la sua query (`/persone?cerca=…`, `?pagina=…`), finisce nella cache `registro`, che non ha limiti né scadenza: cresce senza fine sul dispositivo. Per fare funzionare il registro senza rete basta tenere la conchiglia una volta sola (`/registro`) e i dati di `/api/occurrences`. | 🟢 Bassa |
| 11 | `lib/widget.ts:61`, `lib/widget.ts:21` | `/widget/w/anteprima?w=` con un JSON rotto manda la pagina in errore (nessun `try`); i colori dell'anteprima non sono controllati (`#rrggbb`). Nel codice da incollare il nome del widget entra nell'attributo `title` senza escape: un nome con `"` rompe lo snippet. | 🟢 Bassa |

## Ottimizzazioni consigliate

| # | Dove | Suggerimento | Categoria |
|---|------|--------------|-----------|
| 1 | scheda persona | Oltre al punto 3: caricare nel `load` solo Panoramica e sezione aperta (`?sezione=`), le altre al primo clic. Oggi una scheda costa ~35 richieste anche se si guarda solo l'anagrafica. | Prestazioni |
| 2 | `hooks.server.ts:56` | Le origini dei widget si chiedono all'API a ogni richiesta di una pagina `/widget/…`: una cache in memoria di un minuto per Host basta. | Prestazioni |
| 3 | `routes/(app)/+layout.svelte:73` | `{#key formView.key}` ridisegna dopo il salvataggio, ma passando da `/persone/A` a `/persone/B` (ricerca globale, collegamenti fra familiari) la pagina non si rimonta: i 26 `state_referenced_locally` tengono i valori della scheda di prima. Usare anche `page.url.pathname` nella chiave chiude tutta la classe di problemi. | Correttezza |
| 4 | 30 conversioni euro → centesimi (`Math.round(x * 100)`, `Number(x || 0) * 100`, `(x ?? 0) * 100`…) | Un solo `cents(euros)` in `lib/revenue.ts`, accanto a `money()`. Oggi ognuno tratta a modo suo vuoto, `null` e testo. | Coerenza |
| 5 | `lib/format.ts:39` e 36 copie di `new Date().toLocaleDateString('sv')` | Usare ovunque `today()`. In più `today(1)` somma 24 ore: la notte del cambio d'ora d'ottobre, fra le 00:00 e l'01:00, «domani» resta oggi. Meglio spostare il giorno con `setDate`. | Correttezza |
| 6 | `charges-card.svelte` (1.072 righe), `contabilita/+page.svelte` (961), `prenotazioni/spazi/[id]/+page.svelte` (913) | Estrarre i dialoghi in componenti (proposta già nella revisione del 12/12, non ancora fatta). | Manutenibilità |
| 7 | `lib/components/ui/pagination/` | Non usato da nessuna pagina (l'app ha `Pagination` suo) e con testi inglesi fissi: si può togliere. | Pulizia |

## Coerenza con le convenzioni e con AGENTS.md

| Regola | Stato | Dettaglio |
|---|---|---|
| Testi sempre dai messaggi, it/en/de | ✅ | Nessun testo fisso nelle pagine; restano «Ctrl K» (`app-sidebar.svelte:213`, `(app)/+page.svelte:103`), che su Mac è ⌘K. |
| Paraglide e chiavi | ✅ | 4.758 chiavi, nessuna mancante né doppia; le frasi uguali all'italiano sono parole internazionali (Email, Check-in, Stripe). |
| Riordino con drag & drop (`SortableList`) | ⚠️ | Unica eccezione rimasta: i periodi degli spazi con «Sposta su/giù» nel ⋯ (`prenotazioni/spazi/[id]/+page.svelte:325`). Con la preferenza di Luca («drag & drop ovunque») va portata a `SortableList` e tolta l'eccezione da `convenzioni-interfaccia.md`. |
| Niente pannelli laterali per i record | ✅ | `Sheet` solo nel menu del telefono e nel pannello dei filtri sul telefono. |
| `confirm()` del browser, `<h1>` a mano, `max-w` sulle sezioni | ✅ | Nessuno. |
| Ogni `FormPage` passa `value` | ⚠️ (5) | Senza `value` contano solo tasti e clic: `banca/[id]/assign-form.svelte:136`, `impostazioni/api/nuova/+page.svelte:70`, `staff/nuovo/+page.svelte:50`, `console/(area)/enti/[id]/modifica/+page.svelte:21`, `console/(area)/enti/nuovo/+page.svelte:47`. |
| Stato vuoto con `EmptyState` | ⚠️ (4) | Paragrafi «Nessun …» a mano: `soci/applications-card.svelte:182`, `prenotazioni/booking-calendar.svelte:342`, `prenotazioni/spazi/[id]/+page.svelte:516`, `party/membership-card.svelte:616`. |
| Errori dell'API mostrati, mai inghiottiti | ❌ | Punto 6. |
| Date con `lib/format.ts` | ✅ quasi | I formati di giorno e ora passano da `format.ts`; restano le 36 copie di `today()` (ottimizzazione 5). |
| Colori dai token del tema | ⚠️ | 7 file con colori fissi (`amber-*`, `emerald-*`, `red-500`) invece dei token: da portare su variabili `--warning`/`--success` se si vuole il tema scuro sempre coerente. |

## Cosa va bene

- `svelte-check`, `eslint` e il controllo delle traduzioni sono a zero.
- `{@html}` solo su SVG generati dal server; l'editor dei testi dei modelli ricostruisce l'HTML con una lista chiusa di tag senza attributi; l'anteprima dei documenti sta in un `iframe sandbox=""`.
- CSP con nonce nella build, `frame-ancestors` per i widget preso da origini che il backend valida (`widget_origins.rs::normalize`), `nosniff`, `Referrer-Policy`, HSTS in https.
- Il passaggio di sessione mette il token dopo `#` e chiede conferma; login e passaggio accettano solo percorsi del sito.
- All'uscita la coda del registro parte e la cache del service worker si cancella (dispositivi condivisi).
- Quasi tutti i `load` usano `Promise.all`; gli elenchi lunghi sono paginati dall'API.
- Accessibilità: tutti i pulsanti a icona hanno un'etichetta, i controlli personalizzati hanno l'anello di focus, salto al contenuto (`#contenuto`), `aria-sort` sulle colonne.

## Ordine consigliato

1. Il loop di `assign-form` (punto 1): poche righe, toglie un carico inutile sull'API.
2. Navigazione e scheda persona più veloci (punti 2, 3, poi 4 con `depends`/`invalidate`).
3. `catch` silenziosi con un helper unico per il 403, e le guardie sulle risposte tardive (punti 6 e 7).
4. CSV sicuro, `localPath()` unico, widget e service worker (punti 5, 9, 10, 11).
5. Coerenza: drag & drop dei periodi, `FormPage value`, `EmptyState`, link nelle righe di `DataTable`, `cents()`, `today()`, chiave del `{#key}`.
6. Quando si tocca il file: dialoghi fuori dai tre componenti grandi, `ui/pagination` tolto.

## Stato delle correzioni (13/12, sera)

Tutto sul branch `revisione-frontend`, 22 commit dopo il documento, **non unito** in `integrazione` e senza push.
Controlli: `svelte-check` 0 errori e 0 avvisi, `eslint` e `prettier` puliti, 47 test unitari verdi
(nuovi: `csv`, `local-path`, `revenue`), traduzioni complete, `vite build` riuscita.

- Problemi 1–11: tutti corretti (`assign-form` senza loop, layout con `untrack` e `/me` + `/terms` insieme,
  scheda persona in un solo giro, `reload()` al posto di `invalidateAll()`, `safeCell` nel CSV,
  `unlessForbidden`/`errorText` al posto dei `catch` silenziosi, guardie `stale`, link nelle righe,
  `localPath()`, una sola conchiglia nella cache del service worker, anteprima del widget robusta).
- Ottimizzazioni 2–7 fatte: cache di un minuto delle origini dei widget, `{#key}` anche sul percorso,
  `toCents()` unico, `today()` col giorno di calendario (36 copie tolte), dialoghi estratti
  (`charges-card` 1.072 → 841 righe, contabilità 962 → 847, spazi 913 → 817 con la sezione tariffe),
  `ui/pagination` tolto.
- Coerenza: periodi degli spazi con trascinamento (tolte «Sposta su/giù» e le loro chiavi), `value` in
  tutti i `FormPage`, `EmptyState`, colori `warning`/`success` dal tema, ⌘K su Mac,
  `convenzioni-interfaccia.md` aggiornato.
- Ottimizzazione 1 fatta poi sul branch `scheda`: `GET /persons/{person}/summary` (`person_summaries.show`)
  dà in una query i conteggi della barra e i riassunti della panoramica (prenotazioni e titoli d'ingresso
  nulli per chi non li vede, come i loro elenchi); il `load` chiede persona, fusioni, riepilogo e la sola
  sezione aperta (`sections.ts`), le altre si caricano al primo clic e `reload()` rifà riepilogo e sezione aperta.
- **Non fatta** la prova nel browser: il browser integrato non era raggiungibile da questo thread e la VM
  delle cartelle non vede l'API sul computer di Luca.
