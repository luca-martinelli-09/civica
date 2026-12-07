# Media: avatar dei progetti, foto di persone e organizzazioni, allegati

Data: 7/12/2026. Stato: da approvare (riscritto attorno alla tabella `media`).

## Perché

Riconoscere i progetti a colpo d'occhio nella lista, come gli avatar dei progetti di Jira, e
riconoscere persone e organizzazioni dalla loro immagine invece che dal solo nome. Già che si
aggiungono file nuovi, tutti i file legati a una riga stanno in un posto solo, alla maniera di
spatie/laravel-medialibrary: una tabella `media` polimorfica con le collezioni dichiarate per
modello, invece di una tabella di file per ogni entità (oggi sono quattro, domani sarebbero sette).

## Cosa vede chi usa il gestionale

**Progetti.** Ogni progetto ha un avatar quadrato, che è nell'ordine:

1. l'immagine caricata, se c'è;
2. altrimenti l'icona scelta, chiara, sul colore del progetto;
3. altrimenti l'iniziale del nome sul colore.

Il colore è libero (`#rrggbb`); se manca, se ne ricava uno fisso dal nome (stesso nome, stesso
colore). Le icone sono una selezione fissa di circa 40 icone Lucide adatte a un ente (musica,
sport, calendario, megafono, tenda, trofeo, libro…): il server accetta solo quei nomi. Si
cambia nelle impostazioni del progetto; si vede nella scheda della lista dei progetti e
nell'intestazione della pagina del progetto.

**Persone e organizzazioni.** Una foto profilo (per l'organizzazione è il logo); senza foto,
le iniziali come oggi. Si vede nella scheda della persona o dell'organizzazione, nelle loro
liste e nel portale. La caricano e la tolgono:

- la segreteria con `person.write` (persone e organizzazioni);
- nell'area personale chi accede, per sé e per le persone della famiglia che già vede nel
  portale (la regola `visible` dei documenti del portale).

Sempre, senza legarla al consenso "immagini" (decisione di Luca: è un dato interno per
riconoscere la persona, non una pubblicazione), anche per i minori.

**Allegati di oggi.** Per chi usa il gestionale non cambia niente: il file del documento della
persona, i file dei beni, il giustificativo della spesa e gli allegati delle cose da fare si
caricano, si vedono e si tolgono come prima, dagli stessi indirizzi dell'API, con le stesse
regole (10 MB, PDF e immagini, 30 file per bene o cosa da fare, cifratura art. 9).

## La tabella `media`

Una riga per file, con:

- il proprietario: `model_type` (il nome del modello, `person_document`, `asset`, `expense`,
  `task`, `project`, `person`, `organization`) e `model_id`;
- la `collection` del proprietario;
- nome, tipo, dimensione e impronta SHA-256 del file (nulle solo nei giustificativi delle spese caricati finora, che non le avevano), `encrypted` (la seconda cifratura dei
  documenti particolari), percorso sul disco dell'ente, chi l'ha caricato, quando.
- `custom_properties`, un oggetto JSON libero (`{}` se vuoto) per i dettagli in più che
  serviranno, come in spatie; oggi nessuna collezione lo usa.

Le collezioni sono dichiarate nel codice, come `registerMediaCollections` di spatie: per ognuna
il modello, il nome, se tiene un solo file (un nuovo caricamento sostituisce il vecchio), i tipi
e la dimensione ammessi, il tipo di file sul disco (`files.rs`):

| Modello | Collezione | File | Tipi, dimensione | Disco |
|---|---|---|---|---|
| `person_document` | `file` | uno | PDF e immagini, 10 MB | `documenti` |
| `asset` | `files` | fino a 30 | PDF e immagini, 10 MB | `beni` |
| `expense` | `attachment` | uno | qualunque, come oggi | `spese` |
| `task` | `files` | fino a 30 | PDF e immagini, 10 MB | `cose-da-fare` |
| `project` | `avatar` | uno | PNG, JPEG, WebP, 512 KB | `foto` |
| `person` | `photo` | uno | PNG, JPEG, WebP, 512 KB | `foto` |
| `organization` | `photo` | uno | PNG, JPEG, WebP, 512 KB | `foto` |

Il database tiene le regole che non dipendono dal codice: le coppie modello/collezione ammesse,
un solo file nelle collezioni da uno (indice unico parziale), l'isolamento per ente (RLS come le
altre tabelle). Il percorso dei file già caricati non cambia: le righe passano dalle quattro
tabelle vecchie a `media` con lo stesso `id` e lo stesso percorso, così gli indirizzi e i file
sul disco restano validi.

