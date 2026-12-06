use std::process::ExitCode;

/// Senza argomenti serve l'API (con il worker nei suoi tick); con un nome esegue quel comando:
/// `migrate`, `db:seed dev`, `db:seed examples`, `openapi`, `operator-add`, `tenant-backup`,
/// `tenant-restore`, `backup-all`, `route:list`…
fn main() -> ExitCode {
    let application = app::configure().create();
    // le chiamate dentro il processo (tool MCP, seeder `examples`) passano dal router di Laravel
    application.swap(app::routes::InProcess(application.clone().into_router()));
    application.run()
}
