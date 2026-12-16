# Valutazione d'impatto sulla protezione dei dati (DPIA)

> **Bozza 2026-11** — art. 35 GDPR. Prima dei dati reali in produzione va rivista da un consulente privacy e approvata; poi si aggiorna a ogni cambio che tocca i rischi. La redige il fornitore come responsabile per gli enti titolari, che la usano per la propria valutazione.

## 1. Perché serve

Il servizio tratta su larga scala, per molti enti, **dati di minori** (iscritti ai corsi, al grest, alle scuole di musica) e **dati relativi alla salute** (certificati medici sportivi, allergie e intolleranze, campi classificati come sanitari), oltre a segnalazioni di tutela dei minori. Sono criteri delle linee guida WP248 (interessati vulnerabili, dati particolari, larga scala): la DPIA è necessaria.

## 2. Descrizione dei trattamenti

| Trattamento | Interessati | Dati | Base giuridica (dell'ente) |
|---|---|---|---|
| Anagrafe e famiglie | soci, iscritti, tutori, minori | anagrafica, recapiti, codice fiscale, legami | contratto associativo, obblighi di legge |
| Soci e libro soci | soci | ammissione, quote, stato | obblighi del Codice del terzo settore |
| Iscrizioni, registri, presenze | iscritti, istruttori | frequenze, gruppi, orari | contratto |
| Pagamenti, ricevute, contabilità | paganti, iscritti | importi, metodi, ricevute | obblighi fiscali |
| Documenti e certificati | atleti, minori, volontari | certificati medici, attestati | obbligo sportivo, contratto |
| Tutela dei minori | minori, segnalanti, personale | segnalazioni riservate | obbligo (safeguarding), interesse vitale |
| Comunicazioni | iscritti, tutori | email, Telegram, preferenze | contratto, consenso per le facoltative |
| Portale delle famiglie | tutori, iscritti adulti | account, accessi | contratto |

Flussi: inserimento dal back-office, dal portale e dai moduli pubblici, import da Excel o da CiviCRM; uscite verso email, Stripe (titolare autonomo), webhook e API configurati dall'ente, esportazioni.

## 3. Necessità e proporzionalità

- **Minimizzazione**: i campi oltre il nucleo sono scelti dall'ente e hanno una classe di riservatezza; le pagine pubbliche mostrano al massimo nome e iniziale del cognome (verifica di tessere e biglietti con codice non indovinabile), mai dati di minori.
- **Limitazione della conservazione**: esportazione e cancellazione per ente; regole di conservazione per categoria da completare.
- **Diritti**: esportazione completa in formato aperto, rettifica, anonimizzazione; disiscrizione in un clic dalle comunicazioni facoltative.
- **Trasparenza**: informative versionate per ente, con accettazioni registrate.

## 4. Rischi e misure

| Rischio | Probabilità / gravità prima | Misure | Rischio residuo |
|---|---|---|---|
| Un ente vede i dati di un altro | media / alta | RLS su ogni tabella, sessione e account per ente, test di isolamento a ogni modifica | basso |
| Accesso non autorizzato a un account con ruolo | media / alta | argon2, verifica in due passaggi obbligatoria, passkey, limiti ai tentativi, sessioni revocabili | basso |
| Lettura di dati sanitari o segnalazioni da chi non deve | media / alta | cifratura per ente, permessi dedicati (`health_data.read`, tutela), ogni lettura registrata | basso |
| Abuso del supporto della piattaforma | bassa / alta | ingresso solo con motivo e a tempo, audit con l'operatore, visibile all'ente | basso |
| Perdita di dati | bassa / alta | backup per ente con ripristino cronometrato, esportazione per l'ente | basso |
| Iniezione SQL o accesso diretto al database | bassa / alta | query parametrizzate (revisione F14), nessuna console SQL dal web | basso |
| Dati di minori esposti in pagine pubbliche | bassa / alta | pagine pubbliche senza dati personali oltre nome e iniziale, verificate nella revisione | basso |
| Invio di dati a sistemi esterni sbagliati | media / media | webhook e API configurati dall'ente con permessi dedicati, firme, indirizzi privati bloccati | medio-basso |
| Violazione presso un sub-responsabile | bassa / alta | fornitori UE con DPA, elenco pubblico, notifica entro 48 ore | basso |

## 5. Da completare prima della produzione

- Nome e sede del fornitore, hosting e sub-responsabili effettivi.
- Regole di conservazione per categoria e cancellazione dei backup.
- Test di intrusione esterno sull'ambiente di produzione.
- Parere del responsabile della protezione dei dati, se nominato; consultazione dell'autorità solo se resta un rischio residuo alto.
- Firma e data di approvazione.
