# Anagrafica unica: persone e organizzazioni come un solo soggetto

Documento di progetto del 10/12/2026. Backend: `gestionale-asd-laravel` (Laravel Rust), pagine in `web/`.
Stato: **da approvare**. Nessuna riga di codice prima dell'ok di Luca.

## Perché

Persone e organizzazioni oggi sono due anagrafiche separate, con due elenchi, due ricerche e due
modi diversi di collegarsi al resto. Luca vuole gestirle come **un'unica entità definita da una
tipologia**: un solo elenco «Anagrafica», una sola ricerca, e la possibilità che un'organizzazione
faccia ciò che oggi fa solo una persona dove ha senso (essere socia, pagare, ricevere una fattura,
essere fornitore o controparte di una pratica).

Scelta fatta da Luca il 10/12/2026: unificare **anche i dati**, non solo l'interfaccia, sapendo che
sono settimane di lavoro e il rischio è alto.

## Com'è oggi (rilevato dallo schema)

- **Tabelle** (`database/migrations/0003_persone.rs`):
  - `person`: nome, cognome, nascita, sesso, cittadinanza, codice fiscale (16 caratteri, unico per
    ente), stato del codice fiscale, email, telefono (E.164), indirizzo strutturato, lingua,
    archiviazione, cestino (`deleted_at`, 30 giorni), unione dei doppioni (`merged_into_person_id`),
    decesso, campi personalizzati.
  - `organization`: nome, tipo (testo libero), codice fiscale, partita IVA, codice SDI, PEC, email,
    telefono, indirizzo in un solo testo, campi personalizzati.
  - In comune: `tenant_id`, `id` (uuidv7), codice fiscale, email, telefono, `custom`,
    `custom_special_enc`, `created_at`.
- **Collegamenti**: 70 chiavi esterne, 59 verso `person` e 11 verso `organization` (elenco
  completo in appendice).
  - Dove oggi vale «l'uno o l'altro» ci sono **coppie di colonne** con `num_nonnulls(...) = 1`:
    `contact_point`, `contact_log_party`, `task_contact`, `asset_loan`, `person_relation`
    (persona → persona oppure organizzazione), `payment` (pagatore persona oppure organizzazione).
  - Le fatture (`fiscal_document`) non hanno chiavi: salvano una copia del destinatario in jsonb.
  - `media` è già polimorfica (`model_type`/`model_id`) su persona e organizzazione.
- **RLS**: entrambe hanno `tenant_isolation` (FORCE RLS). Solo `person` ha in più la policy
  restrittiva `reach` (`app_visible(id)`): un operatore limitato a una sezione vede solo le persone
  raggiunte (`app_reach()`). La stessa policy, su `person_id`, c'è su **31 tabelle**. Le
  organizzazioni oggi sono visibili a tutti gli operatori dell'ente.
- **Audit**: trigger `audit` su entrambe; `media_owner_deleted` su entrambe; `reach_new_person` su
  `person` (aggiunge la persona appena creata alla portata della transazione).
- **Web**: Persone usa `DataTable`; Organizzazioni una tabella semplice. La ricerca globale (Ctrl K,
  `GET /search`) trova solo persone; il selettore dei contatti unisce già `/search` e
  `/organizations?q=`.

## Modello: due strade a confronto

| | A. Tabella unica con colonne facoltative | B. Supertipo `party` + tabelle di dettaglio |
|---|---|---|
| Forma | `party` con tutte le colonne di persona e di organizzazione, `kind` e vincoli `check` per tipo | `party` con i campi comuni; `person` e `organization` restano come dettaglio, con lo stesso `id` |
| Collegamenti «solo persona» | servono chiavi composte `(tenant_id, id, kind)` con colonna generata `kind = 'person'` su 59 tabelle | **restano come sono**: puntano a `person`, che contiene solo persone |
| Collegamenti «l'uno o l'altro» | `party_id` | `party_id` |
| Migrazione | si riversano due tabelle in una, si riscrivono 59 chiavi | si **aggiunge** `party` e si riempie dagli id esistenti; `person` e `organization` restano |
| Query | niente join per i campi | un join per i campi di dettaglio |
| Rischio | alto: tocca tutto in un colpo | più basso: si procede tabella per tabella |

