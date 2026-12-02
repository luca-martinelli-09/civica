# Accordo sul trattamento dei dati personali (DPA)

> **Bozza 2026-11** — da far approvare a un consulente privacy prima dei dati reali in produzione. Fra parentesi quadre le parti che compila il fornitore. La versione accettata dall'ente resta registrata con la data.

## 1. Parti e ruoli

L'ente che si registra alla piattaforma (associazione, società sportiva, parrocchia o altro) è **titolare** dei dati personali che vi inserisce. [Ragione sociale del fornitore], con sede in [indirizzo], P. IVA [numero] («fornitore») li tratta per suo conto come **responsabile del trattamento** ai sensi dell'art. 28 del Regolamento (UE) 2016/679 («GDPR»).

## 2. Oggetto, durata, natura e finalità

Il fornitore tratta i dati solo per erogare il servizio scelto dall'ente: anagrafe di persone e famiglie, soci, iscrizioni, pagamenti e ricevute, registri, prenotazioni, eventi, comunicazioni, documenti, contabilità per cassa e le altre funzioni attivate. Il trattamento dura quanto il contratto più il periodo di restituzione e cancellazione del punto 10.

## 3. Categorie di interessati e di dati

- **Interessati**: soci, iscritti e loro familiari o tutori, minori, volontari, personale e collaboratori, fornitori e contatti dell'ente, utenti del portale.
- **Dati comuni**: anagrafica, recapiti, codice fiscale, dati di iscrizione e frequenza, pagamenti, documenti, immagini se l'ente le carica.
- **Dati particolari** (art. 9): certificati medici sportivi e campi che l'ente classifica come sanitari; **dati di minori**; segnalazioni di tutela dei minori. Sono cifrati con una chiave per ente e ogni lettura resta nel registro degli accessi.

## 4. Istruzioni

Il fornitore tratta i dati solo su istruzione documentata dell'ente: la configurazione e l'uso del servizio, questo accordo e le richieste scritte al supporto. Se un'istruzione gli pare contraria alla legge lo dice all'ente prima di eseguirla.

## 5. Riservatezza

Chi accede ai dati per il fornitore è vincolato alla riservatezza. Il supporto entra in un ente solo su richiesta dell'ente o per un guasto, con un motivo scritto, per un tempo limitato; ogni accesso e ogni modifica restano nell'audit e l'ente li vede nella pagina «Accessi di supporto».

## 6. Misure di sicurezza (art. 32)

- Isolamento fra enti nel database (Row Level Security), verificato da test automatici.
- Cifratura in transito (TLS) e, per i dati particolari e i segreti, a livello di campo con chiave per ente.
- Password con argon2; verifica in due passaggi obbligatoria per chi ha un ruolo; passkey disponibili.
- Registro delle modifiche (audit) e degli accessi ai dati particolari.
- Backup per ente, con ripristino provato e cronometrato.
- Query parametrizzate, nessuna console SQL dal web, documenti privati solo ad account autorizzati o con link a scadenza.

Le misure sono descritte nella DPIA e aggiornate quando cambiano i rischi.

## 7. Sub-responsabili

L'ente autorizza in via generale i sub-responsabili elencati in [indirizzo pubblico dell'elenco]: hosting e backup [fornitore, sede UE], invio email [fornitore], SMS [fornitore, se attivato], intermediario per la fattura elettronica [fornitore, se attivato]. Il fornitore avvisa l'ente con 30 giorni di anticipo di ogni aggiunta o sostituzione; l'ente può opporsi per motivi legati alla protezione dei dati e, in mancanza di un'alternativa, recedere senza penali. **Stripe** tratta i dati di pagamento come titolare autonomo, in base al contratto fra l'ente e Stripe.

## 8. Luogo del trattamento

I dati restano nell'Unione europea. Nessun trasferimento verso paesi terzi senza le garanzie del capo V del GDPR e senza averlo comunicato all'ente.

## 9. Assistenza all'ente

Il fornitore aiuta l'ente a rispondere agli interessati (accesso, rettifica, cancellazione, portabilità, opposizione) con gli strumenti del servizio: esportazione dei dati di una persona e dell'intero ente, rettifica, anonimizzazione compatibile con gli obblighi contabili. Lo assiste nella sicurezza, nelle valutazioni d'impatto e nella consultazione dell'autorità. **Violazioni dei dati**: il fornitore le notifica all'ente senza ingiustificato ritardo e comunque entro 48 ore dalla scoperta, con quello che sa (natura, interessati, conseguenze, misure).

## 10. Fine del contratto

L'ente scarica in qualsiasi momento l'esportazione completa in formato aperto (Impostazioni › Configurazione › «Tutti i dati dell'ente»). Alla fine del contratto il servizio resta in sola lettura per [30] giorni per l'esportazione; poi i dati sono cancellati, backup compresi entro [N] giorni, salvo obblighi di legge del fornitore. Gli obblighi di conservazione dell'ente (per esempio i documenti contabili per 10 anni) restano dell'ente, che riceve i dati.

## 11. Verifiche

Il fornitore mette a disposizione le informazioni per dimostrare il rispetto dell'accordo (documentazione delle misure, esiti delle revisioni di sicurezza) e consente verifiche dell'ente o di un suo incaricato, con preavviso ragionevole e senza esporre i dati di altri enti.

## 12. Responsabilità e prevalenza

Per la responsabilità vale l'art. 82 del GDPR e quanto previsto dai termini di servizio. In caso di conflitto fra questo accordo e i termini di servizio, sul trattamento dei dati prevale questo accordo.
