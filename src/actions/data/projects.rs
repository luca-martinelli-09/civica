//! Le query di `http::handlers::projects`.

use uuid::Uuid;

use crate::actions::media::Collection;
use crate::sql::Fetch as _;

#[derive(sqlx::FromRow)]
pub struct SummaryRow {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub image_id: Option<Uuid>,
    pub archived: bool,
    pub open_count: i64,
    pub waiting_count: i64,
    pub overdue_count: i64,
}

/// I progetti attivi o archiviati, con i conteggi delle cose da fare e l'ultima immagine.
pub async fn summaries(archived: bool) -> laravel::Result<Vec<SummaryRow>> {
    // SQL: conteggi per categoria dello stato e scadenze in un solo passaggio
    crate::sql::query(
        "select p.id, p.name, p.description, p.color, p.icon, p.archived_at is not null as archived,
                (select m.id from media m where m.model_type = $2 and m.model_id = p.id
                   and m.collection = $3 order by m.created_at desc limit 1) as image_id,
                count(*) filter (where s.category = 'open') as open_count,
                count(*) filter (where s.category = 'waiting') as waiting_count,
                count(*) filter (where s.category <> 'closed' and t.due_on < (now() at time zone 'Europe/Rome')::date) as overdue_count
         from project p
         left join task t on t.project_id = p.id
         left join task_status s on s.id = t.status_id
         where (p.archived_at is not null) = $1
         group by p.tenant_id, p.id order by lower(p.name), p.id",
    )
    .bind(archived)
    .bind(Collection::ProjectAvatar.model_type())
    .bind(Collection::ProjectAvatar.name())
    .all::<SummaryRow>()
    .await
}