**Scelta: B, supertipo `party` con le tabelle di dettaglio.** I collegamenti che devono restare
solo per le persone (minori, tutori, consensi, presenze, account) lo restano **per costruzione**,
senza vincoli in più; il resto passa a `party_id` un'area alla volta, ogni fase rilasciabile.

### Schema

```
party (tenant_id, id uuid,                 -- id = quello di person o organization
       kind text check (kind in ('person','organization')),
       display_name text not null,         -- «Rossi Mario» / «Comune di Sona», tenuto dai trigger
       tax_code text, email text, phone text,
       custom jsonb, custom_special_enc bytea,
       created_at timestamp, archived_at timestamp, deleted_at timestamp,
       primary key (tenant_id, id),
       unique (tenant_id, id, kind))

person.id       → party (tenant_id, id)    -- più check: il party è di tipo 'person'
organization.id → party (tenant_id, id)    -- più check: il party è di tipo 'organization'
```

- Il tipo del dettaglio si garantisce con una colonna `kind` costante in `person`
  (`generated always as ('person') stored`) e la chiave `(tenant_id, id, kind)` verso
  `party (tenant_id, id, kind)`; lo stesso per `organization`. Così un `party` di tipo persona non
  può avere una riga in `organization` e viceversa.
- I campi comuni (`tax_code`, `email`, `phone`, `custom`…) si spostano su `party`. Nella fase 1
  restano **anche** su `person`/`organization`, allineati da un trigger, per non toccare subito
  gli handler; si tolgono nella fase 7.
- Archiviazione e cestino si spostano su `party` (oggi solo le persone li hanno: le organizzazioni
  li guadagnano). L'unione dei doppioni resta per le persone (`merged_into_person_id`); per le
  organizzazioni si può aggiungere dopo.
- Indici: `party_display_name_trgm` (ricerca unica), `party_tax_code` unico per ente e tipo,
  `party_kind`.
- Il codice fiscale resta valido per tipo: 16 caratteri per le persone, 11 cifre per le
  organizzazioni (vincolo su `party` per `kind`).

## Collegamenti: cosa diventa `party_id` e cosa resta della persona

**Restano verso `person`** (solo persone fisiche, per legge o per natura):
`account`, `guardianship` (tutore e minore), `guardian_signature`, `person_relationship` (parentela),
`consent` e `given_by_person_id`, `person_document`, `issued_document`, `document_request`,
`enrollment`, `attendance`, `absence_notice`, `recovery_credit`, `pass`, `booking_participant`,
`offer_staff`, `offer_teacher`, `offer_schedule.staff_person_id`, `occurrence.staff_person_id`,
`assignment`, `standing_group_membership`, `office` (cariche sociali), `engagement`,
`compensation_declaration`, `expense_claim`, `payee_bank_account`, `safeguarding_*`,
`conduct_acceptance`, `contact_log.by_person_id` (chi ha fatto il contatto), `task_assignee`,
`task.closed_by_person_id`, `person_note`, `person_merge`, `person_not_duplicate`,
`notification_preference`, `unsubscribe_token`.

**Diventano `party_id`** (al posto della coppia o accanto alla sola persona):

