//! L'applicazione dei test (`#[laravel::test]`): la stessa di `app.rs`, con `.env.testing` (o
//! `.env`). Niente `refresh_database`: l'API usa il suo pool `app_user` soggetto alla RLS, che non
//! vedrebbe la transazione di Laravel; i test si isolano creando enti nuovi a ogni test.

use laravel::Application;
use laravel::foundation::ApplicationBuilder;

pub fn configure() -> ApplicationBuilder {
    crate::configure().for_testing(env!("CARGO_MANIFEST_DIR"))
}

pub fn create() -> Application {
    configure().create()
}
