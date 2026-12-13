# Script per il database di sviluppo `gestionale`, da applicare all'unione dei branch

Il database `gestionale` contiene dati reali: ogni script si lancia solo con l'ok dell'utente,
dopo un backup (`ops/anagrafica-unica/backup.sh gestionale <cartella>`), nell'ordine qui sotto e
con le API che girano sul codice che conosce le colonne nuove. Ogni script è idempotente e non
registra la migrazione: dopo, `ops/cargo.sh run -- migrate --force --database owner` rilancia le
migrazioni (anch'esse idempotenti) e le registra.

    docker exec -i gestionale-asd-laravel-db-1 psql -q -U app_owner -d gestionale -v ON_ERROR_STOP=1 < ops/<script>

| # | Script | Migrazione | Cosa fa | Stato su `gestionale` |
|---|---|---|---|---|
| 1 | `dev-db-party-fields.sql` | 0016_campi_per_entrambe | gruppi di campi validi per persone e organizzazioni | applicato l'11/12/2026 |
| 2 | `dev-db-party-notes.sql` | 0017_note_del_soggetto | note anche per le organizzazioni (`organization_id`, `party_id`) | da applicare |
| 3 | `dev-db-invoice-drafts.sql` | 0018_bozze_delle_fatture | fatture in bozza (`invoice_draft`), senza numero fino all'emissione | da applicare |
| 4 | `dev-db-document-emails.sql` | 0019_invii_dei_documenti | invii per email di fatture, note di credito e preventivi (`document_email`) | da applicare |

## Revisione del backend (branch `revisione-backend`)

- Migrazione `0100_indici_delle_chiavi_esterne` (192 indici `(tenant_id, colonna)` sulle chiavi
  esterne): **applicata a `gestionale` il 13/12/2026**, dopo il backup
  `~/backup/gestionale/gestionale-20261213-145645.dump` (letto con `pg_restore -l`).
- Liste predefinite degli enti creati prima della revisione (canali dei contatti, ruoli dello
  staff, cariche, liste dell'inventario, stati delle cose da fare, tipi di pratica, modelli dei
  documenti): oggi nascono con l'ente e non più alla prima lettura. Sul database di sviluppo
  mancano per `ente-a`, `ente-b` e in parte `esempio-oratorio`. Il comando è idempotente
  (`on conflict do nothing`), ma scrive dati: **da lanciare con l'ok dell'utente e un backup**,
  con le API ferme o sul codice di `revisione-backend`:

      ops/cargo.sh run -- tenants:defaults
