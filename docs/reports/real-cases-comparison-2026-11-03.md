# Confronto con i casi reali — 3 novembre 2026

Controllo in sola lettura: il gestionale costruito messo a confronto con quello che cinque realtà usano davvero.

| Fonte | Cosa è |
|---|---|
| `FTPs/bandadisona` | Il vecchio gestionale PHP della banda: soci, scuola di musica, registro, noleggi, divise, eventi, sondaggi, lettere d'incarico |
| `FTPs/parrocchiadilugagnano/iscrizioni` | Le iscrizioni della parrocchia: catechismo, Grest, uscite e campi |
| CiviCRM banda | Tessere, libro soci, cariche, volontari, scuola per stagione, registro lezioni |
| CiviCRM Epops | APS giovane: tessere, domande di ammissione, assemblea costitutiva |
| Polisportiva | Nessun codice: profilo `sport` ed ente `esempio-sport` (discipline, allievi, campi, tariffe) |

Il secondo CiviCRM configurato è **Epops APS, non la Pro Loco**. Lo dicono la denominazione, lo statuto e il verbale costitutivo. Nel §6 di `functional-analysis.md`, la riga "Pro Loco (passaggio 30 novembre, tolleranza 6 mesi…)" riporta in realtà i parametri di Epops.

---

## 1. Si copre tutto con la configurazione?

**Quasi tutto, sì.** Le cose non coperte sono poche e piccole. Diversi comportamenti che nei vecchi sistemi erano scritti nel codice qui diventano configurazione: nomi dei laboratori, prezzi, date, sconto fratelli, regole del primo corso.

### Coperto

| Esigenza reale | Dove la copre il gestionale |
|---|---|
| Tessera a periodo fisso con passaggio (banda 1/10, Epops 30/11), stati Nuovo, In regola, Tolleranza, Scaduto, stati manuali di recesso ed esclusione | Tipi di tessera e regole di stato, rinnovo in blocco, morosi in decadenza |
| Domanda di ammissione online → delibera → libro soci | `admissions`, libro soci, numerazione delle delibere |
| Consiglio Direttivo con cariche e mandato, assemblea costitutiva con verbale e presenti | Organi, cariche, adunanze con presenze e deleghe |
| Registro dei volontari, consensi con data | Staff/volontari, consensi |
| Scuola di musica per stagione: corso, strumento, maestro, prezzo, rate | Offerte per stagione con scelte (strumento, durata, noleggio), incaricati, piani rateali |
| Regole del primo corso della banda (+5 € quota, +5 € assicurazione), 20 € di manutenzione per chi noleggia | Voci d'entrata dell'offerta con condizione `enrollment.person_enrollments`, scelta "strumento dell'associazione" con prezzo |
| Sconto fratelli (banda −20 €, parrocchia −10 € e gratis dal quarto) | Regola di prezzo con `enrollment.siblings`, a scaglioni. Riconosce i fratelli dai tutori, non dall'indirizzo come i vecchi sistemi |
| Codice sconto a importo o percentuale, con scadenza | `enrollment.promo_code` più una condizione sulla data |
| Sconto per i servizi fatti (−9 € a servizio, tetto 90 €) | Campo personalizzato numerico più formula con `min`: il conteggio resta manuale come nel vecchio |
| Arretrati che passano all'anno dopo | Gli addebiti restano sulla persona: niente ricostruzione a mano come in `azzeraDatabase` |
| Registro delle lezioni, individuali e d'insieme, con assenze, visibile a maestro, allievo e segreteria | Registro, occorrenze, presenze, portale |
| Lettere d'incarico con presa visione, compensi dei maestri | Incarichi dello staff, modelli di documento, firme |
| Inventario strumenti, noleggi e richieste, divise per taglia con cauzione | Inventario, prestiti, richieste di prestito, scorte per taglia, kit per offerta |
| Eventi a posti limitati, lista d'attesa che scala, check-in in tempo reale | Eventi, biglietti, widget per evento, check-in |
| Sondaggi fra soci | Richiesta di disponibilità di tipo `poll` |
| Verbali consultabili dai soci | Adunanze con verbale |
| Certificato per bonus e riepilogo detrazioni | Ricevute, riepilogo 730 della persona |
| Contributi pubblici per la trasparenza (L. 124/2017) | Pratiche più pagina `/trasparenza` |
| Crediti formativi: richiesta → approvazione → PDF | Richieste di documenti più modelli |
| Catechismo: gruppo per età, classe e sezione, chi accompagna a casa | Requisiti su `person.birth_year`, gruppi, campi personalizzati, deleghe al ritiro |
| Grest: settimane con posti, laboratorio diverso per settimana, Danza su due settimane consecutive, laboratori per fascia | Scelte con `per_choice_of`, `no_repeat`, `min_consecutive`, posti per scelta, requisiti |
| Maglietta: taglia e consegna | Scelta della taglia più kit con "chi deve ancora ricevere" |
| Uscite con campi propri e prezzo a formula, aperte solo a chi è iscritto alla settimana | Offerta con modulo e formula, requisito `person.enrolled_offers` |
| Animatore che vede "la mia squadra" e "il mio laboratorio" | Gruppi e ruoli con ambito `assigned_only` |
| Pre-iscrizione valida solo con firma e pagamento | Firme dei tutori più stato del pagamento |
| Tessera NOI, numero FSN | Affiliazioni o campo personalizzato |
| Prenotazione campi con tariffe, discipline separate, certificati medici, convocazioni (polisportiva) | Spazi, tariffe, sezioni, documenti, convocazioni |

