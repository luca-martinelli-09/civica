-- Toglie la funzionalità «Rete» da un database già creato: tabelle `platform.network` e
-- `platform.network_member`, e il permesso `network.manage` dai ruoli (un ruolo che lo tiene non si
-- salva più: il permesso è sconosciuto). Da eseguire come app_owner, con un backup e l'ok
-- dell'utente, dopo aver aggiornato il codice; applicato, si toglie.
-- Con FORCE RLS il proprietario non vede le righe e il trigger scriverebbe nell'audit: spenti e
-- rimessi nella stessa transazione.
begin;
alter table role_permission no force row level security;
alter table role_permission disable trigger audit;
delete from role_permission where permission = 'network.manage';
alter table role_permission enable trigger audit;
alter table role_permission force row level security;
drop table platform.network_member, platform.network;
commit;
