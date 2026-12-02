# Revisione dell'analisi — 1 novembre 2026

Due controlli in sola lettura su `analisi-funzionale.md`, `schema-dati.md`, `esempi-configurazione.md`, `piano-sviluppo.md`, la migrazione `0001` e il mockup: **cosa manca** e **cosa non torna** fra i documenti. I numeri di riga si riferiscono alla versione del 1/11/2026 e cambieranno con le correzioni.

Criterio applicato: per gli adempimenti la piattaforma dà **strumenti** (dati strutturati, tag, promemoria, documenti, esportazioni), non regole rigide. Restano fermi solo i vincoli di legge veri, come numerazione e campi delle ricevute.

**Stato (1/11/2026):** decisioni (§1, tutte secondo la proposta), semplificazioni (§2) e incoerenze (§4) applicate ai documenti e al mockup. Della §3 sono stati aggiunti solo i tag per la contabilità (voce 1) e lo stato del socio (richiesta successiva, non elencata qui); il resto è da decidere.

Le soglie normative segnate "da verificare" vanno confermate da un commercialista o consulente prima di entrare nelle specifiche.

---

## 1. Decisioni da prendere

| # | Domanda | Proposta |
|---|---|---|
| D1 | Accesso unico fra i domini dello stesso ente (`ente.piattaforma.it` e `prenotazioni.ente.it`)? Oggi analisi 963 e piano F0 dicono di no, analisi 1109 dice di sì | Sì, con un token di passaggio monouso fra domini dello stesso ente |
| D2 | Lingua dei codici dei permessi: oggi `persona.leggi` nell'analisi, `enrollment.write` nello schema e nella migrazione | Inglese per i codici (come i segnaposto), etichette tradotte nell'interfaccia |
| D3 | Nome della tabella delle offerte: `activity` nella migrazione, "offerta" nel resto | Rinominare in `offer` nella prossima migrazione; "attività" resta solo come etichetta configurabile |
| D4 | Linguaggio dei modelli (MiniJinja o Liquid) | MiniJinja: le formule di prezzo usano già la sua sintassi; con Liquid vanno riscritte |
| D5 | PDF da HTML+CSS con Chromium | Confermare; aggiungere al piano un servizio PDF in F2 |

---

## 2. Semplificazioni ("strumenti, non regole")

| Dove | Oggi | Proposta |
|---|---|---|
| M12 (348–351), §8.2 (668), schema §4.6 e §5.13 (`ledger_account.report_mapping`) | Piano dei conti ETS/ASD, separazione istituzionale/commerciale, rendiconto per cassa e per sezione, budget, rendiconto raccolte fondi, modelli ministeriali DM 5/3/2020 | **Tag** creati dall'ente sui movimenti (incassi, spese, rimborsi, compensi), centri di costo, saldi iniziali di cassa e banca, giroconti, esportazione Excel filtrabile. Il rendiconto lo fa il software del commercialista. Al massimo un modello di esportazione con colonne vicine al modello D |
| §8.5 (704, 707–708, 715) | Motore IVA, aliquote di contributi e ritenute, regole del catalogo come "proposta da accettare" con versioni | Solo ciò che finisce sulle ricevute (diciture delle detrazioni, bollo). Soglie come promemoria. Contributi e ritenute fuori (consulente del lavoro) |
| M8 (233) | Blocco dell'attività a certificato scaduto | Avviso predefinito; blocco solo se l'ente lo sceglie |
| §8.2 (665–666), M11 | Incompatibilità volontario/lavoratore, validazione dei rimborsi | Avvisi con riferimento alla delibera, mai blocchi al salvataggio |
| §16.1 (1336) | Natura dell'entrata obbligatoria su ogni incasso | Predefinita dalla voce di listino, modificabile, affiancata ai tag |
| M13 (361) | Aventi diritto al voto calcolati in automatico | Proposta automatica con correzione manuale motivata |
| §15.4 (1245) | Blocco del registro dopo N giorni | Facoltativo, spento di default |
| §17.1 regola 4 | Versioni su ogni configurazione che tocca soldi, documenti, permessi | Versioni solo per documenti emessi e prezzi; il resto con audit |
| §11 (887) | Contabilità 7–9 settimane | Ridurre dopo la semplificazione |