### Non coperto o coperto male

1. **Tariffa del Grest per numero di settimane.** La parrocchia applica 55, 100, 150 e 190 € per 1, 2, 3 e 4 settimane intere, con tariffe proprie per le mezze giornate. Le regole di prezzo non vedono quante scelte sono state fatte: `enrollment_fields` in `price_rules.rs:23` non ha un conteggio delle scelte. Oggi si arriva solo a un prezzo fisso per settimana. Correzione: un fatto `enrollment.choices.<opzione>` con il numero di scelte, poi scaglioni come per i fratelli.
2. **Classifica delle squadre a punti** (tabellone pubblico del Grest). Le gare calcolano la classifica dalle partite, i gruppi non hanno punti. È un vezzo, non un bisogno: si può lasciare fuori.
3. **Google Wallet** per la tessera: aspetta i certificati, già fra i bloccati.
4. **Richiesta di una sala al Comune via email** e **comandi del bot Telegram**. Non servono: il primo è un modulo di contatto, il secondo un doppione del portale.

---

## 2. Funziona anche per i prossimi anni?

**Il modello sì, il passaggio d'anno no.** I vecchi sistemi azzeravano tutto ogni anno:

- la banda con `azzeraDatabase`, che cancella le iscrizioni e porta i soci al 1970;
- la parrocchia svuotando le tabelle via SQL e cambiando prezzi e nomi nel codice;
- CiviCRM rifacendo a mano evento, form e ricerca per ogni stagione.

Qui invece tutto è legato alla stagione e resta storico: questo regge negli anni. Manca però **il gesto annuale**, quello che la segreteria fa a settembre o a gennaio.

| Cosa serve ogni anno | Stato |
|---|---|
| Rinnovo delle tessere, promemoria, morosi, passaggio alla maggiore età | **C'è** |
| Numerazioni annuali (ricevute, fatture, delibere, tessere) | **C'è** |
| Laboratori, Danza su due settimane, sconti: regole che non cambiano con l'anno | **C'è**, come configurazione |
| **Copiare le offerte nella stagione nuova** (corsi, Grest con settimane e laboratori, classi di catechismo), con le date spostate di un anno | **Manca.** Si fa solo esportando il YAML, correggendolo a mano e reimportandolo |
| **Reiscrivere chi c'era l'anno scorso**: la famiglia conferma, i dati sono precompilati | **Manca.** È nel perimetro dell'analisi (`functional-analysis.md:267`), ma non è ancora costruita |
| **Far avanzare di classe** il catechismo (1ª → 2ª) o di categoria lo sport | **Manca**; è nel perimetro dell'analisi ("passaggio di categoria a fine stagione") |
| **Chiudere la stagione**: stato `closed` che rende di sola lettura | Lo stato esiste ma non ha effetti (`structure.rs:577`) |
| Chiusura dell'esercizio contabile | Manca, ma con "strumenti, non regole" basta il saldo d'apertura per conto, che c'è |

Proposta: un'unica azione **"Nuova stagione"** che fa tre cose:

1. copia le offerte scelte con opzioni, prezzi, regole e finestre spostate di un anno;
2. propone di far avanzare gruppi e classi;
3. apre nel portale il "Reiscrivi" per chi era iscritto alla stagione prima.

Senza questa azione, al primo settembre si ricomincia a mano come con i vecchi sistemi.

---

## 3. Cosa è "in più"

**Il problema maggiore non è quante funzioni ci sono, ma che si vedono tutte, sempre, a tutti.** La sidebar è un elenco fisso di voci uguale per ogni ente (`web/src/lib/components/app/app-sidebar.svelte`). L'oratorio vede SEPA, Gare, Detrazioni e Incassi per sezione. I profili dichiarano già i moduli (`unit_types[].modules` nei YAML, `modules` in `levels.rs:100`), ma nessuno li legge.

### Cosa nessuna delle cinque realtà usa

Indizi dai dati:

