# Controllo della configurabilità — 1 novembre 2026

Controllo in sola lettura su analisi (A), schema dati (S) ed esempi (E) dopo le aggiunte del 1/11. Domanda: ogni esigenza di partenza si risolve con la configurazione, e c'è abbastanza flessibilità per cambiare impostazioni e comportamenti? I numeri di riga ("r.") si riferiscono alla versione del 1/11 e cambieranno con le correzioni.

**In sintesi:** tutte le esigenze di partenza si coprono con la configurazione, nessuna richiede codice su misura. Restano tre debolezze strutturali: **non c'è un linguaggio unico delle condizioni**, **non c'è una regola generale di eredità fra i livelli** (né un legame definito fra profilo ed ente), e **i blocchi facoltativi della regola "strumenti, non regole" non hanno un posto nello schema** dove sceglierli. Più una serie di elenchi chiusi e numeri fissi da rendere impostabili.

---

## 1. Copertura delle esigenze

| Esigenza | Esito | Meccanismo e nota |
|---|---|---|
| Sezioni | Configurabile | B1, `section` + `unit_type` |
| Ruoli e permessi granulari con ambito | Configurabile | B16, `role_assignment` con ambito e `assigned_only` |
| Iscrizioni | Configurabile | B4, `offer`, `requirement_rule`, finestre |
| Rate | **Parziale** | Solo date fisse; mancano date relative o mensili e la cadenza dei solleciti |
| Contanti e bonifico dalla segreteria | Configurabile | Provider `manual`, `payment_method_setting` |
| Prenotazione campi con numero di persone | Configurabile | `space.party_min/max` |
| Prezzo per numero o con formula | Configurabile | `space_rate.pricing_mode`, formula MiniJinja |
| Partecipanti nominativi e campi | Configurabile | `booking_rule.participants`, gruppi su `booking_participant` |
| Webhook (luci 5 minuti prima) | Configurabile | B18, `anchor` + `offset` |
| Certificati medici | **Parziale** | Il blocco "in presenze e convocazioni" non ha un posto dove si configura |
| Corsi e strumenti senza tabelle dedicate | Configurabile | Elenchi di opzioni, `staff_match_rule` |
| Registro, lezioni di gruppo | Configurabile, presenze fisse | `attendance.status` è un elenco chiuso |
| Etichette modificabili | Configurabile | `term_label` |
| Annulli, spostamenti, recuperi, extra | Configurabile solo sul tipo di offerta | `occurrence_states`, `occurrence_policy` |
| IBAN dei maestri | Fisso (giusto: sicurezza) | Verifica del tesoriere |
| Inventario con storico e documenti | **Parziale** | Categorie configurabili; stato, condizione, tipo di consegna fissi |
| Tesseramento e libro soci | Configurabile; libro soci fisso per legge | |
| Stato del socio | Configurabile, con limiti | Regole per entità e non per tipo di tessera; causale di cessazione fissa |
| Volontari e turni | Configurabile | |
| Eventi e biglietteria con widget | **Parziale** | Add-on e check-in offline non sono nello schema |
| Assemblee e voto segreto | Configurabile | `body.kind` fisso, formato del quorum non definito |
| Turni, laboratori, capienze | Configurabile | |
| Deleghe al ritiro | Configurabile | |
| Firme di uno o entrambi i tutori | Configurabile | |
| Tariffe a scaglioni e fratelli | Configurabile, con una chiave ad hoc | `half_day_factor` inventato nell'esempio del grest |
| SaaS multi-ente, account separati | Fisso (giusto) | RLS |
| Domini personalizzati | Configurabile | |
| Multilingua | Configurabile; documenti legali solo in italiano | |
| Impostazioni globali sovrascrivibili | Configurabile su tre livelli | |
| Provider di pagamento modulari | Moduli nel codice, configurati per entità (giusto) | |
| Campi personalizzati | Configurabile | B3 |
| Home a widget per ruolo | Configurabile, ma fuori dall'export YAML | |
| Esportazioni | Configurabile | |
| Modelli di documento MiniJinja | Configurabile | |
| Carte intestate, tessere, biglietti | Configurabile | |
| Regole fiscali | **Parziale** | `revenue_nature` è un elenco chiuso nello schema, contro l'analisi |
| Export/import YAML | **Parziale** | Sezioni incomplete, mancano le colonne `code`, sintassi delle regole rimandata |
| Migrazione da CiviCRM | Configurabile | |

