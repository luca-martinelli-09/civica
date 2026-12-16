# Tipi di consenso definiti dall'ente

Data: 8/12/2026. Stato: da approvare.

## Perché

Oggi i tipi di consenso sono cinque, fissi nel codice e in un vincolo del database: privacy,
immagini, regolamento, marketing, codice di condotta. Un ente che vuole chiedere un consenso
diverso (per esempio "uso delle foto sui giornali locali") può solo farlo rientrare in uno dei
cinque. Luca vuole che l'ente possa aggiungere i propri consensi, con lo stesso valore dei
cinque: un testo versionato che la persona accetta e può revocare, le firme dei tutori per i
minori, lo storico degli atti.

Un campo personalizzato sì/no non basta: non tiene il testo accettato né la sua versione, non ha
le firme dei tutori, lo compila solo la segreteria e il portale non lo mostra (scartato con Luca).

## Cosa vede chi usa il gestionale

**Impostazioni → Informative.** In cima, l'elenco dei tipi di consenso dell'ente: i cinque di
sempre più quelli aggiunti. Per ogni tipo:

- il nome;
- la spunta "obbligatorio per iscriversi";
- se è in uso oppure archiviato.

Si aggiunge un tipo con un nome e la spunta. Un tipo si rinomina, si rende obbligatorio o
facoltativo, si archivia o si rimette in uso. Non si cancella.

Sotto, come oggi, le informative raggruppate per tipo, con versioni, lingue, bozze e
pubblicazione. Nel modulo di una nuova informativa il tipo si sceglie fra quelli in uso.

**Valori di partenza.** I cinque tipi di sempre hanno il nome tradotto di oggi; privacy e
regolamento sono obbligatori, gli altri facoltativi. Un ente che non tocca nulla funziona
esattamente come oggi.

**Portale, iscrizione a un'offerta.** Come oggi si mostrano le informative pubblicate
dell'entità dell'offerta, nella lingua dell'ente. Quelle di un tipo obbligatorio vanno accettate
per iscriversi ("Accetto"), le altre sono facoltative ("Acconsento"). Quelle di un tipo
archiviato non si mostrano più.

**Scheda della persona, consensi.** Come oggi, con il nome del tipo preso dall'elenco dell'ente.
I consensi di un tipo archiviato restano visibili, con stato e storico, e la segreteria può
ancora registrarne la revoca.

## Regole

- **Archiviare** vuol dire "non chiederlo più": il tipo sparisce dal portale e dalla scelta per
  le informative nuove. Le informative già pubblicate restano in vigore e i consensi restano.
- **Il codice** di un tipo è fisso: è quello che lega informative e consensi. Il nome si cambia
  liberamente.
- **Obbligatorio** vale per l'iscrizione dal portale, per tutte le offerte. Lo sportello non
  controlla i consensi, come oggi.
- **Ogni modifica a un tipo** finisce nel registro delle modifiche (`audit_log`) dal trigger,
  come per le altre tabelle dell'ente.
- **L'elenco è dell'ente, le informative delle entità.** Un ente con più entità giuridiche ha un
  solo elenco di tipi; ogni entità pubblica (o no) la propria informativa per ciascun tipo.
  Obbligatorio vale per tutte le entità, ma un tipo obbligatorio senza informativa pubblicata
  dell'entità dell'offerta non blocca l'iscrizione, come oggi: non c'è niente da accettare. Così
  un consenso chiesto da una sola entità si ottiene pubblicando l'informativa solo lì.
- **Rendere obbligatorio un tipo** vale per le iscrizioni dal portale da quel momento: le
  iscrizioni già fatte non cambiano e non si ricalcola nulla.
- **Scheda della persona, tipo archiviato:** si vedono i consensi già dati o revocati, con lo
  storico; un tipo archiviato su cui la persona non ha mai risposto non compare come "da dare".
