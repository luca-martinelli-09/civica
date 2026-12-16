//! Avvisi solo nell'area riservata, con un periodo, e «in primo piano» per avvisi, attività e spazi
//! nella home del portale. Gli avvisi di prima restano per email. Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: `add column if not exists`
    tx.query(
        "alter table announcement
             add column if not exists send_email boolean not null default true,
             add column if not exists visible_from date,
             add column if not exists visible_until date,
             add column if not exists featured boolean not null default false,
             add column if not exists updated_at timestamp;
         alter table announcement drop constraint if exists announcement_visible_check;
         alter table announcement add constraint announcement_visible_check
             check (visible_until >= visible_from);
         alter table offer add column if not exists featured boolean not null default false;
         alter table space add column if not exists featured boolean not null default false;",
    )
    .unprepared()
    .await?;
    Ok(())
}
