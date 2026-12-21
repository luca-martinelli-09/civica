//! Il modello del riepilogo dell'iscrizione in PDF: un tipo di documento in più.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: il vincolo di controllo si sostituisce, lo schema builder non lo modifica
    tx.query(
        r#"alter table document_template drop constraint document_template_kind_check;
         alter table document_template add constraint document_template_kind_check
             check (kind in ('receipt', 'membership_card', 'ticket', 'letter', 'loan', 'certificate',
                             'tax_summary', 'enrollment_summary', 'layout', 'email_layout', 'email'));"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