- **Il nome nel portale** non serve: il portale mostra il titolo dell'informativa, come oggi. Nel
  gestionale il nome di un tipo dell'ente è quello salvato, in qualunque lingua di chi guarda; un
  tipo di sempre non rinominato usa la traduzione nella lingua di chi guarda.

## Obiettivi, non obiettivi

Obiettivi:

- aggiungere tipi di consenso per ente, con la stessa gestione dei cinque;
- decidere per ente quali tipi sono obbligatori per iscriversi dal portale;
- smettere di chiedere un tipo senza perdere i consensi già dati.

Non obiettivi:

- consensi obbligatori solo per alcune offerte;
- cancellare un tipo;
- raccogliere dati personalizzati (taglia, allergie) nel modulo d'iscrizione del portale: è un
  lavoro diverso, con i campi personalizzati;
- la vista dello storico delle modifiche: è il prossimo progetto, separato;
- le preferenze delle notifiche.

Da evitare: un ente che non tocca l'elenco non deve vedere alcuna differenza (stessi nomi,
stessi obbligatori, stesso portale).

## Approcci considerati

- **A. Elenco dei tipi per ente** (scelto da Luca). Una tabella dei tipi con nome, obbligatorio e
  archiviazione. Nome modificabile e obbligatorietà in un posto solo.
- **B. Tipo libero sull'informativa.** Il nome del tipo scritto sull'informativa e
  l'obbligatorietà sull'informativa stessa. Niente tabella nuova, ma il nome fa da chiave e non
  si cambia più, e l'obbligatorietà può divergere fra versioni e lingue.
- **Campo personalizzato sì/no.** Scartato: non è un consenso dimostrabile (vedi Perché).

## Come si costruisce

**I cinque tipi di sempre restano nel codice** (scelta mia, vedi sotto). La tabella nuova tiene
solo ciò che l'ente ha cambiato o aggiunto:

- un tipo aggiunto dall'ente è una riga;
- un tipo di sempre ha una riga solo se l'ente l'ha rinominato, ne ha cambiato l'obbligatorietà o
  l'ha archiviato.

L'elenco effettivo dei tipi è l'unione: i cinque con i valori di partenza, sovrascritti dalla
loro riga se c'è, più i tipi dell'ente. Così un ente nuovo non va preparato in nessun punto
(seeder, registrazione dal sito, ripristino dei backup, test): oggi gli enti nascono in
`seed.rs`, in `signups.rs` e in `tests/it/schema.rs`, e un ente creato senza i cinque tipi non
potrebbe scrivere nessuna informativa.

**Tabella `consent_kind`** (nella migrazione `0010_comunicazioni_e_dati.rs`, corretta sul posto):

- `tenant_id`, `id`;
- `code` (testo, formato dei codici come i gruppi dei campi personalizzati), unico per ente;
- `name_i18n` (jsonb, `i18n_ok`), facoltativo: assente per un tipo di sempre che non è stato
  rinominato;
- `required` (booleano);
- `archived_at` (timestamp, facoltativo);
- RLS, permessi e trigger dell'audit come le altre tabelle dell'ente.

Il vincolo `notice_kind_check` si toglie. Che il tipo di un'informativa esista si controlla in
`check_notice` contro l'elenco effettivo (tipo in uso). Visto che i tipi non si cancellano,
un'informativa non resta mai con un tipo inesistente.

**API** (tag `persons`, come le informative):

- `GET /consent-kinds`: l'elenco effettivo, nell'ordine: i cinque di sempre, poi quelli
  dell'ente per data di creazione. Per ogni tipo: `code`, `name` (assente per un tipo di sempre
  non rinominato: il web usa la traduzione), `required`, `archived`, `builtin`. Permesso
  `person.read`, come `GET /notices`.
- `POST /consent-kinds`: nuovo tipo, con `code`, `name` e `required`. Il web ricava il codice dal
  nome con `slug`, come per i gruppi dei campi personalizzati; il formato è quello di
  `custom_fields::valid_code`. Il codice di un tipo di sempre o di un tipo già esistente è
  `consent_kind.code_taken` (409); nome vuoto o codice malformato è `consent_kind.invalid`
  (400). Permesso `structure.manage`, lo stesso con cui oggi si scrivono le informative.
