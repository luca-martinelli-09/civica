//! Consensi: i canali `online_external` (un modulo web fuori dal portale), `email` e `import` (da
//! un altro gestionale), il modulo firmato fra i documenti della persona (`document_id`) e una
//! nota. Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_column("consent", "document_id").await? {
        tx.schema()
            .alter("consent", |table| {
                table.uuid("document_id").nullable();
                table.text("note").nullable();
            })
            .await?;
    }
    // SQL: la FK che toglie solo il documento quando si cancella, l'indice della FK e il vincolo
    // del canale coi codici nuovi
    tx.query(
        r#"alter table consent drop constraint if exists consent_document_id_fkey;
         alter table consent add constraint consent_document_id_fkey foreign key (tenant_id, document_id)
             references person_document (tenant_id, id) on delete set null (document_id);
         create index if not exists consent_document_id_idx on consent (tenant_id, document_id);
         alter table consent drop constraint if exists consent_channel_check;
         alter table consent add constraint consent_channel_check
             check (channel in ('online', 'desk', 'paper', 'paper_import', 'online_external', 'email', 'import'));"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
