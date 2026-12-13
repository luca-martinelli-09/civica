//! Le query di `http::handlers::space_checkin_lists`.

use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::actions::data::checkin_lists::{CheckinList, lists_sql};
use crate::sql::Fetch as _;

/// Le liste d'ingresso dello spazio, con passati e attesi di oggi.
pub async fn list(locale: &str, space: Uuid) -> laravel::Result<Vec<CheckinList>> {
    // SQL: passati e attesi di oggi, col giorno nell'ora locale (`at time zone`)
    crate::sql::query_built(&format!(
        "{} where l.space_id = $2 order by l.code",
        lists_sql()
    ))
    .bind(locale)
    .bind(space)
    .all()
    .await
}

/// Il nome di una lista dello spazio con passaggi che non è fra i codici dati, se c'è.
pub async fn used_outside(space: Uuid, codes: Vec<&str>) -> laravel::Result<Option<String>> {
    db::table("checkin_list as l")
        .filter(col("l.space_id").eq(space) & col("l.code").is_not_in(codes))
        .filter(db::exists(
            db::table("checkin as c").filter(col("c.checkin_list_id").eq(col("l.id"))),
        ))
        .value("l.name")
        .await
}

/// Crea o aggiorna (nome, passaggio senza rete) la lista dello spazio con quel codice.
pub async fn upsert(
    space: Uuid,
    code: &str,
    name: &str,
    allow_offline: bool,
) -> laravel::Result<()> {
    db::table("checkin_list")
        .upsert(
            values! {
                space_id: space,
                code: code,
                name: name,
                allow_offline: allow_offline,
            },
            ["tenant_id", "space_id", "code"],
            ["name", "allow_offline"],
        )
        .await?;
    Ok(())
}
