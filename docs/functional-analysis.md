# Gestionale ASD / Polisportiva — Analisi funzionale

> Versione 0.6 — 01/11/2026 — modello di distribuzione: **SaaS multi-ente** (§13), interfaccia **multilingua** (§14), **scuola di musica e registro elettronico** (§15), **esigenze degli enti reali** (§16), **piattaforma configurabile** (§17), **biglietteria e widget** (§18), **webhook** (§19), **home a widget, esportazioni, identità e documenti** (§20)
> Stack vincolato: backend **Rust** (API), frontend **SvelteKit + shadcn-svelte**.
> Scopo: perimetro funzionale completo, confronto con il mercato, stima di complessità, verifica di riuso per APS/ETS.

---

## 0. Risposta breve

> **Principio guida (§17):** una piattaforma configurabile caso per caso, fatta di blocchi generici e profili pronti (società sportiva, scuola di musica, banda, APS, Pro Loco, oratorio…). Gli enti citati nel documento sono esempi da cui ricavare le esigenze, non clienti per cui costruire funzioni su misura.

**Quanto è complesso?** È un gestionale verticale di media-alta complessità. Non per la tecnologia (CRUD, PDF, pagamenti, calendario: tutto noto), ma per tre motivi:

1. **I soldi.** Rate, pagamenti parziali, un bonifico che copre due fratelli, rimborsi, ricevute numerate senza buchi e valide per la detrazione, riconciliazione con l'estratto conto, ripartizione degli incassi fra sezioni. È qui che si sbaglia e si perde fiducia.
2. **La struttura polisportiva.** Una persona è socia una volta sola, ma iscritta a più sezioni, ciascuna con il suo responsabile, il suo listino, la sua cassa e i suoi permessi. Permessi "per ruolo" non bastano: servono permessi **per ruolo + ambito** (tutto l'ente / un'entità giuridica / una sezione / un'offerta / le persone assegnate).
3. **La normativa che si muove.** Riforma dello sport (D.Lgs. 36/2021 e correttivi), RASD, Codice del Terzo Settore, riforma IVA degli enti associativi, safeguarding. Ogni anno qualcosa cambia: il software va mantenuto, non solo scritto.

**Ordine di grandezza** (1 sviluppatore senior full-stack, dettaglio al §11):

| Perimetro | Ordine di grandezza |
|---|---|
| Piattaforma completa come descritta in questo documento: tutti i blocchi B1–B18, SaaS multi-ente, multilingua, integrazioni | ≈ 157–210 settimane-persona (≈ 36–48 mesi per una persona; misura relativa, dettaglio al §11) |

**Vale anche per un'APS?** Sì, per circa l'80% del codice, **se** il nucleo si modella su *Ente → Unità organizzative → Attività → Partecipazioni* invece che su *Società → Squadre*. Dettaglio al §9.

---

## 1. Attori

| Attore | Cosa fa | Canale |
|---|---|---|
| Amministratore ente | Configura ente, sezioni, stagioni, ruoli, listini | Web back-office |
| Segreteria | Anagrafiche, iscrizioni, incassi allo sportello, certificati | Web back-office |
| Tesoriere | Pagamenti, riconciliazione, ricevute, prima nota, esportazioni per il commercialista | Web back-office |
| Responsabile di sezione | Come segreteria/tesoriere ma limitato alla sua sezione | Web back-office |
| Tecnico / allenatore / maestro (etichetta configurabile) | Registro di lezioni e allenamenti, presenze, convocazioni, contatti dei propri allievi | Mobile (PWA) |
| Gestore impianti / custode | Calendario spazi, check-in, chiusure, manutenzioni | Web + mobile |
| Socio / atleta maggiorenne | Iscrizioni, pagamenti, ricevute, prenotazioni, tessera | Portale/PWA |
| Genitore / tutore | Tutto quanto sopra per i figli minori | Portale/PWA |
| Utente esterno (non socio) | Prenota e paga un campo | Pagina pubblica |
| Collaboratore sportivo / volontario | Vede incarichi, compensi, rimborsi, presenze | Portale/PWA |
| Revisore / organo di controllo | Sola lettura su libri e contabilità | Web |
| Commercialista | Riceve export | File / accesso in lettura |

---

## 2. Modello concettuale

Le scelte di modellazione che decidono se il prodotto regge o no.

### 2.1 Ente, entità giuridiche, sezioni

"Sotto-società" in Italia significa due cose diverse, e il modello deve reggerle entrambe:

- **Sezioni interne**: stesso codice fiscale, un solo bilancio, ma ogni sezione ha il suo responsabile, listino e "cassa" (centro di costo). È il caso più comune nelle polisportive.
- **Società distinte sotto un ombrello**: ASD/SSD con codice fiscale proprio che condividono impianti e segreteria (gruppo sportivo, consorzio, polisportiva "federata").

```
Organizzazione (tenant)
 └─ Entità giuridica (CF/P.IVA, forma giuridica dal catalogo della piattaforma e iscrizioni a registri, §17.8)
     ├─ Sezione / disciplina (centro di costo, responsabili, listini)
     │   └─ Gruppo (squadra / corso / categoria) per stagione
     └─ Serie numerazione ricevute/fatture, conti, libri sociali
```

Ricevute, libro soci, conti di cassa e banca e RASD/RUNTS stanno sull'**entità giuridica**; listini, gruppi, permessi operativi e reportistica sulla **sezione**.

### 2.2 Persona e rapporti

Una **Persona** esiste una volta sola (deduplicata per codice fiscale). Tutto il resto è un *rapporto* con date di inizio e fine:

| Rapporto | Con chi | Note |
|---|---|---|
| Socio | Entità giuridica | Numero socio, data ammissione/delibera, cessazione e causale. È il libro soci |
| Tesserato | Ente di affiliazione (FSN/EPS/ente nazionale APS) | Numero tessera, tipo, stagione, assicurazione |
| Iscritto | Gruppo/attività per stagione | Genera addebiti |
| Tutore | Altra persona (minore) | Più tutori, chi paga, chi riceve comunicazioni |
| Staff | Sezione/gruppo | Tecnico, dirigente, accompagnatore; contratto o volontariato |
| Volontario | Entità giuridica | Registro volontari |
| Carica sociale | Organo (CD, collegio) | Presidente, consigliere, ecc. con mandato |

Socio, tesserato e iscritto **non coincidono**: si può essere iscritti a un corso senza essere soci (attività verso terzi), essere soci senza fare sport (socio sostenitore), essere tesserati FIGC tramite la sezione calcio e UISP tramite la sezione nuoto.

### 2.3 Stagione ≠ esercizio

La stagione sportiva va tipicamente da settembre ad agosto (o luglio–giugno), l'esercizio sociale spesso da gennaio a dicembre. Le rate di una stagione cadono su due esercizi. Il modello tiene **stagione** (dimensione operativa) e **data contabile** (dimensione fiscale) separate; i report incrociano le due.

### 2.4 Soldi: addebiti, rate, pagamenti, allocazioni

```
Iscrizione ─▶ Addebito (importo dovuto, piano rate)
                 └─ Rata 1..n (scadenza, importo, stato)
Pagamento (incasso reale: canale, data valuta, commissioni)
                 └─ Allocazione ─▶ Rata   (N:M, importi parziali)
Ricevuta / Fattura ◀─ Pagamento (documento fiscale, numerazione per serie)
Rimborso / Nota di credito ◀─ Pagamento
Credito (persona o famiglia) ◀─ Rimborso, ricarica; si usa come pagamento
```

- Importi in **centesimi interi**, mai float.
- Un pagamento può coprire più rate e più persone (famiglia); una rata può essere pagata in più volte.
- Gli scostamenti (sconto, mora, abbuono, storno) sono righe esplicite, non modifiche dell'importo originale: lo storico resta ricostruibile.
- La numerazione dei documenti fiscali è **progressiva e senza buchi** per serie e anno: tabella contatori con lock, non una `SEQUENCE` Postgres (che lascia buchi sui rollback).

### 2.5 Spazi e prenotazioni

```
Impianto (indirizzo, proprietà: propria | comunale in concessione)
 └─ Spazio (campo 1, vasca corsia 3, palestra A) — può essere divisibile
     └─ Occupazione (intervallo tempo)
          ├─ da Allenamento ricorrente di un Gruppo
          ├─ da Gara/evento
          ├─ da Prenotazione (socio / esterno, anche appuntamento con lo staff), con tariffa e pagamento
          └─ da Chiusura / manutenzione
```

La non-sovrapposizione si garantisce nel database (`EXCLUDE USING gist` su `tstzrange` per spazio), non solo nell'applicazione: due prenotazioni simultanee dallo smartphone non devono passare entrambe. Gli spazi divisibili (palestra intera = metà A + metà B) richiedono un controllo su gerarchia.

---

## 3. Moduli funzionali

Il perimetro è unico: tutto ciò che è elencato fa parte della piattaforma. Dove compare la colonna **Perimetro**, separa ciò che è incluso (✓) da ciò che è volutamente **escluso** (meglio comprare o integrare).

### M1 — Identità, ruoli e permessi

| Funzione | Perimetro |
| --- | --- |
| Login email+password (argon2), magic link, reset password | ✓ |
| 2FA (TOTP) obbligatorio per ruoli back-office | ✓ |
| Account **per ente** (nessun account condiviso fra enti, §13.3); nello stesso ente un genitore con un login gestisce più figli (§13.3.1) | ✓ |
| Ruoli predefiniti + ruoli personalizzati | ✓ |
| Permessi granulari con codice in inglese (`person.read`, `payment.record`), raccolti in ruoli e assegnati con un **ambito**: ente, entità giuridica, sezione/unità, offerta, persone assegnate (§4.1). I dati propri del socio o del genitore passano dal portale, non da un ambito | ✓ |
| Più ruoli per utente in ambiti diversi (allenatore under 12 calcio + genitore nel volley) | ✓ |
| Delega temporanea (sostituto del tesoriere) | ✓ |
| **Ruoli collegati alle cariche** (M13): nascono con la nomina e scadono da soli a fine mandato, con avviso prima della scadenza | ✓ |
| Almeno due amministratori consigliati: avviso se l'ente ne ha uno solo | ✓ |
| **Recupero dell'accesso** tramite la piattaforma se l'ente resta senza amministratori (§13.3) | ✓ |
| Audit log di ogni modifica su soldi, anagrafiche, libri sociali | ✓ |
| SSO esterno (Google/Microsoft) | ✓ |
| SPID/CIE | Escluso |

### M2 — Anagrafiche

| Funzione |
| --- |
| Persona fisica: dati, CF con validazione e calcolo da dati anagrafici, residenza, contatti |
| Persone straniere: senza CF italiano, nascita e indirizzo esteri, telefono internazionale, lingua preferita (§14.4) |
| Persona giuridica (sponsor, fornitori, enti, scuole) |
| Nuclei familiari e tutori, minori senza account |
| Possibili doppioni (stesso CF, stessa email o telefono, nome e data di nascita simili) proposti in un elenco; **fusione guidata** con annullamento (dettaglio sotto) |
| Foto, documenti d'identità, allegati con scadenza |
| Campi personalizzati per ente o sezione (taglia, ruolo in campo, livello nuoto), dettaglio al §17.6 |
| Consensi privacy con versione informativa, data, canale; consenso immagini; per i minori firma di uno o di entrambi i tutori, secondo il tipo (§13.3.1) |
| Compimento dei 14 e dei 18 anni: account proprio, conferma dei consensi, proposta di cambio categoria di socio (§13.3.1) |
| **Decesso** impostato a mano, con i suoi effetti (dettaglio sotto) |
| **Ricerca globale** e **cronologia** della persona con note (dettaglio sotto) |
| Email non valida segnata dai rimbalzi, visibile nella scheda (M14) |
| **Import guidato da Excel/CSV** per tipo di dato, con mappature salvate, prova a vuoto, report di quadratura e annullamento (dettaglio sotto) |

#### Fusione dei doppioni

- **Ricerca**: elenco dei possibili doppioni (stesso codice fiscale, stessa email o telefono, nome e data di nascita simili), da confermare o scartare.
- **Procedura guidata**: si sceglie la scheda principale e si risolvono i conflitti campo per campo, campi personalizzati compresi. Passano alla scheda principale account, tutele, iscrizioni, pagamenti, consensi, documenti, presenze e beni in consegna.
- **Due rapporti di socio aperti**: resta il numero più vecchio, l'altro si chiude con una nota nel libro soci. I documenti fiscali già emessi non cambiano: conservano la loro copia dei dati.
- **Account**: se entrambe le schede ne hanno uno, se ne tiene uno solo, scelto nella procedura (§13.3.1).
- La scheda assorbita resta collegata alla principale (`person.merged_into_person_id`); la fusione è nell'audit e si può **annullare** entro N giorni. Permesso `person.merge`.

#### Decesso

Si imposta a mano sulla scheda (`person.deceased_on`, permesso `person.set_deceased`), con una conferma. Effetti automatici:

- stop a comunicazioni e solleciti; account disattivato;
- rapporto di socio chiuso con causale decesso (stato manuale "deceduto", M3);
- tutele in cui la persona è tutore chiuse, con avviso alla segreteria per indicare un altro tutore dei figli minori; deleghe chiuse;
- avviso sui beni in consegna (M16); addebiti aperti segnalati per revisione e mai sollecitati; un eventuale rimborso agli eredi è un'operazione manuale (M6).

Si annulla (errore di inserimento) con audit.

#### Ricerca globale e cronologia

- **Barra di ricerca** unica (§6): nome, codice fiscale, telefono, email, numero socio, numero di tessera, numero di ricevuta. I risultati sono filtrati da permessi e ambito (§4.1): chi non può vedere un dato non lo trova.
- **Cronologia** della persona: un'unica linea del tempo filtrabile con le **note** datate (`person_note`, con autore e visibilità: tutti gli operatori, un solo ruolo, solo l'autore) e gli eventi già registrati: iscrizioni, pagamenti, comunicazioni, cambi di stato del socio, documenti, presenze in sintesi.

#### Import da Excel

- Procedura guidata **per tipo di dato**: persone e famiglie; soci (numero socio, anno di ammissione, categoria, stato); periodi associativi pagati; tessere FSN/EPS; iscrizioni in corso; rate aperte e arretrati; crediti (M6); beni in consegna.
- **Mappatura delle colonne** con suggerimenti; le mappature si salvano e si riusano.
- **Prova a vuoto** con gli errori riga per riga; **report di quadratura**: conteggi e totali importati confrontati con il file.
- Ogni import è un'esecuzione registrata (`import_run`, la stessa dell'import da CiviCRM, §16.6) e ogni record importato porta il suo riferimento (`external_ref`): rilanciare un import non crea doppioni.
- **Annullamento dell'intero import** entro N giorni, se nessuno ha ancora lavorato sui dati importati.

### M3 — Soci e tesseramento

