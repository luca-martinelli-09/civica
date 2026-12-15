//! Prefisso delle fatture per entità giuridica, come quello delle ricevute (0110): è la serie di
//! `document_counter` e `fiscal_document`, con la sua numerazione.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: vincolo su espressione regolare; `if not exists` per poterla rilanciare. Al più 8
    // caratteri: con anno e numero la fattura elettronica ne ammette 20 in tutto («Numero»).
    tx.query(
        r#"alter table legal_entity add column if not exists invoice_prefix text not null default '';
         alter table legal_entity drop constraint if exists legal_entity_invoice_prefix_check;
         alter table legal_entity add constraint legal_entity_invoice_prefix_check
             check (invoice_prefix ~ '^([A-Z0-9][A-Z0-9-]{0,7})?$');"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
