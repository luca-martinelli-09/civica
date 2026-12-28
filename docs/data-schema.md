# Schema dati

> Versione 0.4 — 01/11/2026
> §1–§3: migrazioni già scritte, in [database/migrations](../database/migrations) (schema con `ops/schema-dump.sh`); in caso di differenze valgono le migrazioni. Dal 6/12/2026 i tipi seguono lo standard di Laravel (vedi «Tipi usati» al §5): dove una tabella qui sotto dice ancora `text[]`, `interval`, `tstzrange` o `inet`, la colonna è `jsonb`, un intero con l'unità nel nome, due colonne `starts_at`/`ends_at` o testo. Usano i nomi della migrazione: nella `0002` la tabella `activity` diventa `offer` (e `activity_*` → `offer_*`, `activity_id` → `offer_id`) e `person.given_name`/`family_name` diventano `first_name`/`last_name`; il §5 usa già i nomi nuovi.
> §4: riepilogo delle estensioni per area, con rimando al §5; indice di copertura al §4.7.
> §5: **dizionario dei dati** completo (tabelle, campi, tipi, stato) del modello generalizzato. Esempi di configurazione: [configuration-examples.md](configuration-examples.md).
> Test: `tests/it/schema.rs` (isolamento, audit, nucleo), con `ENV_FILE=.env.testing ops/cargo.sh test --test it schema::`.

## 1. Convenzioni

| Regola | Perché |
|---|---|
| PostgreSQL **18**, chiavi `uuidv7()` | UUID ordinabili nel tempo: indici compatti, nessun ID indovinabile negli URL |
| Ogni tabella di un ente ha `tenant_id`, chiave primaria `(tenant_id, id)` e **FK composite** `(tenant_id, x_id)` | Un riferimento non può puntare a una riga di un altro ente, nemmeno per un bug dell'API |
| **RLS** su ogni tabella: `tenant_id = app_tenant()`, anche per il proprietario (`FORCE`) | Senza `app.tenant_id` impostato nella transazione non si legge né si scrive nulla |
| `tenant_id` ha come default `app_tenant()` | L'API non passa mai il tenant negli insert: lo prende dalla transazione |
| Due ruoli DB: `app_owner` (migrazioni) e `app_user` (API e worker, senza `BYPASSRLS`) | Il codice applicativo non può aggirare l'isolamento |
| Importi in **centesimi** `bigint` | Niente arrotondamenti |
| Stati come `text` + `check` (non `enum` Postgres) | Aggiungere uno stato è una migrazione banale |
| Testi traducibili in `jsonb` `{"it": …, "en": …}` (suffisso `_i18n`) | §14 dell'analisi; fallback lingua utente → lingua ente → italiano |
| Testi che finiscono su documenti fiscali (`charge.description`, `fiscal_document.*`) **non** traducibili | Ricevute e fatture sempre in italiano; se l'ente attiva altre lingue dei documenti legali (`platform.tenant.settings`, es. tedesco e ladino) si stampano plurilingui, con `charge.description_translations` come traduzioni facoltative |
| Ogni **tabella di configurazione** ha `code text` stabile, unico per ente (o per il genitore, §5) | Riferimenti per codice nell'export YAML, negli esempi e nelle condizioni, mai per UUID |
| Le colonne JSON di **condizione** si chiamano `condition` (o `scope` quando dicono a cosa si applica una regola) e usano la grammatica unica del §1.1 | Un solo linguaggio per requisiti, prezzi, controlli, tariffe, filtri e segmenti, validato da un JSON Schema |
| Le impostazioni si ereditano fra livelli (§1.2): vince il più specifico, vuoto = eredita | Un ente piccolo non tocca nulla; uno grande cambia solo dove serve |
| Date di calendario `date`, istanti `timestamp` in UTC (come Laravel); ricorrenze in ora locale (`timestamp`) + Europe/Rome | Le lezioni delle 18:00 restano alle 18:00 dopo il cambio d'ora |
| Nessuno stato economico memorizzato: si calcola (vista `installment_status`) | Nessuna deriva fra "pagato" registrato e pagamenti reali |

