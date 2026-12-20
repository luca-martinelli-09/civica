#!/bin/sh
# Primo avvio del database di produzione (immagine postgres, /docker-entrypoint-initdb.d): i due utenti
# dell'applicazione con password distinte. Gira solo con la cartella dei dati vuota.
#   DB_OWNER (civica_owner)  possiede le tabelle e fa le migrazioni (OWNER_DATABASE_URL)
#   DB_USER  (civica)        l'utente dell'API, soggetto alla Row Level Security (DATABASE_URL)
set -eu
if [ "$DB_OWNER" = "$DB_USER" ] || [ "$DB_OWNER_PASSWORD" = "$POSTGRES_PASSWORD" ]; then
    echo "Il proprietario deve avere nome e password distinti" >&2
    exit 1
fi
psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" \
    -v db="$POSTGRES_DB" -v user="$DB_USER" -v owner="$DB_OWNER" <<'SQL'
\getenv owner_pw DB_OWNER_PASSWORD
\getenv pw POSTGRES_PASSWORD
create role :"owner" login password :'owner_pw';
create role :"user" login password :'pw';
-- le migrazioni danno i permessi ad app_user: un utente con un altro nome li eredita da lui
select :'user' <> 'app_user' as renamed \gset
\if :renamed
create role app_user nologin;
grant app_user to :"user";
\endif
grant create on database :"db" to :"owner";
alter schema public owner to :"owner";
-- il ripristino di un singolo ente spegne i trigger solo nella sua sessione (backup.rs)
grant set on parameter session_replication_role to :"owner";
-- il superutente, che salta la RLS, entra solo da dentro il container (socket), mai dalla rete
alter role postgres password null;
SQL
