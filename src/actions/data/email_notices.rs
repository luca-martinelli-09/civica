//! Le query di `http::handlers::email_notices`.

use std::collections::HashMap;

use laravel::db::{self, col};

/// L'ultima versione dei modelli email dell'ente, per codice.
pub async fn versions() -> laravel::Result<HashMap<String, i32>> {
    Ok(db::table("document_template")
        .select(("code", col("version").max().alias("version")))
        .filter(col("kind").eq("email"))
        .group_by(["code"])
        .get::<(String, i32)>()
        .await?
        .into_iter()
        .collect())
}