Nell'API, ogni richiesta: `BEGIN` → `select set_config('app.tenant_id', $tenant, true)` → query → `COMMIT`. Il tenant viene dal sottodominio, risolto prima dell'autenticazione (§13.3 dell'analisi).

### 1.1 Condizioni

Regole e motivazioni nell'analisi (§17.10). Ogni condizione della configurazione usa la **stessa grammatica JSON**: requisiti (`requirement_rule`), regole di prezzo (`price_rule`), controlli di coerenza (`consistency_check`), tariffe (`space_rate`), filtri dei webhook, segmenti, filtri di esportazioni e viste, ambiti dei gruppi di campi, voucher, carnet, finestre di iscrizione, categorie di partecipante calcolate, destinatari delle richieste di disponibilità.

**Forma**

| Elemento | Forma | Esempio |
|---|---|---|
| Predicato | `{ "field": …, "op": …, "value": … }`, con `params` facoltativo per i campi che lo chiedono | `{ "field": "person.age", "op": "gte", "value": 18 }` |
| Tutte vere | `{ "all": [ … ] }` | `{ "all": [ {…}, {…} ] }` |
| Almeno una vera | `{ "any": [ … ] }` | |
| Negazione | `{ "not": { … } }` | `{ "not": { "field": "person.is_minor", "op": "eq", "value": true } }` |
| Sempre vera | `null` o colonna vuota | Regola senza condizioni |

**Operatori**: `eq`, `ne`, `lt`, `lte`, `gt`, `gte`, `between` (`value` = `[a, b]`, estremi compresi), `in`, `not_in` (`value` = elenco), `contains` (il campo è un elenco e contiene `value`), `exists` (campo valorizzato), `is_empty`. Le date si scrivono `"2028-05-05"`, gli istanti in ISO 8601, gli importi in centesimi (nel YAML in euro, come gli altri importi). Un `value` della forma `{ "param": "<nome>" }` prende il valore dai parametri: per un controllo da `consistency_check.params`, per esportazioni e viste dal filtro chiesto a chi le esegue (un parametro lasciato vuoto toglie il predicato).

**Catalogo dei campi per contesto** (nel codice, come i permessi; ogni campo ha tipo, operatori ammessi ed eventuali `params`). Il contesto lo decide la colonna: un requisito si valuta su persona e iscrizione, una tariffa sulla prenotazione, un controllo sull'entità indicata in `entity`. Ogni contesto comprende i campi della persona collegata (partecipante, prenotante, socio).

| Contesto | Campi (estratto) |
|---|---|
| Persona (`person`) | `person.age` (alla data di inizio dell'offerta o a oggi), `person.birth_year`, `person.is_minor`, `person.member_in_good_standing`, `person.membership_category`, `person.has_valid_document` (`params.document_type`), `person.relationships` (codici dei rapporti attivi), `person.standing_groups`, `person.enrolled_choices` (`params.offer`, `option`), `person.wards_choices` (scelte dei minori di cui è tutore, `params.offer`, `option`), `person.attended_occurrences` (`params.offer_type`, `season`), `person.overdue_installments_days`, `person.data_confirmed_this_year` |
| Iscrizione (`enrollment`) | `enrollment.participant_category`, `enrollment.enrolled_at`, `enrollment.is_renewal`, `enrollment.status`, `enrollment.option_count` e `enrollment.choices` (`params.option`), `enrollment.siblings_count` e `enrollment.sibling_rank` (`params.within`: `season`, `offer`, `section`), `enrollment.person_offers_count` (`params.within`, `offer_types`), `enrollment.has_assignment`, `enrollment.open_loans`, `offer.code`, `offer.type`, `offer.section`, `offer.starts_on`; per i requisiti dei rapporti `relationship.guardian_authorized` (autorizzazione del tutore registrata) |
| Prenotazione (`booking`) | `booking.space` (comprende i sottospazi), `booking.offer`, `booking.start_hour`, `booking.weekday`, `booking.hours`, `booking.minutes`, `booking.people`, `booking.non_members`, `booking.status` |
| Incasso (`payment`) | `payment.method`, `payment.amount`, `payment.revenue_nature`, `payment.section`, `payment.recorded_by_is_minor` |
| Rata (`installment`) | `installment.days_overdue`, `installment.amount` |
| Occorrenza (`occurrence`) | `occurrence.state`, `occurrence.recorded`, `occurrence.days_since_end`, `occurrence.space`, `occurrence.section` |
| Socio (`membership`) | `membership.status`, `membership.type`, `membership.category` |
| Documento generato (`issued_document`) | `issued_document.template`, `issued_document.status`, `issued_document.days_since_issue` |
| Movimento (`cash_entry`) | `cash_entry.entry_date`, `cash_entry.fiscal_year`, `cash_entry.tags`, `cash_entry.cost_center`, `cash_entry.section`, `cash_entry.revenue_category`, `cash_entry.revenue_nature` |
| Bene (`asset`) | `asset.category`, `asset.status`, `asset.section` |

**Campi personalizzati**: i campi `searchable` entrano nel catalogo come `custom.<chiave>` (persona del contesto, es. `custom.isee_band`, `custom.resident`) oppure `<entità>.custom.<chiave>` per le altre entità del contesto (es. `enrollment.custom.preferred_day`). I campi `special` non si usano nelle condizioni di segmenti, viste ed esportazioni (§5.2, `custom_field_def`).

**Scaglioni**: sempre `tiers: [ { "from": …, "to": …, "amount": … } ]` (`to` vuoto = senza limite), con `by` = campo del catalogo che si conta (es. `{ "field": "booking.people" }`); l'importo è il totale dello scaglione in cui cade il valore. Valgono per `space_rate.params` e per l'effetto di `price_rule`.

**Validazione**: grammatica e catalogo sono pubblicati come **JSON Schema** (lo stesso usato dall'import YAML, §5.2 `config_snapshot`); l'API valida ogni condizione al salvataggio (campo esistente nel contesto, operatore ammesso, tipo del valore, codici esistenti) e l'editor mostra l'**anteprima** su casi d'esempio (persone, iscrizioni o prenotazioni reali o inventate). Le formule di prezzo (§4.4) non sono condizioni: restano espressioni MiniJinja.

### 1.2 Livelli ed eredità

Livelli, dal più generale: **piattaforma → profilo → ente → entità giuridica → unità (sezione) → tipo di offerta → offerta**; per gli spazi anche **spazio padre → spazio**. Regola unica: **vince il livello più specifico; un valore vuoto (null) eredita dal livello superiore**. Ogni configurazione dichiara il livello minimo e massimo in cui si può impostare: la tabella completa è nell'analisi (§17.11). Nel dizionario la stessa colonna ripetuta su più tabelle (es. `refund_policy` su `legal_entity.offer_defaults`, `offer_type`, `offer`) indica i livelli ammessi.

| Configurazione | Livelli |
|---|---|
| Integrazioni | `platform.integration_default` → `integration_setting` dell'ente → dell'entità giuridica |
| Rimborso, sospensione, firme dei tutori, `occurrence_states`, `occurrence_policy`, `attendance_states`, `dunning_policy` | entità giuridica → tipo di offerta → offerta |
| Requisiti (`requirement_rule`) | tipo di offerta → offerta (si sommano; un requisito dell'offerta con lo stesso `code` sostituisce quello del tipo) |
| Regole di stato del socio | entità giuridica → tipo di tessera |
| `booking_rule`, `space_rate` | spazio padre → spazio |
| Vocabolario (`term_label`), notifiche (`notification_setting`) | ente → unità |
| Moduli attivi | piano dell'abbonamento (tetto) → forma giuridica (capacità di legge: libro soci, organi) → ente → unità |

Backend: un **risolutore unico** restituisce il valore effettivo e il livello da cui viene; l'interfaccia mostra "ereditato da …" accanto al valore, con "ripristina il valore ereditato".

**Profilo = copia.** Applicare un profilo copia la sua configurazione nell'ente (`tenant_profile.profile_version`; `config_origin` sulle righe copiate). Una nuova versione del profilo diventa una **proposta di differenze**, con lo stesso procedimento dell'import YAML (analisi §17.9, `config_snapshot`): mai una sovrascrittura.

## 2. Mappa delle entità

Nomi della migrazione `0001` (`ACTIVITY` diventa `OFFER` nella `0002`).

```mermaid
erDiagram
    TENANT ||--o{ LEGAL_ENTITY : ""
    LEGAL_ENTITY ||--o{ SECTION : ""
    SECTION ||--o{ ACTIVITY : ""
    SEASON ||--o{ ACTIVITY : ""
    ACTIVITY ||--o{ ACTIVITY_SCHEDULE : ""
    ACTIVITY ||--o{ ACTIVITY_PRICE : ""
    ACTIVITY ||--o{ ENROLLMENT : ""
    PERSON ||--o{ ENROLLMENT : ""
    PERSON ||--o| ACCOUNT : "accede come"
    PERSON ||--o{ GUARDIANSHIP : "tutore"
    PERSON ||--o{ GUARDIANSHIP : "minore"
    ACCOUNT ||--o{ ROLE_ASSIGNMENT : ""
    ROLE ||--o{ ROLE_ASSIGNMENT : ""
    LEGAL_ENTITY ||--o{ MEMBERSHIP : "libro soci"
    PERSON ||--o{ MEMBERSHIP : ""
    PERSON ||--o{ CARD : "tessere FSN/EPS"
    ENROLLMENT ||--o{ CHARGE : ""
    CHARGE ||--o{ CHARGE_ADJUSTMENT : ""
    CHARGE ||--o{ INSTALLMENT : "rate"
    PAYMENT ||--o{ PAYMENT_ALLOCATION : ""
    INSTALLMENT ||--o{ PAYMENT_ALLOCATION : ""
    PAYMENT ||--o{ REFUND : ""
    PAYMENT ||--o{ FISCAL_DOCUMENT : "ricevuta"
    PERSON ||--o{ PERSON_DOCUMENT : "certificati"
    NOTICE ||--o{ CONSENT : ""
    PERSON ||--o{ CONSENT : ""
```

## 3. Aree

### 3.1 Piattaforma (schema `platform`, fuori dalla RLS)

| Tabella | Contenuto |
|---|---|
| `tenant` | Ente cliente: `slug` = sottodominio, stato dell'abbonamento, lingue attive |
| `webhook_event` | Eventi PSP già ricevuti (idempotenza) |
| `job` | Coda dei lavori in background; il worker imposta il tenant del job prima di eseguirlo |

### 3.2 Ente

`legal_entity` (CF, tipo ASD/SSD/APS/ODV/ETS, numeri di iscrizione ai registri) → `section` (centro di costo, nome traducibile) e `season` (stagione operativa, distinta dall'esercizio: `legal_entity.fiscal_year_start_month`).

### 3.3 Persone, account, famiglie

- `person`: unica per ente; CF facoltativo (persone straniere), unico se presente; telefono E.164; paese di nascita e cittadinanza ISO.
- `account`: **sempre di un ente**; email unica per ente senza distinzione di maiuscole; un account = una persona.
- `session`: token salvato solo come hash.
- `guardianship`: tutela fra due persone, con permessi per tutore (`can_view`, `can_enroll`, `can_pay`, `receives_communications`) e chiusura (`valid_to`) per i 18 anni o per limitazioni. L'account di un genitore vede i figli tramite questa tabella.

### 3.4 Ruoli

`role` + `role_permission` (permessi definiti nel codice, in inglese nel formato `<risorsa>.<azione>`, es. `enrollment.write`, `person.read`) + `role_assignment` con **ambito**: nessuna colonna di ambito = tutto l'ente; altrimenti una sola fra `legal_entity_id`, `section_id`, `activity_id` (`offer_id` dalla `0002`). I permessi del portale su sé stessi e sui figli non passano da qui: derivano da `account.person_id` e `guardianship`.

### 3.5 Soci e tesseramenti

- `membership_application`: domanda → delibera (`decided_on`, `decision_ref`).
- `membership`: **libro soci**; numero socio unico per entità; un solo rapporto aperto per persona ed entità; cessazione con causale (recesso, esclusione, decadenza, decesso).
- `membership_fee_rate`: quota associativa per esercizio e categoria (si toglie nella `0002`: la quota diventa un'offerta di tipo tesseramento, §5.16).
- `affiliation_body` + `card`: tessere FSN/EPS/reti nazionali, per sezione e stagione.

### 3.6 Attività e iscrizioni

Nella `0002` `activity`, `activity_schedule`, `activity_staff` e `activity_price` diventano `offer`, `offer_schedule`, `offer_staff` e `offer_price` (§5.6–§5.7).

- `activity`: corso, squadra, camp, evento o servizio di una sezione in una stagione; requisiti (anni di nascita, certificato richiesto, socio, approvazione), capienza, finestre di iscrizione.
- `activity_schedule`: ricorrenze RFC 5545 con eccezioni.
- `activity_price` + `installment_plan` / `installment_plan_line`: listino e piani rate (quote in punti base, somma 10.000).
- `enrollment`: una sola iscrizione "viva" per persona e attività. Il controllo della capienza lo fa l'API, bloccando la riga dell'attività (`SELECT … FOR UPDATE`) nella transazione dell'iscrizione.

### 3.7 Soldi

```
charge (dovuto, importo di listino)
 ├─ charge_adjustment (sconti, maggiorazioni, abbuoni: righe, mai modifiche)
 └─ installment (rate)  ◀── payment_allocation ──▶  payment (incasso reale)
                                                     ├─ refund
                                                     └─ fiscal_document (ricevuta)
```

Garanzie nel database (verificate dai test):
- un pagamento non può essere allocato e rimborsato oltre il suo importo;
- una rata non può essere coperta oltre il dovuto (i tentativi falliti o annullati non contano);
- lo stesso riferimento del PSP non entra due volte (webhook ripetuti);
- solo i pagamenti `succeeded` rendono pagata una rata (`installment_status`).

Garanzia nell'API (da testare nel codice Rust): somma delle rate = listino + rettifiche.

### 3.8 Documenti fiscali

- `next_document_number(entità, tipo, serie, anno)` restituisce il numero successivo **senza buchi**: il contatore resta bloccato fino al commit, quindi documento e numero nascono nella stessa transazione.
- `fiscal_document` conserva una **copia** dei dati di emittente, pagante e beneficiario: l'anagrafica può cambiare, la ricevuta no.
- Un documento emesso non si modifica né si cancella (trigger); sono aggiornabili solo `pdf_key` e `sdi_status`. Le correzioni passano da una nota di credito (`related_document_id`).

### 3.9 Documenti a scadenza e consensi

- `person_document`: certificati medici (dati sanitari: ogni lettura va nell'audit), casellario, patentini, documenti d'identità; scadenza indicizzata per gli avvisi.
- `notice`: informative e regolamenti **versionati per lingua**.
- `consent`: solo inserimenti (l'API non ha i permessi `UPDATE`/`DELETE`); una revoca è una nuova riga. Per i minori registra l'account del tutore che ha dato il consenso.

### 3.10 Comunicazioni e audit

- `message`: ogni email inviata, con lingua e template; è anche lo storico comunicazioni della persona (multicanale dalla `0002`, §5.14).
- `audit_log`: solo inserimenti; distingue l'utente dall'operatore di piattaforma in impersonazione.

## 4. Estensioni previste (oltre la migrazione `0001`)

Le tabelle e le colonne da aggiungere con le migrazioni successive sono descritte **solo nel dizionario del §5** (stato `nuova`, oppure `0001*` con le colonne nuove segnate ✱). Il dizionario applica le generalizzazioni dell'analisi §17.8 (es. `lesson` → `occurrence`; servizi, sponsor e pratiche con enti pubblici → `practice`; domande dell'iscrizione → campi personalizzati). Questo paragrafo dà solo il riepilogo per area, con le regole che valgono per più tabelle. Stesse convenzioni del §1; si traducono in migrazioni con le fasi del [piano di sviluppo](development-plan.md).

### 4.1 Scuola di musica, registro, soci ed esigenze dei profili di esempio (analisi §15–§16)

| Area | Tabelle e colonne | Dizionario |
|---|---|---|
| Ente | `platform.legal_form`, `legal_entity.legal_form`, `ets_branch`, `legal_entity_registration` | §5.1, §5.2 |
| Unità e vocabolario | `unit_type`, `section.unit_type_id`, `term_label` | §5.2 |
| Offerte | `offer` (ex `activity`), `offer_type`, `offer_option`, `offer_option_choice`, `enrollment_option`, `offer.staff_match_rule`, `offer.participants_from` | §5.6 |
| Registro | `space`, `assignment`, `occurrence` (ex `lesson`), `attendance`, `occurrence_change_request`, `recovery_credit` | §5.8 |
| Soci | `membership.admitted_year`, `member_since_year`; **stato del socio**: `membership_type`, `membership_period`, `membership_status_rule`, `membership_status_change`, `membership.status_code` | §5.5 |
| Gruppi stabili | `standing_group`, `standing_group_membership` | §5.5 |
| Prezzi e fisco | `platform.revenue_nature`, `revenue_category` (su `offer_price`, `charge`, `space_rate`, `cash_entry`), `offer_price.discountable`, `installment_plan_line.min_amount_cents`, `due_rule`, `dunning_policy`, `platform.tax_rule`, `tenant_tax_setting`, `offer_type.deduction_rule_code`, `fiscal_document.applied_rules` | §5.1, §5.2, §5.6, §5.7 |
| Documenti e dichiarazioni | `attachment`, `notice.purpose`, `issued_document.status = signed_received` | §5.14 |
| Compensi | `payee_bank_account` | §5.12 |
| Import | `external_ref`, `import_run`, `import_mapping` (CiviCRM ed Excel generico) | §5.15 |

Il nome `occurrence` evita la confusione con la tabella `session` (sessioni di accesso). Le note private del maestro restano nella stessa riga ma l'API le espone solo al maestro e al direttore; se servirà un isolamento più forte si sposteranno in una tabella con policy dedicata.

### 4.2 Inventario (analisi M16)

`asset_category`, `asset`, `asset_stock`, `asset_maintenance`, `asset_loan`, `inventory_session`, `inventory_check` (§5.10). Allegati e verbali dei beni passano da `attachment` e `issued_document`. Cauzioni e addebiti per danni passano da `charge` e `payment` con natura dell'entrata "deposito cauzionale" o "rimborso".

### 4.3 Domini degli enti (analisi §13.13)

`platform.tenant_domain` (§5.1), fuori dalla RLS come `platform.tenant`: serve per risolvere l'ente prima di conoscerlo. Un host già attivo per un ente non può essere aggiunto da un altro. L'endpoint interno che il proxy interroga prima di emettere un certificato legge solo questa tabella e risponde sì per gli host `active`.

### 4.4 Configurabilità (analisi §17)

Principio: ciò che distingue un ente sta nelle tabelle, mai nel codice. Le regole (requisiti, sconti, controlli, filtri) sono `jsonb` con la **grammatica unica delle condizioni** (§1.1), validate dall'API con il JSON Schema pubblicato prima del salvataggio; le impostazioni si ereditano fra livelli (§1.2). Niente linguaggi di scripting. Unica eccezione: le formule di prezzo (analisi M9, B5: `space_rate.formula` e l'effetto `formula` di `price_rule`), espressioni del linguaggio dei modelli (MiniJinja) valutate in modo isolato, con anteprima obbligatoria e permesso `rate.formula`.

Tabelle: `option_list`, `option_item`, `custom_field_group`, `custom_field_def`, colonne `custom jsonb`, `consistency_check` (avvisi e blocchi facoltativi, con `severity` ed `enforce_on`), `platform.profile` (anche privato dell'ente, `owner_tenant_id`), `tenant_profile`, `config_snapshot` per esportare e importare la configurazione in YAML (§5.1, §5.2); `requirement_rule` (§5.6); `price_rule` (§5.7). Sulle colonne `custom` gli indici `GIN` o di espressione si creano solo per i campi usati nei filtri; i campi `special` si leggono solo tramite API con audit e con il permesso `health_data.read` (§5.2).

### 4.5 Biglietteria e canali pubblici (analisi §18)

`platform.embed_origin` (§5.1); `quota`, `quota_member`, `voucher`, `cart_hold`, `offer.hold_minutes`, `offer_addon`, `enrollment.parent_enrollment_id`, `enrollment.expires_at` (§5.6); `offer_price.pay_what_you_want_min_cents` (§5.7); `checkin_device` e check-in offline (§5.9).

### 4.6 Altre aree

| Area | Tabelle | Dizionario |
|---|---|---|
| Persone giuridiche, relazioni, rapporti, accessi (B2, M2) | `organization`, `relation_type`, `person_relation`, `relationship_type`, `person_relationship`, `document_type`, `account_passkey`, `account_identity` | §5.3 |
| Ruoli (B16) | `role_assignment.offer_id`, `assigned_only` | §5.4 |
| Eventi, check-in, risultati (B11, M19, M10) | `event`, `event_date`, `event_partner`, `checkin_list`, `checkin`, `checkin_access`, `competition_result` | §5.9 |
| Richieste di disponibilità (B9) | `availability_request`, `availability_slot`, `availability_response` | §5.9 |
| Governance (B12, M13) | `body_type`, `body`, `office`, `meeting`, `agenda_item`, `meeting_attendance`, `proxy`, `resolution`, `ballot`, `ballot_voter`, `ballot_token`, `vote`; voto segreto e assemblea a distanza (`ballot.secret`, `max_choices`, `paper_tally`, `meeting.mode`) | §5.11 |
| Cariche e recupero dell'accesso | `role_assignment.office_id` (ruolo che scade con il mandato), `platform.access_recovery_request` | §5.1, §5.4, §5.11 |
| Contatti, progetti e cose da fare | `contact_point`, `contact_log`, `contact_log_party`, `organization_relation`, `relation_type.source`, `project`, `task_status`, `task`, `task_assignee`, `task_contact` | §5.3, §5.11 |
| Allegati e immagini dei modelli | `media` (file di documenti, beni, spese e cose da fare; avatar dei progetti, foto di persone e organizzazioni) | §5.11 |
| Staff, compensi, volontari, safeguarding (M11) | `engagement`, `compensation`, `payout_batch`, `payee_bank_account`, `expense_claim`, `insurance_policy`, `safeguarding_report` | §5.12 |
| Contabilità semplificata (M12) | `tag`, `tag_link`, `cost_center`, `cash_account`, `cash_account_opening`, `cash_transfer`, `cash_entry`, `expense`, `bank_statement_line`, `cash_closure`, `practice_type`, `practice` | §5.7, §5.13 |
| Carnet e credito (M9) | `pass`, `pass_use`, `prepaid_account`, `prepaid_entry` (credito generale: prepagato, rimborso, trasferimento, manuale) | §5.6, §5.7 |
| Ritiri, rimborsi, modifiche, trasferimenti, sospensioni | `enrollment.status` (`suspended`, `transferred`, `pending_signature`), `enrollment.transferred_from_enrollment_id`, `enrollment_change`, `offer_type.refund_policy`, `suspension_policy`, `offer.refund_policy`, `offer_price.refundable`, `installment.cancelled_at`, `charge_adjustment.kind`, `refund.method`, `fiscal_document.kind = refund_note` | §5.6, §5.7 |
| Impianti, prenotazioni e servizi su appuntamento (M9) | `space_occupation`, `space_closure`, `booking`, `booking_resource`, `booking_participant`, `space_rate`, `booking_rule`; `offer_type.delivery = appointment`, `booking.offer_id`, `occurrence.booking_id`, `resource_availability.asset_id` | §5.6, §5.8 |
| Persone: fusione, decesso, tutori, note, ricerca | `person.deceased_on`, `merged_into_person_id`, `email_status`, `person_merge`, `person_not_duplicate`, `person_note`, `guardianship.can_sign`, `guardian_signature`, `guardian_signature_rule` su `notice`, `document_template`, `offer_type`, `offer` | §5.3, §5.6, §5.14 |
| Notifiche ed email | `notification_setting`, `notification_preference`, `notification`, `messaging_link`, `message.category`, `message.notification_id`, rimbalzi su `message` e `person.email_status`, `platform.sms_credit_entry` | §5.1, §5.3, §5.14 |
| Cestino | colonne `deleted_at`, `deleted_by_account_id` (§5, colonne comuni), `trash_item`, `audit_log.operation_id`, `platform.tenant.settings` | §5, §5.1, §5.15 |
| Documenti, comunicazioni, report (B13–B15) | `document_template`, `issued_document`, `document_ack`, `request_type`, `request`, `message_template`, `message` multicanale, `push_subscription`, `segment`, `announcement`, `saved_view`, `export_template` | §5.2, §5.14 |
| Automazioni e webhook (B18, analisi §19) | `domain_event`, `webhook_subscription`, `webhook_delivery` | §5.15 |
| Provider di pagamento (analisi §10.4) | `payment_method_setting`, `integration_setting`; `payment.provider` da `check (provider in ('stripe'))` a valore validato contro il registro dei provider del backend, più `manual` per gli incassi della segreteria; `platform.stripe_account` → `platform.provider_account` | §5.1, §5.2, §5.7 |
| Piattaforma SaaS (§13) | `platform.plan`, `platform.subscription`, `platform.operator`, `platform.tenant_key`, `platform.feature_flag`, `platform.integration_default` | §5.1 |

Dati che **non** richiedono tabelle nuove: scheda sanitaria, dati scolastici, taglie e simili (campi personalizzati B3 con classificazione privacy); trasparenza (vista su cariche, compensi e contributi pubblici); tessera digitale (dati del socio e del periodo con codice di verifica); kit consegnato con l'iscrizione (`asset_loan` di tipo dotazione, §5.10).

### 4.7 Indice di copertura

| Area dell'analisi | Dove nello schema | Stato |
|---|---|---|
| Enti, sezioni, stagioni (B1) | §3.2, `0001`; §5.2 | Migrazione scritta / dizionario |
| Persone, account, famiglie (B2) | §3.3, `0001`; §5.3 | Scritta / dizionario |
| Ruoli e permessi (B16) | §3.4, `0001`; §5.4 | Scritta / dizionario |
| Soci, tesseramenti, stato del socio (M3) | §3.5, `0001`; §5.5 | Scritta / dizionario |
| Offerte e iscrizioni (B4) | §3.6, `0001`; §5.6 | Scritta / dizionario |
| Soldi, ricevute (M6, M7) | §3.7–3.8, `0001`; §5.7 | Scritta / dizionario |
| Regole fiscali (B6) | §5.1, §5.2 | Dizionario |
| Documenti a scadenza, consensi | §3.9, `0001`; §5.3, §5.14 | Scritta / dizionario |
| Comunicazioni, audit | §3.10, `0001`; §5.14, §5.15 | Scritta / dizionario |
| Scuola di musica, registro, organico (§15–16) | §4.1, §5.5, §5.8 | Dizionario |
| Inventario (M16) | §5.10 | Dizionario |
| Domini degli enti (§13.13) | §4.3, §5.1 | Dizionario |
| Configurabilità (§17) | §4.4, §5.2 | Dizionario |
| Biglietteria e widget (§18) | §5.6, §5.7 | Dizionario |
| Eventi, disponibilità, governance, staff, contabilità, impianti, documenti, piattaforma SaaS | §4.6, §5.8–§5.14 | Dizionario |
| Import da CiviCRM (§16.6) | §5.15 (`external_ref`, `import_run`) | Dizionario |
| Webhook e registro degli eventi (§19) | §5.15 | Dizionario |
| Controllo di configurabilità del 01/11/2026 (condizioni, eredità, controlli con `severity`, codici e sezioni YAML, scadenzario, natura dell'entrata, privacy, socio, elenchi residui) | §1.1, §1.2, §5.1–§5.15 | Dizionario |
| Funzioni aggiunte il 01/11/2026 (ritiri e crediti, trasferimenti, import Excel, cariche, notifiche, fusione, sospensione, decesso, tutori, cronologia, cestino, email, appuntamenti, voto segreto, configurazione in YAML) | §4.4, §4.6, §5.2–§5.15 | Dizionario |

## 5. Dizionario dei dati

Elenco completo delle tabelle del modello generalizzato (analisi §17.8), con campi, tipi e descrizioni. È il riferimento per nomi, campi e tipi: il §4 ne è solo il riepilogo.

**Stato delle tabelle**

| Sigla | Significato |
|---|---|
| `0001` | Già nella migrazione scritta e testata |
| `0001*` | Già nella migrazione, cambia nella prossima (le colonne nuove o modificate sono segnate ✱) |
| `nuova` | Prevista nelle migrazioni successive |

**Colonne comuni, non ripetute nelle tabelle**

| Campo | Tipo | Descrizione |
|---|---|---|
| `tenant_id` | `uuid` | Ente proprietario; parte della chiave primaria; default `app_tenant()`; filtrato dalla RLS. Assente solo nelle tabelle `platform.*` |
| `id` | `uuid` | Identificativo, default `uuidv7()`; chiave primaria `(tenant_id, id)` |
| `created_at` | `timestamp` | Momento di creazione |

Tipi usati: `uuid`; `text`; `jsonb`; `bigint` per gli importi in centesimi (suffisso `_cents`); `integer`; `smallint`; `boolean`; `date`; `timestamp` (istanti in UTC, e ora locale Europe/Rome per le ricorrenze); `numeric` (quantità non monetarie, es. ore); `bytea` (dati cifrati); durate in interi con l'unità nel nome (`duration_minutes`, `…_months`); periodi in due colonne `starts_at`/`ends_at` (i vincoli `EXCLUDE` usano `tsrange(starts_at, ends_at)`); IP come testo; elenchi come array `jsonb`. I campi `*_i18n` sono `jsonb` `{"it": "…", "en": "…"}`. I riferimenti `*_id` sono FK composite `(tenant_id, *_id)` verso la tabella indicata.

**Colonne delle tabelle di configurazione** (A4 del controllo del 01/11/2026), sulle tabelle elencate nella sezione YAML di `config_snapshot` (§5.2); dove una tabella le ha già, sono nella sua definizione.

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` | `text` | Codice stabile `[a-z0-9_-]`, unico per ente; per le righe figlie (opzioni, voci di listino, righe di un piano, iscrizioni ai registri) unico nel genitore; per i tipi di tessera e le regole di stato unico per entità giuridica. Si sceglie alla creazione (proposto dal nome) e non cambia: è il riferimento dell'export YAML, degli esempi e delle condizioni (§1.1) |
| `config_origin` | `jsonb` | Profilo e versione da cui la riga è stata copiata (`{ profile, version }`); null = creata dall'ente. Serve a proporre le differenze quando il profilo si aggiorna (§1.2) |

**Colonne del cestino** (eliminazione reversibile), sulle tabelle eliminabili dall'interfaccia: `person`, `organization`, `enrollment`, `offer`, `offer_option`, `event`, `booking`, `space`, `asset`, `practice`, `person_note`, `document_template`, `message_template`, `export_template`, `saved_view`, `segment`, `price_rule`, `requirement_rule`, `custom_field_group`, `custom_field_def`, `consistency_check`, `webhook_subscription`, `import_mapping`.

| Campo | Tipo | Descrizione |
|---|---|---|
| `deleted_at` | `timestamp` | Nel cestino da questo momento; null = riga attiva |
| `deleted_by_account_id` | `uuid` | Chi l'ha eliminata |

Regole del cestino:
- Le policy RLS di lettura di `app_user` aggiungono `deleted_at is null`: le query normali non vedono le righe eliminate anche senza filtri nel codice. Eliminazione, elenco del cestino e ripristino passano da funzioni `SECURITY DEFINER` che verificano l'ente e il permesso (`trash.restore` per il ripristino).
- I vincoli di unicità diventano parziali (`where deleted_at is null`): un CF o un'iscrizione nel cestino non bloccano un nuovo inserimento; se nel frattempo è nato un doppione, il ripristino si ferma con un messaggio.
- Eliminare una riga porta nel cestino anche le righe figlie che da sole non hanno senso (es. opzioni di un'offerta), registrate nello stesso `trash_item` (§5.15): il ripristino ricollega tutto.
- Dopo i giorni di conservazione (`platform.tenant.settings`, predefinito 30) un lavoro notturno cancella in modo definitivo.
- **Esclusi**: documenti fiscali, pagamenti, rimborsi, consensi, firme dei tutori, libro soci, verbali e delibere, audit e ciò che la legge impone di conservare: si stornano o si chiudono, non si cancellano. Una persona o un'iscrizione con pagamenti o ricevute non va nel cestino: si archivia (`archived_at`) o si ritira.

### 5.1 Piattaforma (schema `platform`, fuori dalla RLS)

**`platform.tenant`** · `0001*` — Ente cliente.

| Campo | Tipo | Descrizione |
|---|---|---|
| `id` | `uuid` | Identificativo |
| `slug` | `text` | Sottodominio, unico (`[a-z0-9-]`, max 63) |
| `name` | `text` | Nome dell'ente cliente |
| `status` | `text` | `trial`, `active`, `read_only`, `suspended`, `closed` |
| `default_locale` | `text` | Lingua predefinita |
| `locales` | `text[]` | Lingue attive |
| `plan` | `text` | Piano di abbonamento (✱ diventerà riferimento a `platform.plan`) |
| `settings` ✱ | `jsonb` | Impostazioni generali: giorni di conservazione del cestino (30), giorni per annullare una fusione o un import (30 e 14), soglia dell'avviso "un solo amministratore" (2), **altre lingue dei documenti legali** (`legal_extra_locales`, elenco ordinato, es. `[de, lld]`: ricevute, informative e modelli plurilingui, con l'italiano sempre presente e per primo). I tempi di conservazione stanno dentro i limiti di `platform.retention_limit`; i valori predefiniti vengono dal profilo |
| `family_signup`, `family_signup_flow` | `boolean`, `jsonb` | Registrazione delle famiglie dal portale: accesa o no, e gli step scelti dall'ente (`0121`; `null` = quelli predefiniti, `actions/signup_flow.rs`) |
| `theme` | `jsonb` | Aspetto delle pagine (`0122`): `palette`, `accent` (`#rrggbb`), `icon` (impronta in `brand_asset`); `null` = quello di serie (`actions/site_theme.rs`) |
| `created_at` | `timestamp` | |

**`platform.tenant_domain`** · `0005` — Domini dell'ente (analisi §13.13). Il record TXT di verifica è `_verification.<host>` con valore `civica-verification=<codice>` (il nome di prima, `_verifica.<host>`, vale ancora); un dominio attivo di un altro ente non si può aggiungere, uno non attivo sì con un nuovo codice. Solo i domini propri: i sottodomini della piattaforma vengono dallo slug. Il token di passaggio fra domini sta in `auth_token` con `purpose = 'handoff'` (60 secondi).

| Campo | Tipo | Descrizione |
|---|---|---|
| `host` | `text` | Nome host, chiave primaria, minuscolo |
| `tenant_id` | `uuid` | Ente |
| `kind` | `text` | `platform` (sottodominio) o `custom` |
| `status` | `text` | `pending`, `active`, `failed`, `disabled` |
| `verification_token` | `text` | Codice da pubblicare nel record TXT |
| `verified_at` | `timestamp` | Verifica riuscita |
| `is_primary` | `boolean` | Dominio principale per link ed email |
| `landing` | `jsonb` | Pagina d'arrivo (es. prenotazioni di un'unità) |
| `allow_backoffice` | `boolean` | Back-office raggiungibile da questo dominio |
| `default_locale` | `text` | Lingua predefinita del dominio, facoltativa |

**`platform.embed_origin`** · `nuova` — Siti autorizzati a incorporare il widget (§18.2).

| Campo | Tipo | Descrizione |
|---|---|---|
| `tenant_id` | `uuid` | Ente |
| `origin` | `text` | Origine autorizzata (`https://www.esempio.it`) |
| `created_at` | `timestamp` | |

**`platform.legal_form`** · migrazione 0009 — Catalogo delle forme giuridiche con le loro capacità.

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` | `text` | Chiave: `asd`, `ssd`, `aps`, `odv`, `ets`, `ecclesiastical`, `other` |
| `name_i18n` | `jsonb` | Nome |
| `has_members` | `boolean` | Tiene il libro soci |
| `has_governance` | `boolean` | Ha organi sociali e adunanze |
| `can_be_ets` | `boolean` | Può avere qualifica o ramo ETS |
| `defaults` | `jsonb` | Impostazioni proposte (moduli, consensi, regole fiscali) |

**`platform.profile`** · `nuova` — Profili di configurazione (§17.3).

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` | `text` | Chiave (`sport`, `music_school`, `band`, `aps`, `pro_loco`, `oratory`…) |
| `version` | `integer` | Versione |
| `name_i18n` | `jsonb` | Nome |
| `config` | `jsonb` | Pacchetto nelle stesse sezioni dell'export YAML (`config_snapshot`): tipi di unità, vocabolario, elenchi, campi, tipi di offerta, regole, documenti, controlli (esempi nel documento [esempi-configurazione](configuration-examples.md)). Un profilo distribuito da una Rete non contiene webhook |
| `owner_tenant_id` | `uuid` | Null = profilo della piattaforma; altrimenti **profilo privato** dell'ente, salvato dalla sua configurazione e visibile solo a lui |
| `published_at` | `timestamp` | Pubblicazione |

**`platform.tax_rule`** · `nuova` — Catalogo delle regole fiscali (§8.5).

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` | `text` | Chiave (`deduction.sport`, `deduction.music`, `vat.excluded`, `stamp_duty`, `threshold.sport_work`…) |
| `version` | `integer` | Versione |
| `kind` | `text` | `deduction` (dicitura e dati per la detrazione), `vat` (solo dicitura sul documento, nessun calcolo dell'IVA), `stamp_duty` (importo e dicitura del bollo), `threshold` (soglia mostrata come promemoria), `regime` (regime fiscale dell'entità: `l398`, `ets_flat`, `ordinary`…, con diciture e soglie). Niente aliquote di contributi e ritenute: restano al consulente del lavoro |
| `legal_ref` | `text` | Riferimento normativo |
| `params` | `jsonb` | Parametri con schema per tipo (percentuale, tetto, età, soglia…) |
| `requires_registration` | `text` | Registro che l'entità deve avere in `legal_entity_registration` perché la regola si applichi (es. `deduction.music` → `regional_music_schools` o `pa_recognition`): finché manca, la dicitura di detrazione non si stampa. Vincolo di legge, non configurabile dall'ente |
| `valid_from` / `valid_to` | `date` | Validità |

**`platform.revenue_nature`** · `nuova` — Catalogo delle nature dell'entrata con trattamento fiscale fisso (analisi §8.5, §16.1); l'ente le usa tramite le proprie voci (`revenue_category`, §5.7).

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` | `text` | Chiave: `membership_fee` (quota associativa), `specific_fee` (corrispettivo specifico da soci o tesserati), `commercial_fee` (corrispettivo commerciale), `donation`, `public_grant` (contributo pubblico), `five_per_mille`, `fundraising` (raccolta fondi occasionale), `secondary_activity` (attività diverse), `sponsorship`, `reimbursement` (rimborso), `security_deposit` (deposito cauzionale) |
| `tax_treatment` | `text` | `institutional`, `commercial`, `exempt`, `excluded` (proposti dalla piattaforma, da verificare con il commercialista) |
| `label_i18n`, `document_text` | `jsonb`, `text` | Nome e dicitura stampata sul documento (in italiano) |
| `valid_from` / `valid_to` | `date` | Validità |

**`platform.retention_limit`** · `nuova` — Limiti di conservazione entro cui l'ente sceglie i propri tempi: `category text` (`trash` cestino 7–90 giorni, `non_member_participants` dati dei partecipanti non soci massimo 24 mesi, `undo_merge`, `undo_import` giorni per annullare…), `min_value`, `max_value integer`, `unit text` (`day`, `month`), `default_value integer`. Un valore fuori dai limiti (in `platform.tenant.settings`, `booking_rule.params`, profili o import) si rifiuta al salvataggio.

**`platform.plan`**, **`platform.subscription`** · `nuova` — Piani e abbonamenti.

| Campo | Tipo | Descrizione |
|---|---|---|
| `plan.code`, `plan.name_i18n` | `text`, `jsonb` | Piano |
| `plan.limits` | `jsonb` | Tesserati attivi, domini, moduli |
| `plan.price_cents`, `plan.period` | `bigint`, `text` | Prezzo e periodicità |
| `subscription.tenant_id`, `plan_code` | `uuid`, `text` | Ente e piano |
| `subscription.status` | `text` | `trial`, `active`, `past_due`, `cancelled` |
| `subscription.current_period_start` / `_end` | `date` | Periodo pagato |
| `subscription.provider_ref` | `text` | Riferimento dell'abbonamento presso il provider |

**`platform.operator`** · `nuova` — Operatori della piattaforma (console).

| Campo | Tipo | Descrizione |
|---|---|---|
| `operator.id`, `email`, `password_hash`, `totp_secret_enc` | `uuid`, `text`, `text`, `bytea` | Operatore con 2FA obbligatoria |

**`platform.operator_passkey`** · migrazione 0124 — Passkey di un operatore, con le colonne di
`account_passkey` e `operator_id` al posto di ente e account; `credential_id` è unico. Le cerimonie in corso
stanno in **`platform.operator_passkey_challenge`** (`operator_id` facoltativo, `state jsonb`, 5 minuti).

L'accesso di supporto (l'operatore che entra in un ente come un suo account, tabella
`platform.support_access`) è stato tolto il 12/12/2026 (migrazione `0024`). Per aiutare un ente:
un account che l'ente stesso crea per chi lo assiste (con il ruolo che serve, da togliere alla fine), oppure, se l'ente è rimasto senza amministratori, il recupero dell'accesso. `audit_log.operator_id` e l'azione `impersonate` restano per le righe passate.

**`platform.access_recovery_request`** · `nuova` — Richiesta di recupero dell'accesso di un ente rimasto senza amministratori. Fuori dalla RLS perché chi la presenta non può entrare nell'ente.

| Campo | Tipo | Descrizione |
|---|---|---|
| `tenant_id` | `uuid` | Ente |
| `requester_name`, `requester_email`, `requester_tax_code` | `text` | Chi chiede (di norma il nuovo legale rappresentante) |
| `minutes_file_key`, `identity_file_key` | `text` | Verbale del nuovo direttivo e documento d'identità, in un archivio privato della piattaforma |
| `status` | `text` | `submitted`, `verifying`, `approved`, `waiting`, `activated`, `rejected` |
| `verified_by_operator_id`, `verified_at`, `verification_note` | `uuid`, `timestamp`, `text` | Verifica dell'operatore di piattaforma (anche nell'`audit_log` dell'ente) |
| `old_admins_notified_at` | `timestamp` | Avviso ai vecchi amministratori |
| `activate_after` | `timestamp` | Fine dell'attesa (es. 7 giorni dopo l'avviso); un vecchio amministratore può opporsi entro questa data |
| `urgency_reason` | `text` | Urgenza documentata che salta l'attesa |
| `activated_at`, `new_admin_account_id` | `timestamp`, `uuid` | Attivazione: invito con ruolo di amministratore al nuovo account |

**`platform.sms_credit_entry`** · `nuova` — Credito SMS a consumo dell'ente: `tenant_id uuid`, `amount_cents bigint` (positivo ricarica, negativo consumo), `sms_count integer`, `message_batch_ref text` (invio massivo), `at timestamp`, `note text`. Saldo calcolato; prima di un invio massivo l'interfaccia mostra numero di SMS e costo, e lo blocca se il credito non basta.

**`platform.tenant_key`** · `0004` — Chiavi di cifratura per ente (AES-256-GCM). La chiave dell'ente è cifrata con la chiave della piattaforma (`MASTER_KEY`, solo nell'ambiente dell'applicazione); ogni testo cifrato porta la versione della chiave ed è legato a ente e uso (dati associati, es. `account.totp`), quindi non si decifra se copiato in un altro ente o in un'altra colonna.

| Campo | Tipo | Descrizione |
|---|---|---|
| `tenant_id` | `uuid` | Ente |
| `version` | `integer` | Versione della chiave (rotazione) |
| `wrapped_key` | `bytea` | Chiave dell'ente cifrata con la chiave della piattaforma |
| `active` | `boolean` | Chiave in uso per le nuove cifrature |

**`platform.feature_flag`** · `nuova` — Funzioni attive per piano o per ente: `key text`, `tenant_id uuid` (null = tutti), `plan_code text`, `enabled boolean`.

**`platform.provider_account`** · `0001*` — Account presso i provider di pagamento.

| Campo | Tipo | Descrizione |
|---|---|---|
| `provider` ✱ | `text` | Provider (`stripe`, …) |
| `account_id` | `text` | Id dell'account esterno; chiave primaria con `provider` |
| `tenant_id`, `legal_entity_id` | `uuid` | Ente ed entità giuridica |
| `charges_enabled` | `boolean` | Può incassare |
| `updated_at` | `timestamp` | |

**`platform.webhook_event`** · `0001` — Notifiche ricevute dai provider (idempotenza): `provider text`, `event_id text` (chiave con `provider`), `received_at`, `processed_at timestamp`.

**`platform.integration_default`** · `nuova` — Impostazioni globali delle integrazioni (analisi §10.5).

| Campo | Tipo | Descrizione |
|---|---|---|
| `kind` | `text` | `email`, `payment`, `einvoice`, `sms`, `wallet`, `sso` |
| `provider` | `text` | Es. `smtp`, `stripe_connect`, intermediario SdI, `apple_wallet`, `google_wallet`, `google`, `microsoft` |
| `config` | `jsonb` | Parametri non segreti (host, porta, mittente, id piattaforma) |
| `secrets_enc` | `bytea` | Segreti cifrati con la chiave della piattaforma |
| `active` | `boolean` | In uso |

**`platform.job`** · `0001` — Coda dei lavori in background.

| Campo | Tipo | Descrizione |
|---|---|---|
| `id` | `bigint` | Identità |
| `tenant_id` | `uuid` | Ente del lavoro (null = piattaforma) |
| `kind` | `text` | Tipo di lavoro |
| `payload` | `jsonb` | Dati |
| `run_at` | `timestamp` | Quando eseguirlo |
| `attempts`, `max_attempts` | `integer` | Tentativi |
| `locked_until` | `timestamp` | Blocco del worker |
| `last_error` | `text` | Ultimo errore |
| `done_at` | `timestamp` | Completato |

### 5.2 Struttura e configurazione dell'ente

**`legal_entity`** · `0001*` — Entità giuridica (CF proprio).

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` ✱ | `text` | Codice stabile (riferimento nel YAML e nelle condizioni) |
| `name` | `text` | Denominazione |
| `legal_form` ✱ | `text` | Forma giuridica da `platform.legal_form` (sostituisce `kind`) |
| `ets_branch` ✱ | `boolean` | Ramo ETS (enti ecclesiastici) |
| `tax_code` | `text` | Codice fiscale (11 cifre), unico nell'ente |
| `vat_number` | `text` | Partita IVA |
| `address` | `text` | Sede legale |
| `fiscal_year_start_month` | `smallint` | Mese di inizio dell'esercizio |
| `offer_defaults` ✱ | `jsonb` | Valori dell'entità per le regole dei tipi di offerta, ereditati dove tipo e offerta sono vuoti (§1.2): `refund_policy`, `suspension_policy`, `guardian_signature_rule`, `occurrence_states`, `occurrence_policy`, `attendance_states` (stessa forma delle colonne di `offer_type`) |
| `admits_entity_members` ✱ | `boolean` | Lo statuto ammette enti come soci (art. 35 c. 3 CTS); spenta. Nessun controllo del limite numerico |
| `dunning_policy` ✱ | `jsonb` | **Scadenzario delle rate** dell'entità, sovrascrivibile da tipo di offerta e offerta: promemoria `reminders: [ { days_before } ]`, solleciti `notices: [ { days_after } ]`, elenco al responsabile `escalate_after_days`, mora facoltativa `late_fee: { enabled: false, amount \| percent, after_days }` (genera una rettifica `charge_adjustment.kind = late_fee`). Il blocco dei servizi per rate scadute non sta qui: è un `consistency_check` (§5.2). Predefinita dal profilo |
| ~~`kind`, `sport_registry_number`, `runts_number`~~ ✱ | | Sostituiti da `legal_form` e `legal_entity_registration` |

**`legal_entity_registration`** · migrazione 0009 — Iscrizioni a registri e riconoscimenti.

| Campo | Tipo | Descrizione |
|---|---|---|
| `legal_entity_id` | `uuid` | Entità |
| `registry` | `text` | Registro (`sport_registry`, `runts`, `regional_music_schools`, `pa_recognition`, …) da elenco di opzioni |
| `number` | `text` | Numero di iscrizione |
| `since` / `until` | `date` | Validità |
| `attachment_id` | `uuid` | Atto o certificato |

**`unit_type`** · migrazione 0009 — Tipi di unità organizzativa, portati dai profili.

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` | `text` | Chiave (`sport`, `music_school`, `music_group`, `oratory`, `events`…) |
| `name_i18n` | `jsonb` | Nome |
| `modules` | `text[]` | Moduli attivi di default |
| `defaults` | `jsonb` | Vocabolario, tipi di offerta e campi proposti |

**`section`** · `0001*` — Unità organizzativa (sezione, scuola, gruppo, settore).

| Campo | Tipo | Descrizione |
|---|---|---|
| `legal_entity_id` | `uuid` | Entità giuridica di appartenenza |
| `unit_type_id` ✱ | `uuid` | Tipo di unità |
| `code` | `text` | Codice breve, unico |
| `name_i18n` | `jsonb` | Nome |
| `active` | `boolean` | Attiva |

**`season`** · `0001` — Stagione operativa: `code text` (es. `2027/28`), `starts_on`, `ends_on date`, `status text` (`draft`, `open`, `closed`).

**`term_label`** · migrazione 0015 — Etichette configurabili (§15.2): `section_id` (null = tutto l'ente), `term` (`section`, `offer`, `participant`, `staff`, `occurrence`, `event`, `space`), `labels jsonb` per lingua `[singolare, plurale]`. Nel frontend `term()` (`web/src/lib/terms.ts`) sceglie unità → ente → termine predefinito.

| Campo | Tipo | Descrizione |
|---|---|---|
| `term` | `text` | Termine (`participant`, `staff`, `offer`, `occurrence`, `space`, `unit`…) |
| `section_id` | `uuid` | Unità (null = tutto l'ente) |
| `label_i18n` | `jsonb` | Testo singolare e plurale per lingua |

**`option_list`**, **`option_item`** · migrazione 0019 — Elenchi di opzioni riusabili (§17.6).

| Campo | Tipo | Descrizione |
|---|---|---|
| `option_list.code` | `text` | Chiave (`instruments`, `staff_roles`, `school_classes`, `registries`, `end_reasons`, `participant_categories`, `asset_statuses`, `asset_conditions`, `loan_kinds`…) |
| `option_list.name_i18n` | `jsonb` | Nome |
| `option_item.option_list_id` | `uuid` | Elenco |
| `option_item.code` | `text` | Valore stabile |
| `option_item.label_i18n` | `jsonb` | Etichetta |
| `option_item.sort` | `integer` | Ordine |
| `option_item.active` | `boolean` | Disattivabile senza perdere lo storico |
| `option_item.attrs` | `jsonb` | Attributi aggiuntivi (es. famiglia di strumenti) e **attributi di comportamento** letti dal codice per gli elenchi che li prevedono: `behavior` per stati e tipi di consegna dei beni (`available`, `on_loan`, `repair`, `lost`, `retired`; `endowment`, `free_loan`, `rental`, `temporary`), `condition` (grammatica §1.1) per le categorie di partecipante calcolate, `grants_roles` per le cariche |

Elenchi con significato per il codice, portati dai profili e modificabili nelle etichette e nelle voci aggiuntive (ogni voce nuova dichiara il suo `behavior`):
- **Causali di cessazione** (`end_reasons`): `withdrawal` (recesso), `exclusion`, `lapse` (decadenza), `death`, `rejected` (domanda respinta), `cancelled` (annullato), `transferred` (trasferito ad altro ente), `merge` (fusione).
- **Categorie di partecipante** (`participant_categories`): categorie dell'iscrizione (es. ragazzo, animatore, socio, residente), distinte dalle categorie di socio (`membership.category`); una voce con `attrs.condition` è **calcolata** (es. `socio` = `person.member_in_good_standing`, `residente` = `custom.resident`), le altre si scelgono.
- **Inventario**: stati (`asset_statuses`), condizioni (`asset_conditions`), tipi di consegna (`loan_kinds`), con `behavior`.

**`custom_field_group`** · migrazione 0019 (per ora persone e organizzazioni; `placement`, `scope` e validità con le fasi che li usano) — Gruppi di campi personalizzati.

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` | `text` | Codice del gruppo |
| `entity` | `text` | `person`, `organization`, `person_relationship`, `membership`, `offer`, `enrollment`, `occurrence`, `space`, `booking`, `booking_participant`, `asset`, `asset_loan`, `event`, `office`, `practice`, `request`: le tabelle con la colonna `custom` |
| `name_i18n` | `jsonb` | Titolo |
| `sort` | `integer` | Ordine |
| `placement` | `text[]` | Dove compare: `backoffice`, `portal`, `enrollment_form` |
| `scope` | `jsonb` | Condizione (grammatica §1.1) di applicabilità, nel contesto dell'entità: unità, tipo di offerta, offerta, tipo di rapporto, spazio (con i suoi sottospazi), categoria di bene |
| `valid_from` / `valid_to` | `date` | Validità |

**`custom_field_def`** · migrazione 0019 (tipi `file`, `person_ref`, `organization_ref`, `repeatable` ancora no; `read_roles` sono i codici dei ruoli e valgono anche per scrivere; i valori `special` stanno cifrati in `custom_special_enc` dell'entità) — Campo personalizzato.

| Campo | Tipo | Descrizione |
|---|---|---|
| `group_id` | `uuid` | Gruppo |
| `key` | `text` | Chiave nel `jsonb` dei valori |
| `label_i18n`, `help_i18n` | `jsonb` | Etichetta e aiuto |
| `type` | `text` | `text`, `long_text`, `number`, `date`, `boolean`, `choice`, `multi_choice`, `file`, `person_ref`, `organization_ref`, `repeatable` |
| `option_list_id` | `uuid` | Elenco per le scelte |
| `subfields` | `jsonb` | Sottocampi per le liste ripetibili |
| `required` | `boolean` | Obbligatorio |
| `default_value` | `jsonb` | Valore predefinito |
| `constraints` | `jsonb` | Min, max, lunghezza, formato |
| `searchable` | `boolean` | Usabile in filtri e regole; indicizzato |
| `privacy_class` | `text` | `common`, `special` (art. 9), `restricted`. Alla creazione la piattaforma **propone** `special` per i nomi tipici (allergie, farmaci, diete sanitarie, disabilità, patologie) |
| `read_roles`, `write_roles` | `text[]` | Ruoli che vedono e modificano (incluso `self`, `guardian`). Per i campi `special`: si leggono solo con il permesso `health_data.read` **e** uno dei ruoli indicati; `read_roles` vuoto = nessuno tranne l'interessato e il tutore. I campi `special` sono esclusi dai widget della home, dalle viste condivise, dalle condizioni di segmenti, viste ed esportazioni e dalle esportazioni programmate |
| `sort` | `integer` | Ordine nel gruppo |
| `active` | `boolean` | Attivo |

**`integration_setting`** · `nuova` — Impostazioni dell'ente che sostituiscono quelle globali.

| Campo | Tipo | Descrizione |
|---|---|---|
| `kind` | `text` | `email`, `payment`, `einvoice`, `sms`, `wallet`, `sso` |
| `provider` | `text` | Es. `smtp`, `stripe`, `stripe_connect`, `apple_wallet`, `google_wallet`, `google`, `microsoft` |
| `legal_entity_id` | `uuid` | Entità giuridica (null = tutto l'ente); per i pagamenti è obbligatoria |
| `mode` | `text` | `inherit` (usa quella globale), `override` (usa questa) |
| `config` | `jsonb` | Parametri non segreti (host, porta, mittente, id dell'account collegato) |
| `secrets_enc` | `bytea` | Segreti cifrati con la chiave dell'ente; mai restituiti dall'API |
| `webhook_secret_enc` | `bytea` | Segreto delle notifiche del provider per questa configurazione |
| `active` | `boolean` | In uso. Un'integrazione importata da YAML o da un profilo nasce **sempre** con `active = false` e segreti da compilare |
| `status` | `text` | `pending`, `verified`, `error` |
| `last_verified_at` | `timestamp` | Ultima prova riuscita |
| `last_error` | `text` | Ultimo errore della prova |

**`branding`** · `0022` — Carta intestata (nelle pagine; «identità visiva» nell'analisi §20.3). `primary_color` al valore predefinito `#1f1d1a` = segue il colore dell'ente (`tenant.theme`). Nella `0022`: una riga per `legal_entity_id`, `logo_sha256` (immagine in `brand_asset`, per impronta e immutabile: finché non c'è `attachment` i byte stanno lì), `primary_color` (contrasto ≥ 3:1 sul bianco) e `secondary_color`; `header` non si ricopia, viene da `legal_entity` e dai suoi registri. Varianti del logo, carattere e variazione per unità arrivano dopo.

| Campo | Tipo | Descrizione |
|---|---|---|
| `legal_entity_id`, `section_id` | `uuid` | Entità giuridica, con eventuale variazione per unità |
| `logo_attachment_id`, `logo_mono_attachment_id`, `logo_square_attachment_id` | `uuid` | Varianti del logo |
| `colors` | `jsonb` | Colore principale e secondario, con le varianti calcolate per il contrasto |
| `font` | `text` | Carattere facoltativo a licenza aperta |
| `header` | `jsonb` | Dati d'intestazione (denominazione, CF, sede, contatti, registri) |

**`dashboard_layout`** · `nuova` — Home a widget (analisi §20.1).

| Campo | Tipo | Descrizione |
|---|---|---|
| `scope` | `text` | `role`, `account`, `portal` |
| `role_id`, `account_id` | `uuid` | A chi si applica |
| `widgets` | `jsonb` | Elenco: tipo di widget dal catalogo, parametri, posizione, larghezza |
| `locked` | `boolean` | L'utente non può modificarla |
| `allow_personal` | `boolean` | Il ruolo consente la home personale |

**`export_template`** · `nuova` — Modelli di esportazione (analisi §20.2).

| Campo | Tipo | Descrizione |
|---|---|---|
| `code`, `name` | `text` | Codice e nome (es. "Elenco per l'assicurazione") |
| `entity` | `text` | Elenco di partenza (contesto delle condizioni) |
| `condition` | `jsonb` | Condizione (grammatica §1.1, era `filters`); i valori `{ "param": … }` si chiedono a chi esegue l'esportazione |
| `sort` | `jsonb` | Ordinamento |
| `columns` | `jsonb` | Colonne, intestazioni, formati, trasformazioni |
| `grouping` | `jsonb` | Raggruppamenti, salti pagina, totali |
| `format` | `text` | `xlsx`, `csv`, `pdf`, `json` |
| `options` | `jsonb` | Separatore, codifica, mascheramenti |
| `shared` | `boolean` | Visibile agli altri utenti con il permesso |

Esempio portato dai profili ETS: **"Movimenti per il commercialista"**, su `cash_entry`, filtrabile per periodo, tag, centro di costo, sezione e natura dell'entrata, con colonne vicine al rendiconto per cassa degli ETS (modello D): data, conto di cassa o banca, entrata/uscita, importo, natura, tag, centro di costo, descrizione, documento. È un'esportazione, non un rendiconto generato: il rendiconto lo prepara il commercialista con il suo software.

**`export_run`** · `nuova` — Esecuzioni: `export_template_id`, `requested_by_account_id uuid`, `params jsonb` (valori chiesti), `status text`, `row_count integer`, `file_key text`, `expires_at timestamp`.

**`document_bundle`** · `nuova` — I documenti di più record in un solo PDF: `account_id` (solo lui lo vede), `items jsonb` (`[{kind, id}]` nell'ordine di stampa), `status text`, `processed integer`, `skipped jsonb` (`[{id, reason}]`), `path text`. Dura un giorno.

**`export_schedule`** · `nuova` — Esportazioni programmate.

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` | `text` | Codice |
| `export_template_id` | `uuid` | Modello |
| `params` | `jsonb` | Valori fissi dei parametri del modello |
| `rrule`, `next_run_at` | `text`, `timestamp` | Ricorrenza |
| `recipient_account_ids` | `uuid[]` | Destinatari: **solo account dell'ente** con il permesso di vedere quei dati, verificato a ogni esecuzione (un destinatario che lo perde viene saltato, con avviso all'autore). Niente indirizzi liberi |
| `link_expires_after` | `interval` | Si invia un **link privato a scadenza** (accesso con l'account), mai il file allegato |
| `active` | `boolean` | |

Un modello con colonne `special` o `restricted` non si può programmare.

**`tenant_tax_setting`** · `nuova` — Impostazioni fiscali dell'entità (§8.5): `legal_entity_id uuid`, `regime text` (codice di `platform.tax_rule` con `kind = regime`: `l398`, `ets_flat`, `ordinary`…), `enabled_rules text[]`, `texts jsonb` (diciture), `valid_from`, `valid_to date`.

**`tenant_profile`** · `nuova` — Profili applicati all'ente: `profile_code text`, `profile_version integer`, `applied_at timestamp`, `last_proposal_snapshot_id uuid` (ultima proposta di differenze da una versione nuova del profilo, `config_snapshot`). Applicare un profilo copia la configurazione (§1.2).

**`config_snapshot`** · `0025` — Esportazioni e importazioni della configurazione in YAML (permessi `config.export`, `config.import`, solo amministratori).

| Campo | Tipo | Descrizione |
|---|---|---|
| `direction` | `text` | `export`, `import` |
| `format_version` | `text` | Versione del formato (in testa al file, validato da un JSON Schema pubblicato) |
| `sections` | `text[]` | Sezioni incluse, dall'elenco qui sotto |
| `file_key`, `sha256` | `text`, `bytea` | File originale e impronta |
| `mode` | `text` | Per l'import: `dry_run` o `apply` |
| `status` | `text` | `valid`, `invalid`, `applied`, `failed` |
| `diff` | `jsonb` | Differenze proposte (aggiunte, modifiche, rimozioni) e scelte per sezione |
| `applied` | `jsonb` | Differenze applicate; le rimozioni di elementi in uso restano solo proposte |
| `operation_id` | `uuid` | Scritture dell'import nell'`audit_log` (un'unica transazione, tutto o niente) |
| `saved_as_profile_code` | `text` | Profilo privato creato da un'esportazione (`platform.profile.owner_tenant_id`) |
| `created_by_account_id` | `uuid` | Autore |

Riferimenti per codice (`code`), mai per UUID. Mai esportati: dati delle persone, assegnazioni di ruolo, movimenti; i segreti (`secrets_enc`, `webhook_secret_enc`, `secret_enc` e simili) diventano segnaposto `!secret <nome>` da compilare dopo l'importazione. Prezzi e modelli di documento importati diventano nuove versioni: i documenti emessi non cambiano.

**Sezioni** (chiavi di primo livello del file YAML): **una per ogni tabella di configurazione**; le righe figlie viaggiano con il genitore. Restano fuori solo i dati (persone, organizzazioni, iscrizioni, prenotazioni, presenze, eventi con le offerte legate, le liste di check-in e il centro di costo dell'evento, movimenti, beni e prestiti, cariche, adunanze, richieste, assegnazioni di ruolo) e i segreti. Un file può contenere la chiave `examples`, che non è una sezione: l'import la scarta e lo segnala nelle differenze.

| Sezione | Tabelle |
|---|---|
| `legal_entities` | `legal_entity` con, annidati, `legal_entity_registration` (`registrations`), `tenant_tax_setting` (`tax_settings`), `payment_method_setting` (`payment_methods`), `offer_defaults`, `dunning_policy`, `membership_type` (`membership_types`), `membership_status_rule` (`membership_status_rules`) |
| `affiliation_bodies` | `affiliation_body` |
| `unit_types`, `units`, `terms` | `unit_type`, `section`, `term_label` |
| `seasons` | `season` |
| `option_lists` | `option_list`, `option_item` |
| `custom_fields` | `custom_field_group`, `custom_field_def` |
| `integrations` | `integration_setting` (importate disattivate, segreti `!secret`) |
| `branding`, `dashboards` | `branding`, `dashboard_layout` |
| `relation_types`, `relationship_types` | `relation_type`; `relationship_type` con i suoi `requirement_rule` |
| `document_types`, `notices` | `document_type`, `notice` |
| `roles` | `role`, `role_permission` |
| `standing_groups` | `standing_group` |
| `offer_types` | `offer_type` con i suoi `requirement_rule` |
| `offers` | `offer` (senza iscritti) con `offer_schedule`, `offer_option`, `offer_option_choice`, `offer_price`, `offer_addon`, `requirement_rule` |
| `quotas`, `vouchers` | `quota`, `quota_member`; `voucher` |
| `installment_plans` | `installment_plan`, `installment_plan_line` |
| `price_rules`, `revenue_categories`, `cost_centers` | `price_rule`, `revenue_category`, `cost_center` |
| `spaces` | `space`, `space_closure`, `resource_availability` di spazi e beni (quella delle persone è un dato) |
| `space_rates`, `booking_rules` | `space_rate`, `booking_rule` |
| `asset_categories` | `asset_category` |
| `governance` | `body_type`, `body` |
| `tags`, `cash_accounts` | `tag`; `cash_account` (senza saldi) |
| `practice_types`, `request_types` | `practice_type`, `request_type` |
| `document_templates`, `message_templates` | `document_template`, `message_template` |
| `notification_settings` | `notification_setting` |
| `export_templates`, `export_schedules` | `export_template`, `export_schedule` |
| `saved_views`, `segments` | `saved_view` condivise, `segment` |
| `consistency_checks` | `consistency_check` |
| `webhooks` | `webhook_subscription` (importati disattivati) |
| `import_mappings` | `import_mapping` |

Il catalogo "tabella → sezione" sta nel codice; un test (§6) fallisce se una tabella con `code` non compare in nessuna sezione e non è dichiarata dato.

**Import sicuro**: il permesso `config.import` richiede una **verifica 2FA recente**; webhook e integrazioni importati nascono **sempre disattivati**; le differenze evidenziano i permessi sensibili assegnati ai ruoli (`health_data.read`, `role.assign`, `payment.void`, `config.import`, `template.code`, `rate.formula`…) e li applicano solo con conferma esplicita per ciascuno; un profilo distribuito da una Rete non porta webhook.

**`consistency_check`** · `0023` — Controlli di coerenza (B15): il **posto unico degli avvisi e dei blocchi facoltativi** (analisi §17.1 regola 6). I vincoli di legge veri (numerazione e campi delle ricevute, bollo, diciture delle detrazioni) non sono configurabili e non stanno qui.

| Campo | Tipo | Descrizione |
|---|---|---|
| `code`, `name_i18n` | `text`, `jsonb` | Controllo |
| `entity` | `text` | Contesto della condizione (`person`, `enrollment`, `installment`, `occurrence`, `payment`, `issued_document`…) |
| `scope` | `jsonb` | Condizione (grammatica §1.1) di applicabilità: unità, tipo di offerta, offerta, entità giuridica |
| `condition` | `jsonb` | Condizione (grammatica §1.1) che segnala il problema quando è vera |
| `params` | `jsonb` | Parametri richiamati con `{ "param": … }` (es. `{ "days": 7 }`), modificabili senza toccare la condizione |
| `severity` | `text` | `info`, `warn` (**predefinito**), `approval` (l'operazione resta in attesa di chi ha il permesso), `block` (solo se l'ente lo sceglie) |
| `enforce_on` | `text[]` | Dove si verifica: `enrollment`, `attendance`, `convocation`, `booking`, `payment`, `refund`, `register`, `document`; vuoto = solo nell'elenco dei controlli e nei widget |
| `message_i18n` | `jsonb` | Testo mostrato, con segnaposto MiniJinja (`{{ params.days }}`) |
| `roles` | `text[]` | Ruoli che ricevono la segnalazione (non ancora nella `0023`, come `scope`) |
| `active` | `boolean` | |

I profili portano i controlli tipici, tutti a `warn`: certificato scaduto (`enforce_on: [enrollment, attendance, convocation]`), incompatibilità volontario/lavoratore, rimborsi oltre i limiti, rate scadute, registro chiuso dopo N giorni, separazione dei compiti (chi registra non approva), incassi affidati a minorenni.

**`saved_view`** · `nuova` — Viste salvate: `code`, `name text`, `entity text`, `condition jsonb` (grammatica §1.1, era `filters`), `columns jsonb`, `owner_account_id uuid`, `shared boolean` (una vista condivisa non mostra campi `special`).

### 5.3 Persone, organizzazioni, accessi

**`party`** · `0003` (anagrafica unica, fasi 1–7, dicembre 2026) — Il soggetto: ogni persona e ogni organizzazione ha la sua riga, con lo **stesso `id`**. Non si scrive mai a mano: la tengono allineata i trigger `sync_party` di `person` e `organization` (inserimento, modifica, cancellazione). Serve da destinazione unica delle chiavi «persona oppure organizzazione», per l'elenco Anagrafica e per la ricerca.

| Campo | Tipo | Descrizione |
|---|---|---|
| `kind` | `text` | `person` o `organization`; `(tenant_id, id, kind)` è unica e `person`/`organization` vi puntano con la colonna costante `party_kind` (`person_party_fkey`, `organization_party_fkey`): un soggetto ha un solo dettaglio, del suo tipo |
| `display_name` | `text` | «Cognome Nome» o la denominazione; indice trigram `party_display_name_trgm` |
| `tax_code`, `email`, `phone` | `text` | Copia dei campi del dettaglio (che restano la fonte) |
| `created_at`, `archived_at`, `deleted_at` | `timestamp` | Creazione, archivio e cestino della persona (le organizzazioni non hanno archivio né cestino) |

RLS: `tenant_isolation` più la policy `reach`: un operatore limitato a una sezione vede le persone della sua portata e tutte le organizzazioni. Senza trigger `audit` (è una copia: l'audit è sul dettaglio).

Le coppie «persona oppure organizzazione» restano due colonne con `num_nonnulls(...)`, più una **colonna generata** `party_id = coalesce(person_id, organization_id)` con la chiave verso `party` e il suo indice: `contact_point`, `contact_log_party`, `task_contact`, `asset_loan`, `person_relation.related_party_id`, `payment.payer_party_id`, `expense`, `estimate`, `practice`, `membership`, `membership_application`, `charge`. Le colonne generate non sono nei modelli: si filtrano con `col("party_id")`. Nell'API il soggetto si dà solo come `party_id` (fase 7: tolte le vecchie `organization_id`/`person_id` dagli input di preventivi, fatture, spese, pratiche, soci e domande); le risposte hanno ancora le due colonne accanto a `party_id`.

Restano della sola persona (per legge o per natura) account, tutele, consensi, documenti, iscrizioni, presenze, cariche, staff, safeguarding e le altre chiavi elencate nel documento di progetto (`docs/superpowers/specs/2026-12-10-unified-registry-design.md`). Non cambiate per gli enti: `card` (tessere) e `prepaid_account` (credito), che restano della persona.

**`person`** · `0001*` — Persona fisica, unica per ente.

| Campo | Tipo | Descrizione |
|---|---|---|
| `first_name`, `last_name` ✱ | `text` | Nome e cognome (nella `0001` `given_name`, `family_name`; rinominate nella `0002` come i segnaposto dei modelli) |
| `birth_date` | `date` | Data di nascita |
| `sex` | `text` | `F`, `M` (solo per il codice fiscale) |
| `tax_code` | `text` | Codice fiscale, facoltativo, unico se presente |
| `tax_code_status` ✱ | `text` | `valid`, `to_verify` (import: il codice resta com'è, da sistemare; migrazione 0017). "Mancante" è semplicemente `tax_code` vuoto |
| `birth_place`, `birth_country` | `text` | Luogo e paese (ISO) di nascita |
| `citizenship` | `text` | Cittadinanza (ISO) |
| `email`, `phone` | `text` | Contatti; telefono in E.164 |
| `street`, `postal_code`, `city`, `province`, `country` | `text` | Residenza |
| `preferred_locale` | `text` | Lingua delle comunicazioni |
| `custom` ✱ | `jsonb` | Valori dei campi personalizzati |
| `email_status` ✱ | `text` | `ok`, `soft_bounce` (rimbalzi temporanei, nuovi tentativi), `invalid` (rimbalzo permanente: escluso dagli invii, avviso alla segreteria), `complained` (segnalato come spam: vale come disiscrizione dai messaggi facoltativi) |
| `email_status_at`, `email_status_detail` ✱ | `timestamp`, `text` | Ultimo cambio e risposta del server di posta |
| `deceased_on` ✱ | `date` | Data del decesso, impostata a mano con conferma (permesso `person.set_deceased`) |
| `merged_into_person_id` ✱ | `uuid` | Scheda in cui è stata fusa (`person_merge`); la riga resta per l'annullamento e per i riferimenti storici |
| `archived_at` | `timestamp` | Archiviazione |
| `deleted_at`, `deleted_by_account_id` ✱ | `timestamp`, `uuid` | Cestino |
| ~~`notes`~~ ✱ | | Sostituito da `person_note`; il testo esistente diventa la prima nota |

Ricerca globale: nessuna tabella propria. Indici trigram (`pg_trgm`) su nome e cognome, indici su CF, email, telefono; la stessa barra cerca anche `membership.member_number`, `card.card_number` e il numero di `fiscal_document`. I risultati passano dalla RLS e dagli ambiti dei ruoli. La **cronologia** della persona è una vista che unisce `person_note`, iscrizioni, pagamenti, messaggi, `membership_status_change`, documenti e presenze in sintesi.

**Decesso** (`person.deceased_on`): nella stessa operazione si chiudono il rapporto di socio (`end_reason = death`, stato manuale `deceased`), le tutele in cui la persona è tutore (`guardianship.end_reason = death`, con avviso per indicare un altro tutore dei figli minori), le deleghe (`person_relation.valid_to`), l'account (`status = disabled`); si fermano comunicazioni e solleciti; si segnalano beni in consegna e addebiti aperti, mai sollecitati. Il rimborso agli eredi è un'operazione manuale. Annullabile: le scritture dell'operazione hanno lo stesso `audit_log.operation_id` e si ripristinano dai valori `before`.

**`person_note`** · migrazioni 0011 e 0016 (`role`: solo chi ha il ruolo oggi, scelto fra i ruoli dell'autore) — Note datate della cronologia: `person_id uuid`, `author_account_id uuid`, `body text`, `visibility text` (`staff` tutti gli operatori che vedono la persona, `role` solo un ruolo, `author` solo l'autore), `role_id uuid` (per `role`), `pinned boolean`, `updated_at timestamp`.

**`person_merge`** · `nuova` — Fusione di due schede doppie (permesso `person.merge`).

| Campo | Tipo | Descrizione |
|---|---|---|
| `kept_person_id`, `merged_person_id` | `uuid` | Scheda principale e scheda fusa |
| `resolution` | `jsonb` | Scelte campo per campo, anche dei campi personalizzati, con i valori di entrambe le schede |
| `operation_id` | `uuid` | Operazione nell'`audit_log`: elenca le righe spostate (account, tutele, iscrizioni, pagamenti, consensi, documenti, presenze, beni) con i valori precedenti |
| `merged_by_account_id`, `merged_at` | `uuid`, `timestamp` | Chi e quando |
| `undo_until` | `timestamp` | Annullabile fino a questa data (`platform.tenant.settings`) |
| `undone_at`, `undone_by_account_id` | `timestamp`, `uuid` | Annullamento |

Lo spostamento avviene in una funzione `SECURITY DEFINER` (le tabelle in sola aggiunta come `consent` non sono modificabili dall'API). Con due rapporti di socio aperti resta il numero più vecchio; l'altro si chiude con `end_reason = merge` e nota. I documenti fiscali non si toccano: conservano la loro copia dei dati. L'audit resta sull'id originale.

**`person_not_duplicate`** · `nuova` — Coppie segnalate come "non sono la stessa persona", escluse dall'elenco dei possibili doppioni (stesso CF, stessa email o telefono, nome e data di nascita simili): `person_id`, `other_person_id uuid`, `by_account_id uuid`.

**`organization`** · migrazione 0014 (`kind` per ora testo libero) — Persona giuridica o ente esterno.

| Campo | Tipo | Descrizione |
|---|---|---|
| `name` | `text` | Denominazione |
| `kind` | `text` | Da elenco di opzioni (Comune, azienda, parrocchia, associazione…) |
| `tax_code`, `vat_number` | `text` | Identificativi fiscali |
| `sdi_code`, `pec` | `text` | Recapiti per la fattura elettronica |
| `email`, `phone`, `address` | `text` | Contatti |
| `custom` | `jsonb` | Campi personalizzati |

**`account`** · `0001` — Account di accesso, sempre di un ente.

| Campo | Tipo | Descrizione |
|---|---|---|
| `person_id` | `uuid` | Persona, unica per account |
| `email` | `text` | Unica per ente senza distinzione di maiuscole |
| `password_hash` | `text` | Argon2; null finché l'invito non è accettato |
| `totp_secret_enc` | `bytea` | Segreto 2FA cifrato |
| `locale` | `text` | Lingua dell'interfaccia |
| `status` | `text` | `invited`, `active`, `disabled` |
| `email_verified_at`, `last_login_at` | `timestamp` | |

**`session`** · `0001` — Sessioni di accesso: `account_id uuid`, `token_hash bytea` (unico), `expires_at`, `last_seen_at timestamp`, `ip inet`, `user_agent text`.

**`auth_token`** · `0003` — Token monouso legati a un account: `account_id uuid`, `purpose text` (`password_reset` 1 ora, `magic_link` 15 minuti, `invite` 7 giorni), `token_hash bytea` (unico, solo hash), `expires_at`, `used_at timestamp`. Un nuovo token dello stesso tipo invalida i precedenti; oltre 3 richieste in 15 minuti per account non partono altre email. Il link con il token sta nel `payload` del messaggio (chiave `secret_link`) solo finché il worker non lo invia.

**`login_attempt`** · `0003` — Accessi falliti per email (minuscolo), `at`, `ip`: dopo 5 in 15 minuti dallo stesso IP, o 50 da tutti, l'accesso con quell'email si sospende (`auth.too_many_attempts`); un accesso riuscito azzera quelli del suo IP, una nuova password tutti.

**`recovery_code`** · `0004` — Codici di recupero della verifica in due passaggi: `account_id`, `code_hash bytea` (SHA-256 del codice normalizzato), `used_at`. Dieci per account, mostrati una sola volta; rigenerarli invalida i precedenti.

Colonne `0004` su `account`: `totp_enabled_at timestamp` (verifica attiva), `totp_last_step bigint` (ultimo intervallo di 30 secondi usato: un codice non vale due volte); `totp_secret_enc` è cifrato con la chiave dell'ente. Su `platform.tenant`: `require_staff_2fa boolean` (predefinito `true`): chi ha un ruolo deve attivare la verifica e, finché non lo fa, l'API risponde solo a `/me`, `/auth/logout` e `/auth/2fa/*`.

**`account_passkey`** · migrazione 0007 — Passkey WebAuthn di un account: `account_id uuid`, `credential_id bytea` (unico per ente), `credential jsonb` (la credenziale di webauthn-rs: chiave pubblica e contatore, nessun segreto), `name text` (es. "Telefono"), `created_at`, `last_used_at timestamp`. La passkey è legata al dominio su cui è stata creata. Le cerimonie in corso stanno in **`webauthn_challenge`** (`account_id` facoltativo, `purpose` `register`/`login`, `state jsonb`, `expires_at` a 5 minuti), cancellate all'uso.

**`account_identity`** · migrazione 0018 (con `platform.sso_state`: stato monouso di 10 minuti con nonce e PKCE, fuori dalla RLS perché il ritorno arriva sull'indirizzo unico della piattaforma) — Identità SSO esterne collegate a un account: `account_id uuid`, `provider text` (`google`, `microsoft`), `subject text` (unico per provider nell'ente), `email text`, `linked_at timestamp`.

**`guardianship`** · `0001*` — Tutela fra persone, con permessi.

| Campo | Tipo | Descrizione |
|---|---|---|
| `guardian_id`, `ward_id` | `uuid` | Tutore e minore |
| `kind` | `text` | `parent`, `legal_guardian`, `other` |
| `can_view`, `can_enroll`, `can_pay`, `receives_communications` | `boolean` | Permessi del tutore |
| `can_sign` ✱ | `boolean` | Può firmare e accettare per il minore; `false` per i tutori con limitazioni (es. revoca), esclusi dal conteggio delle firme |
| `valid_from`, `valid_to` | `date` | Validità (chiusa a 18 anni o per limitazione) |
| `end_reason` ✱ | `text` | `majority` (18 anni), `restriction`, `death`, `other`; presente se e solo se c'è `valid_to` (migrazione 0008, con `can_sign`) |
| `restriction_note` | `text` | Motivo di una limitazione |

**`guardian_signature`** · `0031` — Firma o accettazione di un tutore per un minore, solo inserimenti come `consent`. Una riga per tutore: quante ne servono lo dice la regola `guardian_signature_rule` (`one`, `one_with_declaration`, `both`) del tipo di offerta o dell'offerta, dell'informativa (`notice`) o del modello di documento (`document_template`).

| Campo | Tipo | Descrizione |
|---|---|---|
| `ward_person_id`, `guardian_person_id` | `uuid` | Minore e tutore (con `guardianship.can_sign`) |
| `subject_table`, `subject_id` | `text`, `uuid` | Cosa si firma: `enrollment`, `issued_document`, `notice` (per l'informativa il consenso nasce in `consent` quando la regola è soddisfatta) |
| `signed_by_account_id`, `signed_at` | `uuid`, `timestamp` | Account del tutore, oppure della segreteria per un modulo cartaceo |
| `method` | `text` | `portal`, `otp`, `paper`, `desk` |
| `declares_other_agrees` | `boolean` | Con la regola `one_with_declaration`: dichiarazione che l'altro tutore è d'accordo |
| `ip`, `user_agent` | `inet`, `text` | Prova dell'accettazione online |

Con la regola `both` l'iscrizione resta `pending_signature` finché manca la firma del secondo tutore, con promemoria. **14 anni**: `notice.self_consent_min_age` dice da quale età il minore accetta da sé (consenso digitale); il minore può avere un account proprio, il tutore resta per il resto. **18 anni**: le tutele si chiudono (`end_reason = majority`), alla persona si chiede di confermare i consensi dati dal tutore (nuove righe di `consent` con il suo account) e la piattaforma propone il cambio di categoria di socio dal periodo successivo; il pagante ai fini della detrazione resta chi ha pagato.

**`family_signup_request`** · migrazione 0121 — Dati di chi si è registrato dal portale, in attesa che apra il link e scelga la password; poi si scrivono sulla scheda e la riga sparisce. Di chi ha già un account attivo restano finché non li aggiunge o li scarta dal portale. Dopo 30 giorni la cancella il lavoro notturno.

| Campo | Tipo | Descrizione |
|---|---|---|
| `person_id` | `uuid` | La persona; una riga sola ciascuna, una registrazione nuova sostituisce |
| `payload_enc` | `bytea` | Anagrafica, campi personalizzati e informative accettate, cifrati (possono esserci dati particolari) |
| `created_at` | `timestamp` | |

**`relation_type`**, **`person_relation`** · migrazione 0014 (documento collegato non ancora: arriva con gli allegati) — Altre relazioni configurabili (delega al ritiro, familiare, referente).

| Campo | Tipo | Descrizione |
|---|---|---|
| `relation_type.code`, `name_i18n` | `text`, `jsonb` | Tipo |
| `relation_type.target` | `text` | `person` o `organization` |
| `relation_type.requires_document` | `boolean` | Es. documento del delegato |
| `person_relation.relation_type_id` | `uuid` | Tipo |
| `person_relation.person_id` | `uuid` | Da chi |
| `person_relation.related_person_id`, `related_organization_id` | `uuid` | Verso chi |
| `person_relation.valid_from`, `valid_to` | `date` | Validità |
| `person_relation.attachment_id` | `uuid` | Documento collegato |

`relation_type.source` (`person` o `organization`, `0003`) dice chi sta dal lato di partenza: le relazioni fra organizzazioni stanno in **`organization_relation`** (`relation_type_id`, `organization_id`, `related_organization_id`, `role`, `valid_from`, `valid_to`, `note`), con tipi `source = organization`.

**`contact_point`** · `0003` — Recapiti di una persona o di un'organizzazione (una delle due): `kind text` (`email`, `phone`, `pec`, `website`, `social`, `other`), `value text`, `label text`, `position integer`. Email e telefono principali restano su `person` e `organization`.

**`contact_log`**, **`contact_log_party`** · `0003` — Storico dei contatti: `contacted_on date`, `by_person_id uuid` (chi ha contattato), `channel text` (voce dell'elenco `contact_channels`), `subject text`, `outcome text`, `task_id uuid` (la cosa da fare da cui nasce), `created_by_account_id uuid`; le parti sono righe di `contact_log_party` con `person_id` oppure `organization_id`.

**`relationship_type`**, **`person_relationship`** · migrazione 0013 (requisiti per ora come `min_age` e `guardian_consent_under`, con `guardian_consent_person_id`/`_at` sul rapporto) — Rapporti con l'ente oltre al socio: staff, volontario, animatore, collaboratore.

| Campo | Tipo | Descrizione |
|---|---|---|
| `relationship_type.code`, `name_i18n` | `text`, `jsonb` | Tipo |
| ~~`relationship_type.requirements`~~ | | Sostituito da righe di `requirement_rule` con `relationship_type_id` (età minima, autorizzazione del tutore, documenti richiesti), con la stessa grammatica delle offerte |
| `relationship_type.volunteer_register` | `boolean` | Compare nel registro dei volontari |
| `person_relationship.relationship_type_id`, `person_id` | `uuid` | Tipo e persona |
| `person_relationship.section_id` | `uuid` | Unità (null = tutto l'ente) |
| `person_relationship.occasional` | `boolean` | Volontario occasionale |
| `person_relationship.valid_from`, `valid_to` | `date` | Periodo |
| `person_relationship.custom` | `jsonb` | Campi personalizzati del rapporto |

**`document_type`** · migrazione 0020 (`privacy_class` per ora `common`/`special`, `uploadable_by` e file con l'archivio dei documenti) — Tipi di documento personale (certificato medico, casellario, documento d'identità, patentino…).

| Campo | Tipo | Descrizione |
|---|---|---|
| `code`, `name_i18n` | `text`, `jsonb` | Tipo |
| `has_expiry` | `boolean` | Ha scadenza |
| `privacy_class` | `text` | `common`, `special`, `restricted` |
| `uploadable_by` | `text[]` | `self`, `guardian`, `staff` |
| `needs_verification` | `boolean` | Verifica della segreteria |
| `reminder_days` | `integer[]` | Avvisi prima della scadenza (predefiniti dal profilo, es. 30, 15, 0) |

Documento scaduto o mancante: requisito sull'offerta (`person.has_valid_document`) e, per presenze e convocazioni, `consistency_check` con `enforce_on: [attendance, convocation]`, a `warn` salvo scelta dell'ente.

**`person_document`** · `0001*` — Documento di una persona.

| Campo | Tipo | Descrizione |
|---|---|---|
| `person_id` | `uuid` | Persona |
| `document_type_id` ✱ | `uuid` | Tipo (sostituisce `kind`) |
| `attrs` ✱ | `jsonb` | Dati del tipo (sport, medico, numero…) (sostituisce `sport`, `issuer`) |
| `issued_on`, `expires_on` | `date` | Date |
| `file_key` | `text` | File privato |
| `status` | `text` | `uploaded`, `verified`, `rejected` |
| `rejection_reason` | `text` | |
| `uploaded_by_account_id`, `verified_by_account_id` | `uuid` | Chi ha caricato e verificato |
| `verified_at` | `timestamp` | |

### 5.4 Ruoli e permessi

**`role`** · `0001` — Ruolo: `key text` (unico; è il `code` del ruolo nel YAML), `name_i18n jsonb`, `is_system boolean`.

**`role_permission`** · `0001` — `role_id uuid`, `permission text` (definito nel codice, in inglese nel formato `<risorsa>.<azione>`: `enrollment.write`, `person.read`, `payment.record`, `occurrence.record`, `rate.formula`…; le etichette si traducono nell'interfaccia). Introdotti con le funzioni del 01/11/2026: `enrollment.withdraw`, `refund.approve`, `credit.use`, `person.merge`, `person.set_deceased`, `trash.restore`, `config.export`, `config.import` (con verifica 2FA recente); con il controllo di configurabilità: `template.code` (modalità codice HTML dei modelli, §5.14), `assignment.write` (cambio dell'orario fisso di un'assegnazione, §5.8), `membership.admit` (ammissione con `admission_mode = delegated`, §5.5). I dati `special` richiedono `health_data.read`.

**`role_assignment`** · `0001*` — Ruolo di un account con ambito.

| Campo | Tipo | Descrizione |
|---|---|---|
| `account_id`, `role_id` | `uuid` | Chi e quale ruolo |
| `legal_entity_id`, `section_id`, `offer_id` ✱ | `uuid` | Ambito: al massimo uno; tutti null = intero ente (`offer_id` era `activity_id` nella `0001`) |
| `assigned_only` ✱ | `boolean` | Solo le persone assegnate (ambito "propri allievi", §15.5) |
| `office_id` ✱ | `uuid` | Assegnazione derivata da una carica (§5.11): nasce con la nomina, `valid_to` segue `office.term_ends_on` (o `ended_on`) e scade da sola; avviso prima della scadenza |
| `valid_from`, `valid_to` | `date` | Validità |

Quali ruoli concede una carica lo dice l'elenco di opzioni delle cariche (`option_item.attrs`: `grants_roles`, `expiry_warning_days`). Se la persona non ha un account, la nomina propone l'invito. Con un solo amministratore attivo la piattaforma mostra un avviso (soglia in `platform.tenant.settings`).

### 5.5 Soci e affiliazioni

**`membership_application`** · `0001` — Domanda di ammissione.

| Campo | Tipo | Descrizione |
|---|---|---|
| `legal_entity_id`, `person_id` | `uuid` | Entità e richiedente persona ✱ (facoltativa) |
| `organization_id`, `representative_person_id` ✱ | `uuid` | Richiedente ente e il suo rappresentante (obbligatorio per un ente, vuoto per una persona); esattamente uno fra `person_id` e `organization_id`; `party_id` generata |
| `submitted_at` | `timestamp` | |
| `submitted_by_account_id` | `uuid` | Chi l'ha inviata (anche il tutore) |
| `status` | `text` | `pending`, `approved`, `rejected`, `withdrawn` |
| `decided_on` | `date` | Data della decisione |
| `decision_ref` | `text` | Riferimento alla delibera (✱ anche `resolution_id`) |
| `rejection_reason` | `text` | |

**`membership`** · `0001*` — Libro soci.

| Campo | Tipo | Descrizione |
|---|---|---|
| `legal_entity_id`, `person_id` | `uuid` | Entità e socio persona ✱ (facoltativa) |
| `organization_id`, `representative_person_id` ✱ | `uuid` | Socio ente, se l'entità ha `admits_entity_members`, e chi vota e firma per lui; esattamente uno fra `person_id` e `organization_id`; `party_id` generata, un solo rapporto aperto per soggetto ed entità (`membership_active`) |
| `member_number` | `integer` | Numero socio, unico per entità |
| `category` | `text` | Categoria (✱ da elenco di opzioni, non più valori fissi) |
| `admitted_on` | `date` | Ammissione (✱ facoltativa dalla migrazione 0017: serve almeno l'anno) |
| `admitted_year` ✱ | `smallint` | Anno, quando il giorno non è noto |
| `member_since_year` ✱ | `smallint` | Anno di ingresso nell'ente, anche precedente |
| `admission_ref`, `application_id` | `text`, `uuid` | Delibera e domanda |
| `membership_type_id` ✱ | `uuid` | Tipo di tessera |
| `status_code` ✱ | `text` | Stato corrente, da `membership_status_rule.code`; ricalcolato ogni notte e a ogni pagamento o modifica |
| `status_is_manual` ✱ | `boolean` | Stato assegnato a mano (permesso `membership.status_set`): il calcolo non lo sovrascrive |
| `ended_on`, `end_reason`, `end_ref` | `date`, `text`, `text` | Cessazione; ✱ `end_reason` è un codice dell'elenco «Causali di cessazione» (`end_reasons`, §5.2: `withdrawal`, `exclusion`, `lapse`, `death`, `rejected`, `cancelled`, `transferred`, `merge` per il rapporto doppio chiuso dalla fusione, più le voci dell'ente) |
| `custom` ✱ | `jsonb` | Campi personalizzati del rapporto di socio |

La morosità è uno strumento, non una regola: la piattaforma propone l'elenco dei soci scaduti oltre la tolleranza; la decadenza la decide il consiglio direttivo e si registra con la delibera (stato manuale "Decaduto per morosità" e cessazione `lapse`). "Moroso" riguarda la quota associativa; le rate scadute di corsi e servizi restano un concetto separato.

**`membership_type`** · `0027` — Tipo di tessera, per entità giuridica.

| Campo | Tipo | Descrizione |
|---|---|---|
| `legal_entity_id` | `uuid` | Entità |
| `code`, `name_i18n` | `text`, `jsonb` | Codice (unico per entità) e nome (es. "Socio ordinario") |
| `period_kind` | `text` | `fixed` (periodo fisso, es. anno solare) o `rolling` (dalla data di pagamento) |
| `duration` | `interval` | Durata del periodo (es. `1 year`) |
| `fixed_start` | `text` | Inizio del periodo fisso, mese-giorno (`01-01`, `09-01`) |
| `rollover_day` | `text` | Giorno di passaggio, mese-giorno: chi si iscrive da quel giorno è coperto fino alla fine del periodo successivo (es. `10-01`) |
| `offer_id` | `uuid` | Offerta di tipo tesseramento che la vende |
| `categories` | `text[]` | Categorie di socio ammesse |
| `admission_mode` | `text` | `board_resolution` (domanda e delibera del consiglio; **predefinito** per le APS), `on_payment_with_ratification` (si diventa soci al pagamento; l'elenco dei nuovi soci da ratificare è uno strumento per il consiglio), `delegated` (ammette chi ha il permesso `membership.admit`) |

**`membership_period`** · `0027` — Periodi coperti dalla quota: lo storico degli anni si legge da qui.

| Campo | Tipo | Descrizione |
|---|---|---|
| `membership_id`, `membership_type_id` | `uuid` | Socio e tipo di tessera |
| `starts_on`, `ends_on` | `date` | Periodo coperto |
| `charge_id` | `uuid` | Addebito della quota; il pagamento crea il periodo |
| `source` | `text` | `payment`, `manual`, `import` |

**`membership_status_rule`** · `0027` — Regole di stato del socio, per entità giuridica ed eventualmente per tipo di tessera, portate dai profili e modificabili. Per ogni socio si valutano prima le regole del suo tipo di tessera, poi quelle senza tipo; la prima che corrisponde vince.

| Campo | Tipo | Descrizione |
|---|---|---|
| `legal_entity_id` | `uuid` | Entità |
| `membership_type_id` | `uuid` | Tipo di tessera; vuoto = vale per tutti i tipi |
| `code`, `label_i18n` | `text`, `jsonb` | Stato (es. `new`, `current`, `grace`, `expired`, `suspended`) |
| `start_anchor`, `end_anchor` | `text` | `application`, `admission`, `period_start`, `period_end`; `end_anchor` null = senza fine |
| `start_offset`, `end_offset` | `interval` | Scarto dall'ancora (es. `3 months` dopo l'ammissione, `5 months` dopo la fine del periodo) |
| `is_manual` | `boolean` | Assegnato solo a mano (Richiesta, Onorario, Sospeso, Recesso, Escluso, Decaduto per morosità, Deceduto, Domanda respinta, Annullato) |
| `ends_membership` | `boolean` | Lo stato manuale chiude il rapporto (`membership.ended_on`) |
| `end_reason_code` | `text` | Causale scritta in `membership.end_reason`, dall'elenco `end_reasons` |
| `counts_as_member` | `boolean` | Vale come "socio in regola" per requisiti, prezzi soci e prenotazioni |
| `can_vote` | `boolean` | Diritto di voto proposto (default: "iscritto da almeno tre mesi", art. 24 CTS salvo statuto, con la regola "Nuovo" a `false`); correggibile con motivo |
| `portal_access` | `boolean` | Accesso all'area soci |
| `card_valid` | `boolean` | Tessera del socio valida |
| `renewal_reminders` | `boolean` | Predefinito `true`; `false` = niente promemoria di rinnovo né solleciti della quota (es. stato manuale "Onorario": socio senza quota, deliberato dal consiglio) |
| `sort` | `integer` | Ordine di valutazione |

Modificare le regole richiede l'**anteprima** di chi cambia stato (quanti e chi, con lo stato prima e dopo); i cambi conseguenti si registrano con motivo "modifica della regola" e, se c'è un'assemblea convocata, la piattaforma avvisa che l'elenco degli aventi diritto al voto può cambiare.

**`membership_status_change`** · `0027` — Storico degli stati: `membership_id uuid`, `from_code`, `to_code text`, `changed_at timestamp`, `by_account_id uuid` (null = calcolo automatico), `reason text`, `ref text` (delibera).

**`affiliation_body`** · `0001` — Ente di affiliazione: `code`, `name text`, `kind text` (`fsn`, `dsa`, `eps`, `national_network`, `other`).

**`card`** · `0001` — Tessera di affiliazione FSN/EPS/rete nazionale: `person_id`, `affiliation_body_id`, `section_id`, `season_id uuid`, `card_number`, `card_type text`, `valid_from`, `valid_to date`, `insurance text`.

Nei modelli di documento (analisi §20.4.1) i segnaposto `card.number` e `card.valid_until` indicano la **tessera del socio** (numero socio da `membership`, validità dal `membership_period` in corso), non questa tabella; allo stesso modo `org.*` è l'ente che emette il documento (`legal_entity` e `branding`), non un soggetto esterno di `organization`.

**`standing_group`**, **`standing_group_membership`** · `0030` — Gruppi stabili (organico, coro, gruppo volontari).

| Campo | Tipo | Descrizione |
|---|---|---|
| `standing_group.code`, `section_id` | `text`, `uuid` | Codice e unità |
| `standing_group.name_i18n` | `jsonb` | Nome |
| `standing_group.position_list_id` | `uuid` | Elenco delle posizioni (sezioni strumentali, voci, ruoli) |
| `standing_group_membership.standing_group_id`, `person_id` | `uuid` | Gruppo e persona |
| `standing_group_membership.position` | `text` | Posizione dall'elenco |
| `standing_group_membership.valid_from`, `valid_to` | `date` | Periodo: i passaggi restano nello storico |

### 5.6 Offerte e iscrizioni

**`offer_type`** · `0024` — Tipi di offerta, portati dai profili. Nella `0024`: `code`, `name_i18n`, `delivery`, `attendance_states`, `occurrence_states` (effetti: `counts_as_held`, `generates_recovery`, `counts_as_absence`), `active`; le altre colonne arrivano con F3–F4.

| Campo | Tipo | Descrizione |
|---|---|---|
| `code`, `name_i18n` | `text`, `jsonb` | Tipo (corso, squadra, turno, gita, tesseramento, evento a biglietto…) |
| `delivery` | `text` | `group`, `individual`, `shifts`, `ticketed`, `membership`, `appointment` (servizio su appuntamento: si vende come prenotazione, §5.8) |
| `deduction_rule_code` | `text` | Regola fiscale di detrazione (`platform.tax_rule`) |
| `attendance_states` | `jsonb` | Stati delle presenze: `[ { code, label, counts_as_present, counts_as_absence } ]`; predefiniti `present`, `absent`, `justified`, `late` (es. una squadra aggiunge "infortunato", che non conta né come presenza né come assenza) |
| `occurrence_states` | `jsonb` | Stati del registro con i loro effetti (conta come svolta, genera recupero, conta come assenza). Il recupero non è uno stato: è l'origine dell'occorrenza (`occurrence.origin = recovery`) |
| `occurrence_policy` | `jsonb` | Regole del registro (analisi §15.4.1): spostamenti del maestro (preavviso minimo, approvazione `none`/`office`/`family`, finestra in giorni), lezioni extra del maestro (ammesse, prezzo predefinito) e recupero per assenza (attivo, preavviso della famiglia, massimo per periodo, scadenza, concessione a discrezione) |
| `refund_policy` | `jsonb` | Regola di rimborso proposta per ritiro e trasferimento: `mode` (`none`, `pro_rata_time` per data, `pro_rata_occurrences` per lezioni o occorrenze restanti), `unit` (`day` o `month` per `pro_rata_time`), `retention` (trattenuta: `amount` o `percent`), `outcomes` ammessi (`credit`, `bank_transfer`, `provider`), `default_outcome`, `credit_expires_after` (interval, facoltativa). Le voci con `offer_price.refundable = false` restano escluse. Il risultato è una proposta correggibile con motivo |
| `suspension_policy` | `jsonb` | Sospensione: `installments` (`shift` rate spostate dopo la ripresa, `due` dovute comunque, `reduced` con `percent`), `exclude_from` (`register`, `calls`, `group_messages`), `reasons` (elenco di opzioni), ripresa automatica alla data di fine |
| `guardian_signature_rule` | `text` | Firme dei tutori per iscrivere un minore: `one`, `one_with_declaration`, `both` (§5.3) |
| `dunning_policy` | `jsonb` | Scadenzario delle rate (forma in `legal_entity.dunning_policy`); null = eredita dall'entità |
| `account_required` | `boolean` | L'iscrizione online richiede un account (predefinito sì); con `false` basta un'email verificata con un codice. I passi dell'iscrizione derivano dall'offerta (opzioni, campi, documenti, firme, pagamento) |
| `defaults` | `jsonb` | Opzioni e testi proposti (i requisiti del tipo sono righe di `requirement_rule` con `offer_type_id`) |

Le colonne di regola (`refund_policy`, `suspension_policy`, `guardian_signature_rule`, `occurrence_states`, `occurrence_policy`, `attendance_states`, `dunning_policy`) vuote ereditano da `legal_entity.offer_defaults` (§1.2).

**`offer`** · `0001*` — Offerta (corso, squadra, turno, gita, tesseramento, evento). Rinominata da `activity` della migrazione `0001` nella migrazione `0002`; "attività" resta un'etichetta configurabile (`term_label`).

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` ✱ | `text` | Codice stabile (es. `u14-calcio-2027`) |
| `section_id`, `season_id` | `uuid` | Unità e stagione (stagione facoltativa per eventi e servizi) |
| `offer_type_id` ✱ | `uuid` | Tipo (sostituisce `kind`) |
| `name_i18n`, `description_i18n` | `jsonb` | Nome e descrizione |
| `capacity` | `integer` | Posti (null = illimitati) |
| `waitlist_enabled` | `boolean` | Lista d'attesa |
| `waitlist_offer_hours` ✱ | `integer` | Ore per accettare un posto liberato  |
| `requires_approval` | `boolean` | Approvazione manuale |
| `enrollment_windows` ✱ | `jsonb` | Finestre di iscrizione `[ { from, to, condition } ]`: la condizione (grammatica §1.1) dice a chi vale la finestra (categoria di partecipante, rinnovo, socio); senza condizione vale per tutti; senza `from` o `to` è aperta da quel lato. Vale solo online e non dipende da `starts_on`/`ends_on` |
| `hold_minutes` ✱ | `smallint` | Minuti per cui un posto resta trattenuto nel carrello (`cart_hold`); predefinito 10 |
| `staff_match_rule` ✱ | `jsonb` | Abbinamento fra un campo personalizzato dello staff e un'opzione dell'iscrizione o un valore fisso (§17.7): `{ staff_field, match: { enrollment_option } }` oppure `{ staff_field, match: { value } }` |
| `event_id` ✱ | `uuid` | Evento a cui appartiene (biglietti) |
| `participants_from` ✱ | `jsonb` | Partecipanti presi da un gruppo stabile invece che da iscrizioni (es. prove della banda) |
| `starts_on`, `ends_on` | `date` | Periodo |
| `status` | `text` | `draft`, `published`, `closed`, `archived` |
| `custom` ✱ | `jsonb` | Campi personalizzati dell'offerta |
| `refund_policy`, `suspension_policy`, `guardian_signature_rule`, `occurrence_states`, `occurrence_policy`, `attendance_states`, `dunning_policy` ✱ | `jsonb` (`text` la firma) | Sostituiscono quelle del tipo di offerta per questa offerta (null = eredita, §1.2) |
| `deleted_at`, `deleted_by_account_id` ✱ | `timestamp`, `uuid` | Cestino |
| ~~`kind`, `min_birth_year`, `max_birth_year`, `requires_membership`, `required_medical`, `enrollment_opens_at`, `enrollment_closes_at`~~ ✱ | | Sostituiti da `offer_type`, `requirement_rule`, `enrollment_windows` |

**`requirement_rule`** · `0029` — Requisiti componibili di un tipo di offerta, di un'offerta o di un tipo di rapporto.

| Campo | Tipo | Descrizione |
|---|---|---|
| `offer_type_id`, `offer_id`, `relationship_type_id` | `uuid` | Proprietario (uno solo); i requisiti del tipo valgono per tutte le sue offerte (§1.2) |
| `code`, `name_i18n` | `text`, `jsonb` | Codice e descrizione leggibile |
| `category` | `text` | Categoria di partecipante (`participant_categories`) a cui si applica; null = tutte |
| `condition` | `jsonb` | Condizione (grammatica §1.1) che deve essere vera: età o anno di nascita, classe, socio in regola, documento valido di un tipo, iscrizione a un'altra offerta o opzione, campo personalizzato |
| `severity` | `text` | Se la condizione è falsa: `info`, `warn` (**predefinito**), `approval`, `waitlist` (solo per i requisiti: l'iscrizione va in lista d'attesa), `block`. Era `on_fail` |
| `sort` | `integer` | Ordine di valutazione |

**`offer_schedule`** · `0001*` — Calendario ricorrente (ex `activity_schedule`): `offer_id uuid` ✱, `dtstart timestamp`, `duration interval`, `rrule text`, `exdates timestamp[]`, `location text` (✱ `space_id uuid`).

**`offer_staff`** · `0001*` — Staff dell'offerta (ex `activity_staff`): `offer_id` ✱, `person_id uuid`, `role text` (✱ da elenco di opzioni "Ruoli dello staff").

**`offer_option`**, **`offer_option_choice`** · `0029` — Opzioni dell'offerta e valori.

| Campo | Tipo | Descrizione |
|---|---|---|
| `offer_option.offer_id` | `uuid` | Offerta |
| `offer_option.code`, `label_i18n` | `text`, `jsonb` | Opzione (strumento, durata, turno, laboratorio, camera) |
| `offer_option.option_list_id` | `uuid` | Valori presi da un elenco di opzioni |
| `offer_option.min_choices`, `max_choices` | `smallint` | Quante scelte |
| `offer_option.constraints` | `jsonb` | Vincoli (stessa scelta su più turni, niente doppioni) |
| `offer_option.per_choice_of_option_id` | `uuid` | Opzione ripetuta per ogni scelta di un'altra (un laboratorio per ogni settimana) |
| `offer_option_choice.offer_option_id` | `uuid` | Opzione |
| `offer_option_choice.code`, `label_i18n` | `text`, `jsonb` | Valore |
| `offer_option_choice.price_cents` | `bigint` | Prezzo o supplemento; negativo = riduzione (es. mezza giornata) |
| `offer_option_choice.capacity` | `integer` | Posti propri |
| `offer_option_choice.parent_choice_id` | `uuid` | Dipendenza (laboratorio di una settimana) |

**`enrollment`** · `0001*` — Iscrizione o biglietto.

| Campo | Tipo | Descrizione |
|---|---|---|
| `offer_id` ✱, `person_id` | `uuid` | Offerta (ex `activity_id`) e partecipante |
| `status` | `text` | `pending_payment`, `pending_approval`, `pending_signature` ✱ (manca la firma del secondo tutore), `waitlisted`, `active`, `trial` ✱, `suspended` ✱, `withdrawn`, `transferred` ✱, `rejected` |
| `channel` | `text` | `online`, `desk`, `import` |
| `participant_category` ✱ | `text` | Categoria dall'elenco `participant_categories` (es. animatore, ragazzo), scelta o calcolata (§5.2); distinta dalla categoria di socio |
| `parent_enrollment_id` ✱ | `uuid` | Biglietto o iscrizione principale di un add-on (`offer_addon`) |
| `enrolled_by_account_id` | `uuid` | Chi ha iscritto |
| `expires_at` ✱ | `timestamp` | Scadenza se non pagata  |
| `custom` ✱ | `jsonb` | Risposte del modulo (campi personalizzati dell'iscrizione) |
| `waitlisted_at`, `activated_at`, `withdrawn_at` | `timestamp` | |
| `withdrawal_reason` | `text` | |
| `ended_on` ✱ | `date` | Data di efficacia del ritiro o del trasferimento: le rate non pagate che scadono dopo si annullano |
| `transferred_from_enrollment_id` ✱ | `uuid` | Iscrizione d'origine di un trasferimento (cambio di gruppo, corso o sezione) |
| `suspended_from`, `suspended_until`, `suspension_reason` ✱ | `date`, `date`, `text` | Sospensione in corso (fine facoltativa; motivo da elenco); lo storico è in `enrollment_change` |
| `deleted_at`, `deleted_by_account_id` ✱ | `timestamp`, `uuid` | Cestino |

**`enrollment_option`** · `0029` — Scelte dell'iscrizione: `enrollment_id`, `offer_option_choice_id uuid`, `quantity smallint`, `removed_at timestamp` e `enrollment_change_id uuid` (scelta tolta o aggiunta da una modifica: lo storico resta).

**`enrollment_change`** · `nuova` — Ritiro, modifica, trasferimento, sospensione o ripresa di un'iscrizione, dalla segreteria o richiesta dal portale (richiesta → approvazione).

| Campo | Tipo | Descrizione |
|---|---|---|
| `enrollment_id` | `uuid` | Iscrizione |
| `kind` | `text` | `withdrawal`, `modification` (settimane, opzione, laboratorio), `transfer`, `suspension`, `resume` |
| `status` | `text` | `requested`, `approved`, `rejected`, `applied`, `cancelled` |
| `requested_by_account_id`, `channel` | `uuid`, `text` | Chi la chiede, `portal` o `desk` |
| `effective_on`, `ends_on` | `date`, `date` | Data di efficacia; fine della sospensione (facoltativa) |
| `reason` | `text` | Motivo (da elenco per le sospensioni) |
| `changes` | `jsonb` | Scelte aggiunte e tolte, nuova offerta e nuove opzioni del trasferimento |
| `new_enrollment_id` | `uuid` | Iscrizione aperta dal trasferimento |
| `calculation` | `jsonb` | Regola di rimborso o prezzi usati e passaggi del calcolo |
| `proposed_amount_cents`, `final_amount_cents` | `bigint` | Differenza proposta e definitiva: positiva = da addebitare, negativa = a favore della famiglia |
| `override_reason` | `text` | Obbligatorio se il definitivo diverso dal proposto |
| `settlement` | `text` | Esito della differenza: `charge`, `credit`, `bank_transfer`, `provider`, `none` |
| `charge_id`, `refund_id`, `prepaid_entry_id` | `uuid` | Addebito, rimborso o credito generati |
| `decided_by_account_id`, `decided_at` | `uuid`, `timestamp` | Approvazione (`enrollment.withdraw`; `refund.approve` se esce denaro) |

Come si applica: le rate interessate non si modificano, si annullano (`installment.cancelled_at`) e se ne creano di nuove, solo al posto di quelle non pagate; le allocazioni dei pagamenti passano alle rate nuove; una rettifica (`charge_adjustment.kind` `withdrawal`, `modification`, `transfer`, `suspension`) porta il dovuto al nuovo importo. Se l'incassato supera il nuovo dovuto, l'eccedenza diventa `refund` (anche verso il credito) con un documento di storno collegato alla ricevuta. Il **trasferimento** chiude l'iscrizione (`transferred`, `ended_on`) e apre la nuova con `transferred_from_enrollment_id`; le assegnazioni e le occorrenze future passano alla nuova offerta, quelle passate restano; i requisiti della nuova offerta danno avvisi; la tessera federale della nuova sezione resta un promemoria. Il trascinamento fra gruppi apre la stessa operazione. La **sospensione** esclude dal registro, dalle convocazioni e dalle comunicazioni del gruppo nel periodo, secondo `offer_type.suspension_policy`.

**`offer_addon`** · `nuova` — Add-on (prodotti aggiuntivi venduti solo con un biglietto o un'iscrizione, nello stesso carrello, analisi §18.1): `offer_id uuid` (offerta principale), `addon_offer_id uuid` (offerta aggiuntiva, con prezzi, capienza e voce d'entrata propri), `min_quantity`, `max_quantity smallint`, `per_person boolean` (una per partecipante). Ritirare l'offerta principale propone il ritiro degli add-on.

**`quota`**, **`quota_member`** · `nuova` — Contingenti condivisi: `code`, `name text`, `capacity integer`; membri `quota_id`, `offer_id` o `offer_option_choice_id uuid`.

**`voucher`** · `nuova` — Codici: `code text`, `effect jsonb` (sconto, sblocco, riserva), `max_uses integer`, `used integer`, `valid_from`, `valid_to timestamp`, `scope jsonb` (condizione, grammatica §1.1, nel contesto dell'iscrizione o della prenotazione).

**`cart_hold`** · `nuova` — Posti trattenuti nel checkout: `offer_id`, `offer_option_choice_id uuid`, `quantity integer`, `token text`, `expires_at timestamp` (ora + `offer.hold_minutes`, o `booking_rule.params.hold_minutes` per le prenotazioni).

**`pass`**, **`pass_use`** · `nuova` — Carnet, pacchetti e abbonamenti (analisi M9, §18.1), venduti come iscrizione a un'offerta: `enrollment_id`, `person_id uuid`, `units_total integer` (ingressi; null = abbonamento a tempo), `valid_from`, `valid_to date`, `scope jsonb` (condizione, grammatica §1.1: spazi, offerte, fasce su cui vale); usi `pass_id`, `booking_id` o `occurrence_id` o `checkin_id uuid`, `units smallint`, `used_at timestamp`. Ingressi residui calcolati, non memorizzati.

### 5.7 Prezzi, addebiti, pagamenti, documenti fiscali

**`installment_plan`**, **`installment_plan_line`** · `0001*` — Piani rate.

| Campo | Tipo | Descrizione |
|---|---|---|
| `installment_plan.code` ✱, `name_i18n` | `text`, `jsonb` | Codice e nome |
| `installment_plan_line.plan_id`, `seq` | `uuid`, `smallint` | Riga |
| `installment_plan_line.due_rule` ✱ | `jsonb` | Scadenza (sostituisce `due_date`): `{ kind: fixed, date }`, `{ kind: after_enrollment, days }` oppure `{ kind: monthly, day_of_month, count }` (la riga genera `count` rate mensili che si dividono la sua quota). Le date effettive si calcolano all'iscrizione e si scrivono in `installment.due_date` |
| `installment_plan_line.share_bp` | `integer` | Quota in punti base (somma 10.000) |
| `installment_plan_line.min_amount_cents` ✱ | `bigint` | Rata generata solo sopra questa soglia |

**`offer_price`** · `0001*` — Voce di listino di un'offerta (ex `activity_price`).

| Campo | Tipo | Descrizione |
|---|---|---|
| `offer_id` ✱ | `uuid` | Offerta (ex `activity_id`) |
| `label_i18n` | `jsonb` | Nome libero (quota d'iscrizione, retta, kit, cauzione…) |
| `code` ✱ | `text` | Codice della voce, unico nell'offerta |
| `amount_cents` | `bigint` | Importo |
| `revenue_category_id` ✱ | `uuid` | Voce d'entrata dell'ente (`revenue_category`), che porta la natura dell'entrata del catalogo `platform.revenue_nature` (analisi §16.1); sostituisce l'elenco chiuso `revenue_nature` |
| `discountable` ✱ | `boolean` | Soggetta agli sconti |
| `refundable` ✱ | `boolean` | Rimborsabile in caso di ritiro; predefinito `false` per la natura `membership_fee` (quota associativa), `true` per le altre |
| `pay_what_you_want_min_cents` ✱ | `bigint` | Prezzo libero con minimo  |
| `participant_category` ✱ | `text` | Prezzo riservato a una categoria di partecipante (`participant_categories`, es. socio); nelle offerte di tesseramento è la categoria di socio scelta, che passa a `membership.category` |
| `installment_plan_id` | `uuid` | Piano rate (null = unica) |
| `mandatory` | `boolean` | Obbligatoria |
| ~~`kind`~~ ✱ | | Sostituito da `label_i18n` + `revenue_category_id` |

**`revenue_category`** · `nuova` — Voci d'entrata dell'ente, sotto-nature leggibili ("quota corso adulti", "contributo comunale sagra"): `code text`, `name_i18n jsonb`, `revenue_nature_code text` (da `platform.revenue_nature`, che fissa il trattamento fiscale), `active boolean`. Portate dai profili; le esportazioni filtrano per voce o per natura.

**`price_rule`** · `nuova` — Regole di sconto e maggiorazione.

| Campo | Tipo | Descrizione |
|---|---|---|
| `code`, `name_i18n` | `text`, `jsonb` | Codice e nome leggibile |
| `scope` | `jsonb` | Condizione (grammatica §1.1) di applicabilità: offerte, unità, tipi di offerta, voci di listino |
| `condition` | `jsonb` | Condizione (grammatica §1.1) nel contesto dell'iscrizione o della prenotazione: fratelli (dalla tutela), numero di offerte, numero di turni, codice, servizi prestati, data di iscrizione, categoria, campi personalizzati (`custom.isee_band`, `custom.resident`) |
| `effect` | `jsonb` | Si somma al prezzo (negativo = sconto): `amount`, `percent`, `free`, `amount_per_unit` con `per` (campo del catalogo che si conta), scaglioni `tiers` con `by` (§1.1), `max` (tetto dello sconto o della maggiorazione), `apply_to` (`this`, `cheapest`), oppure `formula` di prezzo (eccezione del §4.4, permesso `rate.formula`). Il risultato non scende mai sotto zero; una formula ha anteprima obbligatoria su iscrizioni d'esempio e tetto come le tariffe |
| `combinable` | `boolean` | Predefinito `true`: si somma alle altre regole. `false` = **non cumulabile** (vale per gli sconti): il sistema confronta ogni sconto non cumulabile applicabile con la somma delle regole cumulabili e applica il risultato più conveniente per chi paga; le maggiorazioni si sommano sempre. L'anteprima mostra quale regola ha vinto |
| `priority` | `integer` | Ordine di applicazione |
| `valid_from`, `valid_to` | `date` | Validità |

**`cost_center`** · `nuova` — Centro di costo: `code`, `kind text` (`section`, `event`, `project`, `fundraising`), `section_id`, `event_id uuid`, `name_i18n jsonb`, `closed_on date`.

**`charge`** · `0001*` — Addebito.

| Campo | Tipo | Descrizione |
|---|---|---|
| `legal_entity_id` | `uuid` | Entità che incassa |
| `section_id` | `uuid` | Unità (✱ `cost_center_id`) |
| `person_id` ✱ | `uuid` | A chi si riferisce; diventa facoltativa (nella `0001` è `not null`) |
| `organization_id` ✱ | `uuid` | Oppure organizzazione (servizi a terzi, prestiti, quota dell'ente socio). Vincolo `charge_party_check`: esattamente uno fra `person_id` e `organization_id`; `party_id` generata. Gli addebiti degli enti restano fuori dai solleciti automatici |
| `source` ✱ | `text` | `enrollment`, `booking`, `loan`, `practice`, `manual` (sostituisce `kind`) |
| `enrollment_id` | `uuid` | Iscrizione d'origine |
| `description` | `text` | In italiano: va sulla ricevuta |
| `description_translations` ✱ | `jsonb` | Traduzioni facoltative per i documenti plurilingui, per lingua (`{ "de": "…" }`), fra le lingue dei documenti legali dell'ente; una lingua senza traduzione stampa solo l'italiano |
| `revenue_category_id` ✱ | `uuid` | Voce d'entrata, predefinita dalla voce di listino e modificabile **fino all'emissione della ricevuta**; dopo si cambia solo con uno storno (trigger) |
| `season_id`, `fiscal_year` | `uuid`, `smallint` | Stagione ed esercizio |
| `list_amount_cents` | `bigint` | Importo di listino |
| `applied_rules` ✱ | `jsonb` | Regole di prezzo applicate |
| `enrollment_change_id` ✱ | `uuid` | Differenza nata da una modifica o da un trasferimento |
| `created_by_account_id` | `uuid` | |
| `cancelled_at`, `cancel_reason` | `timestamp`, `text` | Annullo |

**`charge_adjustment`** · `0001*` — Rettifica: `charge_id uuid`, `kind text` (`discount`, `surcharge`, `write_off`, ✱ `withdrawal`, `modification`, `transfer`, `suspension`, `late_fee` per la mora della `dunning_policy`), `amount_cents bigint` (negativo = riduzione), `reason text`, `created_by_account_id uuid`, ✱ `enrollment_change_id uuid`.

**`installment`** · `0001*` — Rata: `charge_id uuid`, `seq smallint`, `due_date date`, `amount_cents bigint`, ✱ `cancelled_at timestamp`, `cancel_reason text`, `enrollment_change_id uuid` (rata annullata da ritiro, modifica, trasferimento o sospensione; le rate si annullano e si ricreano, mai si modificano). Stato calcolato dalla vista `installment_status`. La regola dell'API diventa: somma delle rate non annullate = listino + rettifiche.

**`payment_method_setting`** · `nuova` — Metodi di pagamento offerti per entità (§10.4): `legal_entity_id uuid`, `provider text`, `methods text[]`, `is_default boolean`. Credenziali e account stanno in `integration_setting`.

**`payment`** · `0001*` — Incasso reale.

| Campo | Tipo | Descrizione |
|---|---|---|
| `legal_entity_id`, `payer_person_id` | `uuid` | Entità e pagante |
| `payer_organization_id` ✱ | `uuid` | Oppure organizzazione |
| `method` | `text` | `card`, `sepa_debit`, `bank_transfer`, `cash`, `pos`, `check`, `voucher`, `credit` ✱ (uso del credito, permesso `credit.use`), `other` |
| `amount_cents`, `fee_cents` | `bigint` | Importo e commissioni |
| `status` | `text` | `pending`, `succeeded`, `failed`, `cancelled` |
| `received_on` | `date` | Data di incasso o valuta |
| `provider` | `text` | Provider (✱ dal registro dei provider, `manual` per la segreteria) |
| `provider_ref` | `text` | Riferimento esterno; unico per provider (idempotenza) |
| `recorded_by_account_id` | `uuid` | Chi l'ha registrato |
| `note` | `text` | |

**`prepaid_account`**, **`prepaid_entry`** · `nuova` — **Credito** di una persona o di una famiglia: credito prepagato (analisi M9) e credito da rimborso sono la stessa cosa con origine diversa. Il nome delle tabelle resta quello storico.

| Campo | Tipo | Descrizione |
|---|---|---|
| `prepaid_account.person_id`, `legal_entity_id` | `uuid` | Titolare (di solito il genitore pagante) ed entità che deve il credito |
| `prepaid_account.scope` | `text` | `person` (solo per il titolare) o `family` (anche per gli addebiti dei minori di cui è tutore) |
| `prepaid_entry.prepaid_account_id` | `uuid` | Conto |
| `prepaid_entry.amount_cents` | `bigint` | Positivo = credito che entra, negativo = uso o scadenza |
| `prepaid_entry.origin` | `text` | `prepaid` (ricarica), `refund` (rimborso in credito), `transfer`, `modification`, `manual`, `import`, `use`, `expiry` |
| `prepaid_entry.payment_id`, `refund_id`, `enrollment_change_id` | `uuid` | Incasso della ricarica o pagamento con metodo `credit`; rimborso o modifica che l'ha generato |
| `prepaid_entry.expires_on` | `date` | Scadenza facoltativa dei movimenti positivi; alla scadenza un movimento `expiry` azzera il residuo |
| `prepaid_entry.at`, `note`, `created_by_account_id` | `timestamp`, `text`, `uuid` | |

Saldo calcolato dai movimenti, mai negativo (l'API blocca la riga del conto nella transazione dell'uso). Il credito si usa come metodo di pagamento (`payment.method = credit`) su addebiti futuri; uso e rimborso in credito non muovono denaro e non generano `cash_entry`.

**`refund`** · `0001*` — Rimborso: `payment_id uuid`, `amount_cents bigint`, `refunded_on date`, `provider_ref`, `reason text`, `created_by_account_id uuid`, ✱ `method text` (`provider` tramite il provider del pagamento online, `bank_transfer`, `cash`, `credit`), ✱ `enrollment_change_id uuid`, ✱ `approved_by_account_id uuid` (permesso `refund.approve`). La proposta e l'approvazione stanno in `enrollment_change`: la riga nasce solo quando il rimborso si esegue.

**`payment_allocation`** · `0001` — Ripartizione dell'incasso sulle rate: `payment_id`, `installment_id uuid`, `amount_cents bigint`. Vincolo differito sui totali.

**`document_counter`** · `0001` — Numerazione senza buchi: `legal_entity_id uuid`, `kind`, `series text`, `year smallint`, `last_number integer`.

**`fiscal_document`** · `0001*` — Ricevute, fatture, note di credito; immutabili.

| Campo | Tipo | Descrizione |
|---|---|---|
| `legal_entity_id` | `uuid` | Emittente |
| `kind` | `text` | `receipt`, `donation_receipt`, `invoice`, `credit_note`, `refund_note` ✱ (documento di storno o rimborso di una ricevuta: riduce il riepilogo per la detrazione; con la fattura elettronica si usa `credit_note`) |
| `series`, `year`, `number` | `text`, `smallint`, `integer` | Numerazione |
| `issued_on` | `date` | Data |
| `payment_id`, `related_document_id` | `uuid` | Incasso e documento stornato |
| `refund_id` ✱ | `uuid` | Rimborso documentato da `refund_note` o `credit_note` |
| `issuer`, `recipient`, `beneficiary` | `jsonb` | Copie dei dati al momento dell'emissione |
| `recipient_party_id` ✱ | `uuid` | Il destinatario in anagrafica (persona o organizzazione); vuoto nei documenti emessi prima della fase 4 |
| `lines` | `jsonb` | Righe |
| `total_cents` | `bigint` | Totale |
| `applied_rules` ✱ | `jsonb` | Regole fiscali applicate |
| `verification_code` ✱ | `text` | Codice per la verifica pubblica con QR  |
| `pdf_key`, `sdi_status` | `text` | Unici campi modificabili |

### 5.8 Risorse, pianificazione, registro

**`space`** · `nuova` — Spazio (aula, campo, sala, palestra).

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` | `text` | Codice (es. `campo-2`) |
| `section_id` | `uuid` | Unità proprietaria o che lo gestisce |
| `name_i18n` | `jsonb` | Nome |
| `parent_space_id` | `uuid` | Spazio che lo contiene (palestra intera → metà A) |
| `capacity` | `integer` | Persone |
| `party_min`, `party_max` | `integer` | Persone ammesse per prenotazione (padel 2–4); `party_max` non supera `capacity` |
| `opening_hours` | `jsonb` | Orari di apertura |
| `custom` | `jsonb` | Campi personalizzati |

**`resource_availability`** · `nuova` — Disponibilità di persone dello staff, spazi e beni prenotabili: `person_id`, `space_id` o `asset_id uuid`, `rrule text`, `dtstart timestamp`, `duration interval`, `kind text` (`available`, `unavailable`).

**`assignment`** · `nuova` — Assegnazione di un'iscrizione a staff, orario e spazio (lezioni individuali).

| Campo | Tipo | Descrizione |
|---|---|---|
| `enrollment_id` | `uuid` | Iscrizione |
| `staff_person_id` | `uuid` | Persona assegnata (maestro, allenatore) |
| `space_id` | `uuid` | Spazio |
| `dtstart`, `duration`, `rrule` | `timestamp`, `interval`, `text` | Ricorrenza |
| `valid_from`, `valid_to` | `date` | Validità: gli spostamenti restano nello storico. Cambiare l'orario fisso richiede il permesso `assignment.write` (non un ruolo nominato) |

**`occurrence`** · `nuova` — Occorrenza di lezione, allenamento, prova, turno (sostituisce `lesson`).

| Campo | Tipo | Descrizione |
|---|---|---|
| `offer_id`, `assignment_id` | `uuid` | Da quale offerta o assegnazione nasce |
| `origin` | `text` | `schedule` (generata dal calendario), `recovery` (recupero), `extra` (lezione aggiuntiva creata dal maestro, analisi §15.4.1), `appointment` (creata da una prenotazione su appuntamento) |
| `booking_id` | `uuid` | Prenotazione su appuntamento che l'ha creata: entra nel calendario dello staff, nel registro e nel riepilogo dei compensi |
| `created_by_person_id` | `uuid` | Chi ha creato una lezione `recovery` o `extra` |
| `starts_at`, `ends_at` | `timestamp` | Orario |
| `staff_person_id`, `space_id` | `uuid` | Chi e dove |
| `state` | `text` | Stato configurato nel tipo di offerta (`occurrence_states`); il recupero si indica con `origin`, non con uno stato |
| `recovers_occurrence_id` | `uuid` | Occorrenza che recupera |
| `content` | `jsonb` | Argomento, compiti, nota per la famiglia (campi attivabili) |
| `private_note` | `text` | Nota visibile solo allo staff e al responsabile |
| `locked_at` | `timestamp` | Chiusura delle modifiche (il "registro chiuso dopo N giorni" è un `consistency_check` con `enforce_on: [register]`) |
| `custom` | `jsonb` | Campi personalizzati dell'occorrenza (es. brani provati, km della trasferta) |

Vincoli `EXCLUDE` su `(staff_person_id, intervallo)` e, tramite `space_occupation`, sullo spazio.

**`attendance`** · `nuova` — Presenza: `occurrence_id`, `person_id uuid`, `status text` (codice di `attendance_states` del tipo di offerta o dell'offerta, §5.6; predefiniti `present`, `absent`, `justified`, `late`), `note text`.

**`occurrence_change_request`** · `nuova` — Spostamento di una singola lezione proposto dal maestro o in attesa di approvazione (analisi §15.4.1). Uno spostamento senza approvazione aggiorna subito l'occorrenza e resta nell'audit.

| Campo | Tipo | Descrizione |
|---|---|---|
| `occurrence_id` | `uuid` | Lezione da spostare |
| `requested_by_person_id` | `uuid` | Chi propone (di solito il maestro) |
| `proposed_slots` | `jsonb` | Uno o più orari proposti, con aula |
| `approval` | `text` | `office` (segreteria) o `family` (la famiglia sceglie un orario) |
| `status` | `text` | `pending`, `approved`, `rejected`, `expired` |
| `chosen_slot`, `decided_by_person_id`, `decided_at` | `jsonb`, `uuid`, `timestamp` | Esito |
| `expires_at` | `timestamp` | Senza risposta entro la scadenza la lezione resta all'orario originale |

**`recovery_credit`** · `nuova` — Diritto al recupero di un allievo: alimenta il contatore dei recuperi.

| Campo | Tipo | Descrizione |
|---|---|---|
| `enrollment_id` | `uuid` | Iscrizione dell'allievo |
| `source_occurrence_id` | `uuid` | Lezione che ha generato il diritto |
| `reason` | `text` | `cancelled_by_staff`, `absence_with_notice`, `granted` (concesso dal maestro): i contatori restano separati per motivo |
| `granted_by_person_id` | `uuid` | Chi l'ha concesso, per `granted` |
| `expires_on` | `date` | Scadenza; vuota per gli annullamenti del maestro, salvo regola dell'ente |
| `used_by_occurrence_id` | `uuid` | Lezione di recupero che lo consuma (unica) |
| `status` | `text` | `open`, `used`, `expired`, `void` |

**`space_occupation`** · `nuova` — Occupazione unica degli spazi: `space_id uuid`, `period tstzrange`, `source text` (`occurrence`, `booking`, `event`, `closure`), `source_id uuid`. `EXCLUDE USING gist` su spazio e periodo.

**`space_closure`** · `nuova` — Chiusure di uno spazio (festività, manutenzione, uso del Comune), origine `closure` di `space_occupation`: `space_id uuid` (vale anche per i sottospazi), `period tstzrange`, `rrule text` (chiusure ricorrenti, facoltativa), `reason_i18n jsonb`, `created_by_account_id uuid`.

**`booking`** · `nuova` — Prenotazione di risorse: uno spazio, oppure un servizio su appuntamento (staff ed eventuale spazio).

| Campo | Tipo | Descrizione |
|---|---|---|
| `space_id` | `uuid` | Spazio principale; vuoto per un appuntamento senza spazio |
| `offer_id` | `uuid` | Servizio su appuntamento (`offer_type.delivery = appointment`); null = prenotazione di uno spazio |
| `starts_at`, `ends_at` | `timestamp` | Orario |
| `person_id` | `uuid` | Prenotante (anche esterno senza account) |
| `party_size` | `integer` | Numero di persone dichiarato, fra `party_min` e `party_max` dello spazio |
| `participants_due_at` | `timestamp` | Termine per completare l'elenco dei partecipanti (`booking_participant`), calcolato dalle regole dello spazio |
| `custom` | `jsonb` | Campi personalizzati della prenotazione |
| `rate_applied` | `jsonb` | Tariffa e versione applicate, variabili usate e descrizione del calcolo |
| `status` | `text` | `held`, `confirmed`, `cancelled`, `no_show` |
| `charge_id` | `uuid` | Addebito |
| `deleted_at`, `deleted_by_account_id` | `timestamp`, `uuid` | Cestino |

Scelta: `booking.space_id` **resta** come spazio principale (compatibile con le prenotazioni di un solo spazio, il caso più frequente); `booking_resource` contiene le altre risorse.

**`booking_resource`** · `nuova` — Altre risorse di una prenotazione (persona dello staff, beni, spazi aggiuntivi): `booking_id uuid`, `resource_kind text` (`space`, `person`, `asset`), `resource_id uuid`, `period tstzrange`. Le sovrapposizioni restano vietate dai vincoli già previsti: gli spazi (principale e aggiuntivi) da `space_occupation` (origine `booking`), lo staff dall'`EXCLUDE` dell'occorrenza creata dalla prenotazione, i beni da un `EXCLUDE USING gist` su (`resource_id`, `period`) limitato a `resource_kind = 'asset'`. La disponibilità di un appuntamento è l'intersezione fra `resource_availability` dello staff adatto (`offer.staff_match_rule`, `offer_staff`) e gli spazi liberi.

**`space_rate`** · `nuova` — Tariffa di uno spazio o di un servizio su appuntamento (analisi M9, "Numero di persone e prezzo"). Ogni modifica crea una nuova versione.

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` | `text` | Codice, unico per spazio o servizio |
| `space_id`, `offer_id` | `uuid` | Spazio, oppure servizio su appuntamento (uno dei due). Uno spazio senza tariffe proprie usa quelle dello spazio padre (§1.2) |
| `condition` | `jsonb` | Condizione (grammatica §1.1) nel contesto della prenotazione: fascia, giorno, categoria del prenotante, numero di persone |
| `pricing_mode` | `text` | `per_slot`, `per_person`, `base_plus_extra`, `tiers`, `per_person_category`, `formula` |
| `params` | `jsonb` | Parametri del modo: importo, persone incluse e prezzo per persona in più, scaglioni `tiers: [ { from, to, amount } ]` con `by` (predefinito `booking.people`, §1.1), prezzi per categoria |
| `formula` | `text` | Espressione MiniJinja per `pricing_mode = formula` (es. `40 + max(0, people - 10) * 3`), valutata in modo isolato e validata al salvataggio (variabili ammesse, risultato in centesimi, mai negativo); anteprima obbligatoria, permesso `rate.formula` |
| `max_amount_cents` | `bigint` | Tetto del risultato |
| `breakdown_template` | `text` | Descrizione del calcolo per conferma e ricevuta, con segnaposto MiniJinja (`{{ hours }}`) |
| `revenue_category_id` | `uuid` | Voce d'entrata (`revenue_category`) |
| `version`, `valid_from`, `valid_to` | `integer`, `date`, `date` | Versioni: prenotazioni e addebiti tengono quella con cui sono nati |

**`booking_rule`** · `nuova` — Regole di uno spazio o di un servizio su appuntamento: `code`, `space_id` o `offer_id` (uno spazio senza regola propria usa quella dello spazio padre, §1.2), `params jsonb` (`hold_minutes` posto trattenuto durante il pagamento, predefinito 10; anticipo, durata, passo degli orari, risorse richieste per gli appuntamenti: staff obbligatorio, spazi ammessi e se obbligatori, cancellazione, limiti, termine per cambiare il numero di persone, rimborso per chi manca; elenco dei partecipanti: `mode` `none`/`optional`/`required`, termine per completarlo, annullo se incompleto, dati richiesti per partecipante, mesi di conservazione dei dati dei non soci, entro `platform.retention_limit`).

**`booking_participant`** · `nuova` — Partecipante a una prenotazione (analisi M9, "Partecipanti e campi personalizzati"); sostituisce il vecchio `booking.participants jsonb`.

| Campo | Tipo | Descrizione |
|---|---|---|
| `booking_id` | `uuid` | Prenotazione |
| `first_name`, `last_name` | `text` | Sempre richiesti |
| `person_id` | `uuid` | Socio riconosciuto (numero di tessera o scelta fra i soci); null = non socio |
| `contact` | `jsonb` | Dati facoltativi attivati dallo spazio: data di nascita, email, telefono, codice fiscale |
| `custom` | `jsonb` | Campi personalizzati del partecipante |
| `share_charge_id` | `uuid` | Addebito della sua parte, con la quota divisa |
| `checked_in_at` | `timestamp` | Presenza all'ingresso |
| `purge_after` | `date` | Data di cancellazione dei dati per i non soci; resta la sola riga anonima per il conteggio |

Il numero di righe non supera `booking.party_size`; aggiungere una riga oltre il numero aggiorna `party_size` e il prezzo, se ancora entro il termine e il massimo dello spazio.

### 5.9 Eventi e richieste di disponibilità

**`event`** · `nuova` — Evento contenitore.

| Campo | Tipo | Descrizione |
|---|---|---|
| `code`, `section_id` | `text`, `uuid` | Codice e unità organizzatrice |
| `name_i18n`, `description_i18n` | `jsonb` | |
| `client_organization_id` | `uuid` | Committente, se richiesto da terzi |
| `practice_id` | `uuid` | Pratica collegata (servizio, patrocinio) |
| `status` | `text` | `draft`, `published`, `done`, `cancelled` |
| `custom` | `jsonb` | Campi personalizzati |

**`event_date`** · `nuova` — Date: `event_id uuid`, `starts_at`, `ends_at timestamp`, `space_id uuid`, `address text`.

**`event_partner`** · `nuova` — Partner: `event_id`, `organization_id uuid`, `tasks text`.

**`checkin_list`**, **`checkin`** · `nuova` — Liste di accesso (`code`, `event_id`, `name`, `offer_ids uuid[]`, `allow_offline boolean`) e passaggi (`checkin_list_id`, `enrollment_id uuid`, `at timestamp`, `direction text`, `by_account_id uuid`, `checkin_access_id uuid`, ✱ `device_id uuid`, `synced_at timestamp`: null per i passaggi registrati online; `conflict text`: `duplicate` se lo stesso biglietto è passato da due dispositivi offline, segnalato e non annullato).

**`checkin_device`** · `nuova` — Check-in offline (analisi §18.1): dispositivo che scarica la lista per lavorare senza rete. `checkin_list_id`, `checkin_access_id uuid`, `label text`, `snapshot_at timestamp` (copia della lista con i codici dei biglietti firmati, senza altri dati personali), `last_sync_at timestamp`, `revoked_at timestamp`. I passaggi offline si caricano alla riconnessione con l'istante originale.

**`checkin_access`** · `nuova` — Accesso temporaneo dello staff degli eventi, solo check-in, senza account: `checkin_list_id uuid`, `label text` (es. "Cassa ingresso nord"), `code_hash bytea` (link o codice salvato solo come hash), `valid_from`, `valid_until timestamp`, `created_by_account_id uuid`, `revoked_at timestamp`.

**`competition_result`** · `nuova` · tolte le gare il 5/11/2026 (migrazione `0160_via_le_gare.sql`): si gestiscono a mano — Risultati delle gare (analisi M10): `offer_id uuid` (squadra), `event_id uuid` (facoltativo), `competition text`, `played_at timestamp`, `opponent text`, `home boolean`, `score_for`, `score_against integer`, `note text`, `published boolean`. La classifica minima si calcola dai risultati della stessa competizione.

**`availability_request`** · `nuova` — Richiesta a un gruppo di persone.

| Campo | Tipo | Descrizione |
|---|---|---|
| `kind` | `text` | `call` (convocazione), `shifts` (turni), `poll` (sondaggio) |
| `title_i18n`, `body_i18n` | `jsonb` | Testo |
| `segment_id`, `condition` | `uuid`, `jsonb` | Destinatari: un segmento salvato oppure una condizione (grammatica §1.1, contesto persona: gruppo stabile, posizione, rapporto, iscritti a un'offerta, tutori degli iscritti) |
| `event_id`, `occurrence_id` | `uuid` | Collegamento |
| `closes_at` | `timestamp` | Scadenza |
| `one_answer_per_person` | `boolean` | |

**`availability_slot`** · `nuova` — Fasce o opzioni: `request_id uuid`, `label_i18n jsonb`, `starts_at`, `ends_at timestamp`, `role text`, `seats integer`.

**`availability_response`** · `nuova` — Risposte: `request_id`, `slot_id`, `person_id uuid`, `answer text` (`yes`, `no`, `maybe`, scelta), `note text`.

### 5.10 Inventario e prestiti

**`asset_category`** · `nuova` — Categoria di bene: `code`, `name_i18n jsonb`, `mode text` (`item` singolo, `stock` a quantità), `custom_field_group_id uuid`, `variant_option_list_id uuid` (per `stock`: elenco di opzioni delle varianti, es. taglie).

**`asset`** · `nuova` — Bene singolo.

| Campo | Tipo | Descrizione |
|---|---|---|
| `asset_category_id`, `section_id` | `uuid` | Categoria e unità proprietaria |
| `code` | `text` | Codice d'inventario (anche nel QR) |
| `serial_number` | `text` | Matricola |
| `location` | `text` | Ubicazione |
| `status` | `text` | Codice dell'elenco `asset_statuses` (§5.2); il comportamento viene da `attrs.behavior`: `available`, `on_loan`, `repair`, `lost`, `retired` |
| `condition` | `text` | Codice dell'elenco `asset_conditions` (predefiniti `new`, `good`, `to_check`, `damaged`) |
| `acquisition` | `jsonb` | Provenienza: acquisto (fornitore, data, valore), donazione, contributo |
| `custom` | `jsonb` | Marca, modello, taglia, tipo di strumento… |
| `disposed_on`, `disposal_reason` | `date`, `text` | Dismissione |

**`asset_stock`** · `nuova` — Articolo a quantità: `asset_category_id uuid`, `variant text` (codice dall'elenco delle varianti della categoria, es. taglia 48), `quantity_total`, `quantity_available integer`.

**`asset_maintenance`** · `nuova` — `asset_id uuid`, `done_on date`, `provider text`, `cost_cents bigint`, `outcome text`, `next_due date`.

**`asset_loan`** · `nuova` — Consegna.

| Campo | Tipo | Descrizione |
|---|---|---|
| `asset_id` o `asset_stock_id` + `quantity` | `uuid`, `integer` | Cosa |
| `person_id` o `organization_id` | `uuid` | A chi |
| `kind` | `text` | Codice dell'elenco `loan_kinds` con `attrs.behavior`: `endowment`, `free_loan`, `rental`, `temporary` |
| `enrollment_id` | `uuid` | Iscrizione da cui nasce il noleggio |
| `period` | `daterange` | Dal–al previsto; `EXCLUDE` per lo stesso bene |
| `returned_on` | `date` | Restituzione effettiva |
| `condition_out`, `condition_in` | `text` | Condizione (elenco `asset_conditions`) |
| `custom` | `jsonb` | Campi personalizzati della consegna |
| `accessories` | `jsonb` | Accessori consegnati e rientrati |
| `deposit_charge_id` | `uuid` | Cauzione (addebito con natura "deposito cauzionale") |

Il **kit compreso nell'iscrizione** (maglia, borsa) non ha una tabella propria: è un `asset_loan` di tipo `endowment` da un `asset_stock` (variante = taglia), collegato all'`enrollment_id`; "consegnato" = consegna registrata.

**`inventory_session`**, **`inventory_check`** · `nuova` — Inventario periodico: giro di inventario (`location`, `started_at`, `closed_at`, `by_account_id`) e verifiche (`session_id`, `asset_id`, `result text`: `found`, `missing`, `changed`, `unregistered`).

### 5.11 Governance

**`body_type`** · `nuova` — Catalogo dei tipi di organo, portato dai profili (sostituisce `body.kind` fisso): `code text` (`assembly`, `board`, `control`, `auditor`, `technical_committee`…), `name_i18n jsonb`, `passes_resolutions boolean` (delibera, con numerazione), `keeps_legal_book boolean` (tiene un libro di legge: verbali di assemblea o del consiglio), `uses_quorum boolean`, `members_from text` (`members` soci con diritto di voto, `offices` titolari delle cariche).

**`body`** · `nuova` — Organo: `code`, `legal_entity_id uuid`, `body_type_id uuid` (sostituisce `kind`), `name_i18n jsonb`, `quorum_rule jsonb`, `max_proxies_per_person smallint` (limite di deleghe dello statuto, vale anche nel voto online), `remote_meetings_allowed boolean` (lo statuto ammette l'adunanza a distanza).

Formato di `quorum_rule` (parametri, non condizioni):

```json
{ "constitutive": { "first_call":  { "share": 0.5, "more_than": true, "of": "members" },
                    "second_call": { "share": 0, "of": "members" } },
  "deliberative": { "share": 0.5, "more_than": true, "of": "votes_cast" },
  "count_proxies": true }
```

`of`: `members` (aventi diritto), `present` (presenti), `votes_cast` (voti espressi, senza astenuti); `share` frazione richiesta; `more_than: true` = più della frazione (metà più uno), altrimenti almeno; `second_call` null = nessuna seconda convocazione; `count_proxies` = le deleghe contano per il quorum. Maggioranze speciali (modifiche dello statuto, scioglimento) come `deliberative` sul singolo punto (`agenda_item.quorum_rule`, facoltativa). La piattaforma calcola e propone l'esito, il presidente lo conferma.

**`office`** · `nuova` — Carica.

| Campo | Tipo | Descrizione |
|---|---|---|
| `body_id`, `person_id` | `uuid` | Organo e persona |
| `role` | `text` | Da elenco (presidente, vicepresidente, consigliere, tesoriere…) |
| `appointed_by_resolution_id` | `uuid` | Delibera di nomina |
| `runts_notified_on` | `date` | Comunicazione al RUNTS |
| `term_ends_on` | `date` | Scadenza del mandato |
| `ended_on`, `end_reason` | `date`, `text` | Fine effettiva e causa |
| `compensation_cents` | `bigint` | Compenso annuo (trasparenza) |
| `custom` | `jsonb` | Campi personalizzati della carica (es. deleghe operative) |

Una carica può concedere ruoli che scadono con il mandato (`role_assignment.office_id`, §5.4).

**`meeting`** · `nuova` — Adunanza: `body_id uuid`, `convened_at`, `held_at timestamp`, `place text`, `mode text` (`in_person`, `remote`, `mixed`), `video_url text` (collegamento esterno), `convocation jsonb` (modalità usate: email, affissione con data e luogo, posta; le lettere sono `message` con canale `post`), `quorum_reached boolean`, `minutes_document_id uuid`. Il verbale riporta modalità e presenti.

**`agenda_item`** · `nuova` — Punto all'ordine del giorno: `meeting_id uuid`, `seq smallint`, `title text`, `rapporteur_person_id uuid`, `quorum_rule jsonb` (maggioranza speciale, facoltativa), `outcome text`, `postponed_to_meeting_id uuid`.

**`meeting_attendance`**, **`proxy`** · `nuova` — Presenze (`meeting_id`, `person_id`, `status text`: presente, assente giustificato, assente; `mode text`: `in_person`, `remote`; `joined_at timestamp` per le presenze da remoto) e deleghe (`meeting_id`, `delegator_person_id`, `delegate_person_id`, `as_guardian boolean`).

**`resolution`** · `nuova` — Delibera.

| Campo | Tipo | Descrizione |
|---|---|---|
| `meeting_id` | `uuid` | Adunanza |
| `year`, `number` | `smallint`, `integer` | Numerazione per anno e organo |
| `text` | `text` | Testo |
| `votes_for`, `votes_against`, `abstentions` | `integer` | Voti |
| `subject_table`, `subject_id` | `text`, `uuid` | Oggetto collegato (ammissione, spesa, nomina) |

**`ballot`** · `nuova` — Votazione palese o segreta (analisi M13), online, in presenza o mista.

| Campo | Tipo | Descrizione |
|---|---|---|
| `meeting_id`, `agenda_item_id` | `uuid` | Adunanza e punto all'ordine del giorno |
| `question` | `text` | Testo |
| `options` | `jsonb` | Scelte o candidati |
| `secret` | `boolean` | Voto segreto (elezioni delle cariche e dove lo statuto lo chiede) |
| `mode` | `text` | `online`, `in_person`, `mixed` |
| `min_choices`, `max_choices` | `smallint` | Scelta multipla fino a N candidati |
| `allow_blank` | `boolean` | Scheda bianca ammessa |
| `opens_at`, `closes_at` | `timestamp` | Apertura e chiusura |
| `status` | `text` | `draft`, `open`, `closed`, `published` |
| `paper_tally` | `jsonb` | Voto in presenza: solo i totali dello spoglio (per scelta, bianche, nulle, schede), con chi li ha registrati |
| `results` | `jsonb` | Risultati calcolati alla chiusura (online + spoglio); prima della chiusura l'API non li restituisce |

**`ballot_voter`** · `nuova` — **Chi ha votato**: `ballot_id`, `person_id uuid`, `proxy_for_person_id uuid` (delega, entro `body.max_proxies_per_person`), `channel text` (`online`, `in_person`), `voted_at timestamp`; unico per votazione e persona rappresentata.

**`ballot_token`** · `nuova` — Token monouso del voto segreto: `ballot_id uuid`, `token_hash bytea` (unico), `used_at timestamp`. Nessun riferimento alla persona.

**`vote`** · `nuova` — **Cosa si è votato**: `ballot_id uuid`, `choices text[]` (fino a `max_choices`), `kind text` (`valid`, `blank`, `null`), `person_id uuid` solo se il voto non è segreto.

Voto segreto: in una transazione l'API registra il votante in `ballot_voter` e gli consegna un token; il voto arriva con il token, che si marca usato, e si scrive in `vote` senza persona, senza token e senza istante. Per i voti segreti `vote.id` è `gen_random_uuid()` e non `uuidv7()` (che conterrebbe l'ora) e la tabella non ha `created_at`; l'audit registra che la persona ha votato, mai la scelta. Rischio residuo dichiarato: chi amministra il database e ne legge i log di basso livello potrebbe correlare l'ordine di scrittura.

**`project`** · `0008` — Progetto dell'ente: `name text`, `description text`, `archived_at timestamp` (archiviato: le sue cose da fare si leggono soltanto), `created_by_account_id uuid`. Alla creazione copia gli stati predefiniti dell'ente. `color text` (`#rrggbb` minuscolo, `project_color_check`) e `icon text` (un nome della selezione `ICONS` di `src/actions/project_avatar.rs`) per l'avatar, con l'immagine in `media` (`project`·`avatar`).

**`task_status`** · `0008` — Stato delle cose da fare: `project_id uuid` (vuoto: gli stati predefiniti dell'ente, per le cose senza progetto), `name text` (unico nel progetto senza distinzione di maiuscole), `category text` (`open`, `waiting`, `closed`), `position integer`.

**`task`** · `0008` — Cosa da fare, di un progetto o della lista dell'ente: `project_id uuid`, `title text`, `description text`, `status_id uuid` (uno stato del suo progetto), `due_on date`, `position integer` (ordine nella colonna), `closed_at timestamp` e `closed_by_person_id uuid` (impostati entrando in uno stato `closed`, conservati restandoci, tolti uscendone), `created_by_account_id uuid`.

**`task_assignee`**, **`task_contact`** · `0008` — Chi se ne occupa (`task_id`, `person_id`, unici per cosa da fare) e i contatti citati con il `@` (`task_id`, `person_id` oppure `organization_id`). Gli allegati sono in `media` (collezione `task`·`files`). Chi è assegnato vede e modifica la cosa da fare, con i recapiti dei contatti citati, anche senza `project.read` né `person.read`.

**`media`** · `0010` — Allegati e immagini dei modelli, una riga per file, alla maniera di spatie/laravel-medialibrary: `model_type` e `model_id` del proprietario (senza chiave esterna: le righe le toglie il trigger `media_owner_deleted` quando si cancella il proprietario), `collection`, `file_name`, `content_type`, `size_bytes` (nulla nei giustificativi delle spese caricati prima di `media`) e `sha256` (nulla anche nei file di beni e cose da fare copiati dalle tabelle vecchie), `encrypted` (seconda cifratura dei documenti particolari), `custom_properties jsonb` (oggetto, `{}` se vuoto; la copia della foto in una fusione ha `merge_id`), `path` sul disco dell'ente, `uploaded_by_account_id`, `created_at`. Collezioni ammesse (`media_collection_check`): `person_document`·`file`, `asset`·`files`, `expense`·`attachment`, `task`·`files`, `project`·`avatar`, `party`·`photo` (la foto di persone e organizzazioni, dalla fase 4); tutte tranne `files` tengono un file solo (`media_single_key`, indice unico parziale). Fuori dall'audit; i file senza riga più vecchi di un giorno li toglie il lavoro notturno `media-orfani`.

### 5.12 Staff, compensi, volontari, safeguarding

**`engagement`** · `nuova` — Incarico o contratto.

| Campo | Tipo | Descrizione |
|---|---|---|
| `person_id`, `section_id` | `uuid` | Persona e unità |
| `classification` | `text` | Inquadramento (volontario, lavoro sportivo, occasionale, dipendente, P.IVA), con le soglie come promemoria |
| `role` | `text` | Da elenco "Ruoli dello staff" |
| `valid_from`, `valid_to` | `date` | Periodo |
| `rate` | `jsonb` | Compenso orario, per lezione o forfettario |
| `letter_document_id` | `uuid` | Lettera d'incarico generata |
| `rasd_notified_on` | `date` | Comunicazione al registro sportivo, se dovuta (anche su `card` e `offer`, `0116`; `offer.rasd_activity jsonb` ha i dati sportivi dell'attività) |

**`injury`** · `0117` — Registro infortuni: `person_id`, `occurred_on date`, `occurred_time text`, `occurrence_id` e `offer_id` facoltativi, `place`, `description text`, `insurance_policy_id`, `claim_status`, `claimed_on date`, `claim_number`, `note`. Dati sanitari: permesso `injury.manage`, allegati cifrati (raccolta `infortuni`), cancellati con l'anonimizzazione.

**`compensation`** · `nuova` — Compenso di un periodo: `engagement_id uuid`, `period_start`, `period_end date`, `units numeric` (ore o lezioni dal registro), `amount_cents bigint`, `payout_batch_id uuid`.

**`payout_batch`** · `nuova` — Distinta SEPA: `legal_entity_id uuid`, `created_on date`, `file_key text`, `status text`.

**`payee_bank_account`** · `nuova` — IBAN del collaboratore.

| Campo | Tipo | Descrizione |
|---|---|---|
| `person_id` | `uuid` | Collaboratore |
| `iban_enc` | `bytea` | IBAN cifrato con la chiave dell'ente |
| `iban_last4` | `text` | Ultime 4 cifre in chiaro |
| `holder_name` | `text` | Intestatario |
| `valid_from`, `valid_to` | `date` | Un solo conto valido per volta |
| `entered_by_account_id` | `uuid` | Chi l'ha inserito |
| `verified_by_account_id`, `verified_at` | `uuid`, `timestamp` | Verifica del tesoriere |

**`expense_claim`** · `nuova` — Rimborso spese: `person_id uuid`, `kind text` (`documented`, `self_certified`), `amount_cents bigint`, `incurred_on date`, `status text`, `approved_by_account_id uuid`.

**`insurance_policy`** · `nuova` — Polizza: `legal_entity_id uuid`, `insurer text`, `number text`, `covers text[]` (volontari, soci, attività), `valid_from`, `valid_to date`, `attachment_id uuid`.

**`safeguarding_report`** · `nuova` — Segnalazioni riservate di safeguarding (analisi M11): `legal_entity_id uuid`, `submitted_at timestamp`, `reporter_person_id uuid` (null = anonima), `body_enc bytea` (testo cifrato), `status text` (`received`, `in_progress`, `closed`), `handled_by_person_id uuid`. Leggibile solo dal responsabile della protezione (permesso `safeguarding_report.read`, assegnabile solo a lui): esclusa da ricerche, esportazioni e impersonazione; ogni lettura nell'audit.

### 5.13 Contabilità e pratiche

**`financial_statement`** · `0115` — Ciò che si scrive a mano in un rendiconto composto dalla prima nota: `kind` (modello D, 5 per mille, raccolta fondi), `year` o `cost_center_id`, `data jsonb`. Gli importi non si copiano: si ricalcolano. La voce del modello sta sul tag (`tag.report_line`).

Contabilità semplificata (analisi M12): niente piano dei conti obbligatorio, niente calcolo dell'IVA. L'ente classifica i movimenti con **tag** e centri di costo (`cost_center`, §5.7), tiene i saldi dei conti di cassa e banca e consegna al commercialista un'esportazione Excel (modello d'esempio nel §5.2, `export_template`).

**`tag`** · `nuova` — Etichette create dall'ente (es. "Sagra 2027", "5×1000", "Scuola di musica"): `code`, `legal_entity_id uuid` (null = tutto l'ente), `name text`, `color text`, `applies_to text[]` (`payment`, `refund`, `expense`, `expense_claim`, `compensation`, `cash_entry`), `archived_at timestamp`. Gestite con il permesso `tag.manage`.

**`tag_link`** · `nuova` — Tag assegnati, anche in blocco dagli elenchi: `tag_id uuid`, `entity text` (fra quelle di `tag.applies_to`), `entity_id uuid`; unico su (`tag_id`, `entity`, `entity_id`).

**`cash_account`** · `nuova` — Conti di cassa e banca dell'ente (generalizza `bank_account`): `code`, `legal_entity_id uuid`, `kind text` (`cash`, `bank`), `name text`, `iban_enc bytea` (solo banca), `active boolean`.

**`cash_account_opening`** · `nuova` — Saldo iniziale di un conto per esercizio: `cash_account_id uuid`, `fiscal_year smallint` (unico per conto), `opening_cents bigint`, `set_by_account_id uuid`.

**`cash_transfer`** · `nuova` — Giroconto fra due conti (versamento dei contanti in banca, prelievo): `legal_entity_id`, `from_cash_account_id`, `to_cash_account_id uuid`, `amount_cents bigint`, `transferred_on date`, `note text`, `created_by_account_id uuid`. Genera due movimenti di segno opposto in `cash_entry`, esclusi dai totali di entrate e uscite.

**`cash_entry`** · `nuova` — Movimento di cassa o banca (prima nota): `legal_entity_id`, `cash_account_id uuid`, `entry_date date`, `amount_cents bigint` (positivo entrata, negativo uscita), `revenue_category_id uuid` (dall'origine, o scelta per i movimenti a mano), `cost_center_id uuid`, `source_table text` (`payment`, `refund`, `expense`, `expense_claim`, `compensation`, `cash_transfer`, oppure null per i movimenti inseriti a mano; esclusi pagamenti e rimborsi con metodo `credit`, che non muovono denaro), `source_id uuid`, `description text`. I tag sono quelli della riga d'origine; i movimenti a mano hanno i propri. Saldo di un conto = saldo iniziale dell'esercizio + movimenti. Lettura con il permesso `movement.read`.

**`expense`** · `nuova` — Spesa: `legal_entity_id`, `person_id`/`organization_id uuid` (fornitore in anagrafica, al più uno; `party_id` generata), `amount_cents bigint`, `paid_on date`, `cash_account_id`, `cost_center_id`, `attachment_id uuid`, `description text`.

**`bank_statement_line`** · `nuova` — Righe importate dall'estratto conto: `cash_account_id uuid`, `booked_on date`, `amount_cents bigint`, `description text`, `matched_payment_id uuid`.

**`cash_closure`** · `nuova` — Chiusura di cassa: `legal_entity_id`, `cash_account_id uuid`, `closed_on date`, `operator_account_id uuid`, `expected_cents`, `counted_cents bigint`, `note text`.

**`practice_type`**, **`practice`** · `nuova` — Pratiche generiche (servizi richiesti da terzi, sponsor, patrocini, contributi, concessioni).

| Campo | Tipo | Descrizione |
|---|---|---|
| `practice_type.code`, `name_i18n` | `text`, `jsonb` | Tipo |
| `practice_type.states` | `jsonb` | Stati in ordine (es. richiesto → confermato → svolto → incassato) |
| `practice_type.custom_field_group_id` | `uuid` | Campi propri (SIAE, trasporto, contropartita…) |
| `practice.practice_type_id` | `uuid` | Tipo |
| `practice.person_id`, `practice.organization_id` | `uuid` | Controparte (committente, sponsor, ente pubblico, anche una persona), al più una; `party_id` generata |
| `practice.title` | `text` | Oggetto |
| `practice.state` | `text` | Stato corrente |
| `practice.amount_cents` | `bigint` | Importo concordato |
| `practice.due_on` | `date` | Scadenza |
| `practice.event_id` | `uuid` | Evento collegato |
| `practice.custom` | `jsonb` | Valori dei campi propri |

### 5.14 Documenti, consensi, richieste, comunicazioni

**`attachment`** · `nuova` — Allegato generico: `owner_table text`, `owner_id uuid`, `file_key text`, `file_name text`, `content_type text`, `privacy_class text`, `uploaded_by_account_id uuid`.

**`notice`** · `0001*` — Informative e dichiarazioni versionate per lingua.

| Campo | Tipo | Descrizione |
|---|---|---|
| `legal_entity_id` | `uuid` | Entità |
| `code` ✱ | `text` | Codice dell'informativa (le versioni e le lingue condividono il codice) |
| `purpose` ✱ | `text` | Scopo configurabile (privacy, immagini, regolamento, esonero, autorizzazione minori, statuto…) (sostituisce `kind`) |
| `mandatory` ✱ | `boolean` | Obbligatoria per procedere |
| `for_minors` ✱ | `boolean` | Da far accettare al tutore |
| `guardian_signature_rule` ✱ | `text` | `one`, `one_with_declaration`, `both`: quanti tutori devono accettare (§5.3, `guardian_signature`) |
| `self_consent_min_age` ✱ | `smallint` | Età da cui il minore accetta da sé (14 per i consensi digitali); null = sempre il tutore |
| `version`, `locale` | `text` | Versione e lingua |
| `title`, `body` | `text` | Testo |
| `published_at`, `retired_at` | `timestamp` | Validità |

**`consent`** · `0001` — Consenso, solo inserimenti: `person_id`, `notice_id uuid`, `granted boolean`, `recorded_at timestamp`, `given_by_account_id uuid`, `channel text`, `ip inet`, `user_agent text`.

**`data_review_request`** · `0140` — Richiesta della segreteria di rivedere i dati dal portale: `person_id`, `reason` (1–1000 caratteri), `created_by_account_id`, `created_at`, `completed_at`, `completed_by_account_id`. Al più una aperta per persona (indice parziale `data_review_request_open_key` su `completed_at is null`); si chiude quando chi accede conferma in `/portale/revisione`. Si crea dalla scheda o in blocco (`persons.request_review`, che salta chi nessuno vede nel portale).

**`document_template`** · `0021` — Modelli di documento (analisi §20.4). Nella `0021`: `code`, `kind` (per ora `receipt`, `membership_card`, `ticket`, `letter`), `version`, `locale`, `name`, `paper`, `html` (con il suo `<style>`: niente colonna `css` separata), `created_by_account_id`; ogni riga è una versione e non si modifica (trigger `frozen`). Le altre colonne arrivano con carta intestata ed editor visivo.

| Campo | Tipo | Descrizione |
|---|---|---|
| `code` | `text` | Codice (le versioni e le lingue condividono il codice) |
| `kind` | `text` | `letterhead`, `receipt`, `refund_note`, `invoice`, `enrollment_form`, `contract`, `letter`, `certificate`, `minutes`, `ticket`, `membership_card`, `labels`, `email_layout` |
| `legal_entity_id`, `section_id` | `uuid` | Ente o unità a cui appartiene (null = tutto l'ente) |
| `locale` | `text` | Lingua; i documenti legali (ricevute, informative, moduli) hanno sempre l'italiano e, se attivate, le altre lingue dell'ente nello stesso documento |
| `version` | `integer` | Versione; i documenti emessi conservano quella usata |
| `paper` | `text` | Formato (`a4`, `a6`, `ticket`, `cr80` per la tessera, foglio di etichette) |
| `layout` | `jsonb` | Blocchi dell'editor visivo (testo con segnaposto, immagini, QR, tabelle, condizioni) |
| `html` | `text` | Modello HTML nel linguaggio dei modelli MiniJinja (`{{ person.first_name }}`, `{% if … %}`, `{% for … %}`, filtri come `{{ amount \| currency }}`); QR, foto, logo e simili come `<img src="{{ qr.verification }}" alt="…">` (analisi §20.4.1); generato dall'editor visivo o scritto a mano. Il PDF si genera da HTML e CSS con Chromium in un servizio isolato |
| `css` | `text` | Foglio di stile, con `@page` per formato e margini |
| `edit_mode` | `text` | `visual` o `code` (ultima modalità usata); la modalità codice richiede il permesso `template.code` |
| `locked_fields` | `text[]` | Campi obbligatori per legge che il layout non può togliere |
| `letterhead_id` | `uuid` | Carta intestata da applicare |
| `guardian_signature_rule` | `text` | Per i documenti da firmare per un minore: `one`, `one_with_declaration`, `both` |
| `active` | `boolean` | Pubblicato |

**`issued_document`** · `0021` — Documento generato non fiscale. Nella `0021`: `document_template_id` (la versione), `person_id`, `data jsonb` (dati fissati all'emissione: il PDF si ricompone identico, `pdf_key` arriva con l'archivio dei file), `verification_code`, `issued_at`, `issued_by_account_id`.

| Campo | Tipo | Descrizione |
|---|---|---|
| `document_template_id` | `uuid` | Modello e versione |
| `subject_table`, `subject_id` | `text`, `uuid` | Oggetto (iscrizione, consegna, incarico, attestato) |
| `person_id` | `uuid` | Destinatario |
| `pdf_key` | `text` | File |
| `status` | `text` | `issued`, `sent`, `signed_received` |
| `signed_received_at` | `timestamp` | Copia firmata ricevuta |
| `verification_code` | `text` | Verifica pubblica con QR  |

**`document_ack`** · `nuova` — Presa visione: `issued_document_id` o `notice_id uuid`, `person_id uuid`, `acknowledged_at timestamp`, `method text`.

**`request_type`**, **`request`** · `nuova` — Richieste dal portale (attestati, strumenti, giustificazioni).

| Campo | Tipo | Descrizione |
|---|---|---|
| `request_type.code`, `name_i18n` | `text`, `jsonb` | Tipo |
| `request_type.custom_field_group_id` | `uuid` | Modulo della richiesta |
| `request_type.approver_roles` | `text[]` | Chi approva |
| `request_type.output_template_id` | `uuid` | Documento generato all'approvazione |
| `request.request_type_id`, `person_id` | `uuid` | Tipo e richiedente |
| `request.status` | `text` | `submitted`, `approved`, `rejected`, `done` |
| `request.decision_note` | `text` | Motivazione |
| `request.custom` | `jsonb` | Dati del modulo |

**`message_template`** · `nuova` — Modelli di comunicazione: `code`, `trigger text` (evento di dominio o tipo di avviso), `category text` (`service`, `newsletter`), `channel text`, `locale text`, `subject`, `body text` (MiniJinja, come i documenti), `offer_id uuid` (testo specifico per offerta).

**`message`** · `0001*` — Comunicazione inviata, su qualsiasi canale: è lo storico comunicazioni della persona.

| Campo | Tipo | Descrizione |
|---|---|---|
| `person_id` | `uuid` | Destinatario |
| `channel` ✱ | `text` | `email`, `sms`, `push`, `telegram`, `post` (lettera stampata, es. convocazione ai soci senza email) |
| `category` ✱ | `text` | `service` (sempre inviato) o `newsletter` (promozioni: link di disiscrizione e intestazioni `List-Unsubscribe` e `List-Unsubscribe-Post` per la disiscrizione con un clic) |
| `notification_id` ✱ | `uuid` | Avviso del centro notifiche che il messaggio consegna, anche come riepilogo giornaliero |
| `recipient` ✱ | `text` | Indirizzo email, numero E.164, id della sottoscrizione push o della chat (sostituisce `to_email`) |
| `template`, `locale` | `text` | Modello e lingua |
| `subject` | `text` | Oggetto (solo email) |
| `payload` | `jsonb` | Dati usati |
| `status` | `text` | Stato dell'invio |
| `queued_at`, `sent_at` | `timestamp` | |
| `provider_ref`, `error` | `text` | Riferimento del provider ed errore |
| `bounce_kind`, `bounced_at` ✱ | `text`, `timestamp` | Rimbalzo `soft` (nuovo tentativo) o `hard` (aggiorna `person.email_status`) |
| `complained_at` ✱ | `timestamp` | Segnalazione di spam: disiscrizione dai messaggi `newsletter` |
| `cost_cents` ✱ | `bigint` | Costo dell'SMS, scalato da `platform.sms_credit_entry` |

**`push_subscription`** · `nuova` — Iscrizioni alle notifiche push (PWA): `account_id uuid`, `endpoint text` (unico), `keys jsonb` (`p256dh`, `auth`), `user_agent text`, `last_success_at`, `disabled_at timestamp`.

**`messaging_link`** · `nuova` — Collegamento di un account a un canale di messaggistica: `account_id uuid`, `channel text` (`telegram`), `address text` (id della chat), `linked_at`, `disabled_at timestamp`.

**`notification_setting`** · `nuova` — Valori predefiniti dell'ente per i tipi di avviso. Il catalogo dei tipi è nel codice, come i permessi (`receipt.issued`, `installment.reminder`, `occurrence.cancelled`, `occurrence.moved`, `meeting.convened`, `document.expiring`, `enrollment.to_approve`…), ognuno **di servizio** (non disattivabile: ricevute, solleciti, variazioni di lezioni) o **facoltativo**, con il flag `can_be_mandatory` (l'ente può renderlo di servizio; mai per la categoria `newsletter`).

| Campo | Tipo | Descrizione |
|---|---|---|
| `type_code` | `text` | Tipo di avviso dal catalogo |
| `section_id` | `uuid` | Unità (null = tutto l'ente) |
| `enabled` | `boolean` | Tipo attivo nell'ente |
| `mandatory` | `boolean` | Rende di servizio un tipo facoltativo con `can_be_mandatory` (es. convocazioni); rifiutato per gli altri; un tipo di servizio del catalogo resta tale |
| `default_channels` | `text[]` | `email`, `push`, `sms`, `telegram`, oltre al centro notifiche |
| `delivery` | `text` | `immediate` o `daily_digest` (riepilogo giornaliero, tipico per segreteria e responsabili) |
| `digest_hour` | `smallint` | Ora del riepilogo |

**`notification_preference`** · `nuova` — Preferenze di una persona, dal portale o dal link di disiscrizione: `person_id uuid`, `type_code text` (null = tutti i facoltativi; `newsletter` = messaggi di categoria `newsletter`), `channel text` (null = tutti), `enabled boolean`, `delivery text`, `source text` (`portal`, `unsubscribe_link`, `spam_complaint`, `desk`), `updated_at timestamp`. Non si applicano ai tipi di servizio. È anche il registro delle disiscrizioni: il link nei messaggi è firmato e non richiede l'accesso.

**`notification`** · `nuova` — Centro notifiche del portale e del back-office: `person_id uuid` (destinatario), `type_code text`, `title`, `body text` (già nella lingua del destinatario), `link text`, `subject_table text`, `subject_id uuid`, `read_at`, `archived_at timestamp`, `digest_message_id uuid` (riepilogo che l'ha incluso).

**`segment`** · `nuova` — Destinatari salvati: `code`, `name text`, `condition jsonb` (grammatica §1.1, contesto persona; era `filter`).

**`announcement`** · `0119`, `0120` — Avviso a un pubblico: `title`, `body text` (HTML sicuro, o testo semplice per i primi), `audience_kind` (`all`, `section`, `offer`, `group`), `audience_id uuid`, `created_by_account_id`, quando; `send_email boolean` (falso = solo nell'area riservata, col pubblico valutato alla lettura), `visible_from`, `visible_until date` (il periodo; per un avviso via email vale solo per il primo piano), `featured boolean` (in primo piano nella home del portale), `updated_at`. Quello per email si manda una volta: poi cambiano solo periodo e primo piano. Anche `offer` e `space` hanno `featured`.

**`announcement_recipient`** · `0119` — A chi era rivolto un avviso per email e se l'email è partita: serve allo storico e agli Avvisi del portale.

### 5.15 Integrazioni, automazioni, audit

**`external_ref`** · `nuova` — Riferimenti alle fonti di import, per non creare doppioni: `source text` (`civicrm`, `spreadsheet`), `source_entity text`, `source_id text` (per un foglio Excel il valore della colonna chiave scelta nella mappatura, es. CF o vecchio numero socio), `local_table text`, `local_id uuid`, `first_import_run_id uuid` (import che ha creato la riga), `last_import_run_id uuid`.

**`import_run`** · `nuova` — Esecuzione di un import, da CiviCRM o da un file Excel/CSV generico.

| Campo | Tipo | Descrizione |
|---|---|---|
| `source` | `text` | `civicrm`, `spreadsheet` |
| `data_kind` | `text` | `people_families`, `members` (numero socio, anno di ammissione, categoria, stato), `membership_periods`, `cards`, `enrollments`, `installments` (rate aperte e arretrati), `credits`, `asset_loans` |
| `import_mapping_id`, `file_key` | `uuid`, `text` | Mappatura usata e file caricato |
| `mode` | `text` | `dry_run` (prova a vuoto), `real` |
| `status` | `text` | `running`, `done`, `failed`, `undone` |
| `cursor` | `jsonb` | Ripresa |
| `report` | `jsonb` | Errori riga per riga e **quadratura**: conteggi e totali importati contro quelli del file |
| `started_by_account_id`, `started_at`, `finished_at` | `uuid`, `timestamp`, `timestamp` | |
| `undo_until`, `undone_at`, `undone_by_account_id` | `timestamp`, `timestamp`, `uuid` | Annullamento dell'intero import |

Annullamento: possibile entro `undo_until` se nessuno ha lavorato sopra quei dati (nessuna scrittura nell'`audit_log` sulle righe dell'import fuori dall'import stesso). Le righe create (`external_ref.first_import_run_id`) si cancellano, quelle aggiornate tornano ai valori `before` dell'audit; l'id dell'import è l'`operation_id` delle sue scritture.

**`import_mapping`** · `nuova` — Mappature salvate e riusabili: `code`, `name text`, `source text`, `data_kind text`, `columns jsonb` (colonna del file → campo, trasformazioni, valori tradotti, colonna chiave per `external_ref`), `header_signature text` (intestazioni del file: la mappatura si propone per file simili), `created_by_account_id uuid`.

**`trash_item`** · `nuova` — Voci del cestino: `entity text`, `entity_id uuid`, `label text` (descrizione mostrata nell'elenco), `operation_id uuid` (righe figlie eliminate insieme, dall'audit), `deleted_at timestamp`, `deleted_by_account_id uuid`, `purge_after date`, `restored_at timestamp`, `restored_by_account_id uuid`.

**`domain_event`** · `nuova` — Registro degli eventi ("succede qualcosa"): `type text`, `subject_table text`, `subject_id uuid`, `occurred_at timestamp`, `payload jsonb`.

**`webhook_subscription`** · `nuova` — Webhook dell'ente.

| Campo | Tipo | Descrizione |
|---|---|---|
| `code`, `name` | `text` | Codice e nome |
| `event_type` | `text` | Evento dal catalogo |
| `anchor`, `offset` | `text`, `interval` | Per gli eventi a tempo: `start`/`end` e scarto (es. `-5 minutes`) |
| `condition` | `jsonb` | Condizione (grammatica §1.1, era `filters`) nel contesto dell'oggetto dell'evento: spazio, unità, offerta, stato |
| `url` | `text` | Destinazione HTTPS |
| `headers_enc`, `secret_enc` | `bytea` | Intestazioni e segreto di firma cifrati |
| `fields` | `text[]` | Campi inviati |
| `max_delay` | `interval` | Oltre questo ritardo non si invia |
| `active` | `boolean` | Un webhook importato da YAML o da un profilo nasce sempre disattivato |

**`webhook_delivery`** · `nuova` — Consegna: `subscription_id`, `domain_event_id uuid`, `scheduled_at timestamp`, `attempts integer`, `status text`, `response_code integer`, `duration_ms integer`, `error text`, `delivered_at timestamp`.

**`audit_log`** · `0001*` — Registro delle attività, solo inserimenti: `id bigint`, `at timestamp`, `account_id`, `operator_id uuid`, `action text` (`create`, `update`, `delete`, `read`, `login`, `export`, `impersonate`, ✱ `restore`, `purge`, `merge`, `undo`), `entity text`, `entity_id uuid`, `before`, `after jsonb`, `ip inet`, ✱ `operation_id uuid` (raggruppa le scritture di una stessa operazione: fusione, decesso, import, eliminazione, così da poterla annullare dai valori `before`).

### 5.16 Tabelle eliminate o rinominate dalla revisione

`membership_fee_rate`, `activity_question`, `enrollment_answer`, `instrument`, `staff_instrument`, `person_instrument`, `lesson`, `service_request`, `sponsorship`, `public_practice`, `certificate_request`, `volunteer_register_entry`, `fundraising`, `public_grant`, `staff_availability`, `payment_attachment`, `asset_document`, `asset_loan_document`, `payment_provider_config` (diventata `payment_method_setting` + `integration_setting`): sostituite dai meccanismi generici dell'analisi §17.7–§17.8. `membership_fee_rate` è già nella `0001`: si toglie nella prossima migrazione.

Tolte con la semplificazione della contabilità (analisi M12): `ledger_account` (piano dei conti con il collegamento ai modelli ministeriali: la classificazione la fanno tag, centri di costo e natura dell'entrata, il rendiconto lo prepara il commercialista dall'esportazione) e `bank_account` (generalizzata in `cash_account`, che comprende anche la cassa contanti).

Rinominate nella migrazione `0002`: `activity` → `offer`, `activity_schedule` → `offer_schedule`, `activity_staff` → `offer_staff`, `activity_price` → `offer_price` e le colonne `activity_id` → `offer_id` (anche `role_assignment`); `person.given_name`, `family_name` → `first_name`, `last_name`; `message.to_email` → `recipient` con `channel`.

## 6. Test

```bash
ENV_FILE=.env.testing ops/cargo.sh test --test it schema::
```

Avvia un PostgreSQL 18 temporaneo in Docker, applica le migrazioni come `app_owner`, crea due enti ed esegue i test come `app_user`. I test coprono:

| Area | Controllo |
|---|---|
| Isolamento | Senza ente non si vede nulla; B non vede persone, pagamenti e rate di A; B non può scrivere righe per A, riferire righe di A, modificarle o cancellarle |
| Account | Stessa email ammessa in due enti, rifiutata due volte nello stesso ente (anche con maiuscole diverse) |
| Famiglie | Un genitore con due figli |
| Soci e iscrizioni | Un solo rapporto socio aperto; una sola iscrizione viva per attività |
| Soldi | Pagamento su due rate, pagamento parziale, allocazione o rimborso eccessivi rifiutati, pending che non chiude la rata, ripagamento dopo un tentativo fallito, webhook duplicato |
| Documenti fiscali | Numerazione progressiva per ente, immutabilità, aggiornamento del solo PDF |
| Append-only | Consensi e audit non modificabili dall'API |

**Test da scrivere con le migrazioni delle funzioni del 01/11/2026**

| Area | Controllo |
|---|---|
| Voto segreto | Nessun collegamento fra persona e voto: `vote` senza `person_id`, token e istante; `vote.id` non ordinabile nel tempo; un token usato due volte rifiutato; un votante (o una delega) non vota due volte; deleghe oltre `max_proxies_per_person` rifiutate; risultati non restituiti prima della chiusura |
| Fusione | Dopo la fusione nessuna riga che punta alla scheda fusa, salvo `person_merge`, `fiscal_document` (copie) e `audit_log`; un solo rapporto socio aperto, con il numero più vecchio; l'annullamento ripristina esattamente le righe spostate |
| Cestino | Le query normali di `app_user` (con RLS) non vedono le righe con `deleted_at`; unicità parziali: un CF nel cestino non blocca un nuovo inserimento; il ripristino ricollega le righe figlie; documenti fiscali, pagamenti, consensi e libro soci non eliminabili; cancellazione definitiva solo dopo `purge_after` |
| Credito | Saldo mai negativo anche con due usi concorrenti; uso e rimborso in credito senza `cash_entry`; scadenza con movimento `expiry` |
| Ritiro e modifiche | Rate non pagate dopo la data di efficacia annullate, rate pagate intatte; somma delle rate non annullate = listino + rettifiche; allocato + rimborsato ≤ incassato; ricevuta originale invariata e `refund_note` collegata |
| Trasferimento | Vecchia iscrizione `transferred`, nuova collegata; occorrenze passate sulla vecchia offerta, future sulla nuova; presenze storiche intatte |
| Sospensione | Iscrizione esclusa da registro e convocazioni nel periodo; rate spostate secondo la regola; ripresa automatica alla data di fine |
| Firme dei tutori | Con `both` l'iscrizione resta `pending_signature` fino alla seconda firma; tutore con `can_sign = false` non conta; firme non modificabili dall'API |
| Decesso | Socio chiuso, tutele e deleghe chiuse, account disattivato, nessun messaggio né sollecito in coda; l'annullamento ripristina tutto |
| Appuntamenti | Due prenotazioni sovrapposte sullo stesso istruttore, spazio o bene rifiutate; la prenotazione crea un'occorrenza con `origin = appointment` |
| Import | La prova a vuoto non scrive nulla; un secondo import dello stesso file non crea doppioni (`external_ref`); annullamento rifiutato se qualcuno ha modificato i dati importati |
| Notifiche ed email | Un tipo di servizio parte anche con preferenza contraria; indirizzo `invalid` escluso dagli invii; disiscrizione dal link senza accesso; `newsletter` con `List-Unsubscribe` |
| Configurazione in YAML | L'esportazione non contiene dati delle persone, assegnazioni di ruolo, movimenti né segreti (solo `!secret`); un import con un errore non applica nulla; un'offerta con iscritti non si rimuove; un profilo privato non è visibile agli altri enti |
| Cariche | Il ruolo derivato da una carica scade con `term_ends_on`; la richiesta di recupero non si attiva prima di `activate_after` senza urgenza documentata |

**Test da scrivere con il controllo di configurabilità del 01/11/2026**

| Area | Controllo |
|---|---|
| Copertura delle sezioni YAML | Ogni tabella con colonna `code` è nel catalogo "tabella → sezione" di `config_snapshot` (§5.2) oppure dichiarata dato; una tabella di configurazione nuova senza sezione fa fallire il test. Esportazione e reimportazione di un ente d'esempio danno differenze vuote |
| Condizioni | Ogni condizione degli esempi e dei profili passa il JSON Schema; campo fuori contesto, operatore non ammesso, codice inesistente o campo `special` in un segmento rifiutati al salvataggio |
| Eredità | Il risolutore restituisce il valore del livello più specifico e il livello d'origine; vuoto eredita; un valore fuori dai livelli ammessi rifiutato |
| Controlli | `severity` predefinita `warn`; `block` ferma solo le operazioni di `enforce_on`; `approval` mette in attesa |
| Fisco | Voce d'entrata di un addebito non modificabile dopo la ricevuta; dicitura di detrazione assente se manca la registrazione richiesta (`requires_registration`) |
| Import sicuro | Webhook e integrazioni importati con `active = false`; `config.import` rifiutato senza 2FA recente; permessi sensibili applicati solo con conferma |
| Privacy | Campo `special` illeggibile senza `health_data.read`; esportazione programmata rifiutata con colonne `special` o destinatari senza permesso; tempi di conservazione fuori da `platform.retention_limit` rifiutati |
| Scadenzario | `due_rule` mensile genera `count` rate con la somma uguale alla quota della riga; mora creata solo con `late_fee.enabled` |

Nota: strumenti, strumenti suonati e maestri abilitati **non** hanno tabelle proprie: si coprono con elenchi di opzioni, campi personalizzati e regola di abbinamento (analisi §17.7).
