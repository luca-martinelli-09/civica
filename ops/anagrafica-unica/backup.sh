#!/usr/bin/env bash
# Backup completo di un database prima di una fase dell'anagrafica unica
# (docs/superpowers/specs/2026-12-10-anagrafica-unica-design.md, «Migrazione dei dati esistenti»).
#
#   ops/anagrafica-unica/backup.sh <database> [cartella]
#
# Il dump lo fa il superutente `postgres` dentro il container del database: con FORCE RLS il
# proprietario delle tabelle vedrebbe solo le righe dell'ente della sessione, cioè nessuna.
# Il file va fuori dal repository (default ~/backup/gestionale) e si verifica rileggendone
# l'indice; il comando per ripristinarlo in una copia è stampato alla fine.
set -euo pipefail
db="${1:?database, es. gestionale}"
dir="${2:-$HOME/backup/gestionale}"
container="${DB_CONTAINER:-gestionale-asd-laravel-db-1}"
mkdir -p "$dir"
file="$dir/$db-$(date +%Y%m%d-%H%M%S).dump"
docker exec "$container" pg_dump -U postgres -Fc "$db" > "$file"
entries=$(docker exec -i "$container" pg_restore --list < "$file" | grep -vc '^;')
test "$entries" -gt 0
echo "backup: $file ($(du -h "$file" | cut -f1), $entries voci)"
echo "copia per le prove: docker exec $container createdb -U postgres ${db}_copia && docker exec -i $container pg_restore -U postgres -d ${db}_copia < $file"