| Area | Oggi | Domani |
|---|---|---|
| Recapiti | `contact_point.person_id` / `organization_id` | `party_id` |
| Storico contatti | `contact_log_party.person_id` / `organization_id` | `party_id` |
| Cose da fare | `task_contact.person_id` / `organization_id` | `party_id` |
| Prestiti | `asset_loan.person_id` / `organization_id` | `party_id` |
| Relazioni | `person_relation` + `organization_relation` | `party_relation (party_id, related_party_id, relation_type_id, …)` |
| Pagamenti | `payment.payer_person_id` / `payer_organization_id` | `payer_party_id` |
| Spese e preventivi | `expense.organization_id`, `estimate.organization_id` | `party_id` (anche un professionista persona) |
| Pratiche | `practice.organization_id` | `party_id` |
| Fatture | destinatario in jsonb | in più `recipient_party_id` (facoltativo), la copia jsonb resta |
| Soci | `membership.person_id`, `membership_application.person_id` | `party_id` + `representative_person_id` per le organizzazioni |
| Addebiti e credito | `charge.person_id`, `prepaid_account.person_id` | `party_id` |
| Tessere | `card.person_id` | `party_id` (la tessera dell'ente socio) |
| Prenotazioni | `booking.person_id` (chi prenota) | `party_id` (una scuola che prenota) |
| Messaggi | `message.person_id` | resta persona in questa fase; le organizzazioni si raggiungono dai recapiti |
| Media | `model_type` `person`/`organization` | `party` (un solo tipo) |
| Campi personalizzati | `custom_field_group.entity` | `party` con filtro per tipo |

Dove una tabella passa a `party_id` ma una parte delle sue righe deve restare di persone (es.
`charge` delle iscrizioni ai corsi), il vincolo si mette sulla tabella che lo richiede: l'iscrizione
punta a `person`, quindi il suo addebito ha comunque una persona.

## RLS e audit

- `party` ha `tenant_isolation` (FORCE RLS) come oggi le due tabelle.
- **Portata (`reach`)**: resta sulle persone. Su `party` la policy restrittiva diventa
  `kind = 'organization' or app_visible(id)`: un operatore limitato a una sezione continua a vedere
  tutte le organizzazioni (come oggi) e solo le persone raggiunte.
- Le tabelle che passano a `party_id` e oggi hanno `app_visible(person_id)` usano una funzione
  `app_visible_party(party_id)`: vero se la portata è vuota, se l'id è nella portata o se il
  `party` è un'organizzazione (ricerca per chiave primaria). Un test di isolamento per ognuna, nella
  fase in cui cambia.
- `reach_new_person` resta su `person`; un nuovo `party` organizzazione non serve aggiungerlo.
- Audit: trigger `audit` anche su `party`; quelli su `person` e `organization` restano.
- `media_owner_deleted` passa su `party`.

## API e contratto

- **Compatibile, senza versione nuova** fino alla fase 7: le rotte `/persons` e `/organizations`
  restano e rispondono come oggi; le risposte con le coppie (`person_id` / `organization_id`)
  aggiungono `party_id` e mantengono le vecchie chiavi, ricavate.
- Nuove rotte, con `operationId` `parties.*`:
  - `GET /parties?q=&kind=&sort=&page=&per_page=`: elenco e ricerca unici (`PartyRow` con `kind`,
    `display_name`, codice fiscale, contatti, foto).
  - `GET /search` cambia contenuto in modo compatibile: risultati `PartyRow` (aggiunge le
    organizzazioni; il web li distingue per `kind`).
- I campi di input che oggi accettano `person_id` o `organization_id` accettano anche `party_id`;
  nella fase 7 restano solo `party_id`, con un cambio del contratto annunciato e i tipi del web
  rigenerati.
- Errori: nuovi codici `party.kind_mismatch` (un id di organizzazione dove serve una persona) e
  `membership.organizations_not_allowed`.

## Interfaccia

- Voce di menu **Anagrafica** al posto di Persone e Organizzazioni: un solo elenco (`DataTable`)
  con filtro a chip *Tutti / Persone / Organizzazioni* nell'URL (`?tipo=`), ricerca unica, colonna
  del tipo con icona.
- **Nuovo** chiede il tipo, poi apre il modulo giusto (quello della persona o quello
  dell'organizzazione, che già esistono).
- **Schede per tipo**: `/persone/[id]` e `/organizzazioni/[id]` restano, ognuna con le sue sezioni;
  quelle comuni (recapiti, relazioni, contatti, pagamenti, documenti, storico) sono gli stessi
  componenti, alimentati da `party_id`.
- Ctrl K trova persone e organizzazioni; il selettore dei contatti usa `/parties`.
- I vecchi indirizzi `/organizzazioni` portano all'elenco con `?tipo=organizzazione`.

## Soci organizzazioni (Codice del Terzo settore)

- Art. 35 c. 3 CTS (testo vigente verificato su Normattiva il 10/12/2026): gli atti costitutivi
  delle APS possono ammettere come associati altri enti del Terzo settore o senza scopo di lucro,
  se il loro numero non supera il 50% del numero delle APS associate (c. 4: non vale per gli enti
  di promozione sportiva riconosciuti dal CONI con almeno 500 APS).
- Impostazione dell'ente **«Ammette soci enti»**, spenta per default; accesa, le organizzazioni
  possono avere una domanda di ammissione e un rapporto associativo.
- Il socio ente ha un **rappresentante** (`representative_person_id`), una persona dell'anagrafica:
  vota e firma per l'ente; nel libro soci compaiono l'ente e il suo rappresentante.
- **Nessun controllo del limite** (decisione di Luca, 10/12/2026): gli enti soci si ammettono senza
  conteggio né avviso, e il rispetto del limite resta a carico della segreteria. Niente campo
  «APS iscritta al RUNTS» sulle organizzazioni.
- Le quote: l'addebito va al `party` socio; le ricevute e le fatture usano il suo codice fiscale o
  la partita IVA.

## Esportazioni

- Il dataset `members` include gli enti soci, con le colonne per tipo (codice fiscale o partita
  IVA, rappresentante).
- Nuovo dataset `parties` (anagrafica unica), da usare anche col linguaggio di interrogazione delle
  esportazioni previsto dopo (MCP compreso): un'entità `soggetto` con `tipo`, e `persona` /
  `organizzazione` come viste sullo stesso soggetto.

## Migrazione dei dati esistenti

Vale per ogni database con dati, compreso `gestionale` di sviluppo con i dati reali di
`banda-sona`. Le migrazioni si correggono sul posto (regola del progetto); i database esistenti si
allineano con uno script `ops/dev-db-anagrafica-unica.sql` per fase, eseguito **solo con backup e
ok di Luca**.

1. **Backup**: `pg_dump` completo del database, verificato con `pg_restore --list`.
2. **Controllo prima**: nessun id in comune fra `person` e `organization` (sono uuidv7, ma si
   verifica: lo script si ferma se ce n'è anche uno); conteggi per ente di persone, organizzazioni
   e di ogni tabella toccata nella fase.
3. **Riempimento**: `insert into party select … from person` e `… from organization`, con **gli
   stessi id**; nessun id cambia, quindi link, esportazioni salvate, URL e media restano validi.
4. **Colonne nuove** (`party_id`, `payer_party_id`…): riempite da quelle vecchie
   (`coalesce(person_id, organization_id)`), poi `not null` dove serve.
5. **Controllo dopo**: stessi conteggi per ente; `count(party) = count(person) + count(organization)`;
   per ogni tabella, nessuna riga con `party_id` nullo dove prima c'era una delle due colonne;
   confronto a campione degli elenchi del web prima e dopo (con un ente `esempio-*`, mai con
   banda-sona).
6. **Ritorno**: per ogni fase uno script inverso (`ops/dev-db-anagrafica-unica-ritorno-N.sql`) che
   ricostruisce le colonne vecchie dalle nuove e toglie quelle aggiunte; in ultima istanza si
   ripristina il backup.
7. Tutto in **una transazione per fase**, con la connessione `owner` solo per lo schema; i dati si
   leggono e scrivono con il contesto dell'ente (`app.tenant_id`) come prevede la RLS.

## Fasi

Ognuna si chiude con test verdi (`ops/cargo.sh test`, i controlli del web), contratto coincidente,
script di allineamento e di ritorno provati su una copia, e si può rilasciare da sola.

| Fase | Contenuto | Stima |
|---|---|---|
| 0 | Spec approvata; script di backup e dei conteggi | 0,5 giorni |
| 1 | `party` + riempimento + chiavi da `person`/`organization` + trigger di allineamento dei campi comuni + RLS/audit di `party`; nessun cambio di API | 3–4 giorni |
| 2 | `GET /parties`, `/search` con organizzazioni, Ctrl K e selettori; web: elenco **Anagrafica** con filtro e «Nuovo» con scelta | 3–4 giorni |
| 3 | Coppie → `party_id`: recapiti, storico contatti, cose da fare, prestiti, relazioni (`party_relation`), pagatore; `app_visible_party` | 5–7 giorni |
| 4 | Spese, preventivi, pratiche, destinatario delle fatture su `party`; media e campi personalizzati su `party` | 3–4 giorni |
| 5 | Soci enti: impostazione, `party_id` e rappresentante su domande, rapporti, addebiti, credito e tessere; libro soci (nessun controllo del limite dell'art. 35) | 5–7 giorni |
| 6 | Esportazioni: dataset `parties`, enti nel dataset soci | 2–3 giorni |
| 7 | Pulizia: via le colonne doppie e le chiavi vecchie dal contratto (cambio annunciato), documentazione (`docs/schema-dati.md`, `docs/migrazione-laravel.md`) | 2–3 giorni |

Totale indicativo: **24–33 giorni di lavoro**, cioè 5–7 settimane, con le fasi 3–5 come le più
delicate.

## Rischi

- **Fuga di dati per la portata (RLS)**: un errore in `app_visible_party` mostrerebbe persone a
  operatori limitati a una sezione. Mitigazione: test di isolamento per ogni tabella che cambia,
  nella stessa fase.
- **Dati reali di banda-sona**: migrazione su dati veri, anche di minori. Mitigazione: backup,
  conteggi prima/dopo, script di ritorno, prima su una copia del database con una cartella dei file
  sua (mai `ops/dev.sh` né `schedule:work` sulla copia).
- **Contratto che cambia sotto il web**: mitigazione con le chiavi doppie fino alla fase 7.
- **Prestazioni**: un join in più per i campi di dettaglio; l'indice trigram si sposta su
  `display_name` di `party`. Da misurare sugli elenchi più grandi.
- **Semantica che si allarga**: cestino e archivio per le organizzazioni, addebiti e soci enti.
  Le regole del tesseramento oggi pensano a persone (età, minori): vanno rilette in fase 5.
- **Lavoro in parallelo**: le esportazioni con il linguaggio di interrogazione toccano gli stessi
  dati; conviene farle dopo la fase 2, così nascono già sul soggetto unico.

## Non obiettivi

- Unione dei doppioni per le organizzazioni (si può aggiungere dopo la fase 7).
- Organizzazioni come destinatarie di messaggi diretti (per ora si usano i loro recapiti).
- Gerarchie di organizzazioni oltre alle relazioni esistenti.

## Appendice: le 70 chiavi esterne di oggi

Verso `person` (59): `account.person_id`, `person.merged_into_person_id`,
`guardianship.guardian_id`, `guardianship.ward_id`, `person_note.person_id`,
`person_merge.merged_person_id`, `person_merge.kept_person_id`, `person_not_duplicate.person_id`,
`person_not_duplicate.other_person_id`, `person_relationship.person_id`,
`person_relationship.guardian_consent_person_id`, `person_relation.person_id`,
`person_relation.related_person_id`, `person_document.person_id`, `issued_document.person_id`,
`guardian_signature.person_id`, `guardian_signature.guardian_id`, `consent.person_id`,
`consent.given_by_person_id`, `standing_group_membership.person_id`, `document_request.person_id`,
`membership.person_id`, `membership_application.person_id`, `card.person_id`,
`offer_schedule.staff_person_id`, `offer_staff.person_id`, `offer_teacher.person_id`,
`enrollment.person_id`, `charge.person_id`, `payment.payer_person_id`,
`prepaid_account.person_id`, `booking.person_id`, `booking_participant.person_id`,
`pass.person_id`, `occurrence.staff_person_id`, `attendance.person_id`,
`recovery_credit.granted_by_person_id`, `assignment.staff_person_id`, `absence_notice.person_id`,
`office.person_id`, `engagement.person_id`, `payee_bank_account.person_id`,
`compensation_declaration.person_id`, `expense_claim.person_id`,
`safeguarding_officer.person_id`, `conduct_acceptance.person_id`,
`safeguarding_report.reporter_person_id`, `safeguarding_report.handled_by_person_id`,
`asset_loan.person_id`, `loan_request.person_id`, `message.person_id`,
`notification_preference.person_id`, `unsubscribe_token.person_id`, `contact_log.by_person_id`,
`contact_log_party.person_id`, `contact_point.person_id`, `task.closed_by_person_id`,
`task_assignee.person_id`, `task_contact.person_id`.

Verso `organization` (11): `person_relation.related_organization_id`,
`payment.payer_organization_id`, `expense.organization_id`, `estimate.organization_id`,
`practice.organization_id`, `asset_loan.organization_id`, `contact_log_party.organization_id`,
`contact_point.organization_id`, `organization_relation.organization_id`,
`organization_relation.related_organization_id`, `task_contact.organization_id`.