---

## 2. Comportamenti ancora fissi da rendere impostabili

1. **Solleciti delle rate** (A r.705, r.298): nessuna tabella. → `dunning_policy` sull'entità, sovrascrivibile dal tipo di offerta, predefinita dal profilo.
2. **Mora per ritardo** (A r.297): nessun meccanismo. → Maggiorazione nella `dunning_policy`, spenta di default.
3. **Rate solo a data fissa** (S r.976 contro A r.293). → `due_rule`: data fissa, scarto dall'iscrizione, giorno del mese.
4. **Natura dell'entrata e regimi** come elenchi chiusi (S r.987, r.568). → Catalogo della piattaforma con significato fiscale fisso più voci dell'ente collegate.
5. **Stati delle presenze** fissi (S r.1131). → `attendance_states` sul tipo di offerta con effetti; i quattro attuali come predefinito.
6. **Inventario**: stato, condizione, tipo di consegna fissi. → Elenchi di opzioni con attributi di comportamento.
7. **Causale di cessazione del socio** fissa (S r.791). → Lo stato manuale porta `ends_membership` e `end_reason_code`.
8. **Regole di stato del socio per entità, non per tipo di tessera** (S r.821). → `membership_type_id` facoltativo sulla regola.
9. **Ammissione a socio con passi obbligati** (A r.198). → `admission_mode`: delibera del consiglio (predefinito APS), al pagamento con ratifica successiva, delegata.
10. **Tipi di organo** fissi (S r.1292). → Catalogo con capacità (delibera, libro di legge).
11. **Campi personalizzati** mancanti su socio, occorrenza, prestito, pagamento/spesa, carica. → Almeno socio e occorrenza.
12. **`participant_category` senza elenco**, confusa con la categoria di socio. → Elenco dedicato più categorie calcolate da una condizione.
13. **Posto trattenuto 10 minuti** fisso. → `hold_minutes` su offerta e regole di prenotazione.
14. **Testi dell'analisi ancora a elenchi fissi**: categorie di socio (M3), tipi di attività (M4), tipi di certificato e avvisi 30/15/0 (M8), tipi di entità (§2.1), tipi di sezione (§15.2). → Rimandi a `offer_type`, `document_type`, `unit_type`, `legal_form`.
15. **Iscrizione online a passi fissi con account obbligatorio** (A r.257, r.683); il passo "l'attività resta sospesa" contraddice `on_fail`. → Passi dall'offerta; "account richiesto sì/no" per tipo di offerta.
16. **Documenti legali solo in italiano**. → Italiano obbligatorio, bilingue (es. tedesco/italiano) attivabile.
17. **Cambio dell'orario fisso legato a ruoli nominati**. → Permesso `assignment.write`.
18. **Le regole di prezzo non leggono i campi personalizzati** (ISEE, residenza). → Operatore `custom_field` nelle condizioni.

## 3. Troppo configurabile o rischioso

1. **Privacy dei campi senza valori predefiniti**: i dati art. 9 si leggono solo con `health_data.read`; `read_roles` vuoto = nessuno tranne interessato e tutore; classificazione proposta in automatico; esclusi da widget, viste condivise ed esportazioni programmate.
2. **Esportazioni programmate verso indirizzi liberi**: destinatari solo fra gli account dell'ente con permesso; link privato a scadenza, mai allegato; niente campi riservati.
3. **Import YAML e profili di Rete con webhook, ruoli, integrazioni**: importati sempre disattivati; permessi sensibili evidenziati nelle differenze; niente webhook nei profili di Rete; `config.import` con 2FA recente.
4. **Avvisi facoltativi resi obbligatori**: flag `can_be_mandatory` nel catalogo; la newsletter non diventa mai obbligatoria.
5. **Tempi di conservazione senza limiti**: limiti della piattaforma (es. cestino 7–90 giorni, partecipanti non soci massimo 24 mesi).
6. **Regole di stato del socio cambiate senza vedere l'effetto**: anteprima di chi cambia stato, motivo registrato, avviso se c'è un'assemblea convocata.
7. **Regole fiscali**: dicitura di detrazione bloccata finché manca la registrazione richiesta; natura dell'entrata bloccata dopo la ricevuta, si cambia solo con uno storno.
8. **Formule nelle regole di prezzo**: anteprima su iscrizioni d'esempio, tetto e "mai negativo" come per le tariffe.
9. **Modalità codice HTML dei modelli**: permesso dedicato `template.code`.