| Funzione | Perimetro |
| --- | --- |
| Domanda di ammissione online e iscrizione a libro soci secondo la **modalità di ammissione** del tipo di tessera: delibera del consiglio, al pagamento con ratifica successiva, delegata (dettaglio sotto) | ✓ |
| Numero socio progressivo; categoria di socio da un elenco di opzioni portato dal profilo (§17.6) | ✓ |
| Quota associativa annuale distinta dai corrispettivi delle attività | ✓ |
| **Tipi di tessera** per entità giuridica: periodo **fisso** (anno solare, anno sociale da settembre) o **mobile** (una durata dall'ammissione), con **giorno di passaggio** | ✓ |
| **Periodi associativi**: il pagamento della quota crea il periodo coperto; lo storico degli anni si legge dai periodi | ✓ |
| **Stato del socio** calcolato da regole configurabili, automatiche e manuali, con i loro effetti; storico dei cambi di stato (dettaglio sotto) | ✓ |
| Rinnovo massivo a inizio periodo; **morosità come strumento**: elenco proposto dei soci scaduti, decadenza decisa dal consiglio direttivo con delibera | ✓ |
| Cessazione con **causale** dall'elenco di opzioni "Causali di cessazione" (predefinite: recesso, esclusione, decadenza, decesso, domanda respinta, annullato, trasferito ad altro ente, fusione), con delibera e motivazione dove serve; decesso da M2 | ✓ |
| Al compimento dei 18 anni, **proposta di cambio categoria** (minorenne → ordinario) con diritto di voto e quota dal periodo successivo (§13.3.1) | ✓ |
| Libro soci stampabile/esportabile, storico completo | ✓ |
| Tesseramento FSN/EPS/enti nazionali: tessera, tipo, stagione, scadenza, copertura assicurativa | ✓ |
| Export nel formato richiesto dai portali di tesseramento (CSV); import numeri tessera | ✓ |
| Integrazione diretta via API con portali federali/EPS | Escluso (quasi nessuno espone API pubbliche; verificare caso per caso) |
| Tessera digitale con QR (verifica dello stato del socio: vale se lo stato ha l'effetto "tessera valida") | ✓ |

#### Stato del socio

Lo stato dice in che posizione è oggi un socio (nuovo, in regola, in tolleranza, scaduto, sospeso…) e che cosa può fare. Non è un elenco fisso: lo definiscono le **regole di stato** dell'entità giuridica, portate dai profili e modificabili dall'ente.

| Elemento | Come funziona |
|---|---|
| **Tipo di tessera** (`membership_type`) | Nome, periodo fisso o mobile, durata (es. 1 anno), inizio del periodo fisso (es. 1/1 o 1/9), **giorno di passaggio** (chi si iscrive da quel giorno è coperto fino alla fine del periodo successivo), offerta di tipo tesseramento che lo vende (§17.8), categorie ammesse, **modalità di ammissione** (`admission_mode`, sotto) |
| **Periodo associativo** (`membership_period`) | Inizio, fine, addebito collegato, origine (pagamento, manuale, import). Il pagamento della quota crea il periodo |
| **Regola di stato** (`membership_status_rule`) | Nome e codice; **tipo di tessera** facoltativo (vuoto = vale per tutti i tipi); inizio e fine come scarto da un momento di riferimento (domanda, ammissione, inizio o fine del periodo; senza fine se manca); **manuale** sì/no, e per gli stati manuali se **chiude il rapporto** (`ends_membership`) con quale causale (`end_reason_code`); effetti: **conta come socio** (requisiti, prezzi soci, prenotazioni), **voto**, **accesso al portale**, **tessera valida**, **promemoria di rinnovo** (spenti per l'onorario); ordine: vale la prima regola che corrisponde |
| **Storico** (`membership_status_change`) | Ogni cambio con stato precedente e nuovo, data, chi l'ha fatto (vuoto se è il calcolo), motivo, delibera collegata |

- Il calcolo gira ogni notte e a ogni pagamento o modifica. Gli stati **manuali** (nei profili: richiesta, onorario, sospeso, recesso, escluso, decaduto per morosità, deceduto, domanda respinta, annullato) si assegnano con il permesso `membership.status_set` e il calcolo non li sovrascrive. Uno stato manuale che chiude il rapporto registra la cessazione nel libro soci con la sua causale (`membership.end_reason` è un codice dell'elenco "Causali di cessazione").
- **Modifica delle regole di stato**: prima di salvare, anteprima obbligatoria di chi cambia stato; i cambi si registrano nello storico con motivo "modifica della regola"; se c'è un'assemblea convocata, un avviso ricorda che l'elenco degli aventi diritto può cambiare.
- **Socio onorario**: è uno stato manuale deliberato dal consiglio, non un tipo di tessera: conta come socio, vota, ha la tessera valida, non paga la quota e non riceve promemoria né solleciti. Si toglie a mano.
- **Morosità come strumento**: la piattaforma propone l'elenco dei soci scaduti oltre la tolleranza; la decadenza la decide il consiglio direttivo e si registra con la delibera (stato manuale "decaduto per morosità" e cessazione nel libro soci). Nessuna decadenza automatica (§17.1, regola 6).
- **Socio moroso** (quota associativa non rinnovata) e **rate scadute** (corsi e servizi, M6) sono concetti separati: chi ha una rata del corso scaduta resta socio in regola, e viceversa.
- **Diritto di voto**: di default vale "iscritto da almeno tre mesi" (art. 24 CTS, salvo statuto diverso). Lo realizza la regola "nuovo" senza l'effetto voto; l'elenco degli aventi diritto di M13 parte da qui ed è correggibile.
- **Modalità di ammissione** (`membership_type.admission_mode`): `board_resolution`, predefinita per le APS (domanda → istruttoria → delibera del consiglio → libro soci); `on_payment_with_ratification` (si diventa soci al pagamento della quota; l'elenco dei soci da ratificare è uno strumento per il consiglio); `delegated` (ammette chi ha il permesso).

Esempio con i valori in uso oggi in due enti di esempio (banda ed Epops, su CiviCRM):

| Voce | Banda | Epops |
|---|---|---|
| Periodo | Fisso, anno solare dal 1/1, quota 5 € | Fisso, anno solare dal 1/1, quota 10 € |
| Giorno di passaggio | 1 ottobre | 30 novembre |
| Nuovo | 3 mesi dall'ammissione, conta come socio, senza voto | Uguale |
| In regola | Dall'inizio alla fine del periodo | Dal 3° mese alla fine del periodo |
| Tolleranza | Fino a 5 mesi dopo la fine, conta come socio | Fino a 6 mesi |
| Scaduto (non rinnovato) | Dopo la tolleranza | Uguale |
| Stati manuali | Richiesta, sospeso, recesso, escluso, decaduto per morosità, deceduto, domanda respinta, annullato | Uguali |

### M4 — Stagioni, attività, gruppi

| Funzione |
| --- |
| Stagioni con date, stato (in preparazione / aperta / chiusa), copia da stagione precedente |
| Catalogo delle offerte per sezione, con **tipi di offerta** configurabili portati dal profilo (`offer_type`, §17.8) |
| Requisiti scritti con il linguaggio delle condizioni (§17.10): età/anno di nascita, sesso, livello, documento valido, socio in regola (stato che conta come socio, M3), campi personalizzati; se un requisito manca, il suo livello decide (`severity`: avviso predefinito, approvazione, lista d'attesa, blocco; §17.1 regola 6) |
| Capienza, lista d'attesa con promozione automatica |
| Calendario ricorrente con eccezioni (festività, chiusure scuola) |
| Assegnazione tecnici e spazi |
| Passaggio di categoria a fine stagione (under 10 → under 12) |

### M5 — Iscrizioni

| Funzione | Perimetro |
| --- | --- |
| Form pubblico a passi che **derivano dall'offerta**: compaiono solo quelli che servono (chi iscrivi, offerta e opzioni, domande, documenti, dichiarazioni e consensi, pagamento); **account richiesto sì/no** per tipo di offerta (`offer_type.account_required`); posto trattenuto durante la compilazione per `hold_minutes` (sull'offerta, predefinito 10) | ✓ |
| Iscrizione di più familiari nello stesso carrello | ✓ |
| Iscrizione da segreteria (sportello) con la stessa logica | ✓ |
| Upload documenti richiesti (certificato, documento, foto) | ✓ |
| Accettazione regolamento e consensi con prova (timestamp, IP, versione testo) | ✓ |
| **Firme dei tutori** per i minori: uno o entrambi, secondo l'offerta; iscrizione "in attesa della firma del secondo tutore" finché manca (§13.3.1) | ✓ |
| Approvazione manuale opzionale per attività con selezione | ✓ |
| Rinnovo agevolato a fine stagione ("re-iscrivi" con dati precompilati) | ✓ |
| **Ritiro** dalla segreteria o richiesto dal portale, con data di efficacia (dettaglio sotto; rimborsi e crediti in M6) | ✓ |
| **Trasferimento** ad altro gruppo, corso o sezione a stagione iniziata (dettaglio sotto) | ✓ |
| **Sospensione** dell'iscrizione per infortunio, malattia, gravidanza, assenza lunga (dettaglio sotto) | ✓ |
| Firma elettronica avanzata | Escluso (OTP/checkbox con prova basta nella quasi totalità dei casi) |

#### Ritiro, trasferimento e sospensione

**Ritiro.** Lo registra la segreteria, oppure la famiglia lo chiede dal portale e la segreteria lo approva. Ha una **data di efficacia**: le rate non ancora scadute dopo quella data si annullano; per quanto già pagato valgono la regola di rimborso dell'offerta e il credito (M6). Permesso `enrollment.withdraw`.

**Trasferimento.** Un'operazione unica, "**Trasferisci**", per cambiare gruppo, corso o sezione a stagione iniziata:

- chiude l'iscrizione (stato `transferred`, con data) e apre la nuova collegata (`transferred_from_enrollment_id`); lo storico resta;
- la differenza di prezzo segue la regola di rimborso della vecchia offerta e il prezzo della nuova (pro-rata predefinito), come proposta correggibile: diventa un addebito o un credito e si ricalcolano solo le rate non pagate (M6);
- assegnazioni (maestro, orario, aula) e registro: le occorrenze future passano alla nuova offerta, quelle passate restano;
- i requisiti della nuova offerta si ricontrollano, con avvisi; la tessera federale della nuova sezione compare come promemoria;
- il trascinamento di un allievo fra gruppi (§6) apre questa stessa operazione.

**Sospensione.** Stato `suspended` con data di inizio, fine facoltativa e motivo (infortunio, malattia, gravidanza, assenza lunga):

- effetto sulle rate configurabile per tipo di offerta: sospese e spostate, dovute comunque, oppure ridotte;
- durante la sospensione la persona è esclusa da registro, convocazioni e comunicazioni del gruppo;
- alla data di fine l'iscrizione riprende da sola.

### M6 — Listini, rate e scadenzario

| Funzione |
| --- |
| Listino per attività: quota iscrizione, retta, kit, quota associativa, tesseramento |
| Piani rate configurabili (unica, 2, 3, mensile); scadenza di ogni rata da una regola (`due_rule`): data fissa, N giorni dopo l'iscrizione, giorno del mese per N mesi |
| Sconti a regola: fratelli, multi-sport **fra sezioni diverse**, socio, iscrizione anticipata, codice promo |
| Agevolazioni: ISEE, voucher comunali/regionali "dote sport", borse di studio (quota pagata da terzi) |
| Ingresso a stagione iniziata: pro-rata |
| Mora per ritardo **facoltativa**, spenta di default (scadenzario, sotto) |
| **Scadenzario** configurabile (`dunning_policy`): promemoria prima della scadenza, solleciti dopo, elenco al responsabile (dettaglio sotto) |
| Rate scadute: avviso su convocazioni e prenotazioni; il blocco dei servizi è un controllo di coerenza che l'ente attiva se vuole (§17.1 regola 6). È diverso dal socio moroso sulla quota associativa (M3) |
| **Ritiri, rimborsi e crediti**: regola di rimborso per offerta, rimborso con bonifico, tramite il provider o come **credito** riutilizzabile (dettaglio sotto) |
| **Modifica di un'iscrizione pagata** con ricalcolo del prezzo e delle sole rate non pagate (dettaglio sotto) |
| Ripartizione di un incasso fra sezioni (pacchetto multi-sport) |

#### Scadenzario delle rate

| Elemento | Come funziona |
|---|---|
| **Scadenza delle rate** (`installment_plan_line.due_rule`) | `{ kind: fixed, date }` data fissa; `{ kind: after_enrollment, days }` N giorni dopo l'iscrizione; `{ kind: monthly, day_of_month, count }` un giorno del mese per N mesi (es. il 5 di ogni mese per 9 mesi) |
| **Politica dei solleciti** (`dunning_policy`) | Sull'entità giuridica, sovrascrivibile da tipo di offerta e offerta (§17.11), predefinita dal profilo: promemoria `reminders: [ {days_before} ]`, solleciti `notices: [ {days_after} ]`, elenco delle rate scadute al responsabile dopo `escalate_after_days` |
| **Mora** | Facoltativa, spenta di default: `late_fee: { enabled, amount o percent, after_days }`. Diventa una riga di rettifica esplicita sull'addebito (§2.4), mai una modifica dell'importo della rata |
| **Blocco dei servizi** | Non sta nello scadenzario: è un controllo di coerenza sulle rate scadute, a livello avviso di default (§17.1 regola 6) |

#### Rimborsi, crediti e modifiche

| Elemento | Come funziona |
|---|---|
| **Regola di rimborso** | Per offerta o tipo di offerta, portata dai profili: nessun rimborso; pro-rata per data; pro-rata per lezioni o occorrenze restanti; trattenuta fissa (importo o percentuale). La quota associativa per impostazione predefinita non si rimborsa. Il calcolo è una **proposta** che la segreteria può correggere indicando il motivo |
| **Esito** | Bonifico, rimborso tramite il provider di pagamento se il pagamento era online (§10.3), oppure **credito**. Approvazione con il permesso `refund.approve` |
| **Credito** | Saldo riutilizzabile per persona o nucleo familiare, con scadenza facoltativa, usabile come metodo di pagamento sugli addebiti futuri (permesso `credit.use`). È lo stesso credito prepagato di M9: cambia solo l'origine (ricarica, rimborso, import) |
| **Documenti** | Le ricevute emesse non si modificano: si emette un **documento di storno o rimborso** collegato, che riduce il riepilogo per la detrazione (730). Se l'ente emette fattura elettronica, nota di credito |
| **Modifica** di un'iscrizione pagata | Aggiunta o tolta di settimane del grest, cambio di opzione o di laboratorio: il prezzo si ricalcola, la differenza diventa un nuovo addebito o un credito, e si ricalcolano solo le rate non pagate |

### M7 — Pagamenti, documenti fiscali, riconciliazione

| Funzione | Perimetro |
| --- | --- |
| Pagamento online carta/wallet tramite **provider modulari** (§10.3): Stripe per primo; SumUp, Satispay, Nexi, PayPal, GoCardless aggiungibili senza toccare il resto | ✓ |
| Addebito diretto SEPA (Stripe SEPA DD o GoCardless) per rette mensili | ✓ |
| Incassi registrati dalla segreteria (contanti, POS fisico, bonifico, assegno): data di incasso o valuta, chi paga, ripartizione su una o più rate anche di più figli, ricevuta subito stampabile o inviata per email. La famiglia ritrova pagamento e ricevuta nel portale | ✓ |
| Annullo di un incasso solo con permesso dedicato (tesoriere), con motivo e audit; mai cancellazione | ✓ |
| Chiusura di cassa contanti per operatore e giorno (incassato vs registrato) | ✓ |
| Commissioni del PSP registrate separatamente (netto ≠ lordo) | ✓ |
| Ricevuta PDF numerata per entità e serie, con i dati utili alle **detrazioni per oneri** dei ragazzi 5–18 anni: attività sportiva (art. 15 c.1 lett. i-quinquies TUIR) e corsi di musica (lett. e-quater), §8.1. La dicitura di detrazione compare solo se l'entità ha l'iscrizione al registro che la regola richiede (§8.5) | ✓ |
| **Natura dell'entrata** su ogni incasso (catalogo della piattaforma e voci dell'ente, §8.5): si blocca all'emissione della ricevuta, poi si cambia solo con uno storno | ✓ |
| Ricevuta per erogazione liberale (detraibile/deducibile, per APS/ODV/ETS) | ✓ |
| Dichiarazione riepilogativa annua per famiglia (730) | ✓ |
| **Documento di storno o rimborso** collegato alla ricevuta, che riduce il riepilogo per il 730; nota di credito per le fatture elettroniche (M6) | ✓ |
| Credito della persona o della famiglia come metodo di pagamento (M6) | ✓ |
| Fattura elettronica SdI quando il cliente la chiede (azienda, sponsor) | ✓ |
| Import estratto conto (CSV/CBI/CAMT.053) e abbinamento bonifici per causale/importo | ✓ |
| Corrispettivi telematici (bar, shop) | Escluso (fuori perimetro: registratore telematico esistente) |
| pagoPA | Escluso (non pertinente per enti privati) |

### M8 — Certificati medici e documenti a scadenza

| Funzione |
| --- |
| Tipo di documento configurabile (`document_type`, §17.8) portato dal profilo, sport, data visita, scadenza, medico/centro, file |
| Avvisi prima della scadenza ai giorni scelti per tipo di documento (`document_type.reminder_days`, es. 30, 15 e 0) al tesserato o al tutore e al responsabile |
| Semaforo in elenchi, presenze, convocazioni; a certificato scaduto un avviso (predefinito). Il blocco in presenze e convocazioni è un controllo di coerenza con `enforce_on: [attendance, convocation]`, a livello `block` solo se l'ente lo sceglie (§17.1 regola 6) |
| Convenzioni con centri di medicina sportiva (prenotazione visita) |
| Stesso meccanismo per altri documenti a scadenza: casellario staff, brevetti, abilitazioni BLSD, patentini tecnici |

### M9 — Impianti e prenotazioni

| Funzione | Perimetro |
| --- | --- |
| Anagrafica impianti, spazi, spazi divisibili, orari di apertura, chiusure | ✓ |
| Planner settimanale per spazio/sezione con occupazione da allenamenti ricorrenti | ✓ |
| Assegnazione fasce orarie alle sezioni (la palestra comunale divisa fra calcio a 5, volley, basket) | ✓ |
| Prenotazione online di slot per soci ed esterni | ✓ |
| Tariffe per fascia oraria, giorno, socio/non socio, illuminazione, durata | ✓ |
| **Numero di persone** nella prenotazione, con minimo e massimo per spazio; prezzo a slot, a persona, base più persone in più, a scaglioni, a persona per categoria, oppure con **formula** (dettaglio sotto) | ✓ |
| Regole: anticipo massimo, durata min/max, limite prenotazioni attive, cancellazione gratuita entro X ore, no-show | ✓ |
| Pagamento anticipato, in loco, o quota divisa fra giocatori (padel/tennis a 4) | ✓ |
| Pacchetti, carnet, abbonamenti, credito prepagato (lo stesso credito dei rimborsi, M6) | ✓ |
| **Servizi su appuntamento**: si prenotano insieme una persona dello staff ed eventualmente uno spazio (dettaglio sotto) | ✓ |
| Lista d'attesa su slot occupato, cerco-giocatore/matchmaking | Escluso (è il prodotto di Playtomic: non competerci) |
| Prenotazione ricorrente (stagionale) per esterni con contratto | ✓ |
| Check-in con QR, integrazione serrature/luci smart | ✓ |
| Calendario pubblico in sola lettura, embed sul sito | ✓ |

#### Numero di persone e prezzo

**Numero di persone.** Ogni spazio ha un minimo e un massimo di persone per prenotazione (padel 2–4, calcetto 8–14, sala riunioni 1–30); fuori dai limiti la prenotazione non parte. Chi prenota indica il numero; i nomi sono facoltativi e servono per la quota divisa e per il prezzo socio dei singoli partecipanti. Il numero si modifica fino a X ore prima (regola dello spazio) e il prezzo si ricalcola; dopo vale l'ultimo numero dichiarato, senza rimborso per chi manca salvo regola diversa dell'ente.

**Modi di calcolo della tariffa**, combinabili con le condizioni di fascia, giorno, socio/non socio e luce:

| Modo | Esempio |
|---|---|
| A slot | Calcetto 60 € l'ora, qualunque sia il numero |
| A persona | Sala pesi 5 € a persona |
| Base più persone in più | 40 € fino a 10 persone, poi 3 € per ogni persona in più |
| A scaglioni | 1–10 persone 50 €, 11–20 persone 80 € |
| A persona per categoria | Soci 4 €, non soci 7 € (servono i nomi dei partecipanti) |
| **Formula** | Modalità avanzata per i casi che i modi sopra non coprono |

La quota divisa fra i partecipanti si applica sul totale calcolato.

**Formula.** Un'espressione **MiniJinja**, lo stesso linguaggio dei modelli dei documenti (§20.4.1), valutata in modo isolato (`compile_expression` del crate `minijinja`, ambiente ristretto) e con un limite di calcolo. Variabili in inglese messe a disposizione dalla piattaforma: `people`, `members`, `non_members`, `hours`, `start_hour`, `weekday`, `lights`, `is_member` (del prenotante). Funzioni: `min`, `max`, `round`, `ceil` e la condizione `a if condizione else b`.

| Caso | Formula |
|---|---|
| Base più persone in più | `40 + max(0, people - 10) * 3` |
| Soci e non soci | `members * 4 + non_members * 7` |
| Scaglioni | `50 if people <= 10 else 80` |
| Luce dopo le 18 | `hours * 30 + (8 if start_hour >= 18 else 0)` |
| Sconto oltre le 2 ore | `hours * 30 * (0.9 if hours > 2 else 1)` |

Regole della formula:
- **Anteprima obbligatoria** prima di salvare: tabella dei prezzi da 1 al massimo di persone, per soci e non soci.
- Risultato arrotondato al centesimo e calcolato in centesimi interi (mai numeri a virgola mobile per gli importi); mai negativo; tetto massimo configurabile. Una formula che non rispetta questi vincoli, o che usa variabili sconosciute, non si salva.
- Ogni tariffa porta anche una **descrizione del calcolo** con segnaposto (`{{ people }} persone: 40 € + {{ extra }} × 3 €`), che finisce su conferma e ricevuta al posto della formula.
- Ogni modifica è una nuova versione con validità; prenotazioni e addebiti già creati tengono il prezzo con cui sono nati.
- Scrivere o modificare formule richiede un permesso dedicato (`rate.formula`); gli altri usano i modi predefiniti.

Lo stesso tipo di formula è disponibile anche come effetto delle **regole di prezzo** (B5) per iscrizioni e turni, quando le regole predefinite di sconto e maggiorazione non bastano, con le stesse protezioni: anteprima obbligatoria su iscrizioni d'esempio, risultato mai negativo, tetto massimo, permesso `rate.formula`.

#### Partecipanti e campi personalizzati

**Elenco dei partecipanti**, configurabile per spazio. È un elenco proprio della prenotazione, non un campo personalizzato, perché alimenta anche prezzo (soci e non soci, variabili `members` e `non_members` delle formule), quota divisa, check-in ed esportazioni.

| Impostazione | Esempio |
|---|---|
| Elenco | Non richiesto, facoltativo oppure obbligatorio |
| Quando va completato | Alla prenotazione, oppure entro X ore prima dell'inizio: si prenota subito e i nomi si aggiungono dopo; senza elenco completo alla scadenza la prenotazione riceve un sollecito e poi, se l'ente lo prevede, viene annullata |
| Dati per partecipante | Nome e cognome sempre; facoltativi o obbligatori data di nascita, email, telefono, codice fiscale |
| Numero | Tante righe quante le persone dichiarate; aggiungere una riga oltre il numero aumenta il numero e ricalcola il prezzo, entro il termine e il massimo dello spazio |

- **Soci**: un partecipante si riconosce come socio dal numero di tessera o, per chi prenota con un account, scegliendolo fra i soci dell'ente (vede solo nome e cognome, nessun altro dato). Chi non è riconosciuto paga come non socio.
- **Quota divisa**: ogni partecipante può ricevere il link per pagare la sua parte, se ha un'email.
- **Check-in**: all'ingresso si segnano i presenti sull'elenco.
- **Esportazioni**: l'elenco della prenotazione e quello di un giorno o di uno spazio, per assicurazione e sicurezza della sala.
- **Privacy**: i partecipanti non hanno dato i loro dati direttamente all'ente. Si chiedono solo i dati attivati, chi prenota vede un'informativa che dichiara di aver comunicato ai partecipanti, e i dati dei partecipanti non soci si cancellano dopo un periodo fissato dall'ente (es. 12 mesi, al massimo 24 per i limiti della piattaforma, M18), lasciando solo il numero di persone.

**Campi personalizzati** (§17.6) su due livelli, limitabili a uno spazio o a un gruppo di spazi:
- **della prenotazione**: motivo dell'uso della sala, "serve il proiettore", nome della squadra;
- **di ogni partecipante**: numero di tessera federale, "certificato medico valido".

Valgono le regole generali dei campi: obbligatorietà, classificazione privacy, filtri, esportazioni e uso nelle regole (es. la prenotazione non si conferma se manca il numero di tessera di un partecipante). Funzionano come i biglietti nominativi degli eventi (§18).

#### Servizi su appuntamento

La prenotazione si generalizza: si prenotano **risorse**, cioè spazi e persone dello staff (con le disponibilità di `resource_availability`) ed eventualmente beni. Esempi: lezione privata di tennis o padel con istruttore e campo, masterclass a slot, prova strumento, colloquio con il direttore, visita medica in sede.

| Elemento | Come funziona |
|---|---|
| **Tipo di offerta su appuntamento** | Modo di erogazione `appointment` (B4): durata; prezzo con gli stessi modi di calcolo delle tariffe, formula compresa; risorse richieste: una persona dello staff con il requisito giusto (regola di abbinamento `staff_match_rule`, §17.7) e uno spazio facoltativo; anticipo e cancellazione come le prenotazioni |
| Disponibilità | Intersezione fra la disponibilità dello staff e gli spazi liberi |
| Sovrapposizioni | Nessuna, con gli stessi vincoli `EXCLUDE` nel database già usati per spazi e maestri (§2.5, §15.3) |
| Calendario dello staff | La prenotazione crea anche un'**occorrenza** nel calendario della persona dello staff, che entra nel registro (§15.4) e nel riepilogo per i compensi (M11) |
| Modello dati | `booking_resource` (`booking_id`, `resource_kind`: spazio, persona, bene; `resource_id`). **Scelta**: `booking.space_id` resta, per compatibilità, come spazio principale (vuoto per un appuntamento senza spazio); `booking_resource` contiene le altre risorse: persona dello staff, beni, eventuali spazi aggiuntivi |

### M10 — Attività sportiva

| Funzione | Perimetro |
| --- | --- |
| Registro presenze da smartphone del tecnico (anche offline), con stati delle presenze configurabili per tipo di offerta (§15.4) | ✓ |
| Calendario gare, convocazioni con risposta (sì/no/forse), trasporto | ✓ |
| Risultati e classifiche minime | ✓ |
| Statistiche giocatore, video, schede allenamento | Escluso (prodotti dedicati) |
| Report presenze per atleta/gruppo/sezione | ✓ |

### M11 — Staff, lavoro sportivo, volontari

| Funzione | Perimetro |
| --- | --- |
| Anagrafica staff con qualifica, titoli/patentini, documenti a scadenza (casellario per chi lavora con minori) | ✓ |
| Inquadramento: volontario, collaborazione sportiva (co.co.co. riforma), prestazione occasionale, dipendente, P.IVA | ✓ |
| Compensi, monitoraggio delle soglie annue per persona (cumulate su tutti gli enti dichiarati dal collaboratore) | ✓ |
| **Coordinate di pagamento inserite dal collaboratore** (maestri, allenatori, istruttori) dal proprio portale: IBAN con controllo di validità (lunghezza per paese, cifra di controllo), intestatario, eventuale cointestazione; storico delle versioni con data di validità | ✓ |
| Protezione dal cambio fraudolento dell'IBAN (tipico dopo il furto di un account): conferma via email e 2FA, avviso automatico al tesoriere e al collaboratore sull'indirizzo precedente, nuovo IBAN usabile solo dopo la verifica del tesoriere | ✓ |
| IBAN visibile per intero solo al tesoriere e al collaboratore stesso (agli altri le ultime 4 cifre), cifrato nel database, ogni lettura nell'audit | ✓ |
| Distinta dei compensi del mese esportata come bonifico SEPA multiplo (file XML ISO 20022 `pain.001`) da caricare nell'home banking | ✓ |
| Stesso meccanismo, facoltativo, per i rimborsi alle famiglie | ✓ |
| Rimborsi spese documentati e forfettari, rimborsi chilometrici; avviso con riferimento alla delibera se un rimborso supera i limiti (controllo di coerenza: blocco solo se l'ente lo sceglie, §17.1 regola 6) | ✓ |
| Dati per le comunicazioni RASD e per il consulente del lavoro (export, non invio diretto) | ✓ |
| Cedolini, F24, CU, calcolo di contributi e ritenute | Escluso (al consulente del lavoro) |
| Registro volontari (ETS) con assicurazione; avviso se un volontario ha anche un rapporto di lavoro con l'ente (controllo di coerenza: blocco solo se l'ente lo sceglie, §17.1 regola 6) | ✓ |
| Safeguarding: responsabile protezione minori, modelli organizzativi, codice di condotta accettato, segnalazioni riservate | ✓ |

### M12 — Contabilità per cassa ed esportazioni

La piattaforma dà strumenti, non rendiconti: registra i movimenti, li classifica e li esporta. Rendiconto e dichiarativi li prepara il commercialista con il suo software.

| Funzione | Perimetro |
| --- | --- |
| Prima nota per cassa alimentata automaticamente da pagamenti, rimborsi, compensi | ✓ |
| Spese e fornitori, allegato giustificativo | ✓ |
| **Tag** creati dall'ente (nome, colore, a cosa si applicano) su incassi e pagamenti, spese, rimborsi e compensi, assegnabili anche in blocco | ✓ |
| Centri di costo facoltativi: sezioni, eventi, progetti, raccolte fondi | ✓ |
| **Conti di cassa e banca** con saldo iniziale per esercizio; **giroconti** fra conti | ✓ |
| Natura dell'entrata su ogni incasso, dal catalogo della piattaforma o da una voce dell'ente collegata (§8.5), predefinita dalla voce di listino e modificabile fino all'emissione della ricevuta (poi solo con uno storno): distingue istituzionale e commerciale (es. sponsorizzazioni, regime 398/1991) | ✓ |
| **Esportazione Excel** dei movimenti filtrabile per periodo, tag, centro di costo, sezione, natura dell'entrata; un modello di esportazione d'esempio con colonne vicine al rendiconto per cassa ETS (modello D), §20.2 | ✓ |
| Export per il commercialista (CSV/XLSX, eventualmente tracciati per software contabili) | ✓ |
| Piano dei conti ministeriale obbligatorio, rendiconti generati (per cassa, per sezione, raccolte fondi), budget, motore IVA, partita doppia, bilancio per competenza, dichiarativi | Escluso (al commercialista, che riceve le esportazioni) |

### M13 — Organi sociali e libri

| Funzione |
| --- |
| Organi con **tipo da catalogo** (`body_type`, es. assemblea, consiglio direttivo, organo di controllo) e le sue capacità (delibera, libro di legge, quorum); composizione e mandati |
| Convocazione assemblea con ordine del giorno, invio tracciato a tutti i soci aventi diritto |
| Elenco degli aventi diritto al voto **proposto** dagli stati del socio (effetto "voto", M3) e correggibile a mano con motivo; deleghe con limite per delegato |
| Convocazione anche per affissione o per posta ai soci senza email, con la modalità usata registrata |
| Registro presenze, quorum calcolato dalla regola del tipo di organo (`quorum_rule`: presenza minima e maggioranza per prima e seconda convocazione, con parametri definiti nel dizionario dei dati), esiti votazioni, verbale |
| Libri sociali digitali: soci, adunanze assemblea, adunanze CD, organo di controllo, volontari |
| Votazioni **palesi o segrete**, online o in presenza; **assemblea a distanza** se lo statuto la prevede (dettaglio sotto) |
| **Ricambio delle cariche**: ruoli collegati alle cariche, **passaggio di consegne** con lista di controllo (dettaglio sotto) |

#### Votazioni e assemblea a distanza

| Elemento | Come funziona |
|---|---|
| Tipo di votazione | **Palese** o **segreta** (elezione delle cariche e dove lo statuto lo chiede) |
| Voto segreto online | Si registra **chi ha votato** separatamente da **cosa ha votato**: ogni votante usa un token monouso e il voto non è collegato alla persona. Risultati visibili solo alla chiusura; scelta multipla fino a N candidati; schede bianche e nulle |
| Voto segreto in presenza | Si registrano solo i totali dello spoglio |
| Deleghe | Quelle già previste valgono anche nel voto online, entro i limiti dello statuto |
| **Assemblea a distanza** | Se lo statuto la prevede: collegamento video esterno (link), presenze registrate anche da remoto, voto online durante la seduta; il verbale riporta modalità e presenti |

#### Ricambio delle cariche

- Un'assegnazione di ruolo (M1, §4.1) può derivare da una **carica** (`office`): nasce con la nomina e scade da sola alla fine del mandato, con un avviso prima della scadenza.
- **Passaggio di consegne**: quando cambia una carica, una lista di controllo con lo stato di ogni voce: ruoli, firma nei documenti (`signature.president`, §20.4.1), referente del provider di pagamento e verifica dell'identità (§13.5), email di servizio, domini (§13.13), credenziali delle integrazioni (§10.4).
- L'ente dovrebbe avere **almeno due amministratori**: se ne ha uno solo, un avviso lo ricorda. Se resta senza, vale il recupero dell'accesso (§13.3).

### M14 — Comunicazioni

| Funzione | Perimetro |
| --- | --- |
| Email transazionali (conferma iscrizione, ricevuta, sollecito, certificato in scadenza) | ✓ |
| Email massive a segmenti (sezione, gruppo, soci morosi, rate scadute, genitori under 14) con template | ✓ |
| **Notifiche** su email, push del browser o della PWA, SMS, Telegram, con catalogo dei tipi di avviso e preferenze per utente (dettaglio sotto) | ✓ |
| **Centro notifiche** nel portale e nel back-office (non lette, archivio) | ✓ |
| **Riepilogo giornaliero** per la segreteria e i responsabili al posto di un avviso per ogni evento (configurabile) | ✓ |
| SMS a consumo, con costo visibile prima dell'invio massivo | ✓ |
| **Rimbalzi e disiscrizione**: email non valide, categoria servizio o newsletter, `List-Unsubscribe` (dettaglio sotto) | ✓ |
| WhatsApp Business API | Escluso (costoso e vincolante; un link a gruppo/canale basta) |
| Bacheca/news per sezione, documenti condivisi (regolamenti, moduli) | ✓ |
| Storico comunicazioni per persona | ✓ |

#### Notifiche, preferenze ed email

| Elemento | Come funziona |
|---|---|
| **Tipi di avviso** | Catalogo della piattaforma: ricevuta, sollecito, lezione annullata o spostata, convocazione, documento in scadenza, nuova iscrizione da approvare… Ogni tipo è **di servizio** (non si disattiva: ricevute, solleciti, variazioni delle lezioni) oppure **facoltativo**. Il catalogo dice se l'ente può rendere obbligatorio un tipo facoltativo (`can_be_mandatory`); la categoria newsletter non diventa mai obbligatoria |
| **Canali** | Email, push del browser o della PWA, SMS, Telegram; ogni avviso è un messaggio (`message`) multicanale |
| **Preferenze** | Ogni utente sceglie nel portale, per tipo di avviso e canale, che cosa ricevere; l'ente decide i valori predefiniti |
| **Centro notifiche** | Nel portale e nel back-office: avvisi non letti e archivio |
| **Riepilogo giornaliero** | Per la segreteria e i responsabili, un riepilogo al giorno invece di un avviso per ogni evento; configurabile |
| **SMS** | A consumo, con un credito dell'ente (§13.6) o con il provider dell'ente (§10.4); costo visibile prima di un invio massivo |
| **Categoria del messaggio** | **Servizio** (sempre inviato) oppure **newsletter o promozione**, con link di disiscrizione e intestazione `List-Unsubscribe` con disiscrizione in un clic. La disiscrizione aggiorna le stesse preferenze delle notifiche |
| **Rimbalzi** | Rimbalzo permanente: indirizzo segnato come non valido sulla persona (visibile nella scheda, escluso dagli invii, avviso alla segreteria). Rimbalzo temporaneo: nuovi tentativi. Segnalazione di spam: vale come disiscrizione. Con un SMTP proprio dell'ente la piattaforma non riceve i rimbalzi (§10.4) |

### M15 — Portale socio / PWA

| Funzione | Perimetro |
| --- | --- |
| Profilo, famiglia, consensi | ✓ |
| Iscrizioni e stato, richiesta di ritiro (M5), piani rate, paga ora, credito disponibile, ricevute scaricabili | ✓ |
| Certificati: stato e caricamento | ✓ |
| Calendario personale (allenamenti, gare, prenotazioni) e convocazioni | ✓ |
| Centro notifiche e preferenze per tipo di avviso e canale (M14) | ✓ |
| Prenotazioni di campi e di servizi su appuntamento (M9) | ✓ |
| Tessera digitale | ✓ |
| App nativa iOS/Android | Escluso (PWA installabile; nativa solo se servono push iOS affidabili o NFC) |

### M16 — Inventario, consegne e prestiti

Beni dell'ente (strumenti, divise, attrezzature sportive, materiale per eventi) e loro movimenti verso persone o altri enti, con storico completo. Ampliato il 30/10/2026 su richiesta: per la scuola di musica e la banda serve sapere in ogni momento chi ha quale strumento, divisa o attrezzatura, da quando, in che condizioni e con quali documenti.

**Beni**

| Funzione |
| --- |
| Categorie configurabili (strumento, divisa, attrezzatura, materiale) con campi propri: marca, modello, matricola, taglia, colore, accessori compresi (custodia, bocchino, ance) |
| Due modi di gestione: **bene singolo** con matricola (un clarinetto) e **articolo a quantità** per taglia (10 giacche taglia 48) |
| Sezione o centro di costo proprietario, ubicazione (sede, armadio, aula), stato e condizione da **elenchi di opzioni** portati dal profilo, con attributi di comportamento (`available`, `on_loan`, `retired`…): es. stati disponibile, consegnato, in riparazione, smarrito, dismesso; condizioni nuovo, buono, da revisionare, danneggiato |
| Provenienza: acquisto (fornitore, data, valore, fattura allegata), donazione, contributo pubblico o bando (collegato alla pratica del contributo) |
| Foto e documenti allegati al bene (fattura, garanzia, certificato, manuale) |
| Manutenzioni e riparazioni: data, laboratorio, costo, esito; revisioni periodiche con scadenza e promemoria |
| Dismissione: venduto, rottamato, smarrito, rubato, con motivo, data ed eventuale delibera |
| Etichetta con QR stampabile; scansione dal telefono per aprire la scheda o registrare una consegna |
| Valore dei beni per sezione e per anno, per lo stato patrimoniale degli enti che lo tengono |

**Consegne e restituzioni**

| Funzione |
| --- |
| Consegna a una persona (allievo, socio, maestro) o a un altro ente (es. tavoli al Comune) |
| Tipo di consegna da un elenco di opzioni del profilo, es. **dotazione** (divisa del socio), **comodato gratuito**, **noleggio** con quota (collegato all'opzione "strumento dell'associazione" scelta all'iscrizione, §15.3), **prestito temporaneo** (un concerto, un evento) |
| Data di consegna, data prevista di restituzione, condizione e foto all'uscita e al rientro, accessori consegnati |
| **Documenti**: verbale di consegna o contratto di comodato generato in PDF dai dati, firmato dal socio o dal tutore; copia firmata caricata; stato "firmato ricevuto" |
| **Cauzione** come deposito da restituire (non un'entrata), trattenuta parziale per danni con motivo |
| Addebito di danni o mancata restituzione come addebito alla persona (M6) |
| Restituzione parziale (strumento rientrato, custodia no) e passaggio diretto da un allievo a un altro con verbale |
| **Storico** completo per bene (chi l'ha avuto, quando, in che stato) e per persona (cosa ha avuto e cosa ha ancora) |
| Avvisi: restituzione scaduta, fine anno scolastico, **cessazione da socio o ritiro dal corso con beni ancora in consegna** |
| Richiesta di uno strumento dal portale (tipo di strumento, periodo) con coda di attesa |
| Kit compreso nell'iscrizione (es. maglia, borsa) con taglia e consegnato sì/no |

**Inventario periodico**

| Funzione |
| --- |
| Sessione di inventario: elenco atteso per ubicazione, spunta con scansione del QR, differenze (mancanti, trovati non registrati, stato cambiato) |
| Verbale di inventario in PDF, firmato dal responsabile |

**Portale e permessi**

| Chi | Cosa |
|---|---|
| Responsabile inventario (ruolo con ambito ente o sezione) | Tutto: beni, consegne, documenti, inventari |
| Segreteria | Consegne e restituzioni, documenti, cauzioni |
| Maestro / allenatore | In sola lettura, i beni consegnati ai **propri allievi** (§15.5) |
| Socio, genitore | Nel portale: beni in consegna, scadenze, documenti firmati; richiesta di uno strumento |

**Fuori perimetro**: shop online di merchandising (X: Shopify o SumUp Store se serve), gestione di magazzino con ordini ai fornitori.

### M17 — Report, export, integrazioni

| Funzione |
| --- |
| Dashboard: iscritti per sezione/stagione, incassato vs atteso, rate scadute, soci morosi, certificati in scadenza, occupazione impianti |
| Export XLSX/CSV di ogni elenco filtrato |
| Webhook configurabili su eventi istantanei e a tempo (§19) |
| API pubblica documentata (OpenAPI) |
| Integrazione calendario (iCal feed) |
| Sito web: widget iscrizioni/prenotazioni/calendario |

### M18 — Piattaforma e conformità

| Funzione |
| --- |
| Multi-tenant (più enti sulla stessa istanza) con isolamento RLS, dettaglio al §13 |
| GDPR: registro trattamenti, informative versionate, export dati personali, cancellazione/anonimizzazione nel rispetto degli obblighi di conservazione (documenti contabili 10 anni) |
| Retention automatica (es. dati minori non più iscritti, documenti scaduti) entro i **limiti della piattaforma** (`platform.retention_limit`: minimo e massimo per categoria, es. cestino 7–90 giorni, partecipanti non soci al massimo 24 mesi, annullamento delle operazioni), con valore predefinito dal profilo |
| **Cestino**: eliminazione reversibile con ripristino entro N giorni (§6); non sostituisce la cancellazione per i diritti degli interessati |
| Backup cifrati, restore testato |
| Log accessi ai dati sanitari (certificati sono dati sanitari: art. 9 GDPR) |
| Accessibilità WCAG 2.1 AA sulle pagine pubbliche e sul portale |
| Interfaccia multilingua: italiano, inglese, tedesco e altre lingue su richiesta (§14) |

---

## 4. Ruoli e permessi

Matrice dei ruoli predefiniti: è il **valore predefinito dei profili** (§17.3), che l'ente modifica o amplia combinando i permessi (§4.1). L'**ambito** si assegna al momento dell'attribuzione del ruolo (es. "Responsabile di sezione — Volley").

| Area | Admin ente | Segreteria | Tesoriere | Resp. sezione | Tecnico | Gestore impianti | Socio/Genitore | Revisore |
|---|---|---|---|---|---|---|---|---|
| Configurazione ente/sezioni | CRUD | – | – | – | – | – | – | R |
| Anagrafiche | CRUD | CRUD | R | CRUD (sezione) | R (gruppo, solo contatti) | R (nome) | proprie | R |
| Dati sanitari (certificati) | R | CRUD | – | R (sezione) | stato semaforo | – | propri | – |
| Soci/libro soci | CRUD | CRU | R | R | – | – | proprio | R |
| Iscrizioni | CRUD | CRUD | R | CRUD (sezione) | R (gruppo) | – | proprie | R |
| Listini/rate | CRUD | R | CRUD | CRUD (sezione) | – | – | proprie | R |
| Pagamenti/ricevute | R | CR | CRUD | CR (sezione) | – | CR (prenotazioni) | propri | R |
| Storno/rimborso | – | – | CRUD | richiesta | – | – | – | R |
| Prenotazioni impianti | CRUD | CRUD | R | CRUD (spazi assegnati) | R | CRUD | proprie | – |
| Presenze/convocazioni | R | R | – | CRUD (sezione) | CRUD (gruppo) | – | proprie | – |
| Staff/compensi | CRUD | R | CRUD | R (sezione) | propri | – | – | R |
| Prima nota/esportazioni | R | – | CRUD | R (sezione) | – | – | – | R |
| Organi/assemblee/libri | CRUD | CRU | R | – | – | – | proprie convocazioni/voto | R |
| Comunicazioni massive | tutte | tutte | rate scadute, soci morosi | sezione | gruppo | prenotanti | – | – |

Regole trasversali:
- Separazione dei compiti: chi registra un incasso manuale non può stornarlo. È un controllo di coerenza portato dai profili, di cui l'ente sceglie il livello (§17.1 regola 6): negli enti piccoli, dove è la stessa persona, scende ad avviso.
- Ogni accesso a dati sanitari e ogni operazione su soldi finisce nell'audit log.
- Il tecnico vede solo ciò che serve sul campo: nome, contatti d'emergenza, semaforo certificato. Non vede la situazione economica.
- I nomi dei ruoli sono etichette configurabili (es. "Tecnico" → "Maestro" nella scuola di musica, §15.2): cambiare l'etichetta non cambia i permessi del ruolo. Per tecnici e maestri si usa l'ambito "persone assegnate" (i propri allievi, §15.5).


### 4.1 Modello dei permessi: permessi granulari, ruoli, ambiti

- **Permessi granulari** definiti dalla piattaforma, uno per azione su una risorsa, con codice in inglese nel formato `<risorsa>.<azione>` (es. `person.read`, `person.write`, `health_data.read`, `enrollment.approve`, `payment.record`, `payment.void`, `movement.read`, `price_list.write`, `role.assign`); l'interfaccia mostra etichette tradotte. L'ente non crea permessi, li combina.
- **Ruoli** = insiemi di permessi. I profili portano ruoli predefiniti (segreteria, tesoriere, responsabile di sezione, maestro…), con i permessi della matrice del §4 come valore iniziale; l'ente li modifica o ne crea di nuovi combinando i permessi.
- **Assegnazione con ambito**: lo stesso ruolo si assegna a una persona con uno di questi ambiti: **ente**, **entità giuridica**, **sezione/unità**, **offerta**, **persone assegnate** (allievi del maestro, ragazzi dell'animatore). Per più sezioni si fanno più assegnazioni. Esempi: *tesoriere della sola sezione pallavolo*; *amministratore della scuola di musica*; *segreteria di tutto l'ente*.
- **Più assegnazioni si sommano**: una persona può essere tesoriere della pallavolo e allenatore dell'Under 12 del calcio; vale l'unione, ciascun permesso nel suo ambito.

**Regole per gli ambiti di sezione**

| Situazione | Regola |
|---|---|
| Dati di una sezione | Chi ha ambito di sezione vede e modifica iscrizioni, offerte, listini, registro, staff, beni e centro di costo **solo di quella sezione** |
| Persone iscritte a più sezioni | La scheda anagrafica è condivisa; il responsabile della pallavolo vede i dati anagrafici e le iscrizioni alla pallavolo, non quelle al calcio |
| Un incasso che copre rate di più sezioni | Il tesoriere di sezione vede l'incasso e la sola parte allocata alle rate della sua sezione; può registrare incassi solo su rate della sua sezione |
| Permessi che per natura riguardano l'entità giuridica | Numerazione delle ricevute, regole fiscali, libro soci, organi e delibere, integrazioni, identità visiva e domini restano a livello di entità: in un ruolo assegnato a una sezione questi permessi **non hanno effetto**, e la schermata dei ruoli lo segnala |
| Prima nota ed esportazioni | Con ambito di sezione si vedono i movimenti del centro di costo della sezione; i movimenti e le esportazioni di tutta l'entità richiedono l'ambito di entità |
| **Assegnare ruoli** (`role.assign`) | Un amministratore di sezione può assegnare ruoli solo **dentro la propria sezione** e solo con permessi che possiede già: nessuno può dare ad altri più di quanto ha |
| Dati sanitari e riservati | Restano legati al permesso dedicato anche dentro l'ambito: un amministratore di sezione non vede le schede sanitarie se il suo ruolo non include `health_data.read` |
| Separazione dei compiti | Le regole valgono anche per ambito: chi registra un incasso nella sezione non può annullarlo, salvo che l'ente abbia abbassato il controllo ad avviso |

**Verifica**: ogni endpoint controlla permesso **e** ambito sul server; i test di isolamento (§13.2) hanno un equivalente per le sezioni: il tesoriere della pallavolo non deve poter leggere né modificare dati del calcio, nemmeno chiamando l'API direttamente.

---

## 5. Flussi principali

### 5.1 Iscrizione online di un minore (caso più frequente)

1. Il genitore apre il link della sezione (o la pagina pubblica dell'ente) e sceglie la stagione.
2. Login o creazione account (email verificata), se il tipo di offerta lo richiede; altrimenti solo i dati di contatto con email verificata (`offer_type.account_required`). I passi successivi sono solo quelli che l'offerta prevede (M5).
3. Aggiunge il figlio: CF validato; il sistema riconosce se la persona esiste già (ex iscritto) e propone il collegamento, previa verifica.
4. Sceglie l'attività: il sistema filtra per età, mostra posti residui o lista d'attesa.
5. Se richiesto, domanda di ammissione a socio (per il minore, firmata dal tutore).
6. Carica certificato medico, o dichiara che lo porterà: che cosa succede se manca lo decide il livello del requisito (avviso predefinito, approvazione o blocco, §17.1 regola 6).
7. Accetta regolamento, informativa privacy, consenso immagini (separato e facoltativo). Se l'ente chiede la firma di entrambi i tutori, l'iscrizione resta "in attesa della firma del secondo tutore", che riceve un promemoria (§13.3.1).
8. Riepilogo economico: quota associativa + tesseramento + retta con piano rate scelto + sconti calcolati.
9. Paga la prima rata online o sceglie bonifico/contanti (iscrizione "in attesa di pagamento" con scadenza).
10. Conferma: email con riepilogo, ricevuta del pagamento, calendario.
11. Lato ente: notifica alla sezione, coda "da approvare" se attività a selezione, coda "domande di ammissione" per il CD.

### 5.2 Prenotazione campo da parte di un esterno

1. Pagina pubblica dell'impianto → sceglie sport/spazio e data → slot liberi con prezzo.
2. Blocco temporaneo dello slot durante il checkout (`hold_minutes` della regola di prenotazione, predefinito 10 minuti).
3. Dati minimi (nome, email, telefono) o login; consenso privacy.
4. Pagamento online; se fallisce o scade, lo slot torna libero.
5. Conferma con QR / codice; promemoria il giorno prima.
6. Cancellazione dal link: rimborso automatico se entro il termine, altrimenti credito o nulla secondo regola.

### 5.3 Ciclo rate e solleciti

Job giornaliero secondo la politica dei solleciti (`dunning_policy`, M6): rate in scadenza → promemoria ai giorni indicati; rate scadute → solleciti ai giorni indicati e mora se attivata; dopo `escalate_after_days` → elenco delle rate scadute al responsabile di sezione; il blocco dei servizi è un controllo di coerenza, attivo solo se l'ente lo sceglie. Le rate scadute non toccano lo stato del socio, che dipende solo dalla quota associativa (M3). Ogni pagamento ricevuto (webhook PSP o registrazione manuale) chiude le rate allocate e annulla i solleciti pendenti. Un ritiro annulla le rate non scadute dopo la data di efficacia; una sospensione le sposta, le riduce o le lascia dovute secondo il tipo di offerta (M5). Promemoria e solleciti sono avvisi di servizio: arrivano anche a chi ha spento gli avvisi facoltativi (M14).

### 5.4 Chiusura stagione e apertura della successiva

Copia struttura (gruppi, listini, calendari) → passaggi di categoria → campagna di rinnovo agli iscritti uscenti con precedenza fino a una data → apertura pubblica → archiviazione della stagione chiusa (sola lettura) → riepilogo economico per sezione.

### 5.5 Assemblea dei soci

Delibera di convocazione → elenco proposto degli aventi diritto (stati del socio, M3), corretto se serve → invio tracciato (affissione o posta per chi non ha email) → raccolta deleghe → registrazione presenze, anche da remoto nell'assemblea a distanza → votazioni palesi o segrete → verbale con modalità e presenti → inserimento nel libro delle adunanze.

### 5.6 Ritiro o cambio di gruppo a stagione iniziata

1. La famiglia chiede il ritiro dal portale, oppure la segreteria registra un ritiro o un trasferimento (anche trascinando l'allievo in un altro gruppo).
2. Data di efficacia; per il trasferimento, scelta della nuova offerta e controllo dei suoi requisiti (avvisi).
3. Proposta di calcolo dalla regola di rimborso dell'offerta; la segreteria la conferma o la corregge con motivo.
4. Rate non pagate annullate o ricalcolate; la differenza diventa rimborso, credito o nuovo addebito; per quanto rimborsato, documento di storno collegato alla ricevuta (M6).
5. Registro e assegnazioni: le occorrenze future si chiudono o passano alla nuova offerta.
6. Avviso alla famiglia; avviso alla segreteria se ci sono beni in consegna (M16).

---

## 6. Requisiti non funzionali

| Tema | Requisito |
|---|---|
| Utenti target | Volontari non tecnici: ogni operazione frequente in ≤ 3 click, linguaggio dell'associazionismo, non del software |
| Mobile | Portale e app tecnico usabili da smartphone; presenze anche offline con sincronizzazione |
| **Spostamenti a trascinamento** | Ogni spostamento si fa trascinando: schede fra le colonne di una bacheca (iscrizioni, pratiche, prestiti), widget della home, colonne delle esportazioni, volontari nei turni, lezioni e prenotazioni nel planner degli spazi, blocchi dell'editor dei documenti, allievi fra gruppi (apre il trasferimento, M5). Durante il trascinamento si vede dove l'elemento andrà e se lo spostamento è ammesso (es. una sovrapposizione nel planner è segnalata prima del rilascio). Ogni trascinamento ha un'**alternativa da tastiera e con pulsanti** (WCAG 2.2, criterio 2.5.7) e su telefono si attiva con una pressione prolungata |
| **Ricerca globale** | Una barra di ricerca sempre disponibile per persone, numeri di socio, tessere e ricevute, con i risultati filtrati dai permessi (M2) |
| **Cestino** | Le eliminazioni sono reversibili (`deleted_at`, `deleted_by_account_id`) per persone, iscrizioni, offerte, eventi, prenotazioni, modelli, regole e altre configurazioni: ripristino entro N giorni (predefinito 30, fra 7 e 90 per i limiti della piattaforma, M18) che ricollega tutto, poi cancellazione definitiva. Esclusi i documenti fiscali, che si stornano e non si cancellano, e ciò che la legge impone di conservare. Ripristino con il permesso `trash.restore` |
| Picchi | Apertura iscrizioni a settembre e apertura slot prenotazioni: centinaia di utenti simultanei per ente, contesa sugli ultimi posti/slot |
| Correttezza | Nessuna doppia prenotazione, nessun doppio incasso (idempotenza webhook PSP), numerazioni senza buchi |
| Sicurezza | OWASP ASVS L2; dati sanitari e di minori: cifratura a riposo dei file, accessi tracciati |
| Disponibilità | 99,5% è sufficiente; nessuna perdita di pagamenti confermati |
| Conservazione | Documenti fiscali 10 anni; libri sociali senza limite; dati anagrafici secondo informativa |
| Tempo | Fuso Europe/Rome per scadenze e slot; attenzione al cambio ora legale sulle ricorrenze |
| Portabilità | Export completo dei dati dell'ente in formato aperto (evita lock-in, ed è un argomento commerciale) |

---

## 7. Mercato e competitor

Ricerca su pagine pubbliche dei fornitori al 30/10/2026: niente demo, niente recensioni indipendenti salvo dove indicato. Funzioni e prezzi sono **dichiarati** dai fornitori e vanno verificati in demo. "n.v." = non verificato.

### 7.1 Italiani, specifici per ASD/SSD/polisportive

| Prodotto | Prezzo pubblicato | Posizionamento e note |
|---|---|---|
| [Golee](https://www.golee.it) | Free / Plus 399,99 €/anno / Premium 599,99 €/anno ("polisportive") | Il più diffuso (dichiara 20.000+ società), forte nel calcio. Moduli online, libro soci, ricevute, e-fattura, prima nota, 730, CoCoCo, verbali, certificati, presenze, app, sito. Accordi con federazioni e comitati. Il piano "polisportive" aggiunge moduli e storage, non contabilità per sezione (n.v.) |
| [AssoFacile Sport](https://www.assofacile.it/sport-basic/) | Free / 199 / 299 / 499 €/anno | Il più vicino al nostro caso d'uso. Nel piano Exclusive dichiara bilanci separati per sezione con consolidato, centri di costo, compensi sportivi fino a 15.000 € con comunicazioni, RASD, registro volontari, report ETS/RUNTS/398 |
| [Sportnest](https://www.sportnest.club/polisportive) | "Gratis per le ASD" (ricavo presumibilmente sulle transazioni, n.v.) | Architettura multi-sezione più coerente: ogni settore è un club completo con un pannello "polisportiva madre" che aggrega. Stripe + Satispay, prenotazione campi, QR, shop & bar, wallet. Export contabile unificato e pagamenti centralizzati dichiarati "in arrivo" |
| [TeamSystem Sportivi in Cloud](https://www.teamsystem.com/associazioni/sportive-dilettantistiche-asd) | Su preventivo | Il più "amministrativo": compensi con lettere d'incarico, ritenute e CU, centri di costo, piano dei conti, libri sociali, verbali. TS Pay (carta, PayPal anche in 3 rate). Ecosistema (Cassa in Cloud per il bar). Multi-sezione n.v. |
| [Club Manager 360](https://www.manager360.it) | 200 €/anno | Amministrativo essenziale: libro soci, rate, ricevute, rendiconto Terzo Settore, documenti di ammissione/dimissione. Niente app, niente multi-sezione |
| [cluBase](https://www.clubase.it) | 12–49 €/mese per numero atleti | Sito + gestionale + portale famiglie con magic link, convocazioni, certificati. Club singolo |
| [ArenaSport (ZeroFogli)](https://zerofogli.it/soluzione/arenasport/societa-sportive) | 19–45 €/mese IVA incl. | Account famiglia, firma digitale, certificati letti con AI, pagamento con accredito diretto al club, ruoli per sezione, 730, prenotazioni e tornelli nel piano alto. Integrato con Playtomic |
| [GeSoSport](https://gesosport.it/) | Da 250 €/anno (promo) | Discipline/categorie/gruppi nella stessa piattaforma, impianti, app. Fornitore della Federazione Italiana Taekwondo |
| [SportFlow](https://sportflow.cloud/gestionale-asd) | n.v. | Tesseramento con sincronizzazione verso FSN/EPS dichiarata, multi-sede con dati separati, direttivo con firma elettronica. E-fattura in roadmap |

### 7.2 Prenotazioni e palestre (non coprono l'associazione)

| Prodotto | Note |
|---|---|
| [Playtomic Manager](https://www.playtomic.com/manager) | Padel/tennis, Stripe Connect, commissione per prenotazione + marketplace di giocatori. Nessuna parte associativa |
| [Sportclubby](https://www.sportclubby.com) | Palestre, piscine, studi: abbonamenti, prenotazioni, tornelli/QR, certificato. Trustpilot 4,6/5 su 28 recensioni |
| [Anolla](https://anolla.com/it/software-di-gestione-impianti-sportivi) | Prenotazione impianti multi-sede, carnet, abbonamenti, IoT/accessi, Stripe |
| [BookyWay](https://bookyway.com/en) | Corsi e lezioni a crediti, app, API, Stripe |

### 7.3 Internazionali di riferimento

| Prodotto | Note |
|---|---|
| [Spond](https://www.spond.com) (NO) | Gratuito, ricavo sulle commissioni di pagamento (es. 2,5% + fisso). Gruppi/sottogruppi, richieste di pagamento, ottima app. Zero contabilità e conformità italiana |
| [SportEasy](https://www.sporteasy.net/it/) (FR) | Club e squadre, anche in italiano. Prezzi n.v. |
| [TeamSnap](https://www.teamsnap.com/clubs-and-leagues), [SportsEngine](https://www.sportsengine.com) (USA) | Registrazione, pagamenti a rate, leghe. Riferimento UX, non normativo |

### 7.4 Confronto sintetico

V = dichiarato · P = parziale/in arrivo · ? = n.v. · – = assente

| Funzione | Golee | AssoFacile | Sportnest | TeamSystem | ArenaSport | Playtomic | Spond |
|---|---|---|---|---|---|---|---|
| Iscrizione online | V | V | V | V | V | – | P |
| Rate e solleciti | V | ? | ? | V | V | – | V |
| Pagamento online | V | V | V | V | V | V | V |
| Ricevute / e-fattura | V/V | V/V | P/? | V/? | V/? | – | – |
| Certificati a scadenza | V | V | V | V | V | – | – |
| Multi-sezione | P | V | P | ? | P | – | P |
| Contabilità per sezione | ? | V (dichiarata) | P | ? | ? | – | – |
| Prenotazione campi pagata | – | – | V | – | V | V | – |
| Compensi riforma sport / RASD | P | V | ? | P | ? | – | – |
| Libri sociali / assemblee | V | V | ? | V | ? | – | – |
| App atleti/famiglie | V | V | V | ? | V | V | V |

### 7.5 Gap di mercato

1. **Contabilità vera per sezione.** Nessuno la mostra in modo verificabile: ripartizione dei costi comuni fra sezioni, rendiconto per sezione + consolidato nel modello ETS. AssoFacile la dichiara, Sportnest ha l'architettura ma non ancora il consolidato. La piattaforma risponde con centri di costo, tag ed esportazioni per sezione (M12) e lascia il rendiconto al software del commercialista.
2. **Associazione + impianti in un solo prodotto.** I gestionali amministrativi non fanno prenotazioni serie; quelli di prenotazione non fanno l'associazione. Una polisportiva con campi in affitto oggi usa due strumenti (es. ArenaSport + Playtomic).
3. **Riforma dello sport** trattata in modo concreto solo da 1–2 prodotti.
4. **Integrazione con FSN/EPS**: nessuna integrazione diretta verificata; solo accordi commerciali o "sincronizzazione" generica.
5. **Prezzo**: il mercato è affollato e economico (0–600 €/anno). Un nuovo prodotto non vince sul prezzo né sulla quantità di funzioni, ma su **multi-sezione + impianti + conformità**, oppure si costruisce per uso proprio senza ambizioni commerciali.

> Conseguenza pratica: per una singola ASD monosport conviene comprare. Il software proprio ha senso per una polisportiva con esigenze di separazione per sezione e impianti, per chi vuole controllare dati e costi transazionali, o come base per un prodotto per un circuito di enti (es. un comitato, una rete di APS).

---

## 8. Vincoli normativi rilevanti per il software

Non è un parere legale o fiscale: elenca ciò che il software deve rendere possibile. Stato al 30/10/2026. **[V]** = verificato sul testo vigente (Normattiva); **[S]** = solo fonti secondarie, da confermare con un commercialista/consulente del lavoro prima di entrare nelle specifiche.

### 8.1 ASD / SSD — riforma dello sport ([D.Lgs. 36/2021](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2021-02-28;36), D.Lgs. 39/2021 e correttivi)

| Obbligo | Impatto sul software | Fonte |
|---|---|---|
| Iscrizione al **Registro nazionale delle attività sportive dilettantistiche** (Dipartimento per lo Sport), che ha sostituito il registro CONI | Dati dell'entità giuridica, affiliazioni, tesserati e attività esportabili per l'aggiornamento | [V] art. 10 D.Lgs. 36/2021 |
| **Lavoro sportivo**: presunzione di co.co.co. entro 24 ore settimanali; comunicazione al Registro entro il 30° giorno del mese successivo all'inizio (vale come comunicazione al centro per l'impiego, INPS, INAIL) | Anagrafica contratto con date, ore, mansione; scadenzario della comunicazione; export | [V] art. 28 |
| **Soglie**: 5.000 €/anno contributiva, 15.000 €/anno fiscale, con autocertificazione del lavoratore sui compensi presso altri enti | Contatore per collaboratore e anno solare, che somma i compensi dichiarati da altri enti; alert in avvicinamento | [V] artt. 35–36 |
| Contribuzione ridotta al 50% fino al 31/12/2027 | Nessun calcolo: contributi e ritenute li calcola il consulente del lavoro sui dati esportati (M11) | [V] art. 35 c. 8-ter |
| Volontari sportivi | Registro e rimborsi; le regole sui rimborsi forfettari per i volontari sportivi differiscono da quelle del Terzo Settore → regola per tipo di ente | [S] |
| **Safeguarding**: modelli organizzativi e codici di condotta; responsabile contro abusi e discriminazioni | Nomina del responsabile, accettazione del codice da parte di staff e tesserati, canale di segnalazione riservato | [V] art. 16 D.Lgs. 39/2021; [S] delibera CONI 255/2023 e termini |
| **Casellario giudiziario** per chi ha contatti diretti e regolari con minori | Documento a scadenza obbligatorio per lo staff dei gruppi giovanili | D.Lgs. 39/2014 |
| **Certificato medico** agonistico (medico dello sport) / non agonistico, validità di norma annuale | M8 | [S] |
| **Doppia qualifica** ASD + ETS (iscrizione sia al Registro sportivo sia al RUNTS) | Entità giuridica con più qualifiche; le regole sportive si applicano solo all'attività sportiva | [V] art. 6 |
| **Regime L. 398/1991**: resta in vigore; opzione per ASD/SSD affiliate con proventi commerciali dell'anno precedente fino a **400.000 €** | Natura dell'entrata e tag per distinguere istituzionale e commerciale; promemoria quando i proventi commerciali si avvicinano alla soglia | [V] D.Lgs. 186/2025 art. 7 |
| **Detrazioni per oneri** dei ragazzi 5–18 anni: attività sportiva fino a 210 € (lett. i-quinquies); iscrizione e abbonamento a scuole di musica iscritte nei registri regionali, cori, bande e scuole di musica riconosciuti da una PA fino a 1.000 €, per contribuenti con reddito fino a 36.000 € (lett. e-quater). La percentuale nel testo vigente consultato è il 22%: parametro, non costante | Ricevuta con dati dell'ente, del ragazzo e del pagante, causale, pagamento tracciabile; tipo di detrazione per attività; riconoscimento dell'ente (registro regionale o atto della PA) nei dati dell'entità; riepilogo annuo per pagante | [V] TUIR art. 15 c.1 (testo vigente) |

### 8.2 APS / ETS — Codice del Terzo Settore ([D.Lgs. 117/2017](https://www.normattiva.it/uri-res/N2Ls?urn:nir:stato:decreto.legislativo:2017-07-03;117))

| Obbligo | Impatto sul software | Fonte |
|---|---|---|
| **Libri sociali**: libro degli associati; adunanze e deliberazioni dell'assemblea; adunanze e deliberazioni dell'organo di amministrazione e di controllo. Gli associati hanno diritto di esaminarli | M3 + M13; accesso in lettura del socio | [V] art. 15 |
| **Registro dei volontari** non occasionali, separato dal libro soci; incompatibilità con rapporti di lavoro con l'ente | M11 con flag occasionale/non occasionale e avviso di incompatibilità con riferimento alla delibera (blocco solo se l'ente lo sceglie) | [V] art. 17 |
| **Rimborsi ai volontari**: solo spese documentate entro limiti deliberati; niente forfettari; autocertificazione fino a 10 €/giorno e 150 €/mese con delibera | Avviso sui rimborsi oltre i limiti, con riferimento alla delibera; blocco solo se l'ente lo sceglie | [V] art. 17 c. 3–4 |
| **Assicurazione** dei volontari, anche occasionali | Polizza collegata al registro, comunicazione all'assicuratore (nominativa o numerica) | [V] art. 18; [S] DM 6/10/2021 |
| **Bilancio**: rendiconto per cassa ammesso per ETS senza personalità giuridica con entrate fino a **300.000 €** (prima 220.000 €); sotto 60.000 € forma aggregata (modello E, facoltativo dal rendiconto 2026); deposito al RUNTS | Il rendiconto lo redige il commercialista; M12 fornisce movimenti, tag, conti ed esportazione con colonne vicine al modello D | [V] art. 13 vigente; [S] modello E |
| **Raccolte fondi occasionali**: rendiconto per evento | Centro di costo o tag per raccolta ed esportazione dei suoi movimenti (M12, M19) | [V] art. 7; [S] termini |
| **Erogazioni liberali**: ricevute; [S] comunicazione all'Agenzia delle Entrate per tutti gli ETS dal 2027 (donazioni 2026) | Ricevuta per donazione, export annuale per donatore | [S] |
| **Trasparenza compensi** e bilancio sociale sopra soglie (100.000 € / 1 milione €) | Report compensi organi e dirigenti | [V] art. 14 |
| **Regime forfettario** APS/ODV: soglia ricavi commerciali portata a 85.000 € | Promemoria quando i proventi commerciali si avvicinano alla soglia | [V] D.Lgs. 186/2025 art. 2 |

### 8.3 IVA degli enti associativi

Il passaggio dei corrispettivi specifici verso soci e tesserati da **esclusione** a **esenzione** IVA (art. 5 c. 15-quater DL 146/2021), più volte rinviato, è stato spostato al **1° gennaio 2036** dal [D.Lgs. 186/2025, art. 6](https://www.normattiva.it/uri-res/N2Ls?urn:nir:2025-12-04;186~art6) [V]. Oggi quindi, con statuto conforme, quote e corrispettivi specifici verso associati restano esclusi e non serve partita IVA per le sole quote.

Per il software: **nessun motore IVA**. Ogni voce di listino e ogni incasso porta la natura dell'entrata, da un catalogo della piattaforma con trattamento fiscale fisso (§8.5), con la dicitura da stampare sul documento; sulle fatture l'aliquota si indica sulla voce. Un cambio normativo diventa un cambio di diciture e di dati, non di codice; il trattamento fiscale lo decide il commercialista. [S] Il Testo unico IVA (D.Lgs. 10/2026) e un correttivo del 2026 potrebbero riordinare la materia: da verificare.

### 8.4 Trasversali

- **GDPR**: certificati medici = dati relativi alla salute (art. 9), come i campi personalizzati classificati come dati particolari (lettori predefiniti ed esclusioni al §17.6); dati di minori; consenso immagini separato. Registro dei trattamenti, informative versionate, nomina dei responsabili esterni (PSP, provider email, hosting).
- **Conservazione** dei documenti contabili: 10 anni.
- **Pagamenti tracciabili** per detrazioni e per i compensi.

> Rischio: date e soglie cambiano quasi ogni anno (es. art. 13 CTS modificato nel 2024, IVA rinviata nel 2025, nuovi modelli di rendiconto nel 2026). Soglie, percentuali e date vanno in **tabelle di parametri con validità temporale**, non nel codice.

### 8.5 Regole fiscali configurabili

Decisione del 30/10/2026, semplificata il 01/11/2026: la piattaforma tratta solo ciò che finisce sulle ricevute (dati e diciture delle detrazioni, imposta di bollo, diciture della natura dell'entrata) e le soglie da ricordare. È **configurazione**, non codice: quali regole valgono, con quali importi e da quando, sta in tabelle. Niente motore IVA, niente aliquote di contributi e ritenute (al consulente del lavoro, M11).

**Due livelli**

| Livello | Chi lo gestisce | Contenuto |
|---|---|---|
| Catalogo della piattaforma | Operatori della piattaforma (§13.9), aggiornato a ogni cambio normativo e uguale per tutti gli enti | Tipi di detrazione, regole sul bollo, diciture, soglie, con riferimento normativo e periodo di validità |
| Impostazioni dell'ente | Amministratore o tesoriere dell'ente, con valori predefiniti sicuri | Regime dell'ente (es. L. 398/1991, forfettario ETS, ordinario), qualifiche (iscrizione RUNTS o registro sportivo, riconoscimento della scuola di musica), quali regole del catalogo applicare, testi delle ricevute |

**Cosa è configurabile**

| Regola | Parametri |
|---|---|
| Detrazioni (es. sport lett. i-quinquies, musica lett. e-quater) | Riferimento normativo, percentuale, tetto per beneficiario, età del beneficiario, limite di reddito (solo informativo, lo verifica il contribuente), tipi di attività ammessi, requisiti dell'ente, **registrazione richiesta** (`platform.tax_rule.requires_registration`, es. musica → iscrizione al registro regionale o atto della PA), dati obbligatori sulla ricevuta, testo della dicitura. Finché l'entità non ha la registrazione richiesta la dicitura non si attiva: è un vincolo di legge, non configurabile |
| Dicitura IVA per natura dell'entrata | Testo da stampare sul documento (es. operazione esclusa o esente, con riferimento normativo); nessun calcolo automatico del trattamento |
| Imposta di bollo sulle ricevute | Soglia d'importo, importo del bollo, esenzioni per tipo di ente, dicitura. [S] Da verificare per tipo di ente prima di attivarla |
| Natura dell'entrata | **Catalogo della piattaforma** (`platform.revenue_nature`: codice, trattamento fiscale fisso fra istituzionale, commerciale, esente ed escluso, dicitura) più **voci dell'ente** (`revenue_category`: codice, nome, natura collegata) per le sotto-nature, es. "quota corso adulti", "contributo comunale sagra". Listini e incassi puntano a una voce dell'ente o direttamente a una natura; predefinita dalla voce di listino e modificabile sul singolo incasso fino all'emissione della ricevuta |
| Soglie | Lavoro sportivo (5.000 / 15.000 €), L. 398/1991 (400.000 €), forfettario ETS (85.000 €), rendiconto per cassa (300.000 / 60.000 €), come **promemoria**: avvisi quando l'ente si avvicina, mai blocchi |

**Regole di funzionamento**

- Ogni regola ha **validità da/a**: una modifica è una nuova versione, mai una correzione retroattiva.
- La natura dell'entrata di un incasso si **blocca all'emissione della ricevuta**: si cambia solo con uno storno e un nuovo documento.
- Il documento emesso conserva la **copia della regola applicata** (come già fa con i dati dell'anagrafica), quindi una ricevuta del 2027 resta corretta anche se la regola cambia nel 2028.
- Le modifiche alle regole sono nell'audit, con autore e riferimento normativo.
- Un aggiornamento del catalogo vale dalla data indicata per gli enti che usano quella regola; l'ente riceve un avviso con il riferimento normativo.
- Il software non dà consulenza fiscale: le impostazioni predefinite sono un punto di partenza da confermare con il commercialista dell'ente.


---

## 9. Applicabilità ad APS / ETS

### 9.1 Risposta

Sì. La struttura regge un'APS (e in generale un ETS associativo: ODV, circoli, Pro Loco, bande) **a condizione** di generalizzare tre nomi del dominio sportivo:

| Concetto sportivo | Concetto generale | Esempio APS |
|---|---|---|
| Sezione / disciplina | **Unità organizzativa** | Gruppo musicale, settore cultura, circolo territoriale |
| Squadra / corso | **Attività** (con edizioni e partecipanti) | Corso di musica, laboratorio, evento, servizio |
| Tesseramento FSN/EPS | **Affiliazione a rete/ente nazionale** | Tessera ARCI, ACLI, ANBIMA, UNPLI |

La **forma giuridica** e le **iscrizioni a registri** dell'entità (§17.8) attivano o nascondono moduli e regole (ordine di attivazione al §17.11): certificati medici e lavoro sportivo solo con qualifica sportiva; registro volontari e libri sociali del CTS solo con qualifica ETS; entrambi per la doppia qualifica.

### 9.2 Copertura modulo per modulo

| Modulo | ASD | APS | Note per l'APS |
|---|---|---|---|
| M1 Ruoli e permessi | ● | ● | Identico |
| M2 Anagrafiche | ● | ● | + persone giuridiche (donatori, enti partner) più importanti |
| M3 Soci e tesseramento | ● | ● | **Cuore dell'APS**: ammissione, delibera, recesso, esclusione, libro soci. Identico, con più peso |
| M4–M5 Attività e iscrizioni | ● | ● | Corsi, laboratori, eventi, gite |
| M6–M7 Rate, pagamenti, ricevute | ● | ● | + ricevute per erogazioni liberali, 5×1000 come entrata tracciata |
| M8 Certificati medici | ● | ○ | Il meccanismo "documento a scadenza" resta utile (es. abilitazioni, HACCP) |
| M9 Impianti | ● | ◐ | Sale, sede, attrezzature in prestito (stessa logica, regole più semplici) |
| M10 Presenze/convocazioni | ● | ◐ | Presenze ai corsi; convocazioni per esibizioni/servizi |
| M11 Staff e volontari | ● | ● | **Registro volontari CTS** con assicurazione e avvisi sui rimborsi secondo l'art. 17: obbligatorio |
| M12 Contabilità | ● | ● | Tag, raccolte fondi come centri di costo, esportazione con colonne vicine al modello D per il rendiconto per cassa |
| M13 Organi, assemblee, libri | ◐ | ● | Per l'APS è un obbligo centrale, non un accessorio |
| M14–M15 Comunicazioni, portale | ● | ● | Identico |
| M16 Inventario e consegne | ● | ● | Divise, strumenti, attrezzature, costumi; prestiti anche ad altri enti |

● pieno · ◐ parziale · ○ non necessario

Stima: **~80% del codice condiviso**. Il costo specifico APS è soprattutto M13 (organi e libri) e le regole del registro volontari, già previste nel piano completo; il delta stimato è 3–5 settimane se il nucleo nasce generalizzato, molto di più se nasce con "squadre" e "federazioni" scritte nel modello dati.

### 9.3 Mercato APS

Per le APS esistono soprattutto strumenti "soci + quote + contabilità": [TeamSystem Terzo Settore in Cloud](https://www.teamsystem.com/associazioni/terzo-settore-in-cloud/), [Asso360](https://www.asso360.it/prezzi/) (150–480 €/anno, anche ASD), [Tessere Associative](https://www.tessere-associative.it) (49–164 €/anno), AssoFacile, AssociazioneInCloud, oltre a CiviCRM open source configurato a mano. Le reti nazionali (ARCI, UISP, ecc.) hanno sistemi di tesseramento propri non acquistabili.

Il punto debole dell'offerta è lo stesso visto per le ASD, spostato sugli obblighi CTS: **nessun prodotto trovato copre per intero** iter di ammissione con delibera, recessi ed esclusioni, convocazioni con deleghe e verbali, registro volontari con assicurazione e rimborsi a norma. È una possibile differenziazione.

### 9.4 Nota su CiviCRM

Per un'APS "pura" (soci, quote, eventi, comunicazioni) un CiviCRM ben configurato copre già molto, e un gestionale nuovo non si ripaga solo su quello. Il gestionale proprio diventa interessante quando servono insieme: struttura multi-sezione, impianti, rate articolate, regole sportive e CTS, UX semplice per volontari, e i libri sociali generati dagli stessi dati. Per questo M3, M11 e M13 nascono insieme al resto della piattaforma, con l'import da CiviCRM (§16.6) per le APS che vogliono passare con i propri dati.

---

## 10. Architettura proposta

### 10.1 Forma

**Monolite modulare** in Rust, un solo database PostgreSQL, un frontend SvelteKit. Microservizi non servono a questo dominio e moltiplicano il lavoro. I moduli del §3 diventano crate o moduli Rust con confini netti (un modulo non legge le tabelle di un altro: chiama le sue funzioni).

```
┌──────────────────────────┐      ┌──────────────────────────┐
│ SvelteKit + shadcn-svelte│      │ Pagine pubbliche / widget │
│ back-office + portale PWA│      │ (iscrizioni, prenotazioni)│
└────────────┬─────────────┘      └────────────┬─────────────┘
             │ HTTPS JSON (client TS generato da OpenAPI)
┌────────────▼──────────────────────────────────▼─────────────┐
│ API Rust (axum)                                              │
│ auth · persone · soci · attività · iscrizioni · billing ·    │
│ pagamenti · impianti · staff · contabilità · organi · comms  │
├──────────────────────────────────────────────────────────────┤
│ Job worker (stesso binario): solleciti, scadenze, email,      │
│ webhook PSP, PDF, retention                                   │
└──────┬─────────────────┬──────────────────┬──────────────────┘
       │                 │                  │
  PostgreSQL       Object storage (S3)   Servizi esterni:
  (dati + coda     documenti, PDF        Stripe/SumUp, SMTP,
   job)                                  SdI via intermediario
```

### 10.2 Scelte tecniche

| Esigenza | Scelta | Perché |
|---|---|---|
| HTTP | `axum` + `tower` | Standard di fatto, middleware per auth/tenant/rate limit |
| DB | PostgreSQL + `sqlx` (query verificate a compile time) | Vincoli forti (exclusion constraint, check, FK) fanno parte della correttezza |
| Multi-tenant | `tenant_id` su ogni tabella + Row Level Security | Un bug nella query non espone i dati di un altro ente |
| Coda job | Tabella Postgres con `SELECT … FOR UPDATE SKIP LOCKED` (o `apalis`) | Niente Redis/RabbitMQ da gestire |
| Auth | Sessioni server-side in cookie HttpOnly, `argon2`, TOTP | Più semplice e sicuro di JWT per una web app first-party |
| Contratto API | `utoipa` → OpenAPI → client TypeScript generato | Tipi allineati fra Rust e Svelte senza scriverli due volte |
| Modelli di documenti ed email, formule di prezzo | **MiniJinja** (crate `minijinja`) in un ambiente ristretto: solo filtri e funzioni della piattaforma, niente `include`/`import` da file, limite di calcolo, escape automatico dell'HTML (§20.4.1) | Un solo linguaggio per editor visivo, codice HTML, email, anteprime e formule di prezzo (M9) |
| PDF (ricevute, tessere, biglietti, verbali) | Modelli in **HTML + CSS** (anche modificabili a mano, §20.4.1) convertiti in PDF da **Chromium** senza interfaccia, in un servizio isolato: senza rete, JavaScript disattivato, limiti di tempo e di memoria. Dove serve il PDF/A (libri sociali, ricevute da conservare) lo produce uno strumento dedicato nello stesso servizio (es. Ghostscript), da verificare in sviluppo | CSS per formati di pagina (A4, A6, card CR80). Contro: Chromium è più pesante da gestire di una libreria Rust |
| Email | `lettre` + provider SMTP transazionale | |
| Pagamenti | Provider modulari dietro un'interfaccia comune (§10.3); Stripe (`async-stripe`) come primo | Checkout, SEPA DD, Connect se ogni entità incassa sul proprio conto; un nuovo provider è un modulo in più |
| Denaro | `i64` centesimi | |
| Date/ricorrenze | `chrono` + `chrono-tz`, `rrule` | Ricorrenze con eccezioni e ora legale |
| Frontend form | `sveltekit-superforms` + `zod`/`valibot`, componenti shadcn-svelte | Validazione coerente client/server |
| Tabelle dati | shadcn-svelte Data Table (TanStack) con filtri, paginazione server | Il back-office è fatto al 70% di elenchi filtrabili |
| Calendario/planner | Componente dedicato (es. `@event-calendar/core`) | Scriverlo da zero costa settimane |
| PWA | `@vite-pwa/sveltekit` | Push e offline per il tecnico |
| Multilingua | Paraglide JS nel frontend, Fluent (`fluent-templates`) per i testi di sistema del server, campi `JSONB` per i contenuti dell'ente | Dettaglio al §14 |

### 10.3 Provider di pagamento modulari

Requisito del 30/10/2026: Stripe è il primo provider, ma aggiungerne un altro (SumUp, Satispay, Nexi, PayPal, GoCardless, Mollie…) non deve toccare iscrizioni, rate, ricevute né contabilità.

| Aspetto | Scelta |
|---|---|
| Interfaccia comune | Un trait Rust `PaymentProvider` con le operazioni che il resto del sistema usa: crea un pagamento o una sessione di checkout, verifica e traduce una notifica (webhook), rimborso totale o parziale, stato di un pagamento, commissioni, attivazione dell'account dell'ente |
| Capacità dichiarate | Ogni provider dichiara cosa sa fare (rimborso parziale, addebito SEPA, pagamenti ricorrenti, account per ente tipo Connect, pagamento in presenza); l'interfaccia mostra solo i metodi disponibili per l'ente |
| Modello interno unico | Stati, eventi e importi normalizzati (`payment`, `refund`, `payment_allocation` restano uguali): il provider è solo il nome e il riferimento esterno sul pagamento |
| Registro dei provider | I provider sono moduli compilati nel backend e registrati all'avvio; nessun codice caricato a runtime |
| Configurazione per ente | Per ogni entità giuridica: provider attivi, account collegato tramite la piattaforma oppure credenziali proprie (§10.4), metodi offerti alle famiglie, provider predefinito |
| Notifiche | Un endpoint per provider (`/webhooks/{provider}`); verifica della firma nel modulo; idempotenza sull'id dell'evento (`platform.webhook_event` ha già la colonna `provider`) |
| Incassi manuali | Contanti, bonifico, POS fisico, assegno passano dallo stesso modello come provider "manuale", senza chiamate esterne |
| Test | Un provider finto per sviluppo e test automatici: dimostra che il resto del sistema non dipende da Stripe |
| Prima migrazione successiva | Il vincolo `check (provider in ('stripe'))` della `0001` diventa un riferimento al registro dei provider (§4.6 dello schema) |

### 10.4 Integrazioni: impostazioni globali sovrascrivibili per ente

Requisito del 01/11/2026. Le integrazioni esterne hanno un'impostazione **globale della piattaforma**, che vale per tutti, e possono essere **sovrascritte dall'ente** (o da una sua entità giuridica) con account e parametri propri.

| Integrazione | Impostazione globale (predefinita) | Sovrascrittura dell'ente |
|---|---|---|
| **Email in uscita** | SMTP o servizio transazionale della piattaforma, mittente della piattaforma con risposta all'indirizzo dell'ente | Server SMTP dell'ente (host, porta, utente, password, mittente, firma); oppure solo il mittente con il dominio dell'ente verificato (SPF, DKIM) |
| **Pagamenti** (ogni provider, §10.3) | Account piattaforma con Stripe Connect: l'ente collega il proprio account tramite la procedura guidata | Chiavi API dell'account Stripe dell'ente (integrazione diretta, senza Connect), o credenziali di un altro provider |
| **Fattura elettronica** | Intermediario SdI della piattaforma | Intermediario o credenziali dell'ente |
| **SMS** | Provider della piattaforma | Provider dell'ente |
| **Pass nel wallet** (Apple, Google) | Certificati e account della piattaforma | Certificati e account dell'ente |

**Regole**

- **Risoluzione a cascata:** entità giuridica → ente → piattaforma, con il risolutore unico dei livelli (§17.11). Per i pagamenti conta l'entità giuridica (chi incassa); per l'email l'ente, con eventuale mittente diverso per entità.
- Ogni impostazione dell'ente ha stato (attiva, da verificare, in errore), un pulsante **"prova"** (invio di un'email di test, chiamata di verifica al provider) e la data dell'ultima verifica riuscita. Un'impostazione in errore non sostituisce quella globale finché non è verificata.
- **Segreti cifrati:** quelli della piattaforma con la chiave della piattaforma, quelli dell'ente con la chiave dell'ente (`platform.tenant_key`); mai nei log né restituiti dall'API dopo il salvataggio (si possono solo sostituire).
- **Notifiche dei provider con account dell'ente:** ogni configurazione ha il proprio indirizzo di notifica (`/webhooks/{provider}/{id configurazione}`) e il proprio segreto di firma.
- **Sicurezza del server SMTP dell'ente:** solo host pubblici, porte 465 o 587 con TLS obbligatorio, limiti di invio; stessi controlli dei webhook (§19.4).
- **Limiti dichiarati:** con un SMTP proprio l'ente si assume la consegnabilità (SPF, DKIM) e la piattaforma non riceve i rimbalzi; con chiavi Stripe proprie non si applicano commissioni della piattaforma e l'attivazione dell'account resta a carico dell'ente.
- Chi può cambiarle: ruolo amministratore dell'ente con 2FA; ogni modifica è nell'audit e notificata agli altri amministratori.

**Funzioni**

| Funzione |
| --- |
| Meccanismo di risoluzione a cascata, impostazioni globali per email e pagamenti, Stripe Connect |
| Sovrascrittura dell'ente: SMTP proprio, chiavi del proprio account Stripe, altri provider |
| Mittente con dominio dell'ente verificato (SPF, DKIM) |

### 10.5 Punti da decidere presto

1. ~~Uso proprio o SaaS?~~ **Deciso: SaaS multi-ente** (§13).
2. ~~Chi incassa?~~ **Ogni entità giuridica sul proprio conto via Stripe Connect** (§13.5).
3. ~~Contabilità dentro o fuori?~~ **Dentro prima nota per cassa, tag, conti ed esportazioni; fuori rendiconto e partita doppia**, nel software del commercialista (M12).
4. ~~Linguaggio dei modelli e PDF?~~ **MiniJinja per modelli, email e formule di prezzo; PDF da HTML+CSS con Chromium** (§10.2).
5. **Migrazione**: da quali strumenti arrivano i dati (Excel, gestionali esistenti)? L'import pesa più del previsto.

---

## 11. Stima di complessità

Stima per **1 sviluppatore senior** che conosce Rust e Svelte, comprensiva di test e di un minimo di UX. Moltiplicatori di rischio a parte.

| Area | Settimane | Note sulla difficoltà |
|---|---|---|
| Fondamenta: progetto, CI, tenancy con RLS, domini, accesso per ente, audit, permessi con ambito, cestino | 9–12 | Il modello dei permessi va fatto bene subito |
| Persone, famiglie, relazioni, organizzazioni, import da file; fusione dei doppioni, decesso, firme dei tutori e maggiore età, ricerca globale e cronologia | 9–12 | Deduplica e unione più insidiose del previsto |
| Configurabilità: campi personalizzati, elenchi, requisiti, regole di prezzo, controlli con livello, profili, esportazione e importazione YAML della configurazione; grammatica delle condizioni con JSON Schema, livelli ed eredità (§17) | 10–14 | Motore delle regole con una sola grammatica e prova su casi; risolutore unico dell'eredità |
| Soci con tipi di tessera, periodi e stato del socio, tesseramenti, governance (organi, adunanze, delibere, cariche, incarichi); ruoli collegati alle cariche e recupero dell'accesso, voto segreto e assemblea a distanza | 9–14 | Lo stato del socio aggiunge 1–2 settimane |
| Offerte e iscrizioni: opzioni, finestre per categoria, liste d'attesa, wizard pubblico, portale; trasferimenti e sospensioni | 10–13 | La UX del modulo è il biglietto da visita |
| Soldi: listini, rate, pagamenti modulari, ricevute, regole fiscali, riconciliazione, fattura elettronica, SEPA; ritiri, rimborsi, crediti e modifiche; scadenzario dei solleciti, rate a date relative o mensili, mora facoltativa | 13–16 | Idempotenza, rimborsi, numerazione, regole con validità |
| Risorse, assegnazioni, registro delle occorrenze, spazi | 7–9 | Vincoli di non sovrapposizione, ricorrenze con eccezioni |
| Impianti e prenotazioni con pagamento; servizi su appuntamento (risorse prenotabili) | 10–15 | Concorrenza sugli slot, tariffe, cancellazioni |
| Eventi, biglietteria, check-in, richieste di disponibilità, widget completo | 14–19 | Somma di M19 (§16.5) e di biglietteria e widget (§18.3). Contingenti, add-on, carrello a tempo, widget senza cookie di terze parti |
| Inventario e prestiti | 4–5 | Beni singoli e a quantità, cauzioni, QR |
| Staff, compensi, volontari, IBAN, distinte SEPA | 5–6 | Regole normative instabili |
| Contabilità per cassa: tag, centri di costo, conti e giroconti, esportazione Excel; pratiche, trasparenza | 3–4 | Strumenti, non rendiconti (M12) |
| Documenti, modelli, richieste dal portale, comunicazioni, sondaggi; notifiche con preferenze, rimbalzi e disiscrizione | 8–10 | |
| Report, viste salvate, controlli, cruscotti | 3–4 | |
| Automazioni e webhook | 4–5 | Eventi a tempo, protezione SSRF |
| Integrazioni globali sovrascrivibili | 2 | |
| SaaS: attivazione self-service con import guidato da Excel, abbonamenti, console, strumenti GDPR, operatività, Rete, API pubblica | 16–21 | |
| Multilingua: infrastruttura, contenuti traducibili, inglese e tedesco | 5–7 | Più ~5% su ogni funzione |
| Import da CiviCRM via API | 3–4 | |
| Funzionamento offline del registro e del check-in | 3–4 | Sincronizzazione |
| Home a widget, esportazioni, identità visiva, editor dei documenti, biglietti, tessera digitale (§20) | 10–14 | Editor visivo con anteprima e campi di legge bloccati |
| **Totale** | **≈ 157–210 settimane** | Misura relativa della dimensione, non un calendario |

Le stime di dettaglio nelle sezioni successive (§13.11, §14.5, §15.7, §16.5, §18.3, §19.5, §20.5) sono già comprese in questo totale.

Le funzioni aggiunte il 01/11/2026 sono sommate alle righe della loro area, per +21–32 settimane: cestino (1–2) nelle fondamenta; fusione dei doppioni (1–2), decesso (1), firme dei tutori e maggiore età (1–2), ricerca globale e cronologia (2) nelle persone; esportazione e importazione YAML della configurazione (2–3) nella configurabilità; ricambio delle cariche e recupero dell'accesso (1–2), voto segreto e assemblea a distanza (1–2) nei soci e governance; trasferimenti (1–2) e sospensioni (1) nelle offerte; ritiri, rimborsi, crediti e modifiche (2–3) nei soldi; servizi su appuntamento (2–3) negli impianti; notifiche (2–3) e rimbalzi e disiscrizione (1) nei documenti e comunicazioni; import guidato da Excel (2–3) nel SaaS.

Il controllo della configurabilità del 01/11/2026 aggiunge +2–3 settimane: grammatica delle condizioni con JSON Schema, risolutore dell'eredità e controlli con livello (1–2) nella configurabilità; scadenzario dei solleciti e rate a date relative o mensili, con mora facoltativa (1) nei soldi.

Dove si concentra il rischio, in ordine:
1. **Billing** (M6+M7): il dominio è piccolo ma ogni errore è visibile alle famiglie e al tesoriere.
2. **Prenotazioni** (M9): è da solo un prodotto (Playtomic, Matchpoint vivono di questo).
3. **Normativa**: va previsto un budget annuo di manutenzione (indicativamente 10–20% dello sviluppo iniziale).
4. **Adozione**: i volontari tornano a Excel se l'operazione quotidiana è più lenta. Coinvolgere una segreteria reale dal primo sprint.

---

## 12. Raccomandazioni

1. **Validare su enti reali** dei profili d'esempio (polisportiva, Pro Loco, banda con scuola di musica, oratorio) man mano che le fasi del [piano di sviluppo](development-plan.md) si completano.
2. **Costruire nell'ordine delle dipendenze**: fondamenta e configurabilità prima dei moduli, soldi prima di iscrizioni online ed eventi.
3. **Non costruire** ciò che è un prodotto a sé: matchmaking padel, shop, paghe, partita doppia, WhatsApp, statistiche sportive avanzate. Integrare o esportare.
4. **Modellare da subito** entità giuridica ≠ sezione, persona ≠ socio ≠ iscritto, stagione ≠ esercizio, pagamento ≠ rata. Sono le quattro scelte che rendono possibile sia la polisportiva sia l'APS.
5. **Tenere la normativa in configurazione** (soglie, tipi di rapporto, modelli di ricevuta) e non nel codice, dove possibile.

---

## 13. Modello SaaS multi-ente

Decisione del 30/10/2026: il prodotto nasce come **SaaS per più enti**. Questa sezione aggiunge ciò che serve oltre al gestionale in sé.

### 13.1 Cosa cambia rispetto al gestionale per un solo ente

| Area | Uso proprio | SaaS |
|---|---|---|
| Dati | Un ente | Isolamento rigoroso fra enti: un errore è un data breach |
| Ruolo GDPR | Titolare | **Responsabile del trattamento** (art. 28) per i dati dei soci; titolare solo per i dati dei clienti e degli account |
| Soldi degli iscritti | Conto dell'ente | Ogni ente incassa sul **proprio** conto; la piattaforma non deve mai detenere fondi di terzi |
| Configurazione | Codice | Tutto configurabile per ente: sezioni, listini, modelli di ricevuta, testi, logo |
| Normativa | Aggiornamento quando serve | Aggiornamento obbligatorio e simultaneo per tutti i clienti |
| Avvio | Import una volta | Onboarding ripetibile e self-service |
| Ricavi e costi | – | Abbonamenti, fatture ai clienti, supporto, infrastruttura |

### 13.2 Modello di tenancy

**Scelta: database condiviso, `tenant_id` su ogni tabella, Row Level Security di PostgreSQL.**

| Opzione | Pro | Contro | Verdetto |
|---|---|---|---|
| DB condiviso + `tenant_id` + RLS | Un solo schema da migrare, costi minimi, report di piattaforma semplici | Restore del singolo ente più complesso; serve disciplina | **Sì** |
| Schema per ente | Isolamento più leggibile | Migrazioni × N schemi, connection pool complicato oltre qualche centinaio di enti | No |
| DB per ente | Isolamento massimo | Costo e operatività sproporzionati per clienti da 200–500 €/anno | Solo per un eventuale cliente enterprise (es. un ente nazionale) |

Regole di implementazione:
- Ogni richiesta apre una transazione e imposta `SET LOCAL app.tenant_id = …`; le policy RLS filtrano su quel valore. Il ruolo DB dell'applicazione **non** ha `BYPASSRLS`.
- Il worker dei job imposta il tenant per ogni job allo stesso modo.
- Test automatici di isolamento: per ogni endpoint, una richiesta con le credenziali dell'ente A sui dati dell'ente B deve fallire.
- File su object storage con prefisso per ente e URL firmati a scadenza breve.
- Chiavi e segreti per ente (es. credenziali di un PSP alternativo) cifrati con envelope encryption.

### 13.3 Identità: completamente separata per ente

Decisione del 30/10/2026: **ogni ente è un mondo chiuso, account compresi.** Non esiste un'identità globale della piattaforma. Chi ha rapporti con due enti (il genitore con un figlio nella polisportiva A e uno nella banda APS B, l'allenatore che lavora per due società) ha **due account indipendenti**, anche con la stessa email.

**Conseguenze tecniche**

| Tema | Regola |
|---|---|
| Tabella utenti | Ha `tenant_id` ed è sotto RLS come tutto il resto; email unica per **(ente, email)**, non globalmente |
| Accesso | Il tenant si risolve **prima** del login, dal sottodominio (`nomeente.piattaforma.it`) o da uno dei suoi domini personalizzati (§13.13). Ogni ente ha la sua pagina di login; non esiste un login centrale |
| "Non ricordo il mio ente" | Pagina che invia per email i link agli enti in cui l'indirizzo è registrato, con risposta sempre identica a schermo (nessuna enumerazione di chi è iscritto dove) |
| Sessioni | Cookie legato al singolo dominio (host-only, mai `Domain=.piattaforma.it`): una sessione non è mai valida su un altro ente. Fra i domini dello **stesso** ente si passa senza rifare l'accesso con un token di passaggio monouso (§13.13) |
| Password, reset, 2FA, passkey | Tutti per ente; le passkey WebAuthn sono già legate al dominio, quindi al sottodominio dell'ente |
| Operatori di piattaforma | Account in un'area separata, fuori dalle tabelle degli enti; accedono ai dati di un ente solo con l'impersonazione registrata (§13.8) |
| **Recupero dell'accesso** | Se l'ente resta senza amministratori, il nuovo direttivo lo chiede alla piattaforma con il verbale di nomina e la verifica dell'identità del legale rappresentante. Un operatore di piattaforma verifica e registra tutto nell'audit; i vecchi amministratori ricevono un avviso e l'accesso si attiva dopo un'attesa (es. 7 giorni), salvo urgenza documentata. Per evitarlo l'ente dovrebbe avere almeno due amministratori (M1) |
| Utenti di una Rete (§13.4) | Account della Rete, che vedono solo gli aggregati concessi dagli enti, mai gli account o le anagrafiche degli enti |
| Fine contratto | La cancellazione o l'export dell'ente comprende anche gli account: nessun residuo sulla piattaforma |

**Pro:** isolamento più semplice da garantire e da spiegare nel DPA (l'ente è titolare anche degli account), nessun dato che attraversa i confini fra enti, export e cancellazione completi. **Contro:** chi frequenta due enti gestisce due credenziali, e un password manager le distingue per sottodominio.

Il collaboratore sportivo che lavora per più enti dichiara i compensi ricevuti dagli altri enti per il calcolo delle soglie (§8.1) con un'**autodichiarazione** nel singolo ente: nessuna lettura incrociata.

### 13.3.1 Famiglie all'interno di un ente

Dentro lo stesso ente un account gestisce più persone.

| Caso | Regola |
|---|---|
| Un genitore, più figli | Un account collegato a più persone tramite il rapporto di **tutela** (§2.2); un solo carrello per iscrivere tutti, pagamenti e ricevute per famiglia |
| Due genitori | Ognuno con il proprio account, collegati agli stessi figli. Per ogni tutore si configura: chi paga, chi riceve le comunicazioni, chi può iscrivere o ritirare |
| Genitori separati o limitazioni del giudice | La segreteria può limitare o revocare l'accesso di un tutore a un minore; ogni modifica va nell'audit |
| Il genitore non è socio né atleta | L'account è collegato a una persona con il solo rapporto di tutore, senza tessera né quota |
| **Firme dei tutori** | Per ogni tipo di documento, consenso o iscrizione l'ente sceglie se basta **un tutore** o servono **entrambi** (es. consenso immagini, regolamento, campo con pernottamento). Con un tutore si può chiedere la dichiarazione che l'altro è d'accordo. Ogni firma o accettazione si registra per tutore; finché manca la seconda, l'iscrizione resta "in attesa della firma del secondo tutore", con promemoria. I tutori con limitazioni (es. revoca) sono esclusi |
| Minore dai 14 anni | Account proprio facoltativo con funzioni limitate (calendario, presenze, convocazioni); l'età minima per il consenso ai servizi online in Italia è 14 anni (art. 2-quinquies Codice privacy): il minore dà da sé i consensi che la legge gli consente. Pagamenti, iscrizioni e il resto restano al tutore |
| Compimento dei 18 anni | Le tutele si chiudono e l'accesso del tutore ai suoi dati cessa, salvo delega esplicita dell'interessato. La persona riceve l'invito a creare il proprio account e a **confermare i consensi** dati dal tutore; se è socia, **proposta di cambio categoria** (minorenne → ordinario) con diritto di voto e quota dal periodo successivo (M3). Per la detrazione il pagante resta chi ha pagato |
| Decesso di un tutore | Le sue tutele si chiudono e la segreteria riceve un avviso per indicare un altro tutore dei figli minori (M2) |
| Doppioni | La fusione di due schede (M2) sposta account e tutele sulla scheda principale; se entrambe hanno un account, se ne tiene uno, scelto nella procedura |
| Invito della segreteria | Per le anagrafiche già presenti (import, iscrizioni allo sportello) la segreteria invia un invito via email che collega l'account alle persone giuste. Nessun collegamento automatico per sola corrispondenza dell'email |

### 13.4 Gerarchia di clienti: le reti

> Tolta dal prodotto il 16/12/2026: era stata realizzata ma non serviva. Il paragrafo e i rimandi alla Rete restano come analisi.

Oltre al singolo ente, un livello **Rete** permette a un comitato provinciale di un EPS, a una federazione territoriale o a un'associazione nazionale di APS (es. ANBIMA, UNPLI, ARCI) di:
- vedere dati aggregati e anonimi degli enti aderenti, solo con il loro consenso;
- distribuire modelli di configurazione (listini tipo, modelli di statuto, informative);
- acquistare licenze per i propri affiliati.

È il **canale commerciale** più efficace in questo mercato (Golee e GeSoSport crescono con accordi federali), quindi fa parte della piattaforma e del modello dati fin dall'inizio.

### 13.5 Pagamenti degli iscritti: Stripe Connect

- Ogni ente apre un **account Connect** (Standard o Express) con onboarding KYC guidato da Stripe: legale rappresentante, CF dell'ente, IBAN.
- I pagamenti vanno direttamente all'ente; la piattaforma non incassa per conto terzi, quindi non serve una licenza da istituto di pagamento.
- Possibile ricavo aggiuntivo: **application fee** per transazione (modello Spond/Playtomic), oppure zero commissioni come argomento commerciale (ArenaSport lo usa).
- Polisportiva con più entità giuridiche: un account Connect per entità.
- Attrito reale: il KYC Stripe per associazioni piccole (presidente che cambia, documenti dell'ente; vedi il passaggio di consegne in M13) blocca una parte degli enti. Servono guida passo-passo e la possibilità di usare il gestionale anche **senza** pagamenti online (solo incassi manuali).
- Altri provider (Satispay, SumUp, Nexi, PayPal…) si aggiungono come moduli (§10.3) senza toccare il resto. Per quelli senza un sistema tipo Connect, l'ente inserisce le proprie credenziali, salvate cifrate.

### 13.6 Abbonamenti della piattaforma

| Funzione |
| --- |
| Piani (es. Free / Base / Pro / Polisportiva) con limiti per **tesserati attivi** e moduli inclusi |
| Prova gratuita, upgrade/downgrade, rinnovo annuale |
| Pagamento con carta/SEPA (Stripe Billing) |
| **Fattura elettronica** ai clienti: molte associazioni non hanno P.IVA → fattura a CF con codice destinatario 0000000 |
| Insoluti: avvisi, periodo di grazia, poi **sola lettura** (mai blocco dell'export né cancellazione) |
| Sconti per reti e convenzioni |
| Credito SMS a consumo per gli enti che usano il provider della piattaforma (M14) |
| Feature flag per piano e per ente |

Prezzi di riferimento del mercato: 0–600 €/anno per ente (§7). Ordine di grandezza dei ricavi: 100 enti a 400 €/anno = 40.000 €/anno, che non bastano a pagare uno sviluppatore. Per sostenere un piccolo team servono **alcune centinaia di enti**, oppure accordi con reti, oppure ricavi sulle transazioni.

### 13.7 Onboarding self-service

1. Registrazione dell'ente: denominazione, CF, forma giuridica (ASD/SSD/APS/…), legale rappresentante, email verificata.
2. Accettazione di termini di servizio e **DPA** (accordo sul trattamento, art. 28).
3. Wizard di configurazione: sezioni, stagione corrente, quote, modelli tipo per disciplina ("scuola nuoto", "circolo padel", "banda musicale APS").
4. **Import guidato da Excel/CSV** (M2): persone e famiglie, soci, periodi pagati, tessere, iscrizioni in corso, rate aperte e arretrati, crediti, beni in consegna, con mappature salvate, prova a vuoto, report di quadratura e annullamento; **import da CiviCRM via API** (§16.6), nato per la migrazione della banda e riusabile per gli altri enti che usano CiviCRM, sulle stesse esecuzioni registrate (`import_run`); import da gestionali concorrenti.
5. Collegamento Stripe Connect (facoltativo).
6. Personalizzazione: logo, colori, testi delle email, pagina pubblica.
7. Checklist di avvio con avanzamento (prima iscrizione di prova, prima ricevuta).

Dati demo disponibili in un ente di prova separato, mai mescolati ai dati reali.

### 13.8 GDPR e contratti

| Elemento | Contenuto |
|---|---|
| DPA standard | Accettato in fase di registrazione: oggetto, durata, istruzioni, misure di sicurezza, sub-responsabili, assistenza all'ente, restituzione e cancellazione dei dati |
| Sub-responsabili | Elenco pubblico e aggiornato (hosting, backup, email, SMS, intermediario SdI); Stripe è titolare autonomo per i dati di pagamento |
| Hosting | UE; nessun trasferimento extra-UE senza garanzie |
| Registro dei trattamenti | Come titolare (art. 30.1) e come responsabile (art. 30.2) |
| **DPIA** | Probabilmente necessaria: dati sanitari (certificati) e di minori su larga scala. Da fare prima del lancio |
| Data breach | Procedura di notifica agli enti senza ingiustificato ritardo |
| Accesso del supporto | Nessuno: gli operatori della piattaforma non entrano negli enti (l'accesso di supporto è stato tolto il 12/12/2026). Per aiutare un ente: un account che l'ente stesso crea per chi lo assiste (con il ruolo che serve, da togliere alla fine), oppure, se l'ente è rimasto senza amministratori, il recupero dell'accesso |
| Fine contratto | Export completo (CSV/JSON + PDF dei libri), poi cancellazione entro N giorni, salvo obblighi di conservazione dell'ente (che riceve i dati) |
| Diritti degli interessati | Strumenti per l'ente: export dei dati di una persona, rettifica, anonimizzazione compatibile con gli obblighi contabili |
| Termini di servizio | Limiti di responsabilità, SLA, chiarezza che la correttezza fiscale resta in capo all'ente e al suo consulente |

### 13.9 Console di piattaforma

Ruolo **operatore di piattaforma**, separato dai ruoli degli enti (§4):
- elenco enti, piano, stato abbonamento, utilizzo (tesserati attivi, storage, email inviate);
- recupero dell'accesso di un ente senza amministratori (niente ingresso negli enti, §13.8);
- verifica delle richieste di recupero dell'accesso degli enti rimasti senza amministratori (§13.3);
- comunicazioni di servizio a tutti gli enti (manutenzioni, novità normative);
- metriche di attivazione e abbandono;
- gestione modelli di configurazione e aggiornamenti normativi (tabelle di parametri, §8.4).

### 13.10 Operatività

| Tema | Requisito |
|---|---|
| Ambienti | Sviluppo, staging, produzione; migrazioni retro-compatibili (espandi → migra → contrai) perché tutti gli enti si aggiornano insieme |
| Backup | Point-in-time recovery del DB + export logico per singolo ente (serve per restituire o ripristinare un solo cliente) |
| Osservabilità | Log strutturati con `tenant_id`, metriche, tracing, alert; pagina di stato pubblica |
| Equità fra enti | Rate limit per ente e per IP; code dei job con limiti per ente (le email massive di un ente non devono ritardare le ricevute degli altri) |
| Picchi stagionali | Settembre: aperture iscrizioni contemporanee in molti enti. Test di carico prima della stagione |
| Email | Servizio della piattaforma con reply-to dell'ente (SPF/DKIM/DMARC curati); SMTP proprio dell'ente e dominio verificato (§10.4) |
| Domini | Sottodominio per ente più uno o più domini personalizzati in CNAME, con certificati automatici (§13.13) |
| Supporto | Centro assistenza, guide in-app, ticket. Il supporto è il costo nascosto principale: utenti volontari, tutti attivi nelle stesse settimane |

### 13.11 Stima aggiuntiva per il SaaS

| Blocco | Settimane |
|---|---|
| Tenancy con RLS, test di isolamento, risoluzione dell'ente da sottodominio, account e sessioni per ente | 3 |
| Famiglie: più tutori, permessi per tutore, account dei minori, passaggio ai 18 anni, inviti | 1–2 |
| Onboarding self-service, modelli per tipo di ente, import | 3–4 |
| Import guidato da Excel per tutti i tipi di dato (M2) | 2–3 |
| Stripe Connect per ente | 2 |
| Abbonamenti, limiti per piano, feature flag, fatture SdI ai clienti | 3–4 |
| Console di piattaforma, impersonazione, audit | 2–3 |
| GDPR: DPA, export e cancellazione per ente, strumenti per i diritti degli interessati | 2 |
| Operatività: backup per ente, osservabilità, pagina di stato, test di carico | 2–3 |
| Branding e pagina pubblica per ente | 1–2 |
| Documentazione e centro assistenza | 2 |
| **Totale** | **23–31 settimane (≈ 5–7 mesi)** |

Nel totale del §11 una parte di questi blocchi è contata altrove: tenancy nelle fondamenta, famiglie in "Persone", Stripe Connect in "Soldi", branding nel §20. La riga SaaS del §11 (16–21) comprende il resto: onboarding con l'import guidato da Excel, abbonamenti, console, GDPR, operatività, documentazione.

Lavoro non di sviluppo da mettere a budget: DPIA e DPA (consulente privacy), termini di servizio (legale), verifica delle regole fiscali delle ricevute e dei modelli di esportazione (commercialista), assistenza clienti.

### 13.12 Avvio

1. **Enti di prova per ogni profilo** durante lo sviluppo, con dati reali e referenti delle segreterie che provano ogni fase.
2. **Apertura ad altri enti** quando sono pronti attivazione self-service, abbonamenti, console di piattaforma e strumenti GDPR.
3. L'ordine delle fasi è nel [piano di sviluppo](development-plan.md).

### 13.13 Domini degli enti

Requisito del 30/10/2026. Ogni ente è raggiungibile dal proprio sottodominio della piattaforma (`identificativo.piattaforma.it`) e da **uno o più domini propri**, configurati dall'ente con un record CNAME, per esempio `prenotazioni.vivosportlugagnano.it` o `iscrizioni.bandadisona.it`.

**Come funziona**

| Aspetto | Scelta |
|---|---|
| Sottodominio della piattaforma | Sempre presente, creato con l'ente; certificato wildcard `*.piattaforma.it` |
| Domini propri | Più domini per ente, ognuno con: stato (in verifica, attivo, errore, disattivato), dominio principale sì/no, pagina d'arrivo, lingua predefinita facoltativa |
| Configurazione DNS | CNAME del dominio verso un nome fisso della piattaforma (es. `domini.piattaforma.it`) |
| **Verifica di proprietà** | Record TXT con un codice generato (`_verification.prenotazioni.vivosportlugagnano.it`): il dominio si attiva solo dopo la verifica. Il CNAME da solo non basta, perché punta a un nome uguale per tutti gli enti |
| Certificati | Rilasciati automaticamente (ACME, Let's Encrypt) alla prima richiesta, solo per domini attivi: il proxy chiede all'API se il dominio è registrato prima di emetterli (es. Caddy `on_demand_tls` con `ask`), così nessuno può far emettere certificati per domini a caso |
| Dominio di secondo livello senza sottodominio (`vivosportlugagnano.it`) | Il CNAME non è ammesso sulla radice del dominio: serve un record A verso l'IP fisso della piattaforma, o ALIAS/ANAME se il provider DNS lo offre. Supportato, ma si consiglia un sottodominio |
| Risoluzione dell'ente | Prima il sottodominio della piattaforma, poi la tabella dei domini attivi (con cache); un dominio sconosciuto risponde "ente non trovato" |
| **Pagina d'arrivo** per dominio | Il dominio può aprire direttamente una parte pubblica: prenotazioni di una sezione, iscrizioni, calendario. Es. `prenotazioni.vivosportlugagnano.it` → prenotazioni della sezione Vivo Sport |
| Area riservata sui domini propri | Configurabile per dominio: solo pagine pubbliche e portale delle famiglie, oppure anche il back-office. Predefinito: back-office solo sul sottodominio della piattaforma |
| Sessioni e **accesso unico** | Ogni dominio ha la propria sessione (cookie host-only del suo dominio). Chi è autenticato su un dominio passa agli altri domini **dello stesso ente** senza rifare l'accesso: il dominio di partenza emette un **token di passaggio monouso** (valido circa 60 secondi, legato a ente e account, salvato solo come hash) e il dominio di arrivo lo scambia con una propria sessione. Mai fra enti diversi |
| Link nelle email e nei PDF | Usano il dominio principale dell'ente; i QR delle consegne e delle prenotazioni puntano al dominio da cui sono nati |
| SEO | Ogni pagina pubblica dichiara come canonico il dominio principale dell'ente |
| **Domini abbandonati** | Se un ente cessa o rimuove un dominio, il dominio torna libero ma un altro ente può usarlo solo dopo una nuova verifica TXT: un CNAME dimenticato non porta i visitatori a un ente diverso |
| Email in uscita | Il dominio web non cambia il mittente: l'invio da un dominio dell'ente (SPF, DKIM) resta una funzione separata (§13.10) |
| Limiti | Numero di domini propri per piano di abbonamento (§13.6) |

**Funzioni**

| Funzione |
| --- |
| Tabella dei domini, risoluzione dell'ente da dominio proprio, certificati automatici con controllo `ask`, aggiunta del dominio da parte dell'operatore di piattaforma |
| Aggiunta self-service dal back-office: istruzioni DNS, verifica TXT, stato del certificato |
| Pagina d'arrivo e area riservata configurabili per dominio |
| Dominio radice con record A, limiti per piano |
| Accesso unico fra i domini dello stesso ente con token di passaggio monouso |

---

## 14. Interfaccia multilingua

Requisito aggiunto il 30/10/2026. L'infrastruttura multilingua va messa **dal primo commit** anche se all'inizio c'è solo l'italiano: estrarre a posteriori le stringhe da centinaia di schermate costa molto più che scriverle già come chiavi.

### 14.1 Cosa si traduce e cosa no

| Contenuto | Traduzione | Chi la fa |
|---|---|---|
| Interfaccia (back-office, portale, pagine pubbliche) | Sì | Piattaforma, nei file di traduzione del repository |
| Email e notifiche di sistema (conferme, solleciti, scadenze) | Sì, nella lingua del destinatario | Piattaforma (testi base) + ente (personalizzazioni) |
| Contenuti inseriti dall'ente: nomi e descrizioni di attività, listini, regolamenti, news, campi dei moduli | Sì, facoltativa, per lingua attivata dall'ente | Ente |
| Informativa privacy e regolamenti da accettare | Sì, **versionata per lingua**; il consenso registra versione e lingua accettate | Ente (con modelli forniti dalla piattaforma) |
| Documenti con valore legale o fiscale: ricevute, fatture, libro soci, verbali, comunicazioni a enti pubblici | **Italiano sempre obbligatorio**; l'ente può attivare **altre lingue** a fianco (documento plurilingue, es. italiano/tedesco o italiano/tedesco/ladino in Alto Adige) | Ente (testi delle altre lingue) |
| Sigle e istituti giuridici (ASD, APS, RUNTS, codice fiscale) | Non si traducono; spiegazione nel glossario della lingua | Piattaforma |

### 14.2 Lingue

| Lingua | Perimetro | Motivo |
| --- | --- | --- |
| Italiano | Tutto | Lingua di riferimento e di fallback |
| Inglese | Portale socio, pagine pubbliche di iscrizione e prenotazione, email | Famiglie straniere, giocatori esterni nelle prenotazioni |
| Inglese | Back-office | Staff e tecnici stranieri |
| Tedesco | Tutto | Mercato dell'Alto Adige, dove le associazioni lavorano di fatto in tedesco o in due lingue |
| Altre (es. rumeno, albanese, arabo, ucraino, spagnolo) | Portale e pagine pubbliche | Comunità straniere più presenti nello sport giovanile |

Ogni ente sceglie la **lingua predefinita** e le **lingue attive**; ogni utente sceglie la propria lingua (proposta dal browser alla prima visita).

### 14.3 Regole di implementazione

| Tema | Scelta |
|---|---|
| Stringhe dell'interfaccia | **Paraglide JS** (inlang), l'add-on i18n ufficiale di `sv create`: messaggi compilati, tipizzati, solo le traduzioni usate finiscono nel bundle |
| Testi di sistema lato server (email e notifiche della piattaforma, etichette nei PDF) | File **Fluent** (`fluent-templates` in Rust), con plurali e generi gestiti nel messaggio e non nel codice. I modelli dell'ente (documenti ed email) usano MiniJinja (§20.4.1) |
| Errori dell'API | L'API restituisce **codici** di errore e parametri; il frontend li traduce. Nessun testo per l'utente generato dal backend fuori da email e PDF |
| Contenuti dell'ente | Campi traducibili in `JSONB` (`{"it": "…", "en": "…"}`) con fallback lingua utente → lingua dell'ente → italiano |
| Ricerca | Indicizzare tutte le lingue attive dell'ente; ordinamento con collation ICU di PostgreSQL |
| Date, numeri, valuta | `Intl` nel browser secondo la lingua; fuso orario sempre Europe/Rome, euro come unica valuta |
| URL | Back-office: lingua dalla preferenza utente, nessun prefisso. Pagine pubbliche: prefisso facoltativo (`/en/iscrizioni`) per link condivisibili e indicizzazione |
| Layout | Usare da subito le classi logiche di Tailwind (`ms-`/`me-`, `ps-`/`pe-`, `text-start`) al posto di `ml-`/`mr-`: costo nullo oggi, rende possibile l'arabo (destra→sinistra) domani |
| Testi lunghi | Layout che regge stringhe del 30–40% più lunghe (il tedesco), niente larghezze fisse sui pulsanti |
| Qualità | Controllo in CI delle chiavi mancanti o inutilizzate; traduzione automatica come bozza con revisione umana; glossario per lingua |

### 14.4 Effetti sul modello dati

L'apertura a utenti stranieri cambia anche l'anagrafica (M2), non solo i testi:
- persona **senza codice fiscale italiano** (minori stranieri appena arrivati, giocatori esterni) con documento alternativo; il CF resta obbligatorio solo dove la legge lo chiede (es. ricevute per la detrazione, tesseramenti che lo richiedono);
- luogo di nascita estero (stato + città, codice catastale "Z…" per il calcolo del CF);
- indirizzi esteri e numeri di telefono in formato internazionale (E.164);
- nomi con caratteri e diacritici di qualsiasi alfabeto latino ed esteso, senza troncamenti;
- **lingua preferita** della persona e del tutore, usata per le comunicazioni.

### 14.5 Stima

| Blocco | Settimane |
|---|---|
| Infrastruttura i18n (Paraglide, Fluent, codici di errore, controlli CI, selettore lingua) | 1–2 |
| Campi traducibili dei contenuti dell'ente, con editor per lingua | 2 |
| Email, notifiche e PDF multilingua, informative versionate per lingua | 1–2 |
| Anagrafica estera (§14.4) | 1 |
| **Totale** | **5–7 settimane**, più circa il 5% su ogni funzione futura |

La traduzione vera e propria (inglese, tedesco) è un costo a parte, per traduttori o revisori, ripetuto a ogni rilascio.

---

## 15. Scuola di musica, registro elettronico e terminologia configurabile

Requisito aggiunto il 30/10/2026; è il **profilo di esempio «scuola di musica»** (§17.3): tutto ciò che segue si costruisce con i blocchi generici del §17.2. La stessa struttura serve una scuola di musica (anche come sezione di una banda o di un'APS culturale) se si aggiungono tre cose: **terminologia per sezione**, **lezioni individuali con maestro assegnato** e un **registro elettronico** comune a lezioni e allenamenti.

### 15.1 Corrispondenze

| Sport | Scuola di musica | Generico (APS) |
|---|---|---|
| Sezione / disciplina | Scuola, dipartimento (archi, fiati, propedeutica) | Settore |
| Squadra / corso | Corso di strumento, corso collettivo (teoria, propedeutica), ensemble, banda giovanile | Laboratorio, corso |
| Atleta | Allievo | Partecipante |
| Allenatore / istruttore | Maestro, insegnante | Docente, conduttore |
| Allenamento | Lezione (individuale o di gruppo) | Incontro |
| Gara | Saggio, concerto, esame | Evento |
| Campo, palestra | Aula, sala prove | Sala |
| Divise, attrezzatura | Strumenti in comodato, divise | Materiale |

### 15.2 Terminologia configurabile

- Ogni sezione ha un **tipo di unità** (`unit_type`, §17.8) portato dal profilo, che propone un vocabolario predefinito e attiva o nasconde funzioni (es. il certificato medico è richiesto di default solo per le unità sportive).
- L'ente può **rinominare** i termini principali per tutto l'ente o per una sezione: sezione, attività, partecipante, ruoli dello staff (allenatore → maestro), incontro, evento, spazio.
- Le etichette sono **traducibili** come gli altri contenuti dell'ente (§14) e valgono in back-office, portale ed email.
- Restano invariati i codici interni, i permessi e i documenti fiscali: un'etichetta cambia il testo, non le regole. Esempio: il tipo di detrazione (sport, lett. i-quinquies; musica, lett. e-quater) dipende dal tipo di attività e dai requisiti dell'ente, non dall'etichetta.

### 15.3 Funzioni per la scuola di musica

| Funzione | Perimetro |
| --- | --- |
| Strumenti come **elenco di opzioni** (§17.6) e abilitazioni dei maestri come **campo personalizzato** dello staff, collegati dalla regola di abbinamento (§17.7) | ✓ |
| Iscrizione con **scelta del corso e dello strumento**, durata della lezione (30/45/60 min), livello o anno di corso, preferenze di giorno e orario | ✓ |
| **Opzioni dell'attività** che cambiano il prezzo (strumento, durata, frequenza): stesso meccanismo utile allo sport ("2 o 3 allenamenti a settimana") | ✓ |
| Corsi composti: lo strumento comprende la teoria collettiva del proprio livello, assegnata in automatico | ✓ |
| **Assegnazione** dell'allievo a maestro, giorno, orario e aula, fatta dalla segreteria o dal direttore; spostamenti con storico | ✓ |
| Lezioni di gruppo (teoria, propedeutica, musica d'insieme, banda giovanile) con calendario ricorrente, come i corsi sportivi | ✓ |
| Controllo sovrapposizioni: stesso maestro o stessa aula non possono avere due lezioni nello stesso momento | ✓ |
| Aule come spazi (M9) senza prenotazione a pagamento | ✓ |
| Saggi, concerti, esami come eventi con partecipanti e brani | ✓ |
| Strumenti in comodato o noleggio: inventario, consegna, documenti, cauzione, restituzione, storico (M16) | ✓ |
| Repertorio, partiture, valutazioni strutturate | Escluso (fuori perimetro) |

### 15.4 Registro elettronico (lezioni e allenamenti)

Un solo modulo per musica e sport: sostituisce e generalizza il "registro presenze" di M10.

| Funzione |
| --- |
| Calendario del maestro con le sue lezioni (individuali e di gruppo) generate dalle assegnazioni e dai calendari ricorrenti |
| Per ogni lezione uno **stato** fra quelli configurati per tipo di offerta (§17.8); esempio per la scuola di musica: **svolta**, **annullata dal maestro** (genera un diritto al recupero), **assenza dell'allievo** (giustificata o no). Il recupero non è uno stato ma un'**origine** della lezione (ordinaria, recupero, extra), collegata alla lezione da recuperare |
| Presenze per ogni partecipante con **stati configurabili per tipo di offerta** (`offer_type.attendance_states`: codice, etichetta, effetti "conta come presente" e "conta come assenza"); predefiniti: presente, assente, giustificato, in ritardo |
| Argomento svolto, compiti o studio assegnato, note per la famiglia; note private del maestro non visibili alla famiglia |
| Contatore lezioni previste / svolte / da recuperare per allievo (per i corsi venduti a numero di lezioni) |
| Uso da smartphone durante o subito dopo la lezione; funzionamento offline |
| Firma o conferma della lezione da parte del maestro; blocco delle modifiche dopo N giorni **facoltativo, spento di default**: è un controllo di coerenza con `enforce_on: [register]` (§17.1 regola 6); se attivo, correzioni solo dal direttore, con audit |
| Riepilogo ore e lezioni per maestro e mese, base per i **compensi** (M11) |
| Giustificazioni delle assenze inviate dal genitore dal portale |
| Nel portale: presenze, argomenti, compiti e recuperi dei figli |

#### 15.4.1 Annullamenti, spostamenti, recuperi e assenze

Due cose diverse da non confondere:

- **Lo spostamento di una singola lezione** (questo martedì diventa giovedì): può farlo il maestro, se il suo ruolo lo prevede e nei limiti fissati dall'ente.
- **Il cambio dell'orario fisso** (da ora in poi il martedì diventa giovedì): è una modifica dell'assegnazione e richiede il permesso `assignment.write` (nei profili lo hanno segreteria e direttore, non il maestro), perché tocca aule, altri maestri e a volte il prezzo. La vecchia assegnazione resta nello storico.

| Azione del maestro | Effetto |
|---|---|
| **Registrare** una lezione | Stato, presenze, argomento, compiti, note. Sempre, sulle proprie lezioni, fino all'eventuale chiusura dopo N giorni, se l'ente l'ha attivata |
| **Annullare** una lezione | Non è una cancellazione: la lezione resta nel registro come "annullata dal maestro" e genera un **diritto al recupero** per ogni allievo. La famiglia riceve un avviso |
| **Spostare** una singola lezione | Nuovo giorno, ora e aula. Valgono le regole dell'ente qui sotto. Ogni spostamento resta nello storico e avvisa la famiglia; gli eventi a tempo dei webhook (§19) si riprogrammano |
| **Proporre** uno spostamento | Il maestro indica uno o più orari, la famiglia sceglie dal portale. Se nessuno risponde entro la scadenza, la lezione resta all'orario originale |
| **Fissare un recupero** | Il maestro sceglie dal contatore dei recuperi dell'allievo e fissa la lezione con origine "recupero", collegata a quella da recuperare |
| **Creare una lezione extra** | Con il permesso `occurrence.create`, il maestro aggiunge una lezione per i propri allievi o gruppi quando e dove vuole, senza i limiti degli spostamenti (restano solo i controlli di sovrapposizione e di chiusura). Alla creazione sceglie l'origine: **recupero** (consuma un diritto al recupero; se l'allievo non ne ha, il recupero è concesso dal maestro con `recovery.grant` e registrato come tale) oppure **extra**, cioè lezione aggiuntiva (non consuma recuperi; di norma gratuita, a meno che l'ente non preveda un prezzo). Le lezioni extra compaiono separate nel riepilogo ore per i compensi, così il direttore le vede |

**Regole dell'ente per gli spostamenti**, per tipo di offerta:

| Regola | Esempio |
|---|---|
| Preavviso minimo | 24 ore: sotto la soglia il maestro può solo annullare |
| Approvazione | Nessuna (vale subito, con avviso alla famiglia), della segreteria, oppure della famiglia dal portale |
| Finestra | Solo nella stessa settimana, o entro N giorni dall'orario originale |
| Controlli sempre attivi | Nessuna sovrapposizione per maestro, allievo e aula; niente lezioni in giorni di chiusura o festività dell'ente |

**Assenze dell'allievo: di norma non si recuperano.** L'assenza, giustificata o no, conta come lezione svolta (anche per i corsi venduti a numero di lezioni) e non genera recuperi. La giustificazione resta un'informazione del registro e del portale. L'ente può però attivare, per tipo di offerta, il **recupero per assenza**:

| Condizione | Esempio |
|---|---|
| Preavviso della famiglia | L'assenza è comunicata dal portale almeno 24 ore prima: solo allora dà diritto al recupero |
| Limite per periodo | Al massimo 2 recuperi per assenza a quadrimestre |
| Scadenza | Il recupero va fatto entro fine quadrimestre, poi decade |
| A discrezione del maestro | Pulsante "concedi recupero" su un'assenza, se il ruolo ha il permesso `recovery.grant`, anche fuori dalle condizioni sopra |

**Contatore dei recuperi** per allievo, visibile a maestro, segreteria e famiglia: recuperi dovuti per annullamento del maestro e recuperi concessi per assenza restano **separati**, ciascuno con la sua origine e la sua scadenza. Le lezioni annullate dal maestro non scadono, salvo diversa regola dell'ente.

### 15.5 Permessi

| Ruolo (etichetta configurabile) | Può | Non può |
|---|---|---|
| Direttore della scuola (= responsabile di sezione) | Tutto il registro e le assegnazioni della sua sezione; correggere lezioni chiuse (`occurrence.correct`) | Vedere i dati di altre sezioni |
| Maestro / insegnante (= tecnico) | Vedere i **propri allievi** (individuali assegnati a lui e iscritti ai suoi gruppi): nome, contatti del tutore, strumento, livello; compilare il registro delle proprie lezioni (`occurrence.record`); annullare, spostare o proporre lo spostamento di una singola lezione propria e fissare i recuperi, nei limiti del §15.4.1 e se il ruolo ha i permessi `occurrence.cancel`, `occurrence.move`, `recovery.grant`; creare lezioni extra per i propri allievi con `occurrence.create`; vedere il proprio riepilogo ore; indicare e aggiornare il proprio IBAN per i compensi (M11) | Vedere pagamenti, rate, altri allievi, lezioni di altri maestri, note private altrui |
| Segreteria | Assegnazioni e cambi d'orario fisso (`assignment.write`), spostamenti, recuperi, approvazione degli spostamenti proposti dai maestri (se l'ente la richiede), consultazione del registro | Modificare argomenti e presenze registrati dal maestro (solo il direttore) |
| Genitore / allievo 14+ | Calendario, presenze, argomenti e compiti delle proprie lezioni; giustificare assenze | Note private del maestro |

L'ambito "propri allievi" è l'ambito **persone assegnate** del §4.1: non è una sezione né un'offerta, ma l'insieme delle persone assegnate al maestro. Si ricava dalle assegnazioni attive e dallo staff dei gruppi, e vale per gli allenatori sportivi allo stesso modo.

### 15.6 Effetti sul modello dati

Da aggiungere con una migrazione successiva (dettaglio nel [dizionario dei dati](data-schema.md), §5):
- tipo di unità e tabella delle **etichette** (termine, ambito ente o sezione, testo traducibile);
- nessuna tabella per gli strumenti: elenco di opzioni, campi personalizzati e regola di abbinamento (§17.7);
- **opzioni dell'attività** con prezzo e opzioni scelte all'iscrizione;
- modalità dell'attività (di gruppo, individuale, mista);
- **assegnazioni** allievo → maestro, orario ricorrente, aula, con validità;
- **spazi/aule** (M9) e vincoli di non sovrapposizione per aula e per maestro;
- **lezioni** (occorrenze) con stato configurato, origine (ordinaria, recupero, extra) e lezione da recuperare collegata, argomento, compiti, note pubbliche e private;
- **regole del registro** per tipo di offerta (spostamenti, recuperi per assenza), **richieste di spostamento** con orari proposti e approvazione, **diritti al recupero** con origine e scadenza (§15.4.1);
- **presenze** per lezione e partecipante.

### 15.7 Stima

| Blocco | Settimane (misura relativa) |
|---|---|
| Terminologia configurabile e tipo di unità | 1–2 |
| Strumenti, opzioni con prezzo, iscrizione con scelta del corso | 2 |
| Assegnazioni, aule, controllo sovrapposizioni | 2–3 |
| Registro: lezioni, stati, recuperi, presenze, argomenti, portale | 3–4 |
| Permesso "propri allievi" e test di isolamento relativi | 1 |
| **Totale** | **9–12** |

Il registro elettronico serve anche alle sezioni sportive, quindi circa metà di questo lavoro era già prevista in M10.

---

## 16. Esigenze emerse dagli enti reali (banda, Pro Loco, parrocchia)

Esigenze raccolte come **esempi per i profili** (§17.3), non come funzioni dedicate a questi enti. Revisione del 30/10/2026 sulle fonti esistenti: schema del vecchio gestionale della banda, configurazione CiviCRM e note di migrazione di banda ed Epops, verbali del direttivo della banda (2017–2026) e della Pro Loco, gestionali eventi e palchi, portali di iscrizione parrocchiali. Nessun dato personale è stato letto o riportato. 

### 16.1 Esigenze da aggiungere

Esigenze emerse soprattutto dalla banda, generalizzate per tutti i profili.

| Esigenza | Perché | Dove |
|---|---|---|
| **Import da CiviCRM via API** (dettaglio al §16.6): codice fiscale non valido marcato "da verificare" invece di scartare la persona, date di iscrizione note solo per anno, residenti all'estero, pagamenti non collegati a un'iscrizione importati come credito, stagioni passate in sola lettura, **report di quadratura** (conteggi e totali rispetto alla fonte), inviti al posto delle vecchie password | La banda migra dal CRM attuale; le note di migrazione precedenti documentano esattamente questi problemi | M2, §13.7 |
| **Natura dell'entrata** su ogni voce di listino, **predefinita** sull'incasso e modificabile fino alla ricevuta: dal catalogo della piattaforma (quota associativa, corrispettivo specifico, donazione, contributo pubblico, 5×1000, raccolta fondi, attività diverse, rimborso, deposito cauzionale), con le voci dell'ente per le sotto-nature (§8.5) | Serve alle esportazioni per il rendiconto e a distinguere istituzionale e commerciale; affiancata ai tag (M12); difficile da ricostruire a posteriori | M6, M7, M12 |
| Allegati all'incasso (copia del bonifico, lettera di contributo) | Usati oggi per ogni contributo | M7 |
| **Detrazioni configurabili per tipo di attività** (§8.5): sport (lett. i-quinquies) e musica (lett. e-quater), con i requisiti dell'ente; dati raccolti fin dalla prima ricevuta | Le famiglie della scuola di musica li chiedono già; il riepilogo annuo deve essere pronto per la stagione dei 730 | M7, §8.1 |
| **Gruppi stabili** (§17.7): gruppi permanenti (es. banda, banda giovanile, coro, gruppo volontari) con appartenenza datata, posizione da un elenco di opzioni (sezione strumentale, voce, ruolo), passaggi fra gruppi storicizzati; le prove passano dal registro come lezioni di gruppo | Un gruppo musicale non è un corso stagionale: dura anni e il registro delle prove ne ha bisogno | M4, §15.4 |
| **Strumenti suonati** da ogni persona, più d'uno, con il principale: campo personalizzato a lista ripetibile sull'elenco "Strumenti" del profilo (§17.7) | Base dell'organico e delle convocazioni per strumento | B3 |
| Strumento dell'associazione scelto all'iscrizione, con quota d'uso | Già offerto oggi nell'iscrizione alla scuola | §15.3 (opzione con prezzo) |
| Piani rate con condizione d'importo (es. seconda rata solo sopra una soglia) | Regola già in uso | M6 |
| **Dichiarazioni configurabili** oltre alle informative: esonero di responsabilità, autorizzazioni per i minori, accettazione dello statuto | Raccolte oggi su carta o in campi sparsi | M5 (stessa tabella delle informative) |
| Modulo di iscrizione in PDF da firmare, con stato "firmato ricevuto" | Chi si iscrive allo sportello firma su carta | M5 |
| Età minima per l'ammissione a socio, configurabile per ente | Alcuni enti ammettono solo maggiorenni | M3 |

Già coperti dallo schema `0001` senza modifiche: revoca del consenso come nuova riga (mai modifica), firmatario del consenso per i minori, storico dei rapporti per anno, doppia affiliazione (FSN/EPS e reti APS), arretrati da una stagione all'altra (rate di stagioni precedenti ancora aperte).

### 16.2 Nuovo modulo M19 — Eventi, servizi e manifestazioni

Banda e Pro Loco hanno la stessa esigenza vista da due lati: l'evento non è un corso con iscritti, ma un contenitore di date, persone, turni e soldi.

| Funzione | Fonte |
| --- | --- |
| Evento come contenitore: più date, sedi, organizzatore, **enti partner** con compiti divisi, gratuito o a pagamento, sotto-eventi | Pro Loco, siti eventi |
| **Servizi richiesti da terzi** (processioni, sagre, concerti per Comuni e parrocchie): committente, stato (richiesto, confermato, svolto, incassato), compenso, SIAE, trasporto. Oggi è un punto fisso dell'ordine del giorno del direttivo della banda | Verbali banda |
| **Convocazioni e disponibilità** per un servizio o un concerto, per strumento; presenze e conteggio dei servizi per socio | Vecchio gestionale banda |
| **Turni dei volontari** (fascia oraria × ruolo × posti), adesione dal portale, promemoria, disponibilità strutturate invece di note a testo libero | Pro Loco, grest |
| Prenotazioni e biglietti: capienza, acquisto o prenotazione **senza account**, conferma via email con QR, **check-in all'ingresso**, lista d'attesa che avvisa da sola, annullamento dal link, invitati dell'organizzatore | Gestionale eventi, vecchio sito Pro Loco |
| **Riepilogo economico per evento**: incasso di serata inserito a fine evento, spese, sponsor, contributi; l'evento diventa un centro di costo come la sezione | Verbali Pro Loco |
| Movimenti delle raccolte fondi occasionali raccolti per centro di costo o tag, esportabili per il rendiconto (art. 7 CTS) | §8.2 |
| Feed pubblico degli eventi (iCal e JSON) per i siti dell'ente e di terzi | Siti turistico e parrocchiale |

Impatto sul modello: il **centro di costo** non è solo la sezione ma anche l'evento o il progetto; le **persone giuridiche** (committenti, sponsor, Comune, partner) diventano necessarie.

### 16.3 Altre esigenze, per modulo

| Esigenza | Modulo |
| --- | --- |
| **Sondaggi e raccolta disponibilità**: domanda, opzioni, scadenza, un voto per persona, campi liberi (es. taglie) | M14 |
| Invio massivo filtrato sull'ultimo consenso valido per finalità | M14 |
| Notifiche su canale Telegram | M14 |
| **Inventario e prestiti**, specificato per intero in M16: strumenti, divise, attrezzature (tavoli, panche, gazebo); consegne, documenti, cauzioni, storico, inventario periodico | M16 |
| **Cauzione come deposito** da restituire, non come entrata | M6, M7, M16 |
| Richiesta di uno strumento in comodato dal portale; avviso di beni ancora in consegna a chi cessa da socio | M16 |
| **Delibere numerate** per anno con favorevoli, contrari, astenuti; verbale da modello con appello e quorum; estratto; punti rinviati che passano all'ordine del giorno successivo | M13 |
| Delibera di ammissione collegata al libro soci (non un riferimento scritto a mano) | M3, M13 |
| **Incarichi** di consiglieri e volontari decisi in riunione: responsabile, scadenza, stato | M13 |
| Cariche complete: delibera di nomina, organo nominante, comunicazione al RUNTS, scadenza del mandato distinta dalla fine effettiva, causa di cessazione | M13 |
| Assenze ingiustificate al consiglio che portano alla decadenza (se previsto dallo statuto) | M13 |
| Voto dei soci minorenni tramite il tutore (se previsto dallo statuto) | M13 |
| **Pagina trasparenza** pubblica: organigramma con compensi ed estremi degli atti, contributi pubblici ricevuti | M17 |
| **Pratiche con enti pubblici**: patrocinio, richiesta di contributo, concessione, convenzione di servizio; ente, stato, scadenze, allegati, evento collegato | Nuovo, leggero |
| **Sponsor**: contattato, promesso, incassato; contropartita; evento collegato | M2, M19 |
| Contributi erogati dall'ente ad altri (con delibera); quote addebitate ad altri enti per campagne collettive (es. 5×1000 coordinato dalla Pro Loco) | M12 |
| **Lettera d'incarico** dei maestri generata dai dati (compenso orario e totale); nulla osta dei dipendenti pubblici come documento a scadenza | M11 |
| **Scheda sanitaria e alimentare** (allergie, diete, farmaci, contatti d'emergenza): dato art. 9, accessi registrati, vista ridotta per chi segue il minore ("allergia: sì, vedi scheda") | M8 |
| **Deleghe al ritiro dei minori** con persone autorizzate e documento; autorizzazione all'uscita autonoma | M2, M5 |
| Iniziative a turni settimanali (grest, campi estivi): turni come opzioni con prezzo, sconto fratelli, disponibilità dei genitori collegata ai turni volontari | M4, M19 |
| Gite e soggiorni: opzioni (camera, supplementi), cauzione dei partecipanti, priorità in lista d'attesa per gli esclusi dell'edizione precedente | M4, M5 |
| Lezioni di prova prima dell'iscrizione (stato "prova" dell'iscrizione) | M5, §15 |
| Attestati per i crediti scolastici | §15 |
| Punti di iscrizione esterni (negozi, uffici) con utente dedicato | M1 |

### 16.4 Fuori perimetro

- Registratori telematici e corrispettivi della cassa bar (resta il totale di serata inserito a mano, §16.2).
- Invio di SCIA, SIAE, piani di sicurezza: solo scadenze e allegati nelle pratiche (§16.3).
- Contenuti social, locandine, siti turistici e di itinerari.
- **Servizio palchi comunali** gestito dalla Pro Loco per più associazioni, con ripartizione dei compensi in base ai volontari: coinvolge più enti e ha regole proprie. Resta un'applicazione separata; si può valutare come "servizio a terzi con ripartizione ai partner" a livello di Rete (§13.4).
- FAQ e segnalazioni di problemi dal portale: si usano gli strumenti di assistenza della piattaforma (§13.10).

### 16.5 Stima

| Blocco | Settimane (misura relativa) |
|---|---|
| Esigenze del §16.1, esclusa l'importazione | 3–4 |
| Import da CiviCRM via API, ripetibile, con report di quadratura | 3–4 |
| M19 Eventi, servizi e manifestazioni | 6–8 |
| Resto del §16.3 | 10–14 |

Queste stime sono comprese nel totale del §11.

### 16.6 Migrazione da CiviCRM tramite API

Decisione del 30/10/2026: la migrazione legge i dati **direttamente dalle API di CiviCRM**, non da file esportati. Il CRM della banda espone già API4 con autenticazione a chiave, usate oggi per la manutenzione.

| Aspetto | Scelta |
|---|---|
| Accesso | API4 (`/civicrm/ajax/api4/{Entità}/{azione}`, intestazione `X-Civi-Auth: Bearer …`); APIv3 solo per le entità che API4 non espone (es. `ParticipantPayment`) |
| Credenziali | Chiave di un **utente CiviCRM dedicato, in sola lettura**, inserita dall'ente nella procedura di import; salvata cifrata per ente, mai nei log, revocabile a migrazione conclusa |
| Firewall del sito | Il WAF attuale rifiuta i client non-browser: chiedere al gestore del sito di autorizzare l'importatore (indirizzo IP o user-agent dedicato) invece di imitare un browser |
| Cosa si legge | Contatti e persone, relazioni (tutori, maestro-allievo), tessere e loro storico, gruppi, campi personalizzati, iscrizioni ai corsi ed eventi, partecipanti, contributi con righe e pagamenti, attività (lezioni, passaggi di gruppo, consensi), beni e assegnazioni, cariche |
| Mappatura | Configurabile per ente: tipi di tessera → categorie socio, tipi finanziari → natura dell'entrata, gruppi e campi personalizzati → organico, strumenti, corsi. La configurazione della banda è il primo modello |
| **Ripetibilità** | Ogni record importato conserva il riferimento all'id di origine: l'import si può rilanciare (prova, correzioni, aggiornamento finale prima del passaggio) senza creare doppioni |
| Prova a vuoto | Prima esecuzione in modalità simulazione: nessuna scrittura, solo report |
| Anomalie | CF non valido → persona importata con CF "da verificare"; data nota solo per anno → anno di ammissione; pagamento senza iscrizione → credito da allocare; residenza estera → indirizzo estero (§14.4). Ogni anomalia finisce in un elenco da sistemare, nessuno scarto silenzioso |
| **Report di quadratura** | Per ogni entità: conteggi letti, importati, scartati con motivo; totali dei contributi per anno e natura, confrontati con i totali calcolati dalle API |
| Passaggio | Ultimo import di aggiornamento, CiviCRM in sola lettura, inviti agli account (le password non si migrano) |
| Prestazioni | Lettura paginata, limite di richieste al secondo per non sovraccaricare il sito di origine, ripresa dal punto di interruzione |
| Dati sensibili | Consensi e certificati arrivano con la loro storia; nessuna copia intermedia su file locali fuori dall'ambiente della piattaforma |

Lo stesso connettore diventa una funzione di **onboarding** per altri enti che usano CiviCRM (es. Epops), con la propria mappatura. Esecuzioni registrate (`import_run`), riferimenti all'origine (`external_ref`), prova a vuoto, report di quadratura e annullamento sono gli stessi dell'import guidato da Excel (M2): CiviCRM è una fonte in più dello stesso meccanismo.


### 16.7 Dal vecchio sito e gestionale web della banda

Revisione del 30/10/2026 sul codice del sito della banda (area pubblica, area soci, back-office, bot Telegram). Quasi tutto è già coperto da M1–M19 e §15–16; restano queste differenze.

| Esigenza | Modulo |
| --- | --- |
| Voce di listino **non scontabile** (gli sconti non si applicano) | M6 |
| Finestre di iscrizione distinte per tesseramento e per ogni attività, con data e ora (lo schema le ha già per attività) | M3, M4 |
| **Anno di ingresso** nell'ente distinto dalla prima tessera registrata (anzianità, benemerenze) | M2, M3 |
| **Notifiche alla segreteria** su nuove iscrizioni, domande di ammissione e richieste dal portale | M14 |
| **Controlli di coerenza** in cruscotto: firmato ma non pagato, socio non rinnovato, allievo senza strumento o divisa, gruppo incoerente con l'età | M17 |
| Sconto legato ai **servizi prestati** in banda (credito per ogni servizio) | M6, M19 |
| **Verifica pubblica** di ricevute e riepiloghi annui tramite QR e codice (contro le contraffazioni) | M7 |
| **Presa visione tracciata** dei documenti consegnati a staff e soci (lettere d'incarico, regolamenti) | M11, M14 |
| Attestati su richiesta (crediti scolastici, frequenza): richiesta dal portale con i dati della scuola, approvazione motivata, PDF al dirigente. Già in uso negli enti d'esempio | §15 |
| **Stampe in blocco filtrate**: moduli non firmati, tessere, avvisi di pagamento, elenchi | M17 |
| **Viste salvate** al posto della vecchia console SQL e delle "query utili": soci non rinnovati, elenco per l'assicurazione o la federazione, firmati non pagati | M17 |
| Accesso temporaneo per lo staff degli eventi (link o codice a scadenza, solo check-in) | M19 |
| Azioni rapide da telefono per la segreteria (es. "segna pagato" allo sportello) | M15 |
| Richiesta di una sala comunale da modello precompilato | Pratiche (§16.3) |
| Tessera nel wallet del telefono (Google, Apple) | M15 |
| Organico pubblico per strumento sul sito, solo per chi ha dato il consenso | M17 |
| Bot Telegram per soci e segreteria | M14 |

**Da non replicare:** "accedi come un altro utente" per l'amministratore dell'ente (si usano lo sportello e gli inviti; l'impersonazione resta solo agli operatori di piattaforma, §13.8), reset della password a un valore fisso, console SQL via web.

### 16.8 Dalle iscrizioni della parrocchia (oratorio)

Revisione del 30/10/2026 sul sistema di iscrizioni parrocchiali: catechismo, adolescenti, grest, campi estivi, uscite ed eventi. Sono esigenze del profilo oratorio (§17.3).

**Tipo di ente.** Una parrocchia è un ente ecclesiastico civilmente riconosciuto: non ha soci, libro soci né assemblee. Serve:
- una forma giuridica **"ente ecclesiastico"**, con indicazione dell'eventuale ramo ETS; libro soci e organi sociali (M3, M13) nascosti;
- un tipo di unità **"oratorio"** con il suo vocabolario (animatore, ragazzo, gruppo, turno);
- il circolo NOI (APS) come seconda entità giuridica dello stesso ente cliente, quando la segreteria è unica, e la tessera NOI come affiliazione a una rete (§9.1);
- consensi configurati per tipo di ente: per gli enti ecclesiastici vale anche il Decreto generale CEI del 24/5/2018 sulla protezione dei dati, che cambia quali consensi sono obbligatori. [S] Da verificare con un esperto, come le detrazioni applicabili.

| Esigenza | Modulo |
| --- | --- |
| **Conferma annuale** di dati e documenti prima della prima iscrizione della stagione | M2, M5 |
| **Domande personalizzate per attività**: tipi (numero, testo, scelta, casella, liste ripetibili), obbligatorietà, modifica da parte della famiglia fino a una data, prezzo calcolato da regole configurabili o, nei casi particolari, da una formula di prezzo isolata con anteprima e permesso `rate.formula` (§17.1, regola 3) | M5 |
| Testo di conferma per attività nelle email (istruzioni, link, orari dello sportello) | M14 |
| Requisito "iscritto all'attività o al turno X" per uscite ed eventi collegati | M4 |
| **Apertura a orario per categoria** di partecipante (prima gli animatori, poi i ragazzi), messaggio di chiusura, iscrizioni fuori finestra solo allo sportello; coda d'attesa e test di carico per aperture di poche ore | M4, M5, §13.10 |
| Dati scolastici (scuola, classe, sezione, tempo pieno) come campi standard dell'oratorio; la classe come requisito oltre all'anno di nascita | M2, M4 |
| **Regole di prezzo configurabili**: scaglioni sul numero di turni, turno intero o mezzo, gratuità oltre N fratelli (riconosciuti dalla tutela, non da cognome e indirizzo), maggiorazione dopo una data | M6 |
| **Scelte con capienza per turno** (laboratori): posti propri, vincoli (stessa scelta su due turni, niente doppioni), pagina pubblica dei posti liberi | M4 (estende le opzioni del §15.3) |
| **Animatori minorenni**: la stessa persona è iscritta e staff, con autorizzazione del tutore e assegnazione a squadra o laboratorio; ambito "propri ragazzi" senza dati sanitari completi; niente incassi affidati a minorenni (controllo di coerenza portato dal profilo, a livello avviso) | M11, §15.5 |
| "Sa nuotare" e simili come voci della scheda sanitaria, con semaforo per lo staff | M8 (§16.3) |
| Squadre come gruppi; punteggi e tabellone pubblico (senza dati personali come i compleanni) | M4 |
| Sportello rapido con operazioni in blocco (firma ricevuta, pagamento in contanti) per le giornate di iscrizione | M5, M7 |

**Migrazione.** Ogni bambino ha oggi un proprio account con il proprio codice fiscale e i fratelli condividono l'email: l'import deve **ricostruire le famiglie** con revisione manuale. I pagamenti sono un solo totale per iscrizione, senza data né metodo: si importano come pagamento aggregato con data ignota. Il database reale non coincide con lo schema nel codice, quindi l'import va fatto dal database in uso.

### 16.9 Requisiti di sicurezza confermati dalle revisioni

Le revisioni dei sistemi attuali confermano requisiti già previsti per il nuovo gestionale, che diventano casi di test nella revisione di sicurezza della fase F14: query sempre parametrizzate, file e documenti privati con URL firmati a scadenza, password con argon2, nessun reset a valori noti, impersonazione solo con audit (§13.8), nessuna console SQL via web, nessun dato personale di minori su pagine pubbliche, segreti fuori dal codice.

---

## 17. Piattaforma configurabile: blocchi generici e profili

Principio fissato il 30/10/2026: l'obiettivo **non** è un gestionale su misura per gli enti studiati (banda, Pro Loco, parrocchia, polisportiva), ma una piattaforma che ogni ente **configura caso per caso**. Gli enti reali servono come esempi: ogni loro esigenza va ricondotta a un blocco generico più una configurazione.

### 17.1 Regole

1. **Nessun codice per un ente.** Mai "se l'ente è la banda allora…". Ciò che distingue un ente sta nei dati di configurazione.
2. **Test di generalità.** Una funzione entra nel codice solo se serve ad almeno due profili diversi (§17.3) oppure è un obbligo normativo. Altrimenti si copre con configurazione (campi, regole, testi, modelli) o resta fuori.
3. **Configurazione tipizzata, non programmazione.** Niente linguaggi di scripting: le regole si compongono da operatori fissi con un'unica grammatica delle condizioni (§17.10), validati e provabili su un caso d'esempio prima di salvarli. Unica eccezione: le formule di prezzo (M9, B5), espressioni del linguaggio dei modelli valutate in modo isolato, con anteprima obbligatoria e permesso `rate.formula`.
4. **Versioni e validità.** Hanno versioni con validità solo i **documenti emessi**, che conservano il modello e le regole applicate (§8.5, §20.4), e i **prezzi** (listini, tariffe, formule): addebiti e prenotazioni tengono il prezzo con cui sono nati. Il resto della configurazione si modifica direttamente e ogni modifica finisce nell'audit.
5. **Partenza rapida.** Un ente piccolo deve poter partire in pochi minuti scegliendo un profilo, senza toccare la configurazione avanzata.
6. **Strumenti, non regole.** Per gli adempimenti la piattaforma dà dati strutturati, tag, avvisi, documenti ed esportazioni. Un controllo è di norma un **avviso**; il blocco è facoltativo e lo sceglie l'ente. Avvisi e blocchi facoltativi hanno un solo posto, i **controlli di coerenza** (tabella sotto). Le decisioni restano agli organi dell'ente: la piattaforma propone, per esempio, i soci morosi da far decadere e gli aventi diritto al voto (M3, M13). Restano bloccanti solo i vincoli di legge veri, che non sono configurabili e non stanno fra i controlli: numerazione e campi obbligatori delle ricevute, bollo, diciture delle detrazioni con la registrazione richiesta (§8.5).

**Dove si configurano avvisi e blocchi**

| Elemento | Come funziona |
|---|---|
| **Controllo di coerenza** (`consistency_check`) | Condizione con la grammatica del §17.10 (`condition`), parametri (`params`), messaggio traducibile (`message_i18n`), livello e momenti in cui si applica |
| **Livello** (`severity`) | `info` (solo cruscotto), `warn` (avviso, si procede), `approval` (serve l'approvazione di chi ha il permesso), `block` (l'operazione non parte). **Predefinito `warn`**; `block` solo se l'ente lo sceglie |
| **Momenti** (`enforce_on`) | `enrollment`, `attendance`, `convocation`, `booking`, `payment`, `refund`, `register`, `document`: il controllo scatta quando si iscrive, si segna una presenza, si convoca, si prenota, si incassa, si rimborsa, si modifica il registro, si emette un documento |
| **Requisiti delle offerte** (`requirement_rule`) | Stesso livello `severity` dei controlli più `waitlist` (chi non soddisfa il requisito va in lista d'attesa), predefinito `warn` |
| **Controlli portati dai profili** | Certificato scaduto (presenze e convocazioni), incompatibilità volontario/lavoratore, rimborsi oltre i limiti, rate scadute, registro chiuso dopo N giorni, separazione dei compiti, incassi affidati a minorenni (avviso) |

### 17.2 Blocchi generici

| # | Blocco | Cosa configura l'ente | Esigenze di esempio che copre |
|---|---|---|---|
| B1 | **Struttura** | Forma giuridica dal catalogo della piattaforma (ASD, SSD, APS, ODV, ente ecclesiastico…), unità organizzative con tipo, vocabolario e moduli attivi (ordine di attivazione al §17.11) | Polisportiva con sezioni; scuola dentro una banda; parrocchia con circolo NOI |
| B2 | **Persone e relazioni** | Tipi di relazione (tutela, delega al ritiro, familiare, maestro-allievo) e di rapporto (socio, tesserato, staff, volontario, animatore) con requisiti (età minima, documenti, autorizzazione del tutore); **firme richieste** per tipo di documento, consenso o iscrizione (uno o entrambi i tutori, §13.3.1); tipi di tessera con **modalità di ammissione** e **regole di stato del socio** (anche per singolo tipo di tessera) con i loro effetti e le causali di cessazione (M3) | Animatori minorenni; deleghe al ritiro; età minima dei soci; socio nuovo senza voto per tre mesi, tolleranza dopo la scadenza; campo con pernottamento firmato da entrambi i genitori |
| B3 | **Campi personalizzati** | Per persona, attività, iscrizione, rapporto di socio, occorrenza, bene, evento, prenotazione e partecipante a una prenotazione: tipo (testo, numero, data, scelta, sì/no, file, lista ripetibile), obbligatorietà, **classificazione privacy** (comune, dato particolare art. 9, riservato) con lettori predefiniti (§17.6), visibilità per ruolo, validità per stagione | Taglia, "sa nuotare", classe scolastica, livello di strumento, tessera di rete |
| B4 | **Catalogo delle offerte** | Modalità (gruppo, individuale, a turni, evento, servizio a terzi, **su appuntamento** `appointment`, M9); **requisiti componibili** (età, classe, socio in regola, documento valido, iscrizione a un'altra offerta, **categoria di partecipante** da un elenco dedicato o calcolata da una condizione, distinta dalla categoria di socio, campi personalizzati) con livello `severity` (§17.1 regola 6); passi del modulo pubblico e account richiesto sì/no; posto trattenuto `hold_minutes`; finestre di iscrizione per categoria; capienza e lista d'attesa; **opzioni** con prezzo, capienza e vincoli propri; **domande** del modulo; documenti e dichiarazioni richiesti; testi di conferma; **regola di rimborso** (M6) ed effetto della **sospensione** sulle rate (M5) | Corso di strumento con durata; turni del grest con laboratori; gite con camera; squadre; uscite riservate agli iscritti a un turno; lezione privata di padel con istruttore e campo |
| B5 | **Prezzi e regole** | Listini, voci con natura dell'entrata e flag scontabile; **regole dichiarative** di sconto e maggiorazione (fratelli, più offerte, scaglioni per numero di turni, codice promozionale, servizi prestati, iscrizione tardiva, gratuità oltre N), che **si sommano** al listino senza scendere sotto zero, salvo gli sconti dichiarati **non cumulabili** (vale il risultato più conveniente per chi paga); **formule** MiniJinja per i casi particolari (M9, §17.1 regola 3), con anteprima, tetto e "mai negativo"; condizioni e scaglioni con la grammatica del §17.10; piani rate con condizioni e scadenze fisse, relative o mensili; **scadenzario** dei solleciti con mora facoltativa (M6) | Sconto fratelli; seconda rata sopra soglia; tariffe grest a scaglioni |
| B6 | **Regole fiscali** | §8.5 | Detrazioni sport e musica, IVA, bollo, soglie |
| B7 | **Risorse e pianificazione** | Risorse **prenotabili** (persone dello staff, spazi, beni), disponibilità, assegnazioni, calendari ricorrenti, vincoli di non sovrapposizione; prenotazione di più risorse insieme (`booking_resource`, servizi su appuntamento, M9) | Maestri e aule; campi e allenatori; palestra divisa fra sezioni; colloquio con il direttore |
| B8 | **Registro delle occorrenze** | Tipi di occorrenza (lezione, allenamento, prova, turno, servizio), **stati configurabili** per tipo di offerta (svolta, annullata, assenza…), origine (ordinaria, recupero, extra), presenze con stati configurabili, contenuti attivabili (argomento, compiti, note), contatori | Registro della scuola di musica; presenze sportive; prove della banda |
| B9 | **Richieste di disponibilità** | Domanda a un gruppo di persone con opzioni, scadenza e risposte: un solo blocco per convocazioni, turni dei volontari e sondaggi | Convocazione per un servizio; turni bar della sagra; sondaggio taglie |
| B10 | **Inventario e prestiti** | Categorie e campi dei beni, stati, condizioni e tipi di consegna da elenchi di opzioni, documenti, cauzioni (M16) | Strumenti in comodato; divise; tavoli prestati al Comune |
| B11 | **Eventi** | Evento contenitore con date, sedi, partner, biglietti, check-in, riepilogo economico (M19) | Sagra; concerto; servizio per una parrocchia |
| B12 | **Governance** | Organi con tipo da catalogo (`body_type`) e regola del quorum, cariche con ruoli collegati e passaggio di consegne, adunanze anche a distanza, delibere, votazioni palesi o segrete, incarichi; attivabili per tipo di entità (M13) | Libro soci APS; delibere numerate; elezione del direttivo a voto segreto; nessun socio per la parrocchia |
| B13 | **Modelli di documento e identità** | Identità visiva dell'ente (logo, colori, intestazioni), editor visivo a blocchi, carta intestata, ricevute con campi di legge bloccati, moduli, lettere, attestati, verbali, biglietti, tessera digitale, etichette (§20.3–20.4) | Modulo firmato; lettera d'incarico; biglietto della sagra; tessera con QR |
| B14 | **Comunicazioni** | Modelli per evento (iscrizione, sollecito, scadenza), segmenti, canali, testi per offerta; **tipi di avviso** di servizio o facoltativi con preferenze predefinite, riepilogo giornaliero, categoria dei messaggi (servizio, newsletter) (M14) | Conferma con istruzioni dello sportello; riepilogo serale delle nuove iscrizioni per la segreteria |
| B15 | **Home, report, esportazioni** | Home a widget per ruolo e personale; viste salvate; **controlli di coerenza** con livello e momenti di applicazione, il posto unico di avvisi e blocchi facoltativi (§17.1 regola 6); modelli di esportazione, esportazioni programmate (§20.1–20.2) | Home del maestro con le lezioni di oggi; elenco per l'assicurazione; prima nota per il commercialista |
| B16 | **Ruoli e permessi** | Ruoli personalizzati a partire dalla matrice del §4; ambiti: ente, entità giuridica, sezione/unità, offerta, persone assegnate; ruoli collegati alle cariche, che scadono a fine mandato (M13) | Maestro che vede i propri allievi; responsabile inventario; amministratore che decade con il mandato del presidente |
| B17 | **Canali pubblici** | Pagine pubbliche, widget per siti esterni, siti autorizzati a incorporarli, feed, API | Pulsante "iscriviti" sul sito della banda; calendario dei concerti; prenotazioni sul sito di un circolo (§18.2) |
| B18 | **Automazioni** | Webhook su eventi istantanei e a tempo, con filtri, scarto temporale, contenuto, firma (§19) | Luci del campo accese 5 minuti prima di una prenotazione; avviso su Telegram a ogni nuova iscrizione |

I moduli M1–M19 del §3 restano come elenco delle funzioni; i blocchi B1–B18 dicono **come** sono costruiti: ogni funzione specifica di un esempio deve risultare come configurazione di uno di questi blocchi.

### 17.3 Profili

Un **profilo** è un pacchetto di configurazione pronto (tipi di unità, vocabolario, campi, modelli di offerta, regole di prezzo tipo, dichiarazioni, modelli di documento, controlli, report) che l'ente sceglie all'avvio e poi modifica. Un ente può combinarne più d'uno (una polisportiva con una sezione di musica).

| Profilo | Esempio da cui nasce | Blocchi caratterizzanti |
|---|---|---|
| Società sportiva / polisportiva | Analisi di mercato, §2–§5 | B4 squadre e corsi, B7 impianti, certificati medici, lavoro sportivo |
| Circolo con impianti (tennis, padel, calcetto) | Competitor (§7.2) | B7 spazi, prenotazioni a pagamento (M9) |
| Scuola di musica | §15 | B4 corsi individuali con opzioni, B7 maestri e aule, B8 registro |
| Banda, coro, gruppo artistico | §16.1–§16.7 | Organico stabile, B9 convocazioni e servizi, B10 strumenti e divise, B11 servizi a terzi |
| APS / associazione culturale | §9 | B12 governance completa, volontari, raccolte fondi |
| Pro Loco e comitati di eventi | §16.2–§16.3 | B11 eventi e sagre, B9 turni volontari, B10 prestiti ad altri enti |
| Oratorio, grest, campi estivi | §16.8 | B4 turni e laboratori con capienza, B3 scheda sanitaria e dati scolastici, B2 deleghe al ritiro e animatori minorenni, B5 tariffe a scaglioni |

Esempi completi per polisportiva, Pro Loco, banda con scuola di musica e oratorio: [configuration-examples.md](configuration-examples.md).

Ogni profilo è un **file di configurazione versionato**: si può aggiornare, distribuire (anche da una Rete, §13.4) e usare per creare enti di prova. Applicare un profilo **copia** la sua configurazione nell'ente; un aggiornamento del profilo arriva come proposta di differenze, mai come sovrascrittura (§17.11). Ogni profilo ha un ente d'esempio con test end-to-end: una modifica al codice deve far passare i test di tutti i profili. Lo stesso formato serve a esportare e importare la configurazione di un ente (§17.9).

### 17.4 Limiti e rischi della configurabilità

| Rischio | Contromisura |
|---|---|
| Diventare un "CRM da configurare" che i volontari non sanno usare | Profili con valori predefiniti completi; configurazione avanzata separata e riservata all'amministratore |
| Regole che nessuno capisce più | Una sola grammatica delle condizioni (§17.10); ogni regola ha un nome, una descrizione e una prova su un caso d'esempio; elenco delle regole attive per offerta; accanto a ogni valore, il livello da cui viene (§17.11) |
| Prestazioni dei campi personalizzati | Valori in `jsonb` sulle tabelle principali, indici solo sui campi usati nei filtri; niente modello entità-attributo-valore |
| Privacy dei campi personalizzati | Ogni campo ha la sua classificazione; i dati particolari seguono le regole dei certificati (accessi registrati, visibilità ridotta) e hanno lettori predefiniti ristretti (§17.6) |
| Modifiche alla configurazione | Versioni con validità solo per documenti emessi e prezzi, che restano legati alla versione con cui sono nati; il resto si modifica con audit (§17.1, regola 4) |
| Costo di sviluppo maggiore di un gestionale su misura | Si paga una volta (stimato in 10–14 settimane, §11) e si recupera dal secondo profilo in poi |

### 17.5 Come leggere il resto del documento

- I §15 e §16 descrivono le esigenze **dei profili di esempio**, non funzioni dedicate a quegli enti.
- Gli enti di prova (§13.12, [piano di sviluppo](development-plan.md)) servono a **validare i profili**, non a definire il prodotto.


### 17.6 Campi personalizzati in dettaglio (confronto con CiviCRM)

Il blocco B3 riprende il modello dei campi personalizzati di CiviCRM, già usato dagli enti di esempio, con alcune correzioni.

| CiviCRM | Piattaforma |
|---|---|
| **Gruppi di campi** (custom group) che estendono un'entità, con titolo e ordine | **Gruppi di campi** per entità (persona, offerta, iscrizione, rapporto di socio, occorrenza, bene, evento, organizzazione, prenotazione, partecipante a una prenotazione), con titolo traducibile, ordine e posizione nei moduli (scheda, modulo d'iscrizione, portale) |
| Gruppo limitato a sottotipi (es. solo contatti "Allievo") | Gruppo limitato per **unità organizzativa, tipo di offerta, tipo di rapporto o spazio** (es. solo per chi è iscritto alla scuola di musica, solo per gli animatori), con un ambito (`scope`) scritto nella grammatica del §17.10 |
| Gruppi a più righe (multi-record) | Tipo **lista ripetibile** (es. strumenti suonati con anno di inizio, allergie con gravità) |
| Elenchi di opzioni riusabili (option group) | **Elenchi di opzioni** condivisi fra più campi, traducibili, con opzioni disattivabili senza perdere i dati storici |
| Tipi di campo e validazioni | Testo, testo lungo, numero, data, sì/no, scelta singola o multipla, file, collegamento a persona o organizzazione, lista ripetibile; obbligatorietà, valore predefinito, testo d'aiuto, limiti (min/max, lunghezza, formato) |
| Ricerca sui campi personalizzati | Flag **ricercabile**: il campo compare nei filtri di elenchi, viste salvate, segmenti e regole (requisiti, prezzi, controlli) come `custom.<chiave>` (§17.10) |
| Permessi a livello di gruppo, poco usati | **Classificazione privacy** per campo (comune, dato particolare art. 9, riservato) e **ruoli** che possono vedere o modificare; i dati particolari seguono le regole dei certificati, con accessi registrati (regole sotto) |
| Modifiche alla struttura che toccano i dati già salvati | Campi con **validità**: disattivare un campo non cancella i valori storici; cambiare tipo richiede una conversione esplicita |
| Valori in tabelle dedicate, una per gruppo | Valori in una colonna `jsonb` sulla tabella principale, validati dall'API contro la definizione; indici solo sui campi ricercabili |

**Campi con dati particolari (art. 9, `special`)**: si leggono solo con il permesso `health_data.read` più gli eventuali ruoli indicati nel campo; `read_roles` vuoto vuol dire nessuno, tranne l'interessato e il tutore. Alla creazione la classificazione `special` è proposta in automatico per i nomi tipici (allergie, farmaci, diete sanitarie). Questi campi non compaiono nei widget della home, nelle viste condivise e nelle esportazioni programmate.

Ogni campo può essere compilato dalla segreteria, dalla famiglia nel portale (se il ruolo lo consente) o da un modulo d'iscrizione; i profili (§17.3) portano gruppi di campi già pronti. Nella migrazione da CiviCRM (§16.6) gruppi, campi ed elenchi di opzioni si propongono già convertiti nella mappatura.


### 17.7 Esempio di generalizzazione: gli strumenti musicali

Gli strumenti sono il caso tipico di un concetto che sembra richiedere tabelle dedicate (catalogo strumenti, maestri abilitati, strumenti suonati) e invece si copre con tre meccanismi generici, utili anche ad altri profili.

| Esigenza della scuola di musica | Meccanismo generico | Stesso meccanismo in altri profili |
|---|---|---|
| Catalogo degli strumenti | **Elenco di opzioni** "Strumenti" (B3, §17.6) portato dal profilo | Discipline, ruoli in campo, lingue, voci del coro, livelli |
| Strumenti suonati da una persona, con il principale e l'anno di inizio | **Campo personalizzato** a lista ripetibile sulla persona | Sport praticati, lingue parlate, brevetti |
| Strumento scelto all'iscrizione, con prezzo | **Opzione dell'offerta** i cui valori vengono da un elenco di opzioni (B4) | Turno del grest, durata dell'allenamento, camera della gita |
| Maestri abilitati a uno strumento | **Campo personalizzato** dello staff ("strumenti insegnati") sullo stesso elenco | Patentini per categoria, lingue insegnate, specializzazioni |
| Assegnare un allievo di chitarra solo a un maestro di chitarra | **Regola di abbinamento** sull'offerta: il valore scelto nell'opzione X dell'iscrizione deve comparire nel campo Y della persona assegnata (B7) | Allenatore con il patentino della categoria; animatore per fascia d'età |
| Organico per sezione strumentale | **Gruppo stabile** con appartenenza datata e posizione da un elenco di opzioni | Coro per voci, gruppo volontari per ruolo, prima squadra per ruolo |
| Strumenti dell'ente in comodato | **Categoria di bene** dell'inventario con campo "tipo di strumento" sullo stesso elenco (M16) | Divise per taglia, attrezzature per tipo |

Il profilo "scuola di musica" porta già pronti l'elenco "Strumenti", i due campi personalizzati, l'opzione dell'offerta e la regola di abbinamento: nessuna riga di codice dedicata alla musica.


### 17.8 Altre generalizzazioni (revisione del 01/11/2026)

Revisione di tutto il modello con lo stesso criterio degli strumenti: ogni tabella, colonna o elenco di valori nato da un singolo esempio è stato sostituito da un meccanismo generico. Il dettaglio dei campi è nel [dizionario dei dati](data-schema.md) (§5).

| Prima (specifico) | Dopo (generico) | Perché |
|---|---|---|
| `activity.kind` fisso (corso, squadra, camp, evento, servizio) | **Tipi di offerta** configurabili (`offer_type`): nome, modalità predefinita, regola fiscale, campi personalizzati collegati | "Corso di strumento", "turno del grest", "gita" sono tipi diversi per enti diversi |
| `activity.required_medical` (non agonistico, agonistico) | **Tipi di documento** configurabili (`document_type`) e requisito "documento valido di tipo X" | Il certificato medico è un caso sportivo; altri enti chiedono documento d'identità, casellario, HACCP |
| `person_document.kind` fisso | `document_type` con scadenza sì/no, classificazione privacy, chi lo carica | Come sopra |
| `activity_staff.role` fisso (allenatore, assistente…) | Ruolo da un **elenco di opzioni** ("Ruoli dello staff") | Maestro, animatore, accompagnatore, istruttore |
| `notice.kind` fisso | **Scopo** configurabile con obbligatorietà, validità per i minori, ordine nel modulo | Ogni ente ha le sue dichiarazioni |
| `legal_entity.kind` fisso + numeri di registro dedicati | **Forma giuridica** da un catalogo della piattaforma (`platform.legal_form`) con le sue capacità (ha soci, ha organi, può essere ETS) + **iscrizioni a registri** (`legal_entity_registration`: registro sportivo, RUNTS, albo regionale delle scuole di musica…) | Il riconoscimento della scuola di musica per la detrazione è un'iscrizione come le altre |
| `section.kind` fisso | **Tipi di unità** (`unit_type`) portati dai profili: vocabolario, moduli attivi, campi | Oratorio, scuola, dipartimento, squadra… |
| `membership_fee_rate` | La quota associativa è un'**offerta di tipo tesseramento** con prezzi per categoria; il pagamento crea o rinnova il rapporto di socio | Un solo motore di prezzi, rate e ricevute |
| `legal_entity.min_member_age` | **Requisito** sull'offerta di tesseramento | Stesso meccanismo degli altri requisiti |
| `activity_price.kind`, `charge.kind` fissi | Voce di listino con nome libero + **natura dell'entrata** + flag scontabile; l'addebito porta l'origine (iscrizione, prenotazione, consegna, manuale) | Le categorie fisse non coprivano kit, cauzioni, supplementi |
| `activity_question`, `enrollment_answer` | **Campi personalizzati sull'iscrizione** limitati all'offerta (§17.6) | Erano un doppione del blocco B3 |
| `lesson` con stati fissi (svolta, annullata dal maestro, da recuperare…) | **Occorrenza** (`occurrence`) con stati configurabili per tipo di offerta, ciascuno con i suoi effetti (conta come svolta, genera un recupero, conta come assenza); il recupero è un'origine dell'occorrenza (`occurrence.origin`), non uno stato | Gli stati della scuola di musica non servono a un allenamento o a un turno del grest |
| `service_request`, `sponsorship`, `public_practice` | **Pratiche** generiche (`practice` con `practice_type` configurabile: servizio richiesto da terzi, sponsor, patrocinio, contributo, concessione), con stati, organizzazione, evento e soldi collegati | Tre tabelle con la stessa forma |
| `certificate_request` (attestati), richieste di strumenti, giustificazioni | **Richieste** generiche dal portale (`request` con `request_type`: modulo di campi personalizzati, chi approva, documento generato) | Ogni ente ha richieste diverse |
| `volunteer_register_entry` e animatori come casi speciali | **Rapporti** configurabili (`relationship_type`, `person_relationship`): volontario, staff, animatore, collaboratore, con requisiti (età, autorizzazione del tutore) | Il registro dei volontari è una vista sui rapporti di tipo volontario |
| `fundraising`, `public_grant` | Raccolta fondi = **centro di costo** di tipo raccolta; contributo pubblico = **incasso** con natura "contributo pubblico" collegato alla pratica | Nessuna tabella in più; la trasparenza è una vista |
| `staff_availability` | **Disponibilità delle risorse** (`resource_availability`) per persone e spazi | Stessa forma |
| `payment_attachment`, `asset_document`, foto di consegna | **Allegati** generici (`attachment`) collegati a qualunque oggetto | Un solo modo di gestire i file |
| `enrollment.paper_form_received_at` | **Documento generato** (`issued_document`) con stato "firmato ricevuto" | Vale anche per contratti, lettere, verbali |

Nella colonna di sinistra `activity` è la tabella della migrazione 0001, rinominata `offer` nella 0002 (con `offer_staff`, `offer_option`, `offer_price`); "attività" resta solo come parola d'uso ed etichetta configurabile.

Restano specifici, perché obblighi di legge con regole proprie: libro soci (`membership`, con tipi di tessera, periodi e stati configurabili, M3), tessere di affiliazione (`card`), organi e delibere, documenti fiscali, regole fiscali, consensi.

### 17.9 Esportazione e importazione della configurazione (YAML)

La configurazione di un ente si esporta e si importa come file YAML, nello stesso formato dei profili (§17.3).

| Aspetto | Scelta |
|---|---|
| **Cosa** | Tutta la configurazione o le sezioni scelte, con **una sezione per ogni tabella di configurazione** (elenco completo nel [dizionario dei dati](data-schema.md)): entità giuridiche con le loro regole, unità e vocabolario, campi personalizzati, elenchi di opzioni, tipi di offerta, di documento, di rapporto, di pratica, di richiesta e di organo, offerte (senza iscritti), piani rate, spazi, regole di prezzo e tariffe (formule comprese), ruoli e permessi, informative, catalogo e preferenze predefinite delle notifiche, modelli di documento e di esportazione, viste, segmenti, home, identità visiva, tag, controlli di coerenza, gruppi stabili, categorie di beni, webhook. Un test verifica che nessuna tabella di configurazione resti fuori. Le regole per entità (tipi di tessera, regole di stato, regole fiscali) stanno annidate sotto `legal_entities[]` |
| **Mai** | Dati: persone, iscrizioni, movimenti, assegnazioni di ruolo, eventi (con le offerte legate, le liste di check-in e il centro di costo dell'evento: si duplicano dall'interfaccia). I **segreti** (password SMTP, chiavi dei provider, segreti di firma dei webhook) diventano segnaposto `!secret <nome>` da compilare dopo l'importazione. Nei profili e negli esempi i dati illustrativi (persone, disponibilità, cariche occupate, prestiti, movimenti, saldi) stanno in una sezione `examples:` dichiarata **non importabile** |
| **Formato** | Riferimenti per **codice** (`code` stabile su ogni tabella di configurazione, unico per ente e, dove serve, per entità), non per identificativo interno; versione del formato e sezioni presenti in testa, con le stesse chiavi usate nel file; condizioni con la grammatica del §17.10; **JSON Schema pubblicato** per validare il file anche fuori dalla piattaforma (editor, CI) |
| **Importazione** | Validazione → prova a vuoto → **differenze** (aggiunte, modifiche, rimozioni) con scelta per sezione → applicazione in un'unica transazione (tutto o niente) → audit con il file originale. Stesse verifiche dell'editor (formule con anteprima, modelli senza script). Prezzi e modelli di documento diventano nuove versioni: i documenti emessi non cambiano. Le rimozioni sono solo proposte, mai automatiche se l'elemento è in uso (es. un'offerta con iscritti) |
| **Sicurezza** | Webhook e integrazioni importati **sempre disattivati**, da riattivare a mano dopo la verifica; i permessi sensibili (`health_data.read`, `role.assign`, `payment.void`, `config.import`…) sono evidenziati nelle differenze e richiedono una conferma esplicita; i profili distribuiti da una Rete non contengono webhook. Le stesse regole valgono per l'aggiornamento di un profilo (§17.11) |
| **Usi** | Da ente di prova a ente reale; copia fra enti, anche dentro una Rete (§13.4); copia di sicurezza della configurazione; **profilo privato** dell'ente; aggiornamento di un profilo applicato (§17.11); versioni in git per chi è tecnico |
| **Permessi** | `config.export`, `config.import` (con 2FA recente), solo per gli amministratori |
| **Modello dati** | `config_snapshot` (direzione, sezioni, file, hash, autore, esito, differenze applicate); profilo privato dell'ente come profilo con proprietario (dettaglio nel [dizionario dei dati](data-schema.md)) |

### 17.10 Linguaggio delle condizioni

Tutte le condizioni della piattaforma usano la stessa grammatica JSON: requisiti, regole di prezzo, controlli di coerenza, tariffe, filtri dei webhook, segmenti, filtri di esportazioni e viste, ambiti dei gruppi di campi, voucher, pass, finestre di iscrizione, categorie di partecipante calcolate. Una sola grammatica vuol dire un solo motore, un solo editor e un solo modo di provare le regole.

| Elemento | Forma |
|---|---|
| Composizione | `{ "all": [ … ] }` (tutte vere), `{ "any": [ … ] }` (almeno una vera), `{ "not": { … } }`; si possono annidare |
| Predicato | `{ "field": "person.age", "op": "gte", "value": 18 }` |
| Operatori | `eq`, `ne`, `lt`, `lte`, `gt`, `gte`, `between` (`value` = `[a, b]`), `in`, `not_in`, `contains`, `exists`, `is_empty` |
| Campi | Da un **catalogo per contesto** (iscrizione, prenotazione, incasso, occorrenza, socio, persona, rapporto…): ogni contesto dichiara i campi leggibili, con tipo e operatori ammessi. Comprende i campi personalizzati ricercabili come `custom.<chiave>` (es. `custom.isee_band`, `custom.resident`) e i conteggi (es. `enrollment.siblings_count`, `booking.people`) |
| Scaglioni | Sempre nella forma `tiers: [ { from, to, amount } ]`; `to` vuoto = senza limite |
| Nomi delle colonne | Le colonne JSON di condizione si chiamano `condition`; `scope` dove indicano a che cosa si applica una regola, con la stessa grammatica |
| Validazione | **JSON Schema pubblicato** della grammatica e del catalogo dei campi; validazione al salvataggio (un campo sconosciuto o un operatore non ammesso per quel tipo non si salva); anteprima su casi d'esempio |

Esempio composto: requisito del rapporto "animatore", **maggiorenne oppure con l'autorizzazione del tutore**:

```json
{ "any": [
    { "field": "person.age", "op": "gte", "value": 18 },
    { "field": "relationship.guardian_authorized", "op": "eq", "value": true }
] }
```

Esempio con i campi personalizzati: regola di prezzo con effetto "sconto del 30%" per i **residenti con fascia ISEE A o B**, limitata con `scope` alle offerte della scuola di musica:

```json
{ "all": [
    { "field": "custom.isee_band", "op": "in", "value": ["A", "B"] },
    { "field": "custom.resident", "op": "eq", "value": true }
] }
```

### 17.11 Livelli ed eredità

Molte impostazioni si danno a più livelli: una regola di rimborso per tutta l'entità giuridica e una diversa per un'offerta, un vocabolario per l'ente e uno per la scuola di musica. Vale una regola generale, uguale per tutte.

**Livelli**, dal più generale al più specifico: **piattaforma → profilo → ente → entità giuridica → unità (sezione) → tipo di offerta → offerta**; per gli spazi anche **spazio padre → spazio**.

**Regola**: vince il livello più specifico che ha un valore; un valore vuoto eredita dal livello superiore. Ogni configurazione dichiara il livello minimo e massimo in cui si può impostare; fuori da quei livelli il campo non compare.

| Configurazione | Livello minimo (più generale) | Livello massimo (più specifico) |
|---|---|---|
| Integrazioni: email, pagamenti, SMS, pass nel wallet, fattura elettronica (§10.4) | Piattaforma | Entità giuridica |
| Vocabolario (§15.2); catalogo e preferenze predefinite delle notifiche (M14) | Ente | Unità |
| Identità visiva (§20.3) | Entità giuridica | Unità |
| Regola di rimborso, effetto della sospensione, firme dei tutori, stati delle occorrenze (`occurrence_states`), regole di spostamenti e recuperi (`occurrence_policy`), stati delle presenze (`attendance_states`), politica dei solleciti (`dunning_policy`) | Entità giuridica | Offerta |
| Requisiti (`requirement_rule`) | Tipo di offerta | Offerta |
| Regole di stato del socio | Entità giuridica | Tipo di tessera |
| Regole di prenotazione (`booking_rule`) e tariffe | Spazio padre | Spazio |
| Moduli attivi | Piattaforma (piano dell'abbonamento) | Unità (ordine sotto) |

- **Risolutore unico**: nel backend una sola funzione calcola il valore valido per un contesto (ente, entità, unità, tipo di offerta, offerta, spazio) e il livello da cui viene. La usano API, calcoli e interfaccia: nessun modulo scrive la sua cascata.
- **Interfaccia**: accanto a un valore ereditato compare "ereditato da …" (es. "ereditato da: entità giuridica Banda APS"); un valore impostato al livello corrente ha il pulsante "ripristina il valore ereditato".
- **Profilo = copia.** Il livello profilo non è un legame dal vivo: applicare un profilo copia la sua configurazione nell'ente e registra origine e versione (`tenant_profile.profile_version`, e `config_origin` sulle righe dove serve). Poi l'ente modifica liberamente la sua copia. Un aggiornamento del profilo, anche distribuito da una Rete, diventa una **proposta di differenze** con lo stesso procedimento dell'importazione YAML (§17.9): l'ente vede aggiunte, modifiche e rimozioni per sezione e sceglie che cosa applicare. Mai una sovrascrittura.
- **Moduli attivi**, in quest'ordine: (1) il **piano dell'abbonamento** (§13.6) fa da tetto, un modulo fuori dal piano non si attiva; (2) la **forma giuridica** e le iscrizioni a registri (§17.8) decidono le capacità di legge, per esempio libro soci e organi solo per chi ha soci; (3) **ente** e **unità** attivano o spengono i moduli che restano (es. prenotazioni solo nella sezione padel).

---

## 18. Biglietteria (confronto con pretix) e widget per siti esterni

Richiesta del 30/10/2026: verificare se la piattaforma copre le funzioni di [pretix](https://pretix.eu/about/en/features) (software open source di biglietteria) e aggiungere widget da inserire in siti esterni. Fonti: pagina delle funzioni e [documentazione del widget](https://docs.pretix.eu/guides/widget/) di pretix, consultate il 30/10/2026.

### 18.1 Confronto

| Funzione di pretix | Copertura nella piattaforma | Decisione |
|---|---|---|
| Shop ottimizzato per smartphone, colori e logo propri, più lingue, dominio proprio con certificato | Pagine pubbliche, §14, §13.13 | Coperta |
| Domande personalizzate per partecipante (testo, scelte, file), approvazione manuale | B4 (domande del modulo), approvazione delle iscrizioni (M5) | Coperta |
| Serie di eventi con più date, vista elenco o calendario | M19 (evento con più date) | Coperta |
| Prodotti con categorie e **varianti** (taglie, tariffa ridotta) | B4 opzioni e tariffe per categoria di partecipante | Coperta |
| **Contingenti condivisi** fra più prodotti o date (es. 200 posti totali fra intero e ridotto) | Oggi la capienza è per offerta o per opzione | **Da aggiungere** a B4 |
| **Add-on e pacchetti** (workshop acquistabile solo con il biglietto) | Requisito "iscritto a X" (B4) | **Da aggiungere** a B4, già nel dizionario dei dati: prodotti aggiuntivi acquistabili solo insieme al biglietto, nello stesso carrello |
| Prodotto **donazione** (l'acquirente aumenta il prezzo) | Natura dell'entrata "donazione" | **Da aggiungere**: prezzo libero con minimo (es. offerta libera per un CD) |
| Posti a sedere numerati con planimetria | — | Fuori perimetro: nessun ente di esempio li usa |
| **Lista d'attesa** con tempo limitato per acquistare e passaggio al successivo, o assegnazione manuale | Lista d'attesa automatica (M4) | Parziale: aggiungere la scadenza dell'offerta |
| **Voucher**: sconto, sblocco di prodotti nascosti, riserva di posti | Codici sconto (B5) | Parziale: sblocco e riserva |
| Sconti automatici | B5 regole di prezzo | Coperta |
| Abbonamenti e carnet (es. 11 ingressi al prezzo di 10, pass annuale), prodotti riservati ai membri | Requisito "socio in regola" e prezzi soci (B4, B5); carnet in M9 | Parziale: carnet generico di ingressi |
| Acquisto senza account, account facoltativo | §16.2 | Coperta |
| Prenotazione del posto durante il checkout | §5.2 (`hold_minutes` su offerta e regola di prenotazione, predefinito 10 minuti) | Coperta, anche per i biglietti |
| Ordini non pagati (bonifico) che scadono e liberano il posto | Rate e scadenze (M6) | **Da aggiungere** |
| Modifica, annullo, rimborso parziale di un ordine | M6, M7 | Coperta |
| Pagamenti online, bonifico con abbinamento | M7 (Stripe; import dell'estratto conto) | Coperta |
| Fatture anche ad aziende | M7 con intermediario SdI, regole fiscali §8.5 | Coperta |
| Biglietto PDF con QR, pass nel wallet del telefono | M19 QR; wallet (§16.7) | Coperta |
| App di check-in, anche offline; più liste di accesso; entrata e uscita | M19 check-in online da browser | **Da aggiungere** a B11, già nel dizionario dei dati: check-in offline con sincronizzazione (un biglietto vale una volta sola anche con più operatori senza rete) e più liste di accesso |
| Cassa, chiosco, stampa badge, hardware a noleggio | Sportello (M5, M7) | Fuori perimetro |
| Team e permessi per organizzatore | B16 | Coperta |
| Report, export | M17 | Coperta |
| API e webhook | M17, §19 | Coperta |
| Marketplace di plugin | Profili e configurazione (§17) | Fuori perimetro: niente plugin di terzi |
| Widget per il sito dell'evento | — | **Da aggiungere**: §18.2 |

**Conclusione.** Con le aggiunte di questa tabella la piattaforma copre ciò che serve agli eventi associativi (concerti, feste, gite, corsi, masterclass, serate a numero chiuso), con in più ciò che pretix non ha: soci e prezzi riservati, natura dell'entrata e riepilogo economico per evento, volontari e turni, iscrizioni ricorrenti. **Non sostituisce** pretix per la grande biglietteria: posti numerati, casse fisiche, controllo accessi offline ad alta affluenza. Per quei casi resta l'opzione di un collegamento a pretix tramite API.

Le aggiunte si collocano nei blocchi esistenti: contingenti condivisi, add-on, lista d'attesa a tempo e carnet in B4; prezzo libero e voucher avanzati in B5; ordini a scadenza e biglietti in B11.

### 18.2 Widget per siti esterni

Un widget per **qualunque offerta pubblica**, non solo gli eventi: iscrizioni a corsi, prenotazioni di impianti, eventi e biglietti, raccolte fondi. Diventa il blocco **B17 — Canali pubblici** (pagine pubbliche, widget, feed, API pubblica di M17).

| Aspetto | Scelta |
|---|---|
| Varianti | **Pulsante** che apre un'offerta (con data, opzione o codice già scelti); **scheda** di una singola offerta; **elenco o calendario** di offerte filtrate per sezione, categoria o etichetta; modulo d'iscrizione o prenotazione incorporato |
| Inserimento | Uno script caricato una volta nella pagina e un elemento HTML per ogni widget, con attributi (ente, offerta, filtri, lingua). Variante con solo `iframe` per i costruttori di siti che non accettano script. Codice generato dal back-office con anteprima |
| Checkout | In un riquadro sovrapposto alla pagina (iframe) sugli schermi grandi; in una nuova scheda sugli schermi piccoli, senza HTTPS o quando il browser blocca i cookie di terze parti. Il pagamento (Stripe) avviene sempre in una pagina di primo livello, per evitare problemi con la verifica 3-D Secure e con le finestre di pagamento |
| Cookie di terze parti | Il widget non dipende da cookie di terze parti: il carrello è identificato da un codice temporaneo passato fra pagina e riquadro. Così funziona anche con Safari e con i blocchi dei browser |
| Dominio | Il widget e il checkout si servono dal dominio proprio dell'ente quando c'è (§13.13), altrimenti dal sottodominio della piattaforma |
| Siti autorizzati | Elenco dei siti su cui l'ente permette di incorporare il widget (controllo `frame-ancestors` e dell'origine): nessuno può inserire il modulo di un ente in un sito non suo |
| Personalizzazione | Colori, carattere e arrotondamenti tramite variabili; lingua; campi precompilati (es. email), sempre rivalidati dal server; codice sconto precompilato; filtri |
| Integrazione con il sito ospite | Eventi JavaScript (aperto, chiuso, iscrizione o acquisto completato) per statistiche e pagine di ringraziamento del sito ospite |
| Privacy | Nessun cookie di tracciamento nel widget; informativa e consensi dell'ente dentro il modulo; nessun dato personale nelle liste pubbliche (solo posti disponibili) |
| Accessibilità | WCAG 2.1 AA: navigazione da tastiera, fuoco intrappolato nel riquadro, contrasti verificati anche con i colori personalizzati |
| Prestazioni | Script leggero caricato in differita; disponibilità da un'API pubblica in sola lettura con cache breve; prezzi e posti sempre riverificati al momento del checkout |
| Versioni | Indirizzo versionato (`/widget/v1/`); una nuova versione non cambia lo stile dei widget già inseriti senza preavviso |
| Sicurezza | API pubblica con limiti di richieste per ente e per IP; nessuna operazione che modifica dati senza passare dal checkout |

**Funzioni**

| Funzione |
| --- |
| Pulsante e `iframe` della pagina pubblica d'iscrizione, con elenco dei siti autorizzati |
| Widget completo: elenco e calendario, riquadro sovrapposto, filtri, personalizzazione, eventi JavaScript |
| Feed iCal e JSON delle offerte pubbliche (§16.2) |
| Estensione per WordPress |

### 18.3 Stima

| Blocco | Settimane (misura relativa) |
|---|---|
| Widget base (pulsante e `iframe`) | 1 |
| Aggiunte di biglietteria del §18.1 (contingenti, add-on, prezzo libero, voucher avanzati, lista d'attesa a tempo, ordini a scadenza, carnet) | 4–6 |
| Widget completo | 3–4 |

---

## 19. Automazioni: webhook su eventi

Richiesta del 30/10/2026. Qui "evento" significa **"succede qualcosa"** nel gestionale (una prenotazione viene confermata, un pagamento arriva, una prenotazione sta per iniziare), non una manifestazione in calendario. L'ente configura, senza sviluppo, una chiamata HTTP verso un sistema esterno quando succede qualcosa.

Esempio guida: **accendere le luci di un campo 5 minuti prima dell'inizio di una prenotazione e spegnerle 30 minuti dopo la fine**, chiamando un'automazione di Home Assistant, un relè Shelly o un servizio come n8n, Make o Zapier. Altri esempi: aprire una serratura con un codice temporaneo, avvisare un canale Telegram o Slack a ogni nuova iscrizione, aggiornare un foglio di calcolo esterno.

### 19.1 Tipi di evento

| Tipo | Quando scatta | Esempi |
|---|---|---|
| **Istantaneo** | Quando cambia lo stato di qualcosa | Prenotazione creata, confermata, annullata, modificata; iscrizione creata, confermata, ritirata, trasferita, sospesa; pagamento riuscito, rimborsato; rata scaduta; socio ammesso o cessato; lezione registrata, annullata o spostata; check-in a un evento; bene consegnato o non restituito; documento in scadenza |
| **A tempo** | A un orario calcolato da un momento dell'oggetto, con uno scarto configurabile | **Inizio prenotazione − 5 minuti**; **fine prenotazione + 30 minuti**; inizio lezione − 10 minuti; inizio di una data di un evento − 1 giorno |

Il catalogo degli eventi è definito dalla piattaforma e documentato (nome, quando scatta, contenuto); l'ente sceglie quali usare. Ogni nuovo modulo aggiunge i suoi eventi al catalogo.

### 19.2 Configurazione da parte dell'ente

| Campo | Contenuto |
|---|---|
| Nome e descrizione | Es. "Luci campo 2" |
| Evento | Dal catalogo; per quelli a tempo: momento di riferimento (inizio o fine) e scarto (es. −5 minuti, +30 minuti) |
| Filtri | Spazio, sezione, offerta, tipo di prenotazione, stato: es. solo le prenotazioni del campo 2 dopo il tramonto. I filtri usano la grammatica delle condizioni (§17.10) |
| Destinazione | URL HTTPS, metodo (POST predefinito), intestazioni aggiuntive (es. un token di Home Assistant) salvate cifrate |
| Contenuto | JSON standard documentato; l'ente sceglie quali campi includere. Predefinito: **nessun dato personale** (per le luci servono solo spazio, inizio e fine) |
| Ritardo massimo | Oltre questo ritardo l'evento a tempo non si invia più (le luci non si accendono se il server era fermo e la prenotazione è già finita) |
| Attivo sì/no, prova | Pulsante "invia un evento di prova" con risposta del destinatario visibile |

### 19.3 Consegna

| Aspetto | Scelta |
|---|---|
| Affidabilità | Ogni evento si registra nella **stessa transazione** del cambiamento che lo genera (registro degli eventi); un lavoro in background lo consegna. Nessun evento si perde se il destinatario o il server sono momentaneamente giù |
| Eventi a tempo | Programmati quando l'oggetto nasce; **riprogrammati** se cambia l'orario e **annullati** se la prenotazione viene cancellata. Orari calcolati nel fuso Europe/Rome, ora legale compresa |
| Tentativi | Timeout breve (es. 5 secondi), nuovi tentativi con attesa crescente fino a un limite; poi l'evento passa fra quelli falliti e l'amministratore riceve un avviso |
| Idempotenza | Ogni consegna ha un identificativo univoco: il destinatario può ignorare i doppioni |
| Firma | Intestazione con firma HMAC-SHA256 del contenuto e dell'orario, con un segreto per ogni webhook: il destinatario verifica che la chiamata venga davvero dal gestionale |
| Registro | Elenco delle consegne con esito, codice di risposta, durata; nuovo invio manuale |
| Ordine | Non garantito fra eventi diversi; ogni evento porta l'orario in cui è successo |

### 19.4 Sicurezza e privacy

- **Protezione da richieste verso reti interne (SSRF):** solo HTTPS, solo porte standard, nessun indirizzo privato, locale o di servizi cloud interni, controllato dopo la risoluzione del nome. I dispositivi in rete locale (relè, Home Assistant) si raggiungono tramite i loro servizi cloud o un URL pubblico protetto, non direttamente.
- Limiti di frequenza per ente e per destinazione.
- Segreti e intestazioni cifrati con la chiave dell'ente; mai nei log.
- **Dati personali:** inviarli a un sistema esterno è una scelta dell'ente, che ne è titolare e deve avere una base giuridica; la configurazione lo segnala quando si includono campi personali, e i campi con dati particolari (art. 9) non sono selezionabili.
- Ruolo dedicato per gestire i webhook (B16); ogni modifica è nell'audit.

### 19.5 Funzioni e stima

| Funzione |
| --- |
| Registro degli eventi interno nella stessa transazione (serve già alle notifiche alla segreteria) |
| Webhook istantanei e a tempo configurabili dall'ente, con filtri, firma, tentativi, registro, prova, protezione SSRF |
| Modelli pronti per destinazioni comuni (Home Assistant, n8n, Telegram) |
| API pubblica in ingresso e connettori dedicati |

Stima: registro degli eventi 1 settimana; webhook configurabili 3–4 settimane.

---

## 20. Personalizzazione: home a widget, esportazioni, identità e documenti

Requisiti del 01/11/2026.

### 20.1 Home configurabile a widget

La home di ogni utente è una griglia di **widget** scelti da un catalogo della piattaforma. Ogni widget legge solo i dati che l'utente può vedere: i permessi restano quelli dei ruoli (B16), il widget non li allarga mai.

| Aspetto | Scelta |
|---|---|
| Catalogo | Da fare (controlli di coerenza), coda delle iscrizioni, certificati e documenti in scadenza, rate scadute, incassi per unità o centro di costo, calendario della settimana, prossimi eventi, lezioni di oggi e presenze da registrare, propri allievi, occupazione degli spazi, turni da coprire, beni da restituire, avvisi, azioni rapide, una **vista salvata** come elenco o numero, un grafico su una vista salvata |
| Parametri | Ogni widget ha i suoi: unità, offerta, periodo, soglia, numero di righe |
| Disposizione | Griglia con trascinamento e tre larghezze; su telefono i widget si impilano nell'ordine scelto |
| **Home per ruolo** | L'amministratore definisce la home predefinita di ogni ruolo (segreteria, tesoriere, responsabile di unità, maestro, animatore) |
| Personalizzazione personale | L'utente può aggiungere, togliere e spostare widget se il ruolo lo consente; può sempre tornare alla home del ruolo |
| Blocco | Una home di ruolo può essere bloccata (es. per i volontari occasionali) |
| Privacy | I widget non mostrano mai i campi con dati particolari (`special`, §17.6), nemmeno a chi ha il permesso di leggerli nella scheda |
| Portale delle famiglie | Stesso meccanismo per la home del portale, configurata dall'ente: rate da pagare, prossime lezioni o allenamenti, documenti mancanti, tessera digitale, avvisi |
| Profili | Ogni profilo (§17.3) porta le home predefinite dei suoi ruoli |

### 20.2 Esportazioni

Le esportazioni sono uno degli usi più frequenti: assicurazione, enti di affiliazione, commercialista, Comune, famiglie, assemblee.

| Funzione | Dettaglio |
|---|---|
| Ogni elenco esportabile | Con i filtri e l'ordinamento correnti; scelta e ordine delle colonne, campi personalizzati compresi |
| Formati | XLSX con tipi veri (date, numeri, importi), CSV (separatore, codifica UTF-8 con BOM per Excel italiano, intestazioni configurabili), PDF da stampare (elenchi raggruppati con salto pagina e totali), JSON |
| **Modelli di esportazione** | Tracciati salvati e riusabili: colonne, intestazioni, formati di data e importo, trasformazioni (es. codici di un ente di affiliazione), ordinamento, raggruppamenti, totali. Esempi forniti dai profili: elenco per l'assicurazione, tesseramento per l'ente di affiliazione, prima nota per il commercialista, movimenti con colonne vicine al rendiconto per cassa ETS (modello D), riepilogo 730 per famiglia, libro soci, registro dei volontari, fogli presenze |
| Esportazioni programmate | Un modello eseguito a cadenza (es. ogni primo del mese). Destinatari solo fra gli account dell'ente che hanno il permesso di vedere quei dati; l'email porta un **link privato a scadenza**, mai il file allegato; niente campi con dati particolari o riservati (`special`, `restricted`) |
| Grandi volumi | In background, con avviso quando il file è pronto e link privato a scadenza |
| Privacy | Ogni esportazione è nell'audit (chi, cosa, quante righe); i campi con dati particolari si esportano solo con il permesso dedicato e sono segnalati prima del download; opzione di mascheramento (es. codice fiscale parziale) |
| Portabilità | Export completo dei dati dell'ente in formato aperto (§13.8) |
| API | Ogni modello di esportazione è leggibile anche via API (M17) |

### 20.3 Identità visiva dell'ente

| Elemento | Dettaglio |
|---|---|
| Logo | Versione principale, monocromatica e quadrata; SVG ripulito o immagine; usato nel back-office, nel portale, nelle email, nei PDF, nei biglietti e nella tessera |
| Colori | Colore principale e secondario dell'ente, con controllo automatico del contrasto (un colore che non passa il 4,5:1 viene corretto o rifiutato) |
| Carattere | Facoltativo, fra quelli con licenza aperta |
| Dati di intestazione | Per entità giuridica: denominazione, codice fiscale, sede, contatti, registri; una parrocchia e il suo circolo hanno identità distinte |
| Livello | Identità dell'entità giuridica, con eventuale variazione per unità (es. la scuola di musica con il suo logo) |
| Email | Le comunicazioni usano logo e colori dell'ente |

### 20.4 Documenti configurabili

Estende i modelli di documento (B13) con un **editor visivo** a blocchi, anteprima su dati d'esempio e versioni.

| Documento | Dettaglio |
|---|---|
| **Carta intestata** | Intestazione e piè di pagina applicati a tutti i PDF dell'ente: ricevute, lettere d'incarico, verbali, attestati, moduli d'iscrizione, elenchi |
| **Ricevute e fatture** | Layout personalizzabile, ma i campi obbligatori per legge (numerazione, dati fiscali, diciture delle detrazioni) sono bloccati e non si possono togliere |
| **Moduli, lettere, attestati, verbali** | Testo con segnaposto (`{{ person.first_name }}`, `{{ offer.name }}`…), blocchi condizionali (es. la firma del tutore dentro `{% if person.is_minor %}…{% endif %}`) |
| **Biglietti degli eventi** | Formato A4 stampabile, A6 o biglietto; QR di accesso, data, luogo, tipo di biglietto, eventuale posto, logo, sponsor; anche pass nel wallet del telefono |
| **Tessera digitale** | Fronte e retro: logo, colori, foto, nome, numero, validità, bollino della stagione, QR di verifica; nel portale, come pass nel wallet (Apple e Google, con credenziali globali sovrascrivibili, §10.4) e come PDF per la stampa su card in PVC (85,6 × 54 mm) |
| Etichette | Fogli di etichette (indirizzi, inventario con QR) da elenchi ed esportazioni |

Regole: ogni documento emesso conserva la versione del modello con cui è nato (come le regole fiscali); un modello si prova su una persona d'esempio prima di pubblicarlo; immagini e loghi caricati sono ripuliti (SVG senza script).

#### 20.4.1 Modalità codice: modelli in HTML

Oltre all'editor visivo, ogni modello si può aprire e modificare **in HTML e CSS**, con il permesso dedicato `template.code`. L'editor visivo produce lo stesso HTML, quindi si passa da una modalità all'altra senza perdere nulla (le modifiche a mano che l'editor visivo non sa rappresentare restano un blocco "HTML personalizzato").

| Elemento | Come si scrive |
|---|---|
| Linguaggio | **MiniJinja** (crate `minijinja` in Rust) in un ambiente ristretto: solo i filtri e le funzioni della piattaforma, niente `include` o `import` da file, limite di calcolo ("fuel"), escape automatico dell'HTML. Lo stesso linguaggio serve per le email dell'ente e per le formule di prezzo (M9) |
| Lingua dei segnaposto | **Inglese**, in snake_case (`person.first_name`, `card.valid_until`, `org.tax_code`), uguale per tutti gli enti e tutte le lingue dell'interfaccia; l'editor li mostra con un'etichetta tradotta |
| Dati | Segnaposto `{{ person.first_name }}`, `{{ enrollment.offer }}`, `{{ org.name }}`, `{{ receipt.number }}` (gli spazi dentro le graffe sono ammessi e consigliati); i valori sono **sempre** convertiti in testo sicuro (nessun HTML iniettato dai dati) |
| Condizioni e ripetizioni | `{% if person.is_minor %}…{% endif %}`, `{% for line in lines %}…{% endfor %}` |
| Formati (filtri) | `{{ amount \| currency }}` (12,50 €), `{{ value \| date }}` (gg/mm/aaaa), `{{ value \| date_long }}` (1 novembre 2026), `{{ tax_code \| mask }}` (codice fiscale parziale) |
| **Immagini generate** | HTML standard: `<img src="{{ qr.verification }}" alt="QR di verifica">`. Il segnaposto nel `src` restituisce l'immagine prodotta dalla piattaforma: `{{ qr.verification }}`, `{{ qr.ticket }}`, `{{ barcode.ticket }}`, `{{ person.photo }}`, `{{ org.logo }}`, `{{ org.logo_mono }}`, `{{ season.badge }}`, `{{ signature.president }}`, oltre alle immagini caricate dall'ente (`{{ asset.name }}`). Dimensioni, forma e posizione si decidono con il CSS (`width: 28mm; border-radius: 50%`) |
| **Blocchi di sistema** | `{{ block.required_fields }}` inserisce il blocco dei campi di legge delle ricevute, generato dalla piattaforma e non modificabile |
| Pagina | CSS standard con `@page` per formato e margini (A4, A6, biglietto, card 85,6 × 54 mm), intestazioni e piè di pagina ripetuti |
| **Lati** (tessera) | Ogni lato è un elemento con l'attributo standard `data-side`: `<section data-side="front">…</section>` e `<section data-side="back">…</section>`. Ogni lato diventa una pagina del PDF nel formato della card: la piattaforma aggiunge da sola l'interruzione di pagina prima del retro, così il file è pronto per la stampa fronte/retro su PVC. Il CSS di un lato si scrive con `[data-side="front"] { … }`. L'anteprima mostra un lato alla volta, con il pulsante per girare la tessera |
| Risorse | Immagini, loghi e caratteri caricati nell'ente; nessun indirizzo esterno |

**Controlli prima della pubblicazione**

- Solo i segnaposto previsti per quel tipo di documento; un segnaposto sconosciuto o un campo di dati particolari senza permesso blocca la pubblicazione con un messaggio che indica la riga.
- **Ricevute e fatture**: il segnaposto `{{ block.required_fields }}` deve essere presente; senza, il modello non si pubblica.
- **Tessera**: deve avere esattamente un lato `data-side="front"` e uno `data-side="back"`; tutto il contenuto sta dentro uno dei due.
- **Immagini**: il `src` di un `<img>` può essere solo un segnaposto di tipo immagine o una risorsa caricata dall'ente; indirizzi esterni e `data:` scritti a mano sono rifiutati; l'`alt` è obbligatorio (accessibilità di PDF ed email).
- HTML ripulito con un elenco di tag e attributi ammessi: niente script, gestori di eventi, iframe, form o collegamenti a risorse esterne.
- Anteprima su dati d'esempio e su una persona reale scelta (con il permesso di vederla), versioni con confronto fra due versioni e ritorno a una precedente.

**Sicurezza della generazione**: il PDF si genera in un servizio separato, senza accesso alla rete e ai servizi interni, con JavaScript disattivato, limiti di tempo e di memoria per documento. Così un modello scritto a mano non può leggere dati di altri enti né fare richieste verso l'esterno.

Lo stesso linguaggio vale per le **email** dell'ente: nei PDF le immagini generate sono incorporate (QR e codici in formato vettoriale), nelle email diventano indirizzi privati a scadenza, perché molti programmi di posta non mostrano le immagini incorporate. I pass del wallet (Apple, Google) non sono HTML: hanno campi propri, compilati con gli stessi segnaposto. Il loro retro (i campi "dietro" del pass) si configura dall'editor visivo, non dal codice HTML della tessera.

### 20.5 Stima

| Blocco | Settimane (misura relativa) |
|---|---|
| Home a widget con catalogo, home per ruolo, portale | 3–4 |
| Modelli di esportazione, esportazioni programmate e in background | 2–3 |
| Identità visiva, editor visivo dei documenti, carta intestata | 3–4 |
| Biglietti, tessera digitale, pass nel wallet, etichette | 2–3 |
| **Totale** | **10–14** |