- `PUT /consent-kinds/{code}`: `name`, `required`, `archived`. Vale anche per i tipi di sempre
  (crea o aggiorna la loro riga). Permesso `structure.manage`.
- Errori: `consent_kind.invalid` (400), `consent_kind.code_taken` (409).
- `GET /portal/offers/{offer}/notices`: ogni informativa porta anche `required`; quelle dei tipi
  archiviati non ci sono più.
- `POST /portal/enroll`: gli obbligatori vengono dall'elenco effettivo, non più dalla costante
  `REQUIRED_NOTICES`.

Il nome si scrive nella lingua predefinita dell'ente, come per i gruppi dei campi
personalizzati (`custom_fields::i18n`).

**Configurazione** (`config_io.rs`): una sezione `consent_kinds` prima di `notices`, con le
righe della tabella (`code`, `name_i18n`, `required`, `archived_at`), così l'esportazione e
l'importazione portano anche i tipi dell'ente. L'importazione crea o aggiorna le righe per codice,
anche quelle dei tipi di sempre (le loro modifiche); una riga di un tipo non di sempre senza nome
è rifiutata. Venendo prima, i tipi esistono già quando si importano le informative che li usano.

**Web**:

- `web/src/lib/notices.ts`: oltre alla mappa dei nomi tradotti, una funzione che dà il nome di
  un tipo dall'elenco effettivo (nome dell'ente, altrimenti traduzione, altrimenti il codice);
- pagina delle informative: la sezione dei tipi in cima, i gruppi e la scelta del tipo
  dall'elenco effettivo;
- scheda della persona: il nome del tipo dall'elenco effettivo;
- portale, iscrizione: `required` dalla risposta, non più dalla lista fissa;
- traduzioni nuove in paraglide.

**Database di sviluppo**: uno script `ops/dev-db-consent-kinds.sql` che toglie il vincolo e crea
la tabella con RLS, permessi e audit. Si fa girare su `gestionale` solo con un backup e l'ok di
Luca, dopo una prova su una copia.

**Test** (`tests/it/`, area consensi):

- un ente senza righe vede i cinque tipi con i valori di oggi;
- un tipo nuovo si crea, si usa per un'informativa, si rinomina, si archivia;
- un'informativa con un tipo inesistente o archiviato è rifiutata;
- il codice di un tipo di sempre è rifiutato in creazione;
- dal portale, un tipo aggiunto e obbligatorio blocca l'iscrizione senza accettazione;
  regolamento reso facoltativo non la blocca più;
- un tipo archiviato non compare nelle informative del portale, ma i consensi della persona
  restano;
- il giro di esportazione e importazione della configurazione porta i tipi.

## Scelte mie, da controllare

- I cinque tipi di sempre restano nel codice e la tabella tiene solo le modifiche, invece di
  creare cinque righe per ogni ente: niente da preparare quando nasce un ente.
- Anche privacy si può rendere facoltativa: è una decisione dell'ente.
- Si archivia invece di cancellare, e l'archiviazione toglie il tipo solo dal portale e dalle
  informative nuove.
- Il nome di un tipo è in una lingua sola, quella dell'ente, come per i campi personalizzati.
- Un solo elenco per ente, non per entità giuridica; obbligatorio vale dove l'entità ha
  pubblicato l'informativa.
- Rendere obbligatorio un tipo non tocca le iscrizioni già fatte.
- Nella scheda della persona un tipo archiviato compare solo se la persona ha già risposto.

## Lasciato a chi costruisce

- Se il controllo del tipo dell'informativa resta solo nel codice o diventa anche un constraint
  trigger.
- Come la risposta del portale porta `required` (campo nel tipo `Notice` o tipo dedicato).
- La disposizione della sezione dei tipi nella pagina, con i componenti già in uso.
- Un tipo aggiunto negli enti `esempio-*`, per provarlo nel browser.