Da lasciare fissi: numerazione e immutabilità dei documenti fiscali, separazione fra chi vota e cosa vota, RLS, protezione dell'IBAN, "niente incassi affidati a minorenni" (almeno come avviso predefinito).

## 4. Coerenza del modello di configurazione

1. **Linguaggio delle condizioni non unico**: almeno dodici colonne JSON con forme diverse; niente `and`/`or`/`not`; scaglioni in due forme. → Grammatica unica `{all|any|not, field, op, value}` con catalogo dei campi per contesto e JSON Schema, prima di scrivere il motore.
2. **Chiavi ad hoc da un solo esempio** (`half_day_factor`, `capacity_per_choice`, `variants_from`, `category` sul requisito). → Opzione con prezzo, `quota`, `category` su `requirement_rule`.
3. **I blocchi facoltativi non hanno un posto**: esiste solo `requirement_rule.on_fail` all'iscrizione. → `consistency_check` con `severity` (`info`/`warn`/`block`), `enforce_on` (iscrizione, presenza, convocazione, incasso, rimborso, registro) e parametri; predefinito `warn`.
4. **Predefinito di `on_fail` non dichiarato**, esempi spesso a `block`. → Predefinito `warn`.
5. **Manca una regola generale di eredità**: esiste solo caso per caso. → Tabella dei livelli in §17 (piattaforma → profilo → ente → entità → unità → offerta), "vince il più specifico, vuoto = eredita", livello minimo e massimo per ogni configurazione; risolutore unico nel backend; "ereditato da…" nell'interfaccia.
6. **Profilo ed ente, copia o legame?** → Applicare un profilo = copia con origine registrata; l'aggiornamento è una proposta di differenze come l'import YAML, mai una sovrascrittura.
7. **Moduli attivati in sei posti diversi**. → Ordine dichiarato: il piano fa da tetto, la forma giuridica decide le capacità di legge, poi ente e unità.
8. **Sezioni YAML incomplete** (entità giuridiche, tipi di documento, rapporti, informative, piani rate, spazi, tariffe, gruppi stabili, pratiche, richieste, categorie di beni, organi, viste, segmenti, home, branding…). → Una sezione per ogni tabella di configurazione, con test.
9. **Riferimenti per codice impossibili**: molte tabelle di configurazione non hanno `code`. → `code` stabile, unico per ente, su ogni tabella di configurazione.
10. **Configurazione e dati mescolati negli esempi**; regole del socio alla radice anche con due entità giuridiche. → Sezione `examples` non importabile; regole annidate sotto `legal_entities[]`.

## 5. Prime 10 azioni

1. Grammatica unica di condizioni e scaglioni, con JSON Schema.
2. Tabella dei livelli e dell'eredità in §17, risolutore unico; profilo = copia aggiornata con proposte di differenze.
3. Posto ai blocchi facoltativi: `consistency_check` con `severity`, `enforce_on`, parametri; `on_fail` predefinito `warn`.
4. `code` su tutte le tabelle di configurazione, sezioni YAML complete, esempi separati dai dati.
5. Scadenzario configurabile: `dunning_policy`, rate a date relative o mensili, mora facoltativa.
6. Fisco: natura dell'entrata da catalogo; requisiti delle detrazioni; natura bloccata dopo la ricevuta.
7. Protezioni privacy: lettori predefiniti dei campi riservati, esportazioni programmate, limiti di conservazione, avvisi obbligatori solo se ammessi.
8. Import sicuro di YAML e profili di Rete.
9. Socio: regole per tipo di tessera, causale dallo stato manuale, modalità di ammissione, anteprima dell'impatto.
10. Chiudere gli elenchi residui (presenze, inventario, organi, categorie di partecipante, campi su socio e occorrenza), togliere le chiavi ad hoc, pulire i testi superati di M3, M4, M8, §2.1, §15.2.

---

