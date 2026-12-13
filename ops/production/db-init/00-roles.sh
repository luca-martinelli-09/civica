#!/bin/sh
# Primo avvio del database di produzione (immagine postgres, /docker-entrypoint-initdb.d): i due ruoli
# dell'applicazione con le password di .env. Gira solo con la cartella dei dati vuota.
#   app_owner  possiede le tabelle e fa le migrazioni (OWNER_DATABASE_URL)
#   app_user   il ruolo dell'API, soggetto alla Row Level Security (DATABASE_URL)
set -eu
: "${APP_OWNER_PASSWORD:?manca APP_OWNER_PASSWORD}"
: "${APP_USER_PASSWORD:?manca APP_USER_PASSWORD}"
psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" \
    -v owner_pw="$APP_OWNER_PASSWORD" -v user_pw="$APP_USER_PASSWORD" -v db="$POSTGRES_DB" <<'SQL'
create role app_owner login password :'owner_pw';
create role app_user login password :'user_pw';
grant create on database :"db" to app_owner;
alter schema public owner to app_owner;
-- il ripristino di un singolo ente spegne i trigger solo nella sua sessione (backup.rs)
grant set on parameter session_replication_role to app_owner;
SQL