---

## 3. Cosa manca

### 3.1 Bloccante per un ente reale

1. **Tag ed esportazione per la contabilità esterna** — vedi §2. Nuova tabella `tag` e collegamento ai movimenti; assegnazione in blocco.
2. **Ritiri, rimborsi, crediti, modifica di un'iscrizione pagata** (oggi una riga in M6) — da quando cadono le rate, rimborso pro-rata o con trattenuta, quota associativa non rimborsabile, nota di credito ed effetto sul 730, credito riutilizzabile (tabella), richiesta di ritiro dal portale, aggiunta di una settimana di grest con ricalcolo.
3. **Cambio di gruppo, corso o sezione a stagione iniziata** — chiusura e nuova iscrizione con storico, differenza di prezzo, nuove rate, passaggio di assegnazione e registro, tessera della nuova sezione.
4. **Import da Excel oltre le persone** — numeri socio, tessere, iscrizioni in corso, rate aperte, arretrati, crediti, beni in consegna; mappatura colonne, prova a vuoto, report di quadratura (generalizzare `import_run`).
5. **Ricambio delle cariche e recupero dell'accesso** — ruoli legati alle cariche con scadenza a fine mandato, passaggio di consegne, almeno due amministratori consigliati, procedura per l'ente rimasto senza amministratori, aggiornamento a cascata di firma, referente Stripe, email di servizio.
6. **Notifiche** — preferenze per utente e tipo di avviso, avvisi obbligatori contro facoltativi, riepilogo giornaliero per la segreteria, centro notifiche nel portale, storico multicanale (`message` oggi ha solo `to_email`), iscrizioni push, costo SMS.

### 3.2 Adempimenti come strumenti

7. **Scadenzario dell'ente** per entità giuridica: assemblea del rendiconto, deposito RUNTS, rinnovi di affiliazioni e polizze, 5×1000, EAS, RASD, revisione del DAE. Modelli dai profili, modificabili; widget in home.
8. **Infortuni e sinistri** — registro collegato a seduta, evento o turno, testimoni, allegati, polizza, promemoria di denuncia; dati art. 9.
9. **Safeguarding operativo** — responsabile pubblicabile, codice di condotta con presa visione e rinnovo, canale di segnalazione riservato leggibile solo dal responsabile (anche anonimo), attestati di formazione. Obbligo D.Lgs. 39/2021 art. 16 per ASD/SSD.
10. **5×1000** — tag dedicato, promemoria del rendiconto d'uso, documento da pubblicare.
11. **Contanti sopra soglia** — avviso configurabile allo sportello (per il regime 398 la soglia di tracciabilità va verificata).
12. **Donazioni con controprestazione** — avviso se si emette una ricevuta di erogazione liberale su un biglietto o un servizio; correggere gli esempi Pro Loco ("Offerta libera") e oratorio ("Contributo" del catechismo).
13. **Fatture passive SdI** — import del file FatturaPA come spesa con fornitore, allegato, tag.
14. **Requisiti nei turni dei volontari** — HACCP per la cucina, maggiorenne per la cassa, BLSD; elenco nominativo giornaliero per l'assicurazione. Avviso, non blocco.

### 3.3 Ciclo di vita delle persone

15. **Fusione di anagrafiche duplicate** — regole per account, soci, tutele, iscrizioni, pagamenti, campi in conflitto; anteprima, `merged_into`, annullabile.
16. **Sospensione dell'iscrizione** (infortunio, malattia) con effetto configurabile su rate, registro, convocazioni.
17. **Conservazione dei documenti** — PDF/A per libri e ricevute (Chromium non lo produce da solo), chi conserva le fatture elettroniche, conservazione a norma esterna come opzione.
18. **Decesso** — ferma comunicazioni e solleciti, disattiva l'account, chiude tutele e deleghe con passaggio ad altro tutore, avviso sui beni in consegna, rimborso agli eredi.
19. **18 anni (e 14)** — conferma dei consensi, passaggio di categoria socio con voto e quota, pagante del 730 che resta il genitore.
20. **Tessere e polizze a cavallo di stagione** — controllo "partecipante con tessera o polizza scaduta nel periodo" (es. campo estivo a luglio).

