//! Le query di `http::handlers::occurrences`.

use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::actions::register::{ENROLLED, OccurrenceRow, ROWS};
use crate::models::Enrollment;
use crate::pagination::{FilterChoice, PageQuery, empty_filters};
use crate::sql::Fetch as _;
use crate::support::time::to_utc;

/// Le occorrenze del periodo che si vedono (tutte senza `sections`, o quelle delle sezioni date, le proprie come insegnante con
/// `mine`), di un'offerta se data, per ora e offerta.
pub async fn list(
    locale: &str,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    offer_id: Option<Uuid>,
    mine: bool,
    person: Uuid,
    sections: Option<Vec<Uuid>>,
) -> laravel::Result<Vec<OccurrenceRow>> {
    // SQL: le righe del registro (`ROWS`), come sopra
    crate::sql::query_built(&format!(
        "{ROWS} where o.starts_at < $3 and o.ends_at > $2 and ($4::uuid is null or o.offer_id = $4)
                  and (($5 and o.staff_person_id = $6) or (not $5 and ($7::uuid[] is null or o.staff_person_id = $6
                       or o.offer_id in (select id from offer where section_id = any($7)))))
         order by o.starts_at, offer_name"
    ))
    .bind(locale)
    .bind(from)
    .bind(to)
    .bind(offer_id)
    .bind(mine)
    .bind(person)
    .bind(sections.clone())
    .all()
    .await
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PagedQuery {
    #[param(value_type = DateTime<Utc>)]
    pub from: laravel::time::Timestamp,
    #[param(value_type = DateTime<Utc>)]
    pub to: laravel::time::Timestamp,
    /// Solo le mie, come insegnante.
    #[default]
    pub mine: bool,
    #[param(nullable)]
    pub offer_id: Option<Uuid>,
    /// Solo di chi insegna.
    #[param(nullable)]
    pub staff_person_id: Option<Uuid>,
    /// Solo le registrate (o solo quelle da registrare).
    #[param(nullable)]
    pub recorded: Option<bool>,
    /// Filtri chiesti vuoti, coi nomi separati da virgola: `staff_person_id` (senza insegnante).
    #[param(nullable)]
    pub empty: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: OccurrenceRow,
    total: i64,
}

/// Le occorrenze del periodo che si vedono, prima degli altri filtri (`$2`–`$6`).
fn visible() -> String {
    // le occorrenze del periodo che si vedono, prima degli altri filtri (`$2`–`$6`)
    format!(
        "{ROWS} where o.starts_at < $3 and o.ends_at > $2
                  and (($4 and o.staff_person_id = $5) or (not $4 and ($6::uuid[] is null or o.staff_person_id = $5
                       or o.offer_id in (select id from offer where section_id = any($6)))))"
    )
}

/// Una pagina delle occorrenze visibili del periodo coi filtri, col numero di tutte.
pub async fn page(
    q: &PagedQuery,
    page: &PageQuery,
    locale: &str,
    person: Uuid,
    sections: Option<Vec<Uuid>>,
) -> laravel::Result<(Vec<OccurrenceRow>, i64)> {
    let visible = visible();
    let (from, to) = (to_utc(q.from), to_utc(q.to));
    let empty = empty_filters(q.empty.as_deref(), &["staff_person_id"])?;
    // SQL: le righe del registro (`ROWS`) filtrate, con il conteggio a finestra
    let (rows, total) = page
        .fetch(
            |limit, offset| {
                crate::sql::query_built(&format!(
                    "select x.*, count(*) over () as total from ({visible}) x
         where ($7::uuid is null or x.offer_id = $7)
           and ($8::uuid is null or x.staff_person_id = $8)
           and ($9::bool is null or $9 = (x.state is not null))
           and ('staff_person_id' <> all($12::text[]) or x.staff_person_id is null)
         order by x.starts_at, x.offer_name, x.id
         limit $10 offset $11"
                ))
                .bind(locale)
                .bind(from)
                .bind(to)
                .bind(q.mine)
                .bind(person)
                .bind(sections.clone())
                .bind(q.offer_id)
                .bind(q.staff_person_id)
                .bind(q.recorded)
                .bind(limit)
                .bind(offset)
                .bind(empty.clone())
            },
            |r: &Counted| r.total,
        )
        .await?;
    Ok((rows.into_iter().map(|r| r.row).collect(), total))
}

/// Le offerte e gli insegnanti distinti delle occorrenze visibili del periodo, per nome.
pub async fn filter_choices(
    q: &PagedQuery,
    locale: &str,
    person: Uuid,
    sections: Option<Vec<Uuid>>,
) -> laravel::Result<(Vec<FilterChoice>, Vec<FilterChoice>)> {
    let visible = visible();
    let (from, to) = (to_utc(q.from), to_utc(q.to));
    // SQL: offerte e insegnanti distinti delle occorrenze visibili del periodo
    let choices = |id: &str, name: &str| {
        format!(
            "select distinct x.{id} as id, x.{name} as name from ({visible}) x
             where x.{id} is not null and x.{name} is not null order by name, id"
        )
    };
    let mut lists = Vec::with_capacity(2);
    for (id, name) in [
        ("offer_id", "offer_name"),
        ("staff_person_id", "staff_name"),
    ] {
        let list: Vec<FilterChoice> = crate::sql::query_built(&choices(id, name))
            .bind(locale)
            .bind(from)
            .bind(to)
            .bind(q.mine)
            .bind(person)
            .bind(sections.clone())
            .all()
            .await?;
        lists.push(list);
    }
    let teachers = lists.pop().unwrap_or_default();
    let offers = lists.pop().unwrap_or_default();
    Ok((offers, teachers))
}

/// Una riga del registro.
pub async fn find(locale: &str, id: Uuid) -> laravel::Result<OccurrenceRow> {
    // SQL: le righe del registro (`ROWS`)
    crate::sql::query_built(&format!("{ROWS} where o.id = $2"))
        .bind(locale)
        .bind(id)
        .one()
        .await
}

/// Se l'occorrenza ha presenze registrate.
pub async fn has_attendance(id: Uuid) -> laravel::Result<bool> {
    db::table("attendance")
        .filter(col("occurrence_id").eq(id))
        .exists()
        .await
}

/// Toglie le presenze dell'occorrenza.
pub async fn clear_attendance(id: Uuid) -> laravel::Result<()> {
    db::table("attendance")
        .filter(col("occurrence_id").eq(id))
        .delete()
        .await?;
    Ok(())
}

/// Registra la presenza di una persona all'occorrenza.
pub async fn add_attendance(
    id: Uuid,
    person: Uuid,
    status: &str,
    note: Option<&str>,
) -> laravel::Result<()> {
    db::table("attendance")
        .insert(values! {
            occurrence_id: id,
            person_id: person,
            status: status,
            note: note,
        })
        .await?;
    Ok(())
}

/// Un diritto al recupero a ogni iscritto dell'occorrenza (riapre quelli annullati).
pub async fn grant_recoveries(id: Uuid) -> laravel::Result<()> {
    // SQL: CTE (`ENROLLED`) e upsert con una `where` (torna aperto solo un diritto annullato)
    crate::sql::query_built(&format!(
        "{ENROLLED}
             insert into recovery_credit (enrollment_id, source_occurrence_id, reason)
             select enrollment_id, $1, 'cancelled_by_staff' from enrolled
             on conflict (tenant_id, source_occurrence_id, enrollment_id)
                 do update set status = 'open' where recovery_credit.status = 'void'"
    ))
    .bind(id)
    .bind(Enrollment::ATTENDING.to_vec())
    .exec()
    .await?;
    Ok(())
}
