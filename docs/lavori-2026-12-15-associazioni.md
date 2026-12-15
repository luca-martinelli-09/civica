# Funzioni per le associazioni (15/12/2026)

Ramo `funzioni-associazioni`, senza push. Prove a schermo solo su `esempio-sport`, in una copia di
prova (`gestionale_assoc`) con dati inventati. Il database `gestionale` non è stato toccato.

## Cosa c'è di nuovo

| Funzione | Dove | Cosa fa |
|---|---|---|
| Rendiconto per cassa (modello D) | Contabilità → Rendiconti | Si compone dalla prima nota, con l'anno prima a fianco, i movimenti ancora senza voce, i saldi di cassa e banca, PDF ed Excel |
| Raccolte fondi occasionali | Contabilità → Rendiconti | Un rendiconto per ogni centro di costo «raccolta fondi», con relazione |
| 5 per mille | Contabilità → Rendiconti | Incasso, spese scelte dalla prima nota, accantonamento, scadenza, relazione |
| RASD | Soci → RASD | Tesserati, attività e collaboratori con le colonne del portale, elenchi da scaricare, data di comunicazione |
| Cruscotto | Home → Personalizza | Soci attivi, incassi, scadenze, attività più frequentate, iscritti per sezione: ognuno sceglie e ordina i suoi trascinandoli |
| Registro infortuni | Attività → Infortuni e scheda persona | Fatto, lezione, polizza, stato della denuncia, allegati cifrati, esportazione |
| Presenze col QR | Registro → lezione → Presenze col QR | La famiglia inquadra il codice ed è segnata presente; chi insegna conferma salvando il registro |
| Avvisi | Avvisi e area riservata | Email a tutti, a una sezione, a un'attività o a un gruppo, con anteprima dei destinatari e storico |

Non sono tornati assemblee online e votazioni, turni dei volontari, Telegram, notifiche push e SMS.

Due permessi nuovi: `injury.manage` (dati sanitari) e `communication.send`. Chi non li ha non vede
le pagine. Gli avvisi sono una categoria facoltativa: ogni persona li può spegnere, e li ritrova
comunque nell'area riservata.

## Corretto durante le prove

- Una lezione con tutti presenti non si poteva salvare («Nessuna modifica da salvare»): ora sì.
  Il difetto c'era già prima.
- Attività e tessere senza stagione sparivano dall'elenco RASD: ora valgono per le date.
- La firma del modello D finiva da sola su una terza pagina.

## [S] Da verificare col commercialista

1. **Voci proposte del modello D**: quote associative in A1, corrispettivi dei soci in A3, erogazioni
   liberali in A4, 5 per mille in A5, raccolte occasionali in C2. Si cambiano dando una voce al tag.
2. **Modello D o modello E**: fino a 60.000 € di entrate il DM 18/2/2026 ammette il modello E, più
   sintetico. C'è solo il modello D, che vale fino a 300.000 €.
3. **Chi deve farlo**: il modello D è per gli enti del terzo settore. Un'ASD fuori dal RUNTS segue il
   suo statuto.
4. **Costi e proventi figurativi**: facoltativi, si scrivono a mano.
5. **Carattere secondario delle attività diverse**: il testo si scrive a mano, il calcolo delle
   soglie non c'è.
6. **5 per mille**: per l'invio serve il modulo PDF del Ministero; qui ci sono i dati da riportare.
   Da controllare scadenze (12 mesi, 36 per l'accantonamento) e obbligo di invio da 20.000 €.
7. **RASD**: le colonne seguono le maschere del portale, che non importa file. Se l'ente affiliante
   comunica già i tesserati, non vanno inseriti una seconda volta.

## Verifiche

- Rust: 134 test unitari e 355 d'integrazione passati, 1 saltato (richiede l'estrazione da CiviCRM);
  7 sono nuovi. Formato e clippy puliti, contratto OpenAPI uguale.
- Web: tipi, traduzioni (it, en, de), lint, 54 test, build.
- A schermo, anche a 390 px in tema scuro: 18 schermate in `docs/screenshot/2026-12-15-associazioni/` (tolte il 16/12/2026, si ritrovano in git con `git show 6505c9e:docs/screenshot/…`).
- Non provati: l'arrivo vero delle email (messe in coda, il worker era spento) e la lettura del QR
  con la fotocamera di un telefono (aperto l'indirizzo del codice).

## Per metterle in uso

Migrazioni `0115`–`0119`: aggiungono tabelle e colonne, non cambiano dati. Vanno applicate insieme
all'unione del ramo, perché il codice nuovo legge le colonne nuove.

1. copia di sicurezza di `gestionale` con `pg_dump`;
2. unione di `funzioni-associazioni` in `integrazione` e poi `main`;
3. `ops/cargo.sh run -- migrate --force --database owner`.
