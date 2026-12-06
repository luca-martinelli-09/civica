#!/usr/bin/env bash
# Ricrea il database `gestionale_schema` come `gestionale_test`, vi applica le migrazioni e stampa
# su stdout lo schema (pg_dump --schema-only) senza commenti, righe vuote e righe \restrict, nello
# stesso ordine. Serve a confrontare lo schema prima e dopo la riscrittura delle migrazioni:
#   ops/schema-dump.sh > /tmp/dopo.sql && diff baseline.sql /tmp/dopo.sql
# Tutto il resto (avanzamento, errori) va su stderr. Il database di sviluppo non si tocca.
set -euo pipefail
cd "$(dirname "$0")/.."

db=gestionale_schema
env_file=$(mktemp)
trap 'rm -f "$env_file"' EXIT
# l'ambiente dei test, col solo nome del database cambiato (URL dell'API e del proprietario)
sed -E "s#^((OWNER_)?DATABASE_URL=.*)/gestionale_test\$#\1/$db#" .env.testing > "$env_file"
owner_url=$(sed -n 's/^OWNER_DATABASE_URL=//p' "$env_file")
case $owner_url in */$db) ;; *) echo "OWNER_DATABASE_URL di .env.testing non punta a gestionale_test" >&2; exit 1 ;; esac

# superutente del PostgreSQL di sviluppo (compose.yaml): stesso host e porta del proprietario
server=${owner_url#*@}; server=${server%%/*}
admin_url=${ADMIN_DATABASE_URL:-postgres://postgres:postgres@$server/postgres}

echo "ricreo $db" >&2
psql "$admin_url" -v ON_ERROR_STOP=1 -q >&2 <<SQL
drop database if exists $db with (force);
create database $db;
grant create on database $db to app_owner;
SQL
psql "${admin_url%/postgres}/$db" -v ON_ERROR_STOP=1 -q >&2 -c 'alter schema public owner to app_owner'

echo "migro $db" >&2
ENV_FILE="$env_file" ops/cargo.sh run -q -- migrate --force --database owner >&2

echo "scarico lo schema" >&2
pg_dump --schema-only "$owner_url" | grep -Ev '^(--|\\restrict |\\unrestrict |[[:space:]]*$)'
