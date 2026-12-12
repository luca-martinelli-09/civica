//! Regole dei tutori di un minore: «basta un tutore», «uno con la dichiarazione dell'accordo
//! dell'altro» o «servono entrambi» sul tipo di rapporto (autorizzazioni) e sul tipo di tessera
//! (firme sulla domanda di ammissione, in `guardian_signature` con `subject_table =
//! 'membership_application'`). L'autorizzazione di un rapporto ricorda la dichiarazione.
//! Si può rilanciare: le colonne si aggiungono se mancano, i vincoli si ricreano.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx
        .schema()
        .has_column("relationship_type", "guardian_consent_rule")
        .await?
    {
        tx.schema()
            .alter("relationship_type", |table| {
                table.text("guardian_consent_rule").default("one");
                table.check(
                    "relationship_type_guardian_consent_rule_check",
                    db::raw!("guardian_consent_rule in ('one', 'one_with_declaration', 'both')"),
                );
            })
            .await?;
    }
    if !tx
        .schema()
        .has_column("membership_type", "guardian_signature_rule")
        .await?
    {
        tx.schema()
            .alter("membership_type", |table| {
                table.text("guardian_signature_rule").default("one");
                table.check(
                    "membership_type_guardian_signature_rule_check",
                    db::raw!("guardian_signature_rule in ('one', 'one_with_declaration', 'both')"),
                );
            })
            .await?;
    }
    if !tx
        .schema()
        .has_column("person_relationship_guardian_consent", "declaration")
        .await?
    {
        tx.schema()
            .alter("person_relationship_guardian_consent", |table| {
                // con un solo tutore: dichiara che l'altro è d'accordo
                table.boolean("declaration").default(false);
            })
            .await?;
    }
    // SQL: il vincolo di `guardian_signature` si ricrea con la domanda di ammissione
    tx.query(
        "alter table guardian_signature drop constraint if exists guardian_signature_subject_table_check;
         alter table guardian_signature add constraint guardian_signature_subject_table_check
             check (subject_table in ('enrollment', 'notice', 'issued_document', 'membership_application'));",
    )
    .unprepared()
    .await?;
    Ok(())
}
