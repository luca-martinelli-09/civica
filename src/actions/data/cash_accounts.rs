//! Le query di `http::handlers::cash_accounts`.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Conto con l'apertura in vigore: id, entità, tipo, nome, metodi, attivo, giorno e importo.
pub type AccountRow = (
    Uuid,
    Uuid,
    String,
    String,
    crate::sql::Jsonb<Vec<String>>,
    bool,
    Option<NaiveDate>,
    Option<i64>,
);

/// I conti con l'apertura in vigore al giorno dato, prima gli attivi.
pub async fn list(on: NaiveDate) -> laravel::Result<Vec<AccountRow>> {
    // SQL: colonna `methods` jsonb e apertura in vigore con un `lateral`
    crate::sql::query(
            "select a.id, a.legal_entity_id, a.kind, a.name, a.methods, a.active, o.opening_on, o.opening_cents
             from cash_account a
             left join lateral (select opening_on, opening_cents from cash_account_opening x
                                where x.cash_account_id = a.id and x.opening_on <= $1
                                order by opening_on desc limit 1) o on true
             order by a.active desc, a.kind, a.name",
        )
        .bind(on)
        .all()
        .await
}

/// Crea un conto; il suo id.
pub async fn create(
    legal_entity_id: Uuid,
    kind: &str,
    name: &str,
    methods: &[String],
    active: bool,
) -> laravel::Result<Uuid> {
    // SQL: colonna `methods` jsonb, che il query builder non lega
    crate::sql::query(
        "insert into cash_account (legal_entity_id, kind, name, methods, active) values ($1, $2, $3, $4, $5) returning id",
    )
    .bind(legal_entity_id)
    .bind(kind)
    .bind(name)
    .bind(serde_json::json!(methods))
    .bind(active)
    .scalar_one()
    .await
}

/// Modifica un conto; quante righe ha toccato.
pub async fn update(
    id: Uuid,
    kind: &str,
    name: &str,
    methods: &[String],
    active: bool,
) -> laravel::Result<u64> {
    // SQL: come sopra
    crate::sql::query(
        "update cash_account set kind = $2, name = $3, methods = $4, active = $5 where id = $1",
    )
    .bind(id)
    .bind(kind)
    .bind(name)
    .bind(serde_json::json!(methods))
    .bind(active)
    .exec()
    .await
}
