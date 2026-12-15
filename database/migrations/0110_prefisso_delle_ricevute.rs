//! Prefisso delle ricevute per entità giuridica: diventa la serie dei documenti (`series` di
//! `document_counter` e `fiscal_document`), con la sua numerazione, così le ricevute del sito non
//! si scontrano con quelle fatte altrove. `document_label` è il numero come si mostra.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: colonna col vincolo su espressione regolare e funzione; `if not exists` e
    // `create or replace` per poterla rilanciare. Il prefisso è in maiuscolo: la serie `fe` delle
    // note di credito elettroniche resta distinta.
    tx.query(
        r#"alter table legal_entity add column if not exists receipt_prefix text not null default '';
         alter table legal_entity drop constraint if exists legal_entity_receipt_prefix_check;
         alter table legal_entity add constraint legal_entity_receipt_prefix_check
             check (receipt_prefix ~ '^([A-Z0-9][A-Z0-9-]{0,9})?$');
         create or replace function document_label(p_series text, p_year integer, p_number integer) returns text
             language sql immutable
             as $$
         select case when p_series in ('', 'fe') then '' else p_series || '-' end
             || p_year || '/' || lpad(p_number::text, greatest(4, length(p_number::text)), '0')
         $$;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
