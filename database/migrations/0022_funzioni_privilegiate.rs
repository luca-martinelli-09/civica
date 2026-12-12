//! Le funzioni `security definer` girano coi diritti del proprietario e scavalcano la RLS: le
//! esegue solo `app_user`, non chiunque si colleghi (Postgres le dà a `public` quando le crea).
//! Si può rilanciare: `revoke` e `grant` già fatti non cambiano niente.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: privilegi sulle funzioni, che lo schema builder non fa
    tx.query(
        "revoke execute on function undo_operation, merge_person_refs, audit_forget_person,
             merge_organization_refs from public;
         grant execute on function undo_operation, merge_person_refs, audit_forget_person,
             merge_organization_refs to app_user;",
    )
    .unprepared()
    .await?;
    Ok(())
}
