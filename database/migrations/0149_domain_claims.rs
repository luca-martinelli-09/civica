//! Più enti possono chiedere lo stesso dominio: lo prende il primo che prova il record TXT, e la
//! richiesta di uno non cancella quella di un altro. Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: `if exists`, e un indice unico parziale che lo schema builder non ha
    tx.query(
        "alter table platform.tenant_domain drop constraint if exists tenant_domain_pkey",
    )
    .statement()
    .await?;
    tx.query(
        "alter table platform.tenant_domain
             add constraint tenant_domain_pkey primary key (host, tenant_id)",
    )
    .statement()
    .await?;
    tx.query(
        "create unique index if not exists tenant_domain_active
             on platform.tenant_domain (host) where status = 'active'",
    )
    .statement()
    .await?;
    Ok(())
}
