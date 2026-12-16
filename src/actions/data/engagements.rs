//! Le query di `http::handlers::engagements`.

use uuid::Uuid;

use crate::actions::staff::{ENGAGEMENTS, Engagement};
use crate::pagination::{FilterChoice, PageQuery};
use crate::sql::Fetch as _;

/// L'ordine da `?sort=`, sempre chiuso dall'`id`; uno che non c'è è `None`.
pub fn ordering(sort: Option<&str>) -> Option<&'static str> {
    Some(match sort.unwrap_or_default() {
        "" => {
            "x.valid_to is not null and x.valid_to < (now() at time zone 'Europe/Rome')::date, lower(x.person_name), x.valid_from desc, x.id"
        }
        "person" => "lower(x.person_name), x.valid_from desc, x.id",
        "-person" => "lower(x.person_name) desc, x.valid_from desc, x.id",
        "role" => "lower(x.role_label), lower(x.person_name), x.id",
        "-role" => "lower(x.role_label) desc, lower(x.person_name), x.id",
        "from" => "x.valid_from, x.id",
        "-from" => "x.valid_from desc, x.id",
        _ => return None,
    })
}

/// I filtri dell'elenco degli incarichi; i testi vuoti sono già `None`.
pub struct EngagementFilters<'a> {
    pub person_id: Option<Uuid>,
    pub relation: Option<String>,
    pub role: Option<String>,
    pub letter: Option<String>,
    pub classification: Option<String>,
    pub section_id: Option<Uuid>,
    pub q: Option<&'a str>,
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: Engagement,
    total: i64,
}

/// Gli incarichi della pagina, filtrati e ordinati (`order` da `ordering`), con il totale.
pub async fn list(
    locale: &str,
    order: &str,
    f: &EngagementFilters<'_>,
    page: &PageQuery,
) -> laravel::Result<(Vec<Engagement>, i64)> {
    // SQL: `ENGAGEMENTS` con filtri facoltativi, conteggio a finestra, ordine da un elenco fisso
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query_built(&format!(
        "select x.*, count(*) over () as total from ({ENGAGEMENTS}) x
         where ($2::uuid is null or x.person_id = $2)
           and ($3::text is null or $3 = case when x.valid_to < (now() at time zone 'Europe/Rome')::date
                                              then 'ended' else 'current' end)
           and ($4::text is null or x.role = $4)
           and ($5::text is null or $5 = case when x.letter_acknowledged_at is not null then 'read'
                                              when x.letter_document_id is not null then 'sent' else 'todo' end)
           and ($6::text is null or x.classification = $6)
           and ($7::uuid is null or x.section_id = $7)
           and concat_ws(' ', x.person_name, x.role_label) ilike all($8::text[])
         order by {order}
         limit $9 offset $10"
    ))
    .bind(locale)
    .bind(f.person_id)
    .bind(&f.relation)
    .bind(&f.role)
    .bind(&f.letter)
    .bind(&f.classification)
    .bind(f.section_id)
    .bind(crate::actions::persons::search_words(f.q))
    .bind(limit)
    .bind(offset)
        },
        |r: &Counted| r.total,
    )
    .await?;
    Ok((rows.into_iter().map(|r| r.row).collect(), total))
}

/// Le unità distinte degli incarichi, col nome nella lingua dell'ente.
pub async fn sections(locale: &str) -> laravel::Result<Vec<FilterChoice>> {
    // SQL: le unità distinte degli incarichi, col nome nella lingua dell'ente
    crate::sql::query(
        "select distinct u.id, coalesce(u.name_i18n ->> $1, u.name_i18n ->> 'it') as name
         from engagement g join section u on u.tenant_id = g.tenant_id and u.id = g.section_id
         order by name, u.id",
    )
    .bind(locale)
    .all()
    .await
}

/// Un incarico, coi nomi nella lingua dell'ente.
pub async fn find(locale: &str, id: Uuid) -> laravel::Result<Option<Engagement>> {
    // SQL: `ENGAGEMENTS` per un id
    crate::sql::query_built(&format!(
        "select x.* from ({ENGAGEMENTS}) x where x.id = $2"
    ))
    .bind(locale)
    .bind(id)
    .optional()
    .await
}

/// I compensi dell'incarico già in una distinta.
pub async fn paid_compensations(id: Uuid) -> laravel::Result<i64> {
    // SQL: conteggio dei compensi pagati dell'incarico
    crate::sql::query(
        "select count(*) from compensation where engagement_id = $1 and payout_batch_id is not null",
    )
    .bind(id)
    .scalar_one()
    .await
}

/// Toglie l'incarico e i suoi compensi non pagati; la lettera emessa resta nell'archivio.
pub async fn delete(id: Uuid) -> laravel::Result<u64> {
    // SQL: prima i compensi (chiave esterna), poi l'incarico
    crate::sql::query(
        "delete from compensation where engagement_id = $1 and payout_batch_id is null",
    )
    .bind(id)
    .exec()
    .await?;
    crate::sql::query("delete from engagement where id = $1")
        .bind(id)
        .exec()
        .await
}
