-- Allinea il database di sviluppo alla migrazione 0011: spazi, preventivi, modelli di documento e
-- codici di condotta si eliminano, festività e chiusure degli spazi si modificano. Solo permessi,
-- nessun dato. Da eseguire come app_owner, con un backup e l'ok dell'utente; applicato, si toglie.
begin;
grant delete on space, estimate, document_template, conduct_code to app_user;
grant update on holiday, space_closure to app_user;
commit;
