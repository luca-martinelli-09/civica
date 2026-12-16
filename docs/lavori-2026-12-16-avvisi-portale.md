# Avvisi nell'area riservata e «in primo piano» (16/12/2026)

## Cosa c'è

- **Avvisi solo nell'area riservata**: in Avvisi › Nuovo avviso, «Dove: Solo area riservata». Non
  parte nessuna email; l'avviso compare nel portale alle persone interessate, dal giorno «Dal» al
  giorno «Al» compresi (vuoti = senza limite). Lo vede anche chi si iscrive dopo. Si modifica e si
  elimina.
- **Avvisi per email**: come prima. Una volta partiti cambiano solo il primo piano e il suo periodo, e
  restano nello storico.
- **In primo piano**: per gli avvisi (di entrambi i tipi), per le attività (Modifica offerta ›
  Iscrizioni) e per spazi ed eventi (impostazioni di prenotazione › Generale). Compaiono in cima alla
  home del portale; nel catalogo vanno prima, con l'etichetta.

## Scelte

- Il pubblico degli avvisi solo-portale si valuta a ogni lettura: niente `announcement_recipient`.
  «Persone» nello storico è il conteggio all'ultimo salvataggio, e può essere zero.
- Nel portale `featured` è già «in primo piano oggi»: il periodo lo controlla l'API, non la pagina.
- Attività e spazi non hanno un periodo: restano in primo piano finché ci si iscrive o si prenota.
- `featured` assente in `PUT /offers/{id}` e `PUT /spaces/{id}/booking-settings` non cambia niente:
  i client vecchi e il connettore MCP non lo azzerano. Va e viene con l'esportazione della
  configurazione.
- Se avvisi o catalogo non rispondono, la home si apre senza la sezione.

## Database

Migrazione `0120_avvisi_nel_portale`: solo colonne nuove coi valori predefiniti, rilanciabile.
Applicata a `gestionale` il 16/12/2026; copia di prima in
`storage/backup-dev/gestionale-2026-12-16-prima-degli-avvisi-portale.dump`.

## Come provarlo

Su un ente `esempio-*`: crea un avviso «Solo area riservata» per un'attività, accendi «In primo
piano», poi apri `/portale` con l'account di un iscritto o di un genitore. Test:
`tests/it/associazioni.rs` (`avviso_*`, `attivita_e_spazi_in_primo_piano`).
