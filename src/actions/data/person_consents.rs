//! Le query di `http::handlers::person_consents`.

use chrono::{DateTime, NaiveDate, Utc};
use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ConsentAct {
    pub id: Uuid,
    pub notice_id: Uuid,
    #[serde(skip)]
    pub legal_entity_id: Uuid,
    #[serde(skip)]
    pub kind: String,
    pub version: String,
    pub granted: bool,
    /// Il tutore; assente = l'interessato.
    pub given_by_person_id: Option<Uuid>,
    pub given_by_name: Option<String>,
    pub declaration: bool,
    /// `desk`, `paper` (modulo firmato), `online` (dal portale), `paper_import`,
    /// `online_external`, `email`, `import`.
    pub channel: String,
    /// Il giorno della firma: l'ordine dello storico.
    pub given_on: NaiveDate,
    /// Il modulo firmato, fra i documenti della persona: si apre da `GET /documents/{document}/file`.
    pub document_id: Option<Uuid>,
    pub document_file_name: Option<String>,
    pub note: Option<String>,
    /// Quando l'atto è stato inserito.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub recorded_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
pub struct CurrentNotice {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub kind: String,
    pub version: String,
    pub title: String,
    pub self_consent_age: Option<i16>,
    pub guardian_signature_rule: String,
}

/// L'informativa in vigore di ogni ente e tipo, nella lingua della persona se c'è.
pub async fn current_notices(id: Uuid) -> laravel::Result<Vec<CurrentNotice>> {
    // SQL: `distinct on` per l'informativa in vigore di ogni tipo, nella lingua della persona se c'è
    crate::sql::query(
        "select distinct on (n.legal_entity_id, n.kind)
                n.id, n.legal_entity_id, n.kind, n.version, n.title, n.self_consent_age, n.guardian_signature_rule
         from notice n, person p
         where p.id = $1 and n.published_at is not null and n.retired_at is null
         order by n.legal_entity_id, n.kind, (n.locale = coalesce(p.preferred_locale, 'it')) desc, n.locale",
    )
    .bind(id).all()
    .await
}

/// Tutti gli atti di consenso della persona, dal più vecchio per giorno della firma.
pub async fn acts(id: Uuid) -> laravel::Result<Vec<ConsentAct>> {
    // SQL: letta nella struttura del contratto, con le date di chrono che il query builder non decodifica
    crate::sql::query(
        "select c.id, c.notice_id, n.legal_entity_id, n.kind, n.version, c.granted, c.given_by_person_id,
                g.first_name || ' ' || g.last_name as given_by_name, c.declaration, c.channel, c.given_on,
                c.document_id, (select m.file_name from media m where m.model_type = $2 and m.model_id = c.document_id
                                and m.collection = $3 order by m.created_at desc limit 1) as document_file_name,
                c.note, c.recorded_at
         from consent c
         join notice n on n.tenant_id = c.tenant_id and n.id = c.notice_id
         left join person g on g.tenant_id = c.tenant_id and g.id = c.given_by_person_id
         where c.person_id = $1 order by c.given_on, c.recorded_at, c.id",
    )
    .bind(id)
    .bind(crate::actions::media::Collection::DocumentFile.model_type())
    .bind(crate::actions::media::Collection::DocumentFile.name())
    .all()
    .await
}

/// I tutori della persona che possono firmare oggi, con il nome, in ordine di cognome.
pub async fn guardians(id: Uuid) -> laravel::Result<Vec<(Uuid, String)>> {
    db::table("guardianship as t")
        .join(
            "person as g",
            col("g.tenant_id").eq(col("t.tenant_id")) & col("g.id").eq(col("t.guardian_id")),
        )
        .select(["g.id"])
        .add_select([db::raw!("g.first_name || ' ' || g.last_name").alias("name")])
        .filter(col("t.ward_id").eq(id) & col("t.can_sign").eq(true))
        .filter(db::raw!(
            "t.valid_from <= (now() at time zone 'Europe/Rome')::date and (t.valid_to is null or t.valid_to >= (now() at time zone 'Europe/Rome')::date)"
        ))
        .order_by("g.last_name")
        .order_by("g.first_name")
        .get()
        .await
}
