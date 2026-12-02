-- 0014_permessi_laravel.sql — Le tabelle di Laravel (code e cache) le usa l'API come app_user:
-- non hanno `tenant_id` né RLS (un job porta il suo ente nel payload e lo ripristina).
grant select, insert, update, delete on jobs, failed_jobs, job_batches, job_batch_jobs, cache, cache_locks to app_user;
grant usage, select on all sequences in schema public to app_user;
