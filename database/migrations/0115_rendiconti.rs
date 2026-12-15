//! Ciò che un rendiconto ha in più dei movimenti: testi, importi scritti a mano e voci scelte, per
//! il rendiconto per cassa (modello D), quello del 5 per mille e quelli delle raccolte fondi.
//! Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("financial_statement").await? {
        tx.schema()
            .create("financial_statement", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("financial_statement_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("legal_entity_id");
                // `cash` (modello D), `five_per_thousand`, `fundraising`
                table.text("kind");
                // l'esercizio, o l'anno finanziario del 5 per mille; assente per una raccolta fondi
                table.small_integer("year").nullable();
                table.uuid("cost_center_id").nullable();
                table.jsonb("data");
                table
                    .timestamp("updated_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "id"]);
                table
                    .foreign(["tenant_id", "legal_entity_id"])
                    .references("legal_entity", ["tenant_id", "id"])
                    .name("financial_statement_legal_entity_fkey");
                table
                    .foreign(["tenant_id", "cost_center_id"])
                    .references("cost_center", ["tenant_id", "id"])
                    .name("financial_statement_cost_center_fkey")
                    .cascade_on_delete();
                table
                    .index(["tenant_id", "cost_center_id"])
                    .name("financial_statement_cost_center");
            })
            .await?;
    }
    // SQL: indice unico `nulls not distinct`, vincoli rilanciabili, RLS, trigger d'audit e permessi
    // di app_user come per ogni tabella dell'ente
    tx.query(
        r#"create unique index if not exists financial_statement_key on financial_statement
             (tenant_id, legal_entity_id, kind, year, cost_center_id) nulls not distinct;
         alter table financial_statement drop constraint if exists financial_statement_kind_check;
         alter table financial_statement add constraint financial_statement_kind_check
             check (case kind when 'fundraising' then cost_center_id is not null and year is null
                              when 'cash' then cost_center_id is null and year is not null
                              when 'five_per_thousand' then cost_center_id is null and year is not null
                              else false end);
         alter table financial_statement enable row level security;
         alter table financial_statement force row level security;
         drop policy if exists tenant_isolation on financial_statement;
         create policy tenant_isolation on financial_statement
             using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop trigger if exists audit on financial_statement;
         create trigger audit after insert or delete or update on financial_statement
             for each row execute function audit_row();
         grant select, insert, update, delete on financial_statement to app_user;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}
