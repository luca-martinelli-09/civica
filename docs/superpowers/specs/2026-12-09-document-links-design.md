# Documenti delle persone come link

Data: 9/12/2026. Stato: approvato da Luca il 9/12/2026.

## Perché

Luca tiene su Google Drive i moduli del tesseramento firmati e altri documenti delle persone. Nel
gestionale li vuole solo come collegamento, senza caricare di nuovo il file. Oggi un documento
della persona (`person_document`: tipo, date, semaforo, verifica) può avere solo un file
caricato.

Deciso con Luca:

- il link sta nei **documenti delle persone**, non in un archivio dell'ente (che non esiste e non
  serve per ora);
- lo staff può **nascondere un intero documento dal portale**; di partenza resta visibile come
  oggi;
- i link li mette **solo lo staff** dal back-office. Dal portale le famiglie continuano a
  caricare il file.

## Cosa vede chi usa il gestionale

**Scheda della persona → Documenti.** Il modulo "Aggiungi documento" ha, oltre al file, un campo
"Link (https://…)" e la spunta "Nascondi nel portale". Si compila il file oppure il link, non
tutti e due. Nell'elenco un documento con link mostra un pulsante col nome dell'host
(es. `drive.google.com`) che apre il link in una nuova scheda. Un documento nascosto ha l'etichetta
"Nascosto nel portale". Una matita apre il link e la spunta di un documento già registrato,
così si aggiungono anche ai documenti di oggi.

**Portale → persona → Documenti.** I documenti nascosti non ci sono. Un documento con link mostra
il pulsante del link e non permette di caricare un file.

## Regole

- **Solo `https://`**, con un host, fino a 2048 caratteri: il server rifiuta il resto
  (`document.link_invalid`), il database ha un vincolo uguale. Il web lo apre con
  `target="_blank" rel="noopener noreferrer"`.
- **File oppure link.** Mettere un link a un documento con un file, o caricare un file su un
  documento con un link, è un 400 `document.file_or_link`. Togliere il link (vuoto) è sempre
  possibile.
- **Documenti particolari** (dati sanitari): il link si vede nel back-office solo con
  `health_data.read`, come il file. Il link non passa dal gestionale, quindi la lettura non resta
  nell'audit: lo controlla chi gestisce la cartella su Drive.
- **Nascosto vale solo per il portale**: l'elenco, il file e il caricamento del file dal portale
  danno 404. Il documento conta lo stesso per il semaforo, per le condizioni delle offerte e per
  gli avvisi di scadenza via email alla famiglia (che dicono tipo e data, senza link né file).
- **Permessi**: cambiare link e spunta è `person.write`, come verificare o togliere un documento.
  Ogni modifica finisce in `audit_log` dal trigger della tabella.

## Approcci considerati

1. **Due colonne su `person_document`** (`link_url`, `portal_hidden`). Scelto: il link è un
   attributo del documento come le date, si valida in un punto e si filtra nella stessa query
   dell'elenco.
2. **Un "file" di tipo link nella tabella `media`.** Scartato: `media` descrive byte cifrati su
   disco (percorso, sha256, dimensione); la pulizia notturna e la cifratura dovrebbero saltarlo.
3. **Il link dentro `attrs`.** Scartato: `attrs` sono i dati del tipo (testi brevi fino a 200
   caratteri, compilabili anche dal portale), senza validazione dell'indirizzo né vincolo.

## Come si costruisce

- **Migrazione** (correzione sul posto di `0003_persone.rs`): `link_url text null` con il vincolo
  `person_document_link_check` (`link_url ~ '^https://[^/?#\s]+'` e lunghezza ≤ 2048),
  `portal_hidden boolean not null default false`. Script `ops/dev-db-document-links.sql` per il
  database di sviluppo, da far girare solo con l'ok di Luca e dopo un backup.
- **Modello** `PersonDocument`: i due campi.
- **API**: nuova azione `documents::update`, `PUT /documents/{document}` con
  `{ link_url: string | null, portal_hidden: bool }` (corpo intero, niente PATCH a tre stati).
  `PersonDocument` del contratto prende `link_url` e `portal_hidden`. `DocumentInput` (usato anche
  dal portale) non cambia: lo staff registra il documento e poi, se serve, fa il `PUT`, come
  già oggi il file arriva con una seconda chiamata.
- **`actions::documents::list`** prende il pubblico: back-office (con o senza `health_data.read`)
  o portale. Nel portale esclude i nascosti, nel back-office senza permesso toglie il link dei
  particolari.
- **`actions::document_files`**: `document()` restituisce anche `portal_hidden` e se c'è un link;
  il portale dà 404 sui nascosti, il caricamento rifiuta i documenti con link.
- **Web**: `documents-card.svelte` dello staff (campi, etichetta, matita), quello del portale
  (pulsante del link, niente caricamento); messaggi in italiano e inglese.
- **Test** in `tests/it/`: link valido e non valido, file oppure link nei due versi, portale senza
  i nascosti (elenco e file), link dei particolari senza `health_data.read`.

## Lasciato a chi costruisce

Il testo esatto delle etichette, l'icona del link, dove sta la matita nella riga.

## Non fa parte di questo lavoro

Un archivio dei documenti dell'ente; i link dal portale; l'anteprima o il controllo che il link
risponda; tracciare chi apre il link.
