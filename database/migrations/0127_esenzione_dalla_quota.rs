//! L'esenzione dalla quota di un periodo coperto: il motivo e la delibera. Un periodo esente non ha
//! addebito né corso che comprende la quota. Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx
        .schema()
        .has_column("membership_period", "exempt_reason")
        .await?
    {
        tx.schema()
            .alter("membership_period", |table| {
                table.text("exempt_reason").nullable();
                table.text("exempt_ref").nullable();
                table.check(
                    "membership_period_exempt_check",
                    db::raw!(
                        "exempt_reason is null or (charge_id is null and enrollment_id is null)"
                    ),
                );
            })
            .await?;
    }
    Ok(())
}
