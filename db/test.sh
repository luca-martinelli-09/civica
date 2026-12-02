#!/usr/bin/env bash
# Applica le migrazioni su un PostgreSQL 18 usa-e-getta (Docker) ed esegue i test SQL come app_user.
set -euo pipefail
cd "$(dirname "$0")"

name="gestionale-asd-test-$$"
docker run -d --rm --name "$name" -e POSTGRES_PASSWORD=test postgres:18-alpine >/dev/null
trap 'docker stop "$name" >/dev/null' EXIT
# -h 127.0.0.1: il server temporaneo dell'init ascolta solo sul socket, così si aspetta quello definitivo
until docker exec "$name" pg_isready -q -h 127.0.0.1 -U postgres; do sleep 0.5; done

su() { docker exec -i "$name" psql -U postgres -d postgres -v ON_ERROR_STOP=1 -q "$@"; }

su <<'SQL'
create role app_owner;
create role app_user login;
grant create on database postgres to app_owner;
alter schema public owner to app_owner;
SQL

for f in ../database/migrations/*.sql; do
    # i permessi sulle tabelle di code e cache, che crea Laravel con le sue macro (0012, 0013)
    [[ $f == *0014_permessi_laravel.sql ]] && continue
    echo "migrazione $f"
    { echo 'set role app_owner;'; cat "$f"; } | su
done

su <<'SQL'
insert into platform.tenant (id, slug, name) values
    ('00000000-0000-7000-8000-00000000000a', 'ente-a', 'Ente A'),
    ('00000000-0000-7000-8000-00000000000b', 'ente-b', 'Ente B');
SQL

for f in tests/*.sql; do
    echo "test $f"
    docker exec -i "$name" psql -U app_user -d postgres -v ON_ERROR_STOP=1 < "$f"
done
