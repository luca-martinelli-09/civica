# Contatti, storico dei contatti e progetti con cose da fare

Documento di progetto del 5/12/2026. Backend: `gestionale-asd-laravel` (Laravel Rust), pagine in `web/`.

## Perché

Due problemi raccontati dall'utente:

1. **Le persone da contattare restano in attesa.** Si deve sentire qualcuno (lo sponsor, il Comune,
   il fornitore del palco) e la cosa si perde: nessuno ricorda chi doveva farlo, se l'ha fatto e
   com'è andata.
2. **Nei progetti, soprattutto gli eventi, non si vede chi fa cosa e a che punto si è.**

Successo: aprendo un progetto si vede in un colpo d'occhio cosa è fermo, cosa aspetta una
risposta e chi ci sta lavorando; aprendo un contatto si vede quando è stato sentito, da chi, per
cosa, e cosa resta aperto con lui.

## Obiettivi

- Contatti nell'**anagrafica unica**: persone e organizzazioni, con più **punti di contatto**
  (email, telefono, PEC, sito, social…).
- **Relazioni** molti-a-molti: persona↔persona e persona↔organizzazione (esistono già),
  in più **organizzazione↔organizzazione**; il **ruolo** dentro un'organizzazione
  ("Assessore allo sport" del Comune di Sona) è una relazione con date.
- **Storico dei contatti**: contattato il giorno X, da chi, per cosa, con quale mezzo, esito.
- **Progetti** con **cose da fare**: titolo, descrizione estesa, allegati, più assegnati,
  scadenza facoltativa, stato.
- **Stati personalizzabili**: una lista predefinita dell'ente, copiata in ogni progetto e
  modificabile per il singolo progetto.
- Cose da fare che **citano un contatto**: "contattare @Mario Rossi", "@Comune di Sona".
- Vista **"Le mie cose da fare"** per chi ha un account.

## Non obiettivi

- **Nessun promemoria per email** né altre notifiche: bastano le liste (decisione dell'utente).
- Niente commenti o discussioni dentro le cose da fare, niente sottocompiti, dipendenze,
  diagrammi di Gantt, stime di tempo.
- Niente collegamento diretto progetto↔evento delle prenotazioni o progetto↔pratica: si possono
  aggiungere dopo se servono.
- Niente esportazione dedicata dello storico o dei progetti in questa fase.
- Niente nuove notifiche agli assegnati quando vengono aggiunti.

## Anti-obiettivi

- **Non una rubrica separata** dall'anagrafica: il contatto che diventa socio non deve essere un
  doppione.
- **Non regole rigide**: gli stati sono dell'ente e del progetto, nessun flusso obbligato fra stati
  (coerente con "strumenti, non regole").
- Non una complicazione dell'interfaccia per chi non usa i progetti: il modulo si può togliere dal
  menu.

## Vincoli

- Multi-ente con **FORCE RLS** e audit: ogni nuova tabella ha `tenant_id`, chiavi composte
  `(tenant_id, id)`, la RLS e il trigger di audit come le altre (il ciclo che li applica è in
  `0011_isolamento_e_audit.sql` e copre solo le tabelle che esistono quando gira: le tabelle nuove
  devono riceverli esplicitamente se stanno in una migrazione successiva).
- Regole del repository in `AGENTS.md`: handler in `src/http/handlers/<risorsa>.rs`, logica
  condivisa in `src/actions/`, modelli in `src/models/`, corpi con `crate::http::Valid<T>`, query
  con `crate::http::Query<T>`, contratto OpenAPI rigenerato e tipi del web aggiornati.
- Email e telefono principali restano su `person.email` / `person.phone` (e sulle colonne di
  `organization`): li leggono ricevute, inviti, accessi, comunicazioni.
- GDPR: i dati nuovi legati alla persona rientrano nell'anonimizzazione (`actions/gdpr.rs`,
  `ERASE`) e nella fusione dei doppioni (`handlers/merges.rs`).