- banda: quote in contanti, quote della scuola tutte con bonifico, nessun addebito diretto, nessuna fattura, nessuna uscita registrata;
- parrocchia: solo contanti in segreteria;
- Epops: 16 quote in contanti;
- CiviPledge, CiviCampaign, raccolte fondi, 5x1000 e mailing: a zero su entrambi i CiviCRM.

| Funzione | Verdetto | Perché |
|---|---|---|
| **SEPA**: mandati, distinte pain.008, insoluti | **Togliere** dall'interfaccia, codice congelato | Nessuno lo usa. Serve una banca che lo attivi: oltre una piccola APS |
| **Chiusura di cassa dell'operatore** | **Togliere** | Nessuno conta la cassa per operatore. Basta il conto "Cassa" nella prima nota |
| **Fatturazione elettronica SdI e preventivi** | **Togliere dall'interfaccia** finché un ente non la chiede | Già bloccata sull'intermediario. Le sponsorizzazioni della Pro Loco sono il primo caso vero: si riattiva allora |
| **Incassi per sezione** | Solo con il modulo "sezioni" | Interessa solo la polisportiva con più discipline |
| **Detrazioni** come pagina a sé | **Accorpare** nella scheda persona e nell'export | Si usa (banda: riepilogo annuale e certificato bonus), ma basta il documento della persona più un export |
| **Scadenze e solleciti** con escalation | **Semplificare** a un elenco "rate scadute" con promemoria | Nessuna realtà ha solleciti. La banda ha due rate solo nelle FAQ |
| **Banca**: import dell'estratto e abbinamento | **Tenere, in Contabilità** | Utile alla banda: 493 bonifici della scuola abbinati a mano |
| **Centri di costo, voce del modello D, giroconti** | **Tenere nascosti** dietro "Avanzate" nella prima nota | Coerenti con "tag + export Excel", ma non devono comparire nel primo uso |
| **Economia dell'evento** (sponsor, incassi di serata) | Tenere dentro l'evento | Serve alla Pro Loco per le sagre |
| **Pratiche** | **Accorpare in Contabilità** come "Contributi e sponsor" | Usate per la trasparenza dei contributi pubblici |
| **Distinte dei bonifici XML ai collaboratori** | **Togliere** | Pochi compensi l'anno: si pagano dalla banca |
| **Gare e campionati** | Solo con il profilo sport | — |
| **Tutela minori** | Solo per gli enti sportivi | È un obbligo per le ASD, non per banda e oratorio |
| **Richieste** (solo documenti) | **Accorpare** nella scheda persona o in Avvisi | Una voce di sidebar per una sola funzione |
| **Webhook, API, MCP/OAuth, SSO, reti di enti, import/export YAML, lingue extra dei documenti legali, domini personalizzati, modalità codice dei modelli** | **Fuori dalla sidebar**, sotto Impostazioni → Avanzate, già legate al piano dove serve | Nessuna delle cinque realtà le chiederebbe. Restano utili per vendere il SaaS |
| **Web Push** | Tenere | Costa poco, e il campanello è già al suo posto |

### Proposta di riordino

La sidebar passa da circa 20 voci di primo livello a 8–10, filtrate dal modulo:

| Voce | Cosa raccoglie | Modulo |
|---|---|---|
| Home | — | sempre |
| Persone | persone, famiglie, organizzazioni, richieste di documenti | sempre |
| Soci | soci, tessere, organi, assemblee | `membership` |
| Attività | offerte e iscrizioni, gruppi, registro, disponibilità e convocazioni | sempre |
| Prenotazioni | spazi e tariffe | `bookings` |
| Eventi | eventi, biglietti, check-in, economia dell'evento | `events` |
| Gare | — | `competitions`, solo sport |
| Inventario | beni, prestiti, divise, kit | `inventory` |
| Staff | incarichi, compensi, rimborsi, volontari | sempre |
| Contabilità | vedi sotto | sempre |
| Avvisi | — | sempre |
| Impostazioni | — | sempre |

Contabilità diventa una pagina con quattro schede:

1. Movimenti, cioè la prima nota con conti, spese, tag ed export, più le funzioni "Avanzate";
2. Rate da incassare, cioè le scadenze semplificate;
3. Banca;
4. Contributi e sponsor.

Il lavoro è piccolo e non tocca i dati:

1. leggere `modules` (profilo → ente) e i permessi già presenti in `Me`;
2. filtrare la sidebar;
3. raccogliere le pagine contabili in schede;
4. togliere dalla sidebar SEPA, cassa operatore e fatture.

---

## In breve