**Quando sparisce il proprietario.** Non c'è una chiave esterna verso un modello qualunque:
quando si cancella una riga che ha media, un trigger toglie le sue righe di `media` (come faceva
il `cascade` delle tabelle vecchie). Non c'è una catena dalla persona: la chiave esterna
`person_document_tenant_id_person_id_fkey` non è a cascata, quindi una persona con documenti non
si cancella; la pulizia passa dall'anonimizzazione (lo svuotamento del cestino chiama
`gdpr::anonymize`).
Il codice che toglie un file lo cancella subito dal disco; i file rimasti senza riga (per una
cancellazione a catena, o già orfani oggi) li toglie un lavoro notturno, solo se più vecchi di un
giorno, così non tocca un file appena caricato da una richiesta ancora in corso.

## Immagini

- Il browser ritaglia un quadrato al centro del file scelto (anche una foto grande del
  telefono) e lo riduce a 512×512 prima di inviarlo.
- Il server accetta solo PNG, JPEG e WebP fino a 512 KB, riconosciuti dai byte, errore
  `image.invalid`. Niente SVG: servito da un indirizzo dell'API potrebbe eseguire codice.
- Si scarica da un indirizzo dell'API con l'`id` del media (`?v=…`), con una cache lunga e
  privata: cambiando immagine cambia l'indirizzo. Le risposte di progetti, persone e
  organizzazioni portano l'indirizzo (`image_url` / `photo_url`), nullo se non c'è.
- Sostituire o togliere l'immagine cancella il file vecchio.

## Privacy e dati

- La foto entra nell'esportazione GDPR della persona (come data URL nel JSON).
- L'anonimizzazione cancella la foto e i file dei documenti, righe e file.
- Nella fusione di due persone resta la foto della persona tenuta; se non ne ha, prende una
  copia di quella dell'altra (file suo), così l'annullamento lascia a ognuna la sua.
- Il backup dell'ente copia già tutte le tabelle e tutti i file dell'ente. Le tabelle cambiano,
  quindi il formato dei file esportati passa da 2 a 3 e i backup vecchi non si ripristinano
  (taglio netto, come per il formato 2).
- Il database di sviluppo `gestionale` si converte con uno script (copia delle righe nelle
  tabelle nuove, poi via le vecchie), dopo un backup, una prova su una copia e l'ok di Luca.

## Approcci considerati

- **Tabella `media` polimorfica con collezioni (scelto, richiesta di Luca):** un solo codice
  per caricare, controllare, servire, copiare e cancellare file; le collezioni nuove sono una
  riga di dichiarazione. Costa i trigger al posto delle chiavi esterne.
- Colonna del percorso su ogni entità (`image_path`, `photo_path`): la più piccola per le sole
  immagini, ma lascia cinque modi diversi di tenere file.
- `brand_asset` per impronta, come il logo dell'ente: i file sono condivisi e restano per i
  documenti emessi, mentre una foto deve sparire davvero quando la si toglie. Resta com'è,
  come le esportazioni e i file da importare, che non sono file di una riga.

## Fuori

L'avatar del progetto nelle cose da fare e altrove; ritaglio manuale dell'immagine (si ritaglia
al centro); icone fuori dalla selezione; conversioni o miniature generate dal server; ordine
manuale dei file di una collezione (restano dal più recente).