- Interfaccia multilingua: le etichette fisse passano dall'i18n del web; i testi scritti dall'ente
  (nomi degli stati, dei progetti) restano come scritti.
- Il database di sviluppo contiene dati reali di `banda-sona`: prove e schermate solo sugli enti
  `esempio-*`.

## Approcci considerati

1. **Allargare quello che c'è (scelto).** Contatti = `person` e `organization` esistenti con tabelle
   accanto (punti di contatto, relazioni fra organizzazioni, storico); cose da fare = la tabella
   `task` esistente allargata con progetti, stati, assegnati, allegati, collegamenti ai contatti.
   Poco codice nuovo, nessun doppione, l'anagrafica resta l'unico posto dove cercare qualcuno.
2. **Rubrica separata** con contatti propri, collegabili all'anagrafica. Non tocca l'esistente ma
   crea doppioni quando uno sponsor diventa socio e obbliga a cercare in due posti. Scartata.
3. **Le pratiche come motore dei progetti** (hanno già stati configurabili). Le pratiche sono un
   registro economico e di trasparenza (controparte, importo, incasso, pubblicazione dei contributi
   pubblici); usarle come lista di lavoro complica entrambe. Scartata.
4. **Spostare tutte le email e i telefoni nei punti di contatto.** Più pulito, ma tocca tutto il
   codice che manda email o riconosce le persone. Scartata: i punti di contatto si aggiungono a
   email e telefono principali.

## Decisioni dell'utente

- Tutto va in `gestionale-asd-laravel`; il vecchio backend axum è stato tolto (branch
  `chore/rimuovi-backend-axum` di `gestionale-asd`).
- Contatti nell'anagrafica unica (proposta accettata).
- Le cose da fare hanno **descrizione estesa e allegati**.
- Stati personalizzabili **anche per singolo progetto**.
- **Scadenza facoltativa.**
- **Niente promemoria**: bastano le liste.
- Il **ruolo in un'organizzazione** si gestisce come relazione.
- Il **passaggio di consegne** delle cariche **si toglie**.

## Il disegno

### 1. Anagrafica: punti di contatto

Nuova tabella `contact_point`:

| Colonna | Note |
|---|---|
| `person_id` / `organization_id` | esattamente uno dei due |
| `kind` | `email`, `phone`, `pec`, `website`, `social`, `other` (elenco fisso nel codice) |
| `value` | email valida per `email`/`pec`; telefono in E.164 come `person.phone`; URL per `website`; testo libero per `social` e `other` |
| `label` | facoltativa: "Instagram", "ufficio", "cellulare di lavoro" |
| `position` | ordine di visualizzazione |

Email e telefono principali restano dove sono; nella scheda si vedono in cima, i punti di
contatto sotto. *(Mia scelta: tipi fissi, perché sono pochi e il valore si valida in base al tipo;
la `label` copre le varianti.)*

### 2. Anagrafica: relazioni e ruoli

- `person_relation` riceve una colonna **`role`** (testo facoltativo, separato dalla `note`):
  "Mario Rossi — *ricopre un incarico in* — Comune di Sona — ruolo: Assessore allo sport —
  dal 2024". Quando cambia giunta si chiude con `valid_to`.
- Nuova tabella **`organization_relation`**: `organization_id`, `related_organization_id`
  (diversi), `relation_type_id`, `role`, `valid_from`, `valid_to`, `note`.
- `relation_type` riceve **`source`** (`person` | `organization`, predefinito `person`): i tipi
  con `source = organization` e `target = organization` servono alle relazioni fra organizzazioni.
  La pagina dei tipi di relazione (`impostazioni/organizzazione`) mostra e permette di scegliere
  l'origine.

*(Mia scelta: pochi tipi generici con il ruolo scritto a testo, invece di un tipo per ogni ruolo.)*

### 3. Anagrafica: storico dei contatti

Nuova tabella **`contact_log`**:

| Colonna | Note |
|---|---|
| `contacted_on` | data, predefinita oggi |
| `by_person_id` | chi ha contattato; predefinito la persona dell'account, modificabile (anche un volontario senza account) |
| `channel` | codice da un elenco di opzioni dell'ente (`option_list` con codice `contact_channels`), precaricato con telefono, email, di persona, messaggio, lettera, social, altro |
| `subject` | per cosa (obbligatorio) |
| `outcome` | esito, facoltativo |
| `task_id` | facoltativo: la cosa da fare da cui nasce |
| `created_by_account_id`, `created_at` | |

I contatti sentiti stanno in **`contact_log_party`** (`contact_log_id`, `person_id` o
`organization_id`, unico per riga): una registrazione può riguardare più persone e organizzazioni
("sentiti Mario Rossi e Anna Bianchi del Comune"), almeno una. *(Mia scelta: una tabella di
collegamento invece di due colonne, perché chiudere una cosa da fare con più contatti scrive una
sola registrazione.)*

Lo storico compare:
- nella scheda della persona, dentro la **cronologia** esistente (`handlers/timeline.rs`, accanto
  alle note) *(mia scelta: un solo flusso cronologico invece di una scheda in più)*;
- nella nuova scheda dell'organizzazione;
- nella cosa da fare da cui nasce.

### 4. Scheda dell'organizzazione

Oggi `web/src/routes/(app)/organizzazioni` è solo un elenco. Serve **`/organizzazioni/[id]`**
con: dati, punti di contatto, persone collegate (con ruolo e date), organizzazioni collegate,
storico dei contatti, cose da fare che la citano, e *(mia proposta)* le sue **pratiche** in sola
lettura con link, così guardando il Comune si vedono il contributo chiesto, chi l'ha sentito e
cosa resta da fare. Le pratiche oggi si leggono solo con `practice.manage`: la card compare solo a
chi ha quel permesso.

La scheda della persona riceve le card **Punti di contatto** e **Cose da fare** che la citano o
che le sono assegnate.

### 5. Progetti e stati

Nuova tabella **`project`**: `name`, `description`, `archived_at`, `created_at`,
`created_by_account_id`. *(Mia scelta: nessuna data di inizio/fine né responsabile del progetto;
si aggiungono se servono.)*

Nuova tabella **`task_status`**:

| Colonna | Note |
|---|---|
| `project_id` | vuoto = lista predefinita dell'ente |
| `name` | testo scritto dall'ente, unico nel progetto |
| `category` | `open`, `waiting`, `closed` |
| `position` | ordine delle colonne |

- Ogni ente nasce con la lista predefinita: *Da fare* (open), *In corso* (open), *In attesa di
  risposta* (waiting), *Fatto* (closed), *Annullato* (closed). Si cambia nelle impostazioni.
- Un progetto nuovo **copia** la lista predefinita; poi si cambia nel progetto senza toccare gli
  altri.
- Il **gruppo** (`category`) dice al sistema cosa è finito e cosa no, qualunque sia il nome dello
  stato: serve per "in ritardo", per i conteggi e per "Le mie cose da fare".
- Ogni lista ha almeno uno stato `open` e uno `closed`. Togliere uno stato usato chiede in quale
  stato spostare le cose da fare che ce l'hanno.
- *(Mia scelta)* Nomi degli stati in testo semplice, non in `name_i18n`: sono dati di lavoro
  interni scritti dall'ente.

### 6. Cose da fare

La tabella **`task`** esistente si rifà (il passaggio di consegne, unico uso attuale, si toglie;
in sviluppo si corregge la migrazione sul posto):

| Colonna | Note |
|---|---|
| `project_id` | facoltativo: una cosa da fare senza progetto usa gli stati predefiniti dell'ente |
| `title` | obbligatorio |
| `description` | testo esteso, facoltativo (testo semplice con a capo) |
| `status_id` | uno stato del suo progetto, o della lista predefinita se senza progetto |
| `due_on` | facoltativa |
| `position` | ordine dentro la colonna |
| `closed_at`, `closed_by_person_id` | impostati quando passa a uno stato `closed`, tolti se torna aperta |
| `created_at`, `created_by_account_id` | |