### 3.4 Funzioni quotidiane dei concorrenti

21. **Ricerca globale e cronologia della persona** con note datate (oggi `person.notes` è un campo unico).
22. **Cestino** con ripristino entro N giorni (esclusi i documenti fiscali).
23. **Email** — rimbalzi che segnano l'indirizzo, disiscrizione e `List-Unsubscribe`, servizio contro newsletter.
24. **Grest: entrata e uscita giornaliere** con chi ritira fra le deleghe, uscita autonoma, conteggio pasti e diete, rapporto animatori/ragazzi come controllo.
25. **Iscrizione di squadre e organizzazioni** — espositori ai mercatini, squadre a un torneo, gruppi scout (oggi `enrollment` richiede una persona).
26. **Prenotare una persona come risorsa** — lezione privata con istruttore più spazio e pagamento.
27. **Assemblea a distanza e voto segreto**, convocazione per i soci senza email.
28. **Distinta di gara** con numeri di maglia e tessere; rimborsi trasferte.
29. **DAE e BLSD** — DAE come bene con revisioni nel profilo sport; avviso "nessun BLSD valido presente" su sedute e prenotazioni.

### 3.5 Minori

- Fusione o scissione di enti, spostamento di una sezione fra enti.
- Regole di conservazione dei dati per categoria, mostrate all'ente.
- Aiuto nell'app e assistenza con consenso all'impersonazione.
- Attestazioni per welfare aziendale e bonus comunali dei centri estivi (modello nel profilo oratorio).
- Parrocchia: esempio senza modello di ricevuta; rendiconto alla diocesi come esportazione.

---

## 4. Incoerenze fra i documenti

### 4.1 Di sostanza

1. **Formule sì o no**: M9 (272–289), B5 (1515), schema e esempi le prevedono; §17.1 regola 3 (1503), §16.8 (1475) e schema §4.4 (201) le vietano. → Riscrivere la regola: formule isolate, con anteprima e permesso dedicato, unica eccezione.
2. **Stati delle lezioni** elencati come fissi in §15.4 (1240) contro `occurrence_states` configurabili. → "Stati configurati per tipo di offerta; esempio:…".
3. **Ruoli**: 469 e 492 dicono che i permessi restano quelli della tabella, 497–500 che l'ente li combina; quattro elenchi di ambiti diversi (M1 133, §4.1 499, B16 1526, schema 798 e migrazione 344). → La matrice del §4 è il default dei profili; un solo elenco di ambiti.
4. **Accesso unico fra domini** (vedi D1).
5. **Mockup**: MaestroLezione 155 e MaestroOggi 154–157 fanno recuperare le assenze giustificate, contro §15.4.1.
6. **"Recupero" sia stato sia origine**: tenerlo solo come `occurrence.origin`; togliere lo stato `recovery` da esempi e mockup.
7. **Permessi in due lingue** (vedi D2).
8. **Formule e modelli con sintassi diverse** (vedi D4).

### 4.2 Stime e piano

9. Totale §11: le righe sommano 135–175, il testo dice 135–174.
10. Fasi del piano: sommano 132–170, non 135–174.
11. Eventi nel §11 (12–16) sottostimati rispetto a §16.5 + §18.3 (14–19).
12. Analisi 1491: revisione di sicurezza in "F7", ma è F14.
13. Il piano usa i modelli di documento (ricevute F4, tessera F5, biglietti F8) prima di costruirli (F11), e il servizio PDF non c'è. → Motore dei modelli e servizio PDF in F2; in F11 solo l'editor visivo.
14. Assenti dal piano: documenti a scadenza con semaforo (M8), assemblee e voto, safeguarding, soglie del lavoro sportivo, SSO e passkey, risultati e classifiche, Telegram, accesso temporaneo dello staff degli eventi, delega temporanea.

