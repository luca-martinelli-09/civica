-- Ruoli del database di sviluppo (password solo per uso locale).
-- app_owner esegue le migrazioni (connessione `owner` di Laravel, OWNER_DATABASE_URL); app_user è il
-- ruolo dell'API e dei modelli (DATABASE_URL, la connessione predefinita), soggetto alla RLS.
create role app_owner login password 'app_owner';
create role app_user login password 'app_user';
grant create on database gestionale to app_owner;
alter schema public owner to app_owner;
-- il ripristino di un singolo ente spegne i trigger solo nella sua sessione (backup.rs)
grant set on parameter session_replication_role to app_owner;

-- Il database dei test (.env.testing): stessi ruoli, dati separati da quelli di sviluppo.
create database gestionale_test;
grant create on database gestionale_test to app_owner;
\c gestionale_test
alter schema public owner to app_owner;