## Scelte di dettaglio fatte nello schema, da confermare

- Credito di famiglia: `prepaid_account` della persona con `scope: family` (niente tabella del nucleo familiare).
- Ruoli concessi da una carica negli attributi dell'elenco delle cariche (`grants_roles`); passaggio di consegne con `task` + `office_id`.
- Tariffe degli appuntamenti su `space_rate` e `booking_rule` con `offer_id` (il nome `space_rate` diventa stretto).
- Annullamento di decesso, fusione, import, eliminazione basato sull'`audit_log` raggruppato per `operation_id`.
- Voto segreto: voti con id casuale e senza orario; rischio dichiarato di correlazione da parte di chi amministra il database.
- Firme dei tutori a tre valori: `one`, `one_with_declaration`, `both`.
- Ricalcolo delle rate: "somma delle rate non annullate = listino + rettifiche"; l'eccedenza incassata diventa un rimborso con documento di storno.
- Nel mockup: sconto fratelli solo nella stessa sezione; quota associativa compresa nella retta della scuola di musica.

---

## Stato (1/11/2026)

Le 10 azioni sono applicate ad analisi (v0.6, nuovi §17.10 "Linguaggio delle condizioni" e §17.11 "Livelli ed eredità"), piano (v0.4), schema (v0.4, §1.1 e §1.2) ed esempi (v0.3). Totale stimato: **157–210 settimane**. Le scelte di dettaglio della sezione precedente sono confermate.

### Nuove scelte di dettaglio (decise l'1/11/2026)

Confermate così come scritte sotto: 1, 3, 4, 5, 6, 9, 11. Cambiate:

- **2 → gli eventi sono dati.** Non entrano nell'export YAML: con l'evento restano fuori le offerte legate (biglietti, add-on), le liste di check-in e il centro di costo dell'evento; si duplicano dall'interfaccia. Negli esempi la sagra è passata sotto `examples:`.
- **7 → sommati, con sconti non cumulabili.** Nuova colonna `price_rule.combinable` (predefinito `true`). Uno sconto non cumulabile si confronta con la somma delle regole cumulabili e vale il risultato più conveniente per chi paga; le maggiorazioni si sommano sempre; mai sotto zero. Esempio: iscrizione anticipata della polisportiva.
- **8 → onorario come stato manuale.** Niente tipo di tessera `socio_onorario`: "Onorario" è uno stato manuale deliberato dal consiglio (conta come socio, vota, tessera valida), con il nuovo effetto `membership_status_rule.renewal_reminders = false` (niente promemoria né solleciti della quota).
- **10 → più lingue.** `legal_extra_locales` (elenco ordinato, es. `[de, lld]`) al posto di `legal_second_locale`; `charge.description_translations jsonb` per lingua al posto di `description_alt`. L'italiano resta obbligatorio e per primo.

Testo originale delle scelte:

1. Nel YAML la tabella `section` è la chiave `units`, perché `sections` è già usata nell'intestazione del file.
2. Gli eventi (con le liste di check-in) sono configurazione; partner e richieste di disponibilità sono dati.
3. La capienza di un laboratorio per settimana usa i posti delle scelte figlie (`parent_choice_id`), non una `quota`.
4. La mezza giornata del grest è una scelta con prezzo negativo (−20 € a settimana), non più un fattore sugli scaglioni.
5. I regimi fiscali stanno in `platform.tax_rule` con `kind = regime`, senza un catalogo separato.
6. Il catalogo `platform.revenue_nature` comprende anche `commercial_fee` e `sponsorship`; i trattamenti fiscali sono proposti, da verificare con il commercialista.
7. Gli effetti delle regole di prezzo si sommano al prezzo di listino e il risultato non scende mai sotto zero.
8. Socio onorario: tipo di tessera `rolling` senza durata né offerta, stato dato solo dalla regola del tipo.
9. Nuovo permesso `membership.admit` per l'ammissione delegata; `legal_entity.offer_defaults` per le regole dei tipi di offerta al livello entità.
10. Seconda lingua dei documenti legali con `legal_second_locale` nelle impostazioni dell'ente; descrizione tradotta in `charge.description_alt`.
11. `requirement_rule.severity` ha anche `waitlist` (chi non soddisfa il requisito va in lista d'attesa).