Tabelle accanto:
- **`task_assignee`** (`task_id`, `person_id`): zero o più persone dell'anagrafica, anche senza
  account.
- **`task_contact`** (`task_id`, `person_id` o `organization_id`): i contatti citati.
- **`task_file`**: allegati come `asset_file` (file cifrati con la chiave dell'ente tramite
  `files.rs`, nome, tipo, dimensione, chi l'ha caricato).

*(Mia scelta: cose da fare anche senza progetto, perché "contattare @X" nasce spesso dalla scheda
del contatto e non deve obbligare a creare un progetto.)*

**Il @.** Scrivendo `@` nel titolo (o nella descrizione) si apre la ricerca su persone e
organizzazioni; scegliendo, il nome entra nel testo e il contatto si aggiunge a `task_contact`,
mostrato come etichetta sotto il titolo. I collegamenti sono le etichette, il testo è solo testo:
cancellare il nome dal testo non toglie il collegamento, lo toglie la × dell'etichetta.

**Chiudere o mettere in attesa una cosa da fare con contatti** propone di registrare il contatto
nello storico (precompilato: contatti, oggetto = titolo, data oggi, chi = io), saltabile.
È il legame fra le due metà: "In attesa di risposta" è uno stato della cosa da fare, il contatto
fatto è nello storico.

### 7. Viste

```
Progetti                                   [+ Nuovo progetto]
Festa d'estate 2027     12 aperte · 3 in attesa · 2 in ritardo
Concerto di Natale       4 aperte · 0 in attesa
```

```
Festa d'estate 2027                    [Assegnati ▾] [Stati…]
Da fare            In attesa risposta      Fatto
───────────        ──────────────────      ──────
Chiedere palco     Contattare @Comune      Prenotare SIAE
 Mario, Anna        Luca · entro 12/1 🔴     Anna
```

- **`/progetti`**: elenco dei progetti con i conteggi; archiviati nascosti con un filtro.
- **`/progetti/[id]`**: colonne per stato, trascinamento per cambiare stato e ordine; filtro per
  assegnato; le cose scadute non chiuse sono segnate in rosso. Su telefono le colonne scorrono in
  orizzontale. Le impostazioni del progetto (nome, descrizione, stati, archivio) in un pannello.
- **`/cose-da-fare`** ("Le mie cose da fare"): le cose non chiuse assegnate alla persona del mio
  account, di tutti i progetti e senza progetto, ordinate per scadenza (prima le scadute), poi
  raggruppate per progetto (ogni account ha sempre una persona: `account.person_id` è obbligatorio).
- **Cosa da fare** in un pannello laterale: titolo con @, descrizione, stato, scadenza, assegnati,
  contatti, allegati, storico dei contatti nati da lei.
- Nella home *(mia proposta)* un riquadro con il numero delle mie cose scadute e in attesa, che
  porta a `/cose-da-fare`.

### 8. Permessi e modulo

- Punti di contatto, relazioni, storico: stessi permessi dell'anagrafica di oggi
  (`person.read` per vedere, `person.write` per scrivere), come `OrganizationPolicy`.
- Nuovi permessi nel catalogo di `permissions.rs`, con le etichette nel web:
  - **`project.read`** (deciso dall'utente): vedere tutti i progetti e lavorarci (creare,
    modificare, spostare cose da fare, anche senza progetto);
  - **`project.manage`**: creare, modificare, archiviare progetti; gestire gli stati (anche quelli
    predefiniti dell'ente); eliminare cose da fare.
- **Chi è assegnato** a una cosa da fare la vede e la modifica tutta (titolo, descrizione, stato,
  scadenza, assegnati, contatti, allegati, storico) anche senza `project.read`, salvo eliminarla o
  spostarla di progetto; non vede il resto del progetto.
- Cose da fare **senza progetto**: le vede e le modifica chi ha `project.read` e chi è assegnato;
  dalla scheda di un contatto le crea chi ha `project.read` o `person.write`.
- **I contatti citati** in una cosa da fare (deciso dall'utente): chi è assegnato ne vede nome,
  email, telefono e punti di contatto anche senza `person.read`, solo dentro quella cosa da fare
  (la risposta della cosa da fare li include); non apre la loro scheda.
- Ruoli: `admin` ha già tutti i permessi; i due nuovi si aggiungono ai ruoli di segreteria dei
  profili (`profiles/*.yaml`). Gli enti esistenti li concedono dalle impostazioni dei ruoli.
- Ruoli limitati (sezione, gruppo, i propri): `contact_point`, `contact_log_party` e
  `organization_relation`/`person_relation` seguono la policy `reach` delle tabelle legate alla
  persona (migrazione `0011`), come le note; `task_assignee` e `task_contact` no, perché la
  visibilità di una cosa da fare la decidono i permessi sopra. `project.*` non va in
  `permissions::LIMITED`: i progetti sono dell'ente intero.
- Nuovo modulo **`projects`** in `actions/tenant_modules.rs::MODULES`: se l'ente lo toglie,
  spariscono menu, viste e card delle cose da fare; contatti e storico restano (sono anagrafica).

### 9. GDPR e fusione

- Anonimizzazione (`actions/gdpr.rs`):
  - `contact_point` della persona si cancellano (in `ERASE`);
  - le righe di `contact_log_party` della persona si cancellano; una registrazione che resta senza
    nessun contatto si cancella; dove la persona è `by_person_id` il campo si svuota;
  - `task_assignee` e `task_contact` della persona si tolgono; nei titoli e nelle descrizioni delle
    cose da fare che la citavano, il testo `@Nome Cognome` inserito dal `@` si sostituisce col nome
    anonimo; il resto del testo libero resta com'è, come per le note che la nominano;
  - le stesse tabelle entrano nella lista fissa di `audit_forget_person`
    (`0011_isolamento_e_audit.sql`), altrimenti l'audit conserva i dati cancellati.
- Fusione dei doppioni: `merge_person_refs` sposta già le colonne che puntano a `person` e scarta
  il doppione su un vincolo di unicità; bastano i vincoli unici su `task_assignee`, `task_contact`
  e `contact_log_party` e il trigger di audit (per annullare la fusione).

### 10. Togliere il passaggio di consegne

Da togliere: la costante `HANDOVER` e la creazione delle voci in `handlers/offices.rs`,
`handlers/office_tasks.rs` e la rotta `/offices/{id}/tasks`, `handlers/tasks.rs` (`/tasks/{task}/done`),
`tasks_of` e `Task` in `actions/governance.rs`, il modello `Task` in `src/models/body.rs` (da rifare per la nuova tabella), la parte "consegne aperte" di
`handlers/governance_warnings.rs` e della card `web/src/routes/(app)/organi/warnings-card.svelte`,
le colonne `office_id` e `item_code` di `task`, i test collegati.

L'**invito** nel gestionale per chi riceve una carica che concede ruoli (oggi una voce `invite`
di `task`) diventa *(mia scelta)* un avviso calcolato al volo negli avvisi della governance:
"carica che concede ruoli, persona senza account". Nessun dato da conservare.

## Cosa resta al costruttore

- Nomi esatti di rotte, handler, modelli e messaggi i18n, seguendo le convenzioni del repository.
- Dove mettere le tabelle nuove fra le migrazioni (area esistente corretta sul posto o migrazione
  nuova con RLS, FORCE e audit espliciti) e come aggiornare il database di sviluppo.
- La ricerca per il `@` (endpoint esistenti di persone e organizzazioni con `q`, o uno unico).
- Il componente di trascinamento delle colonne (riusare quello che c'è nel web se esiste).
- Test d'integrazione in `tests/it/` per area: RLS delle tabelle nuove, permessi (assegnato senza
  `project.read`), stati per progetto e spostamento alla rimozione, chiusura che imposta
  `closed_at`, anonimizzazione e fusione.
