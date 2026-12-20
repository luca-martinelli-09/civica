# Date modificabili — 20/12/2026

Richiesta di Luca: poter correggere le date dove servono (iscrizioni, rate, tutele, maestri,
storico dei soci) e collegare la quota al corso che la comprende, sia per chi registra a mano
dati arrivati dopo sia per portare lo storico della banda con le date originali.

## Cosa fa

- **Iscrizione** — allo sportello un giorno passato (`enrolled_on` in `POST /offers/{offer}/enrollments`,
  non per il canale online né nel futuro): iscrizione, attivazione, scadenze delle rate e anno
  fiscale lo seguono. Dopo, `PUT /enrollments/{enrollment}/date` (permesso `enrollment.write`):
  cambia solo il giorno, le rate restano. `notify: false` non manda il riepilogo con le rate a chi
  paga (per un'iscrizione già pagata registrata dopo).
- **Rate** — `PUT /installments/{installment}/due-date` (permesso dei pagamenti); nella card dei
  pagamenti «Cambia le scadenze», una data per rata attiva.
- **Tutele** — `valid_from` facoltativo in creazione e modifica (assente: oggi, o quella di prima).
- **Maestro** — `valid_from` nell'assegnazione del solo insegnante (assente: la prima lezione o oggi).
- **Quota compresa nel corso** — `enrollment_id` in `PUT /memberships/{m}/periods/{p}`: iscrizione
  della stessa persona, non ritirata; il periodo può avere anche l'addebito dell'iscrizione.
- **Storico degli stati del socio** — `POST/PUT/DELETE /memberships/{m}/status-changes[/{id}]`
  (permesso `membership.set_status`): giorno, stato di prima e di dopo (tra quelli dell'entità),
  motivo, delibera. Lo stato attuale non si ricalcola. La migrazione `0141` mette l'audit anche su
  modifiche ed eliminazioni di `membership_status_change`.

## Prove

- Test `tests/it/editable_dates.rs`: date, rifiuti (futuro, online, iscrizione di un altro), 404,
  niente riepilogo con `notify: false`, storico con validazione.
- CI in locale: fmt, clippy, tutti i test, contratto OpenAPI, build, lint, check, i18n, unit.
- Schermate su `esempio-banda` in `storage/screenshots/2026-12-20-date-modificabili/`. Trovato e
  corretto lì: il dialogo delle scadenze andava in errore all'apertura (valore della data non
  ancora caricato). Manca la schermata del periodo collegato al corso (nell'ente d'esempio nessun
  socio ha un'iscrizione).