1. **Copertura:** sì, tranne la tariffa a scaglioni sul numero di settimane del Grest. Per quella serve un fatto nuovo nelle regole di prezzo.
2. **Anni successivi:** il modello regge; manca l'azione "Nuova stagione" (copia offerte, avanzamento di classe, reiscrizione precompilata). È il buco più grosso: senza, ogni settembre si torna al lavoro a mano.
3. **In più:**
   - **togliere** SEPA, chiusura di cassa, distinte XML e, per ora, fatture SdI;
   - **accorpare** le sette voci contabili in una;
   - **mostrare per modulo** Gare, Tutela, Incassi per sezione e tutto il tecnico (API, MCP, webhook, YAML, reti).

Da correggere nei documenti: la riga Pro Loco del §6 dell'analisi, che riporta i parametri di Epops.

---

## Stato (3/11/2026, sera)

- **Tariffa per numero di settimane: fatta.** Le regole di prezzo conoscono `enrollment.choices.<opzione>`, cioè quante scelte ha fatto l'iscritto in ogni opzione. Con questo si possono configurare:
  - scaglioni come "2 settimane −5%, 3 −10%, 4 −15%";
  - la tariffa della parrocchia (55/100/150/190 € intere, 35/60/95/130 € mezze), con una formula sulla quota della prima settimana.

  Corretta anche l'anteprima delle regole: prima ignorava le scelte a pagamento, quindi sul Grest mostrava sempre 0.
- **Nuova stagione: fatta la copia delle offerte.** Il pulsante di copia sta su ogni stagione, in Impostazioni → Organizzazione. Le offerte arrivano in bozza, con date e finestre spostate di un anno e gli anni aggiornati nei codici e nei nomi (`grest-2027` → `grest-2028`). Seguono anche i requisiti che nominano offerte copiate insieme. Le regole di prezzo che nominano le offerte di prima tornano come "da estendere". L'offerta ora ha il campo Stagione, e c'è `GET /seasons`.
- **Avanzamento di classe e reiscrizione dalla segreteria: fatti.** «Iscrivi da un'altra offerta» porta gli iscritti di un'offerta (la classe dell'anno prima) in un'altra, uno per uno come allo sportello, e dice chi non passa e perché. L'elenco delle offerte si filtra per stagione.
- **"Reiscrivi" dal portale: fatto.** La famiglia trova nella home del portale le attività della stagione nuova copiate da quelle dell'anno prima, e il modulo si apre già compilato con la persona e l'attività.
- **Stagione chiusa: fatto, da confermare.** Le offerte di una stagione chiusa non prendono iscrizioni nuove; lo storico resta e la stagione si può riaprire.
- **Voci del menu spegnibili: fatto il meccanismo.** In Impostazioni → Organizzazione ogni ente spegne i moduli che non usa (SEPA, Gare, Incassi per sezione, integrazioni…), che spariscono dal menu. Di partenza è tutto acceso. Per gli enti nuovi i predefiniti vengono dal profilo (l'oratorio nasce con 30 voci invece di 43). **Pagine contabili accorpate:** una voce «Contabilità» con le schede Prima nota, Scadenze, Banca, Cassa, SEPA, Detrazioni e Incassi per sezione; le schede dei moduli spenti non compaiono.
- **Fatture e preventivi: restano, senza invio allo SdI** (4/11/2026). Tolto solo l'invio automatico all'intermediario. Le fatture si emettono con il loro XML FatturaPA, da caricare a mano. I preventivi si trasformano in fattura.
- **Nuova stagione: tolta la parte automatica** (4/11/2026, decisione dell'utente). Copia delle offerte, «Iscrivi da un'altra offerta» e «Reiscrivi» dal portale non servono: il cambio d'anno si fa a mano. Restano lo storico, il campo Stagione con il filtro e il blocco delle stagioni chiuse. Degli altri buchi del punto 1 serve solo la tariffa per numero di settimane, già fatta.
- **Banca, movimenti, esportazioni** (4/11/2026, richieste dell'utente). Più conti bancari, con la banca chiesta prima dell'import e «Assegna come…» sulle righe dell'estratto. La prima nota fa da elenco unico dei movimenti. Tutte le esportazioni stanno in «Esportazioni», con elenchi pronti, filtri, colonne e ordine.
- **Riordino del menu: fatto** (4/11/2026). 13 voci con le pagine raggruppate in schede, come nella proposta. Pratiche come «Contributi e sponsor» in Contabilità, richieste e organizzazioni in Persone, tecnico sotto «Avanzate» in Impostazioni, funzioni avanzate della prima nota dietro un interruttore, Scadenze diventate «Rate da incassare» con segnalazione e mora nascoste. La pagina Detrazioni non c'è più: restano la scheda della persona e l'esportazione. SEPA e chiusura di cassa non sono state tolte ma restano spegnibili, spente di partenza per banda, APS e oratorio.
- **SEPA: tolto** (4/11/2026, decisione dell'utente). Mandati, distinte d'incasso e insoluti non ci sono più; resta la distinta dei bonifici ai collaboratori.
