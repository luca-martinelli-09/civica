# Elenchi preimpostati in OData (16/12/2026)

Ramo `elenchi-odata`, unito in `integrazione`, senza push. Nessuna migrazione.

**Prima di riaprire `/esportazioni`: riavviare `ops/dev.sh`.** Le pagine usano un campo dell'API che
il programma rimasto acceso non conosce.

## Cosa cambia

- I 17 elenchi di `/esportazioni` sono richieste OData già scritte. Anteprima, Excel, CSV, PDF ed
  esportazioni salvate passano dallo stesso motore; il vecchio SQL degli elenchi non c'è più.
- **«Apri nel costruttore»** porta l'elenco aperto, con filtri, ricerca, colonne e ordine scelti,
  nell'esportazione personalizzata. Il menu «Esportazione personalizzata» ha tutti gli elenchi
  (prima cinque).
- Il costruttore ha in più: «Cerca nelle colonne», la condizione «da, o vuoto», i nomi al posto degli
  identificativi (ente, sezione, stagione…), le colonne calcolate con un nome qualunque e da spostare
  fra le altre.
- «Salva come esportazione» salva la richiesta: l'esportazione si riapre nel costruttore.
- Connettore MCP: `GET /lists` dà la richiesta pronta di ogni elenco (`q`), da passare a `query_data`.
  `/v1` non usava gli elenchi e resta com'era.

## Confronto fra vecchio e nuovo

Fatto su una copia locale di `gestionale`, poi cancellata, con righe inventate aggiunte solo in
`esempio-banda` ed `esempio-sport`. Ogni elenco è stato provato con i suoi filtri, uno alla volta e
combinati: colonne, righe, valori e ordine. Le colonne sono uguali ovunque.

| Elenco | esempio-banda: casi uguali, righe | banda-sona: casi uguali, righe |
|---|---|---|
| Persone | 1 su 1, 7 | tutti, 286 |
| Anagrafica | 1 su 1, 8 | tutti, 287 |
| Soci attivi | 2 su 2, 4 | 2 su 2, 262 |
| Libro soci | 1 su 1, 2 | tutti, 251 |
| Iscritti | 6 su 6, 6 | 12 su 12, 1407 |
| Tessere | 6 su 6, 13 | nessun ente di affiliazione |
| Prima nota | 33 su 33, 217 | 30 su 30, 8666 |
| Detrazioni | 6 su 6, 14 | 6 su 6, 22 |
| Incassi per sezione | 3 su 3, 6 | 3 su 3, 8 |
| Ricevute e fatture | 6 su 6, 52 | 6 su 6, 46 |
| Serie | 6 su 6, 16 | 6 su 6, 16 |
| Rapporti | 20 su 20, 82 | 20 su 20, 630 |
| Prenotazioni | 6 su 6, 9 | 3 su 3, 6 |
| RASD: tesserati | 5 su 5, 22 | 11 su 11, 0 |
| RASD: attività | 5 su 5, 4 | 11 su 11, 0 |
| RASD: collaboratori | 5 su 5, 28 | 11 su 11, 40 |
| Registro infortuni | 4 su 4, 15 | 4 su 4, 0 |

Le righe sono la somma dei casi. Anche `bandadisona`, `esempio-aps` ed `esempio-oratorio` sono uguali.
In `esempio-sport` due casi delle prenotazioni su 18 hanno le stesse righe, ma in ordine diverso fra
prenotazioni che cominciano alla stessa ora: l'ordine non era deciso nemmeno prima.

Tessere, RASD e infortuni su `banda-sona` non hanno dati: lì il confronto vale per i dati inventati.

## Differenze volute

- Prima nota «Origine», iscritti e prenotazioni «Stato»: il nome in italiano, non più il codice
  (`payment`, `active`). Nel confronto queste colonne sono escluse. Chi rilegge quei file con un
  programma deve aggiornarlo.
- Detrazioni e incassi per sezione: in Excel gli importi sono numeri.
- Libro soci «Ammissione»: testo, la data o il solo anno.
- Elenchi dei collaboratori ed esportazioni salvate: anche i campi personalizzati che chi scarica può
  leggere.
- Nome del file: elenco e data di oggi. Intestazioni sempre in italiano.
- Oltre 50 000 righe il file è un errore e non esce tagliato.
- L'ordine su una colonna che l'elenco non ha è un errore in tutti gli elenchi.
- Il registro infortuni si interroga anche dall'esportazione personalizzata e dal connettore, solo per
  chi ha `injury.manage`.

## Esportazioni salvate

In `gestionale` non ce n'è nessuna, in nessuno degli 8 enti: niente da convertire, database non
toccato e nessun backup necessario. Altrove:

```bash
ops/cargo.sh run -- exports:to-queries
```

Ciò che c'era resta in `filters.before`; l'SQL per tornare indietro, provato sulla copia, è in
`docs/laravel-migration.md`, «Gli elenchi pronti sono richieste OData». Una non convertita (per
esempio senza un filtro obbligatorio) resta com'era.

## Prove

- Test nuovi: ogni elenco con tutti i filtri e tutte le colonne; ogni elenco e ogni insieme del
  catalogo eseguiti dall'API; conversione delle salvate con lo stesso file prima e dopo.
- Nel browser, su `esempio-banda` ed `esempio-sport`: i 17 elenchi dalla pagina o dal menu al
  costruttore, stesse righe e colonne e nessun errore; salvataggio, Excel e PDF.
- Suite completa: 359 su 360. `offers::cinquanta_iscrizioni_su_cinque_posti` è caduto con il computer
  carico (una o più delle 50 iscrizioni insieme senza risposta) e da solo passa 3 volte su 3. Dopo le
  ultime novità di `integrazione` ripetuti solo i 46 test delle aree toccate: passano.

## Resta

- Risolto sul ramo `elenchi-area-esportazioni`: `/lists` è passato dall'area Anagrafica a Esportazioni,
  quindi il connettore e le chiavi con la sola «Esportazioni» leggono le richieste pronte.
- Tessere e Prenotazioni chiedono ente di affiliazione e spazio quando ce n'è più d'uno o nessuno:
  «Apri nel costruttore» compare dopo la scelta; dal menu si aprono senza quel filtro.
