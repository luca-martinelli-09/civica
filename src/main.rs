use std::process::ExitCode;

/// Senza argomenti serve l'API (con il worker nei suoi tick); con un nome esegue quel comando:
/// `migrate`, `seed-dev`, `seed-examples`, `openapi`, `operator-add`, `tenant-backup`,
/// `tenant-restore`, `backup-all`, `route:list`…
fn main() -> ExitCode {
    app::configure().run()
}
