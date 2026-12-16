# Registrazione delle famiglie a step (16/12/2026)

Branch `registrazione-a-step`, senza push e senza merge. Specifica in
`docs/superpowers/specs/2026-12-16-step-signup-design.md`.

## Cosa c'è di nuovo

- **`/registrati` a step**, con avanzamento, Indietro e Avanti. Di base:
  1. Chi sei: nome, cognome, codice fiscale ed email, tutti obbligatori.
  2. I tuoi dati: sesso, nascita, telefono e i campi personalizzati obbligatori che il portale fa già
     modificare.
  3. Consensi: quelli obbligatori che hanno un'informativa pubblicata, con «Leggi».
- **«Calcola» il codice fiscale** apre una finestra con i dati di nascita, che poi si ritrovano già
  scritti nello step dopo.
- **Impostazioni → Registrazione**: step e voci si trascinano. Si aggiungono dati, campi
  personalizzati, consensi e testi, si sceglie cosa è obbligatorio e si può tornare al predefinito.
  Il codice fiscale può diventare facoltativo, per chi non ce l'ha.

## Quando si salvano i dati

Subito nascono solo la scheda (nome, cognome, email) e l'invito. Il resto resta cifrato in attesa e si
scrive quando la persona apre il link e sceglie la password, solo nei campi vuoti. Un consenso la cui
informativa è stata ritirata nel frattempo si salta. I dati mai confermati si cancellano dopo 30 giorni.

## Chi è la persona che si registra

| Caso | Cosa succede |
|---|---|
| Scheda con la stessa email e lo stesso codice fiscale | È la sua, anche se il nome è scritto in un altro modo |
| Scheda con la stessa email e lo stesso nome, senza codice fiscale | È la sua, e riceve il codice |
| Come sopra, ma con un codice importato «da verificare» | È la sua. Il codice da verificare resta: lo corregge la segreteria |
| Come sopra, ma con un'altra data di nascita (padre e figlio omonimi) | È un'altra persona: scheda nuova |
| Stessa email e stesso nome, ma un altro codice fiscale | È un'altra persona: scheda nuova |
| Codice fiscale di una scheda con un'altra email | Quella scheda non si tocca. Nasce una scheda nuova **senza** codice fiscale (è unico nell'ente), e la segreteria unisce il doppione |
| Email di un invito in attesa | Si rimanda l'invito a quella persona. I dati si tengono solo se il codice fiscale coincide o, se uno dei due manca, nome e cognome |
| Email di un account attivo, o scheda che ha già un account con un'altra email | Parte il link di accesso. Se la persona è la stessa, i dati restano in attesa e il portale chiede se aggiungerli; se è un'altra, non si salva niente |

La pagina risponde sempre allo stesso modo, quindi non rivela chi è già registrato.

**Decisione di Luca: un'email dà un solo accesso.** Il secondo genitore con la stessa email si aggiunge
come familiare dal portale del primo, o si registra con una sua email. C'è scritto sotto il campo email.

## Chi ha già un account

Branch `registrazione-account-attivo`. Prima i dati di chi aveva già un account si scartavano senza dirlo.

- **Riquadro in Panoramica**, al primo accesso con qualsiasi mezzo e finché non si decide: «Hai inviato
  dei dati con la registrazione del…: vuoi aggiungerli alla tua scheda?», con l'elenco di ciò che si
  aggiungerebbe (solo campi vuoti, campi personalizzati, consensi non ancora dati), Aggiungi e Scarta.
- **Perché si chiede**: chi conosce nome ed email di un altro può registrarsi al posto suo. Se fra la
  lettura e il clic arriva un'altra registrazione, non si scrive niente e si rivedono i dati nuovi.
- Un codice fiscale che è già di un'altra scheda non compare nell'elenco, perché non si può scrivere.
- Se non c'è niente da aggiungere il riquadro non compare; dopo 30 giorni i dati si cancellano.
- La pagina di registrazione alla fine non nomina più la password: i dati si aggiungono dopo aver
  aperto il link dell'email.

## Dati da completare

Nella Panoramica un avviso discreto dice a chi della famiglia manca qualcosa, con il collegamento per
completare. Contano i dati obbligatori del flusso di registrazione (per i figli non email e telefono), i
campi personalizzati obbligatori che la famiglia compila e i consensi obbligatori non dati. Solo per le
persone di cui chi accede può cambiare i dati.

## Differenze dalla specifica

- «Calcola» apre una finestra, perché il codice fiscale ora si chiede prima dei dati di nascita.
- Il titolo dello step non è ripetuto accanto a «Passo 2 di 3».
- I comuni suggeriti e il calcolo del codice fiscale senza accesso rispondono 404 se la registrazione è spenta.
- L'indirizzo si scrive tutto insieme, e solo se sulla scheda è vuoto.
- Se l'indirizzo è obbligatorio, provincia e paese restano facoltativi.
- Un campo spento o un tipo di consenso archiviato dopo il salvataggio sparisce da solo dalla pagina.

- I campi personalizzati obbligatori che il portale nasconde o mostra in sola lettura non entrano nel
  flusso predefinito: la pagina è pubblica e ne mostrerebbe nome e voci a chiunque. Si aggiungono a mano
  da Impostazioni → Registrazione.

## Revisione

Una revisione a parte ha trovato quattro punti importanti, tutti corretti: i campi interni nel flusso
predefinito, i codici «da verificare», gli omonimi con un'altra data di nascita, i consensi inviati da
altri (vedi sotto). Corretti anche tre minori: il link a chi ha l'account con un'altra email, un limite
di 200 caratteri ai testi, un rifiuto registrato dopo l'invio che vale più del consenso in attesa.

Corretti dopo: due registrazioni nello stesso istante con la stessa email nuova non danno più errore (la
seconda usa la scheda della prima), e l'avviso per uno step vuoto nell'editor è nella lingua di chi lo usa.

L'errore sotto un campo ora si toglie appena il campo cambia, senza premere «Avanti», anche se a scriverlo
è «Calcola».

## Da sapere

- Chi conosce nome ed email di un altro può inviare una registrazione al posto suo. Dati (solo nei campi
  vuoti) **e consensi** si salverebbero se il vero titolare aprisse quell'invito e scegliesse la
  password. La pagina dell'invito ora lo avvisa e gli dice dove controllarli.
- Le registrazioni sono al massimo 10 all'ora per indirizzo IP, contando anche quelle con errori.

## Migrazione

La `0121` è applicata al database di sviluppo `gestionale` (16/12/2026, con l'ok di Luca). Il backup di prima è
`storage/backup-dev/gestionale-2026-12-16-prima-della-registrazione.dump`.
