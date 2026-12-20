//! Le richieste di revisione dei dati: la segreteria chiede a una persona, con un motivo, di
//! controllare i propri dati nel portale; la persona conferma e la richiesta si chiude. Al massimo
//! una aperta per persona; quelle confermate restano come storico. Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("data_review_request").await? {
        tx.schema()
            .create("data_review_request", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("data_review_request_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("person_id");
                table.text("reason");
                table
                    .uuid("created_by_account_id")
                    .nullable()
                    .default(db::raw!("app_setting_uuid('app.account_id')"));
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.timestamp("completed_at").nullable();
                table.uuid("completed_by_account_id").nullable();
                table.primary(["tenant_id", "id"]);
                table
                    .foreign(["tenant_id", "person_id"])
                    .references("person", ["tenant_id", "id"])
                    .name("data_review_request_tenant_id_person_id_fkey")
                    .cascade_on_delete();
                table.check(
                    "data_review_request_reason_check",
                    db::raw!("length(reason) between 1 and 1000 and reason = btrim(reason)"),
                );
                table.check(
                    "data_review_request_completed_check",
                    db::raw!("completed_by_account_id is null or completed_at is not null"),
                );
            })
            .await?;
    }
    // SQL: le FK verso l'account con `on delete set null (colonna)`, l'indice parziale (una sola
    // aperta per persona), RLS, audit e permessi di app_user come per ogni tabella dell'ente
    tx.query(
        r#"alter table data_review_request
             drop constraint if exists data_review_request_created_by_fkey,
             add constraint data_review_request_created_by_fkey foreign key (tenant_id, created_by_account_id)
                 references account (tenant_id, id) on delete set null (created_by_account_id),
             drop constraint if exists data_review_request_completed_by_fkey,
             add constraint data_review_request_completed_by_fkey foreign key (tenant_id, completed_by_account_id)
                 references account (tenant_id, id) on delete set null (completed_by_account_id);
         create unique index if not exists data_review_request_open_key
             on data_review_request (tenant_id, person_id) where completed_at is null;
         alter table data_review_request enable row level security;
         alter table data_review_request force row level security;
         drop policy if exists tenant_isolation on data_review_request;
         create policy tenant_isolation on data_review_request
             using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop trigger if exists audit on data_review_request;
         create trigger audit after insert or delete or update on data_review_request
             for each row execute function audit_row();
         grant select, insert, update, delete on data_review_request to app_user;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