### 4.3 Analisi ↔ dizionario dei dati

15. Senza tabella: carnet, pacchetti, credito prepagato; voto online; segnalazioni di safeguarding; iscrizioni push; risultati delle gare; passkey e identità SSO; chiusure degli spazi; accesso temporaneo al check-in; kit consegnato; `message` multicanale.
16. Wallet (e SSO) mancano fra le impostazioni sovrascrivibili (§10.5, `integration_setting.kind`).
17. Residui di MVP e rinvii: migrazione riga 1, piano riga 3, schema 228, analisi 765, 994, 1003, 1674.
18. Lo schema §4 elenca ancora tabelle eliminate in §5.16 e colonne superate. → Ridurre il §4 a rimandi al §5.
19. `custom_field_group.entity` non include space, person_relationship, practice, request (che hanno `custom`) e include `occurrence` (che non ce l'ha).
20. `charge.person_id` è `not null` nella migrazione ma lo schema ammette `organization_id` in alternativa.

### 4.4 Nomi

21. `activity` contro offerta (vedi D3).
22. "Sessione" in B8 e schema 251 contro `occurrence`.
23. `given_name/family_name` (schema 687) contro `first_name/last_name` e i segnaposto; `card.valid_until` contro `valid_to`; `card` è la tessera FSN/EPS nello schema ma la tessera socio nei modelli; `org.*` è l'ente mentre `organization` sono i soggetti esterni.
24. `space_rate.max_amount_cents` è `integer`, la regola è `bigint`; l'elenco dei tipi non comprende `daterange`, `tstzrange`, `numeric`, `integer[]`.

### 4.5 Esempi YAML

25. Polisportiva: `custom_fields` compare due volte (in YAML il secondo cancella il primo). → Unire.
26. Due forme di `staff_match_rule` (righe 96 e 409).
27. Banda: `offer_type: service` (439) non esiste come tipo di offerta; `enrolled_in: "Tesseramento 2027/28"` (411) non esiste.
28. `terms` in due formati (mappa e elenco).
29. `roles` con `scope`, ma nello schema l'ambito sta nell'assegnazione.
30. Chiavi diverse dal dizionario: `deduction_rule`, `breakdown`, `max_amount`, `party`, `custom_fields_on_enrollment`, `notices.scope`, `revenue_nature: commercial`, `practice_states_service`, `lesson_lengths` inutilizzato; prezzo del tesseramento in due forme.

### 4.6 Mockup

31. Ruolo "Maestro / allenatore" con soli `persona.leggi registro.compila` (AdminImpostazioni 534): mancano i permessi su annullo, spostamento, extra, recupero; `registro.*` non esiste nell'analisi.
32. Classi di privacy "Comune / Riservato / Sanitario" contro comune / dato particolare art. 9 / riservato.
33. "Socio in regola" soddisfatto dalla tessera del genitore (AdminIscrizioni 276–318): il requisito è del partecipante.
34. AdminDocumenti: ricevuta A5 (formati previsti A4, A6, biglietto, card); variabile CSS `--colore-principale` in italiano; filtro `date` non elencato nell'analisi.
35. Webhook: "Prenotazione Under 14 calcio" è un allenamento (occorrenza), non una prenotazione.
36. Dati fra schermate: retta di Tommaso 460 € contro 450 €; seconda rata 31 gennaio contro 15 dicembre; il totale della procedura di iscrizione somma quota e sconto fratelli anche dove la quota è già inclusa.

### 4.7 Riferimenti e refusi

37. Analisi 1605 "§6" → §5; 1803 "§19" → M17; 1295 "nuovo rispetto al §4" (già citato); §10 ordinato 10.1, 10.2, 10.4, 10.5, 10.3.
38. Versioni in testa: analisi "0.4 — 30/10/2026", schema "0.2 — 30/10/2026".
