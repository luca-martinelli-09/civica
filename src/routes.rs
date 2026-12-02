//! Le rotte dell'API. Ogni handler entra con `routes!(…)` in tre posti insieme: nel router di
//! Laravel (`/api/…`), nel contratto OpenAPI da cui il frontend genera i tipi, e in un router axum
//! uguale che si chiama dentro il processo (tool MCP ed enti d'esempio).
//!
//! Gli handler sono handler di Laravel (`laravel::routing::Handler`): Laravel li monta da sé, e il
//! router axum interno usa lo stesso `into_method_router` di Laravel.

use std::sync::OnceLock;

use axum::extract::DefaultBodyLimit;
use axum::http::Method;
use axum::routing::MethodRouter;
use laravel::http::layer;
use laravel::http::middleware::{LimitBody, LimitUploads};
use laravel::routing::Router;
use utoipa::__dev::{SchemaReferences, Tags};
use utoipa::OpenApi;
use utoipa::openapi::path::{PathItem, Paths};
use utoipa::openapi::{RefOr, schema::Schema};
use utoipa_axum::PathItemExt;
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouter};

use crate::*;

/// Una registrazione nel router di Laravel, fatta quando Laravel costruisce le rotte.
/// La registrazione di un handler: `tenant` dice se la rotta è di un ente (con la sua transazione).
pub(crate) type Register = Box<dyn FnOnce(&mut Router, bool) + Send>;

/// I metodi di un percorso, ognuno con l'indicazione se usa la sessione di Laravel.
fn methods(path: &str, item: &PathItem) -> Vec<(Method, bool)> {
    [
        (&item.get, Method::GET),
        (&item.post, Method::POST),
        (&item.put, Method::PUT),
        (&item.patch, Method::PATCH),
        (&item.delete, Method::DELETE),
        (&item.options, Method::OPTIONS),
    ]
    .into_iter()
    .filter_map(|(op, m)| op.as_ref().map(|op| (m, uses_session(path, op))))
    .collect()
}

/// La sessione di Laravel (cookie `sid`) solo dove serve: le rotte che il contratto vuole con la
/// sessione e quelle dell'accesso (`/auth/…`). Le pubbliche (widget nei siti degli enti, biglietti,
/// webhook, chiavi API, MCP) restano senza cookie e senza righe in `sessions`.
fn uses_session(path: &str, op: &utoipa::openapi::path::Operation) -> bool {
    path.starts_with("/auth/")
        || path == "/me"
        || op.security.iter().flatten().any(|requirement| {
            serde_json::to_value(requirement).is_ok_and(|v| v.get("session").is_some())
        })
}

/// Un handler di Laravel col suo `#[utoipa::path]` (`P`): entra nel contratto (`paths`,
/// `schemas`), nel router axum che si chiama dentro il processo e nel router di Laravel.
pub(crate) fn document<P, H, T>(
    handler: H,
    paths: &mut Paths,
    schemas: &mut Vec<(String, RefOr<Schema>)>,
) -> (MethodRouter, Register)
where
    P: utoipa::Path + SchemaReferences + for<'t> Tags<'t>,
    H: laravel::routing::Handler<T>,
    T: 'static,
{
    let path = P::path();
    let mut operation = P::operation();
    let tags = P::tags();
    if !tags.is_empty() {
        let operation_tags = operation.tags.get_or_insert(Vec::new());
        operation_tags.extend(tags.iter().map(ToString::to_string));
    }
    P::schemas(schemas);
    let types = P::methods();

    let mut own = Paths::new();
    own.add_path_operation(&path, types.clone(), operation.clone());
    paths.add_path_operation(&path, types.clone(), operation);

    let router = types.iter().fold(MethodRouter::new(), |router, method| {
        router.merge(
            handler
                .clone()
                .into_method_router(method.to_method_filter()),
        )
    });
    (router, register(own, handler))
}

/// La registrazione di un handler nel router di Laravel, col percorso e i metodi del suo
/// `#[utoipa::path]`.
fn register<H, T>(paths: Paths, handler: H) -> Register
where
    H: laravel::routing::Handler<T>,
    T: 'static,
{
    Box::new(move |route, tenant| {
        for (path, item) in paths.paths {
            for (method, session) in methods(&path, &item) {
                // `get` risponde anche a HEAD, come faceva axum
                let registered = if method == Method::GET {
                    route.get(&path, handler.clone())
                } else {
                    route.on(&[method], &path, handler.clone())
                };
                // la sessione fuori dalla transazione dell'ente: si salva anche se la richiesta
                // finisce con un errore che ha annullato la transazione
                match (session, tenant) {
                    (true, true) => {
                        registered.middleware((laravel::session::StartSession, in_tenant()))
                    }
                    (true, false) => registered.middleware(laravel::session::StartSession),
                    (false, true) => registered.middleware(in_tenant()),
                    (false, false) => registered,
                };
            }
        }
    })
}

/// `routes!(persons::index, persons::store)`: gli handler di un percorso, coi metodi e il percorso
/// del loro `#[utoipa::path]`.
macro_rules! routes {
    ($( $module:ident :: $handler:ident ),+ $(,)?) => {{
        let mut paths = utoipa::openapi::path::Paths::new();
        let mut schemas = Vec::new();
        let mut router = axum::routing::MethodRouter::new();
        let mut laravel = Vec::new();
        $(
            let (one, register) = utoipa_axum::paste! {
                crate::routes::document::<$module::[<__path_ $handler>], _, _>(
                    $module::$handler,
                    &mut paths,
                    &mut schemas,
                )
            };
            router = router.merge(one);
            laravel.push(register);
        )+
        ((schemas, paths, router), laravel)
    }};
}
pub(crate) use routes;

/// Un gruppo di rotte documentate.
pub struct Api {
    doc: OpenApiRouter,
    laravel: Vec<Register>,
}

impl Default for Api {
    fn default() -> Self {
        Self::new()
    }
}

impl Api {
    pub fn new() -> Self {
        Self {
            doc: OpenApiRouter::new(),
            laravel: Vec::new(),
        }
    }

    fn with_openapi(openapi: utoipa::openapi::OpenApi) -> Self {
        Self {
            doc: OpenApiRouter::with_openapi(openapi),
            laravel: Vec::new(),
        }
    }

    pub fn routes(mut self, (documented, laravel): (UtoipaMethodRouter, Vec<Register>)) -> Self {
        self.doc = self.doc.routes(documented);
        self.laravel.extend(laravel);
        self
    }

    pub fn merge(mut self, other: Api) -> Self {
        self.doc = self.doc.merge(other.doc);
        self.laravel.extend(other.laravel);
        self
    }

    /// Corpo fino a `bytes` per queste rotte (file caricati), invece dei 2 MB di sempre.
    pub fn body_limit(mut self, bytes: usize) -> Self {
        self.doc = self.doc.layer(DefaultBodyLimit::max(bytes));
        let inner = std::mem::take(&mut self.laravel);
        self.laravel.push(Box::new(move |route, tenant| {
            route
                .middleware((
                    LimitBody::bytes(bytes),
                    LimitUploads::bytes(bytes),
                    layer(DefaultBodyLimit::max(bytes)),
                ))
                .group(|route| {
                    for r in inner {
                        r(route, tenant);
                    }
                });
        }));
        self
    }

    fn register(self, route: &mut Router, tenant: bool) {
        for r in self.laravel {
            r(route, tenant);
        }
    }
}

/// Contratto dell'API: generato dalle annotazioni degli handler, da cui il frontend genera i tipi
/// (`cargo run -- openapi`, poi `npm run gen:api` in web/).
#[derive(utoipa::OpenApi)]
#[openapi(
    info(title = "Gestionale", description = "API di un ente: ogni richiesta appartiene all'ente del dominio."),
    servers((url = "/api")),
    modifiers(&SessionCookie)
)]
struct ApiDoc;

struct SessionCookie;

impl utoipa::Modify for SessionCookie {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        use utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
        openapi
            .components
            .get_or_insert_default()
            .add_security_scheme(
                "session",
                SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(auth::SESSION_COOKIE))),
            );
        // l'API pubblica: `Authorization: Bearer gak_…`, una chiave dell'ente
        openapi
            .components
            .get_or_insert_default()
            .add_security_scheme(
                "api_key",
                SecurityScheme::Http(utoipa::openapi::security::Http::new(
                    utoipa::openapi::security::HttpAuthScheme::Bearer,
                )),
            );
    }
}

/// Staff, compensi e bonifici (F10).
fn staff_routes() -> Api {
    Api::new()
        .routes(routes!(staff::list, staff::create))
        .routes(routes!(staff::update))
        .routes(routes!(staff::letter))
        .routes(routes!(staff::portal))
        .routes(routes!(staff::acknowledge))
        .routes(routes!(staff::preview))
        .routes(routes!(staff::compensate))
        .routes(routes!(staff::compensations))
        .routes(routes!(staff::payee_account, staff::set_payee_account))
        .routes(routes!(staff::verify))
        .routes(routes!(staff::batches, staff::prepare))
        .routes(routes!(staff::xml))
        .routes(routes!(staff::roles))
        .routes(routes!(staff_records::claims))
        .routes(routes!(staff_records::submit))
        .routes(routes!(staff_records::decide))
        .routes(routes!(staff_records::policies, staff_records::add_policy))
        .routes(routes!(staff_records::volunteer_coverage))
        .routes(routes!(staff_records::thresholds))
        .routes(routes!(staff_records::declare))
        .routes(routes!(safeguarding::overview))
        .routes(routes!(safeguarding::set_officer))
        .routes(routes!(safeguarding::publish_code))
        .routes(routes!(safeguarding::pending))
        .routes(routes!(safeguarding::record_acceptance))
        .routes(routes!(safeguarding::portal_conduct))
        .routes(routes!(safeguarding::portal_accept))
        .routes(routes!(safeguarding::channels))
        .routes(routes!(safeguarding::submit_report))
        .routes(routes!(safeguarding::reports))
        .routes(routes!(safeguarding::read_report))
        .routes(routes!(safeguarding::report_status))
}

/// Contabilità per cassa: conti, saldi, spese, giroconti, tag, centri di costo, prima nota (F10).
fn ledger_routes() -> Api {
    Api::new()
        .routes(routes!(ledger::movements))
        .routes(routes!(ledger::accounts, ledger::create_account))
        .routes(routes!(ledger::update_account))
        .routes(routes!(ledger::set_opening))
        .routes(routes!(ledger::transfer))
        .routes(routes!(ledger::entry))
        .routes(routes!(ledger::expenses, ledger::expense))
        .routes(routes!(ledger::attach, ledger::attachment))
        .routes(routes!(ledger::tags, ledger::create_tag))
        .routes(routes!(ledger::cost_centers, ledger::create_cost_center))
        .routes(routes!(ledger::classify_many))
        .routes(routes!(practices::types))
        .routes(routes!(practices::list, practices::create))
        .routes(routes!(practices::update))
        .routes(routes!(practices::transparency))
        .routes(routes!(home::home))
        .routes(routes!(home::set_layout))
        .routes(routes!(template_texts::texts))
        .routes(routes!(lists::catalog))
        .routes(routes!(lists::preview))
        .routes(routes!(lists::file))
        .routes(routes!(exports::overview))
        .routes(routes!(exports::create))
        .routes(routes!(exports::update))
        .routes(routes!(exports::download))
        .routes(routes!(exports::queue))
        .routes(routes!(exports::run_file))
        .routes(routes!(exports::public_file))
        .routes(routes!(
            document_requests::portal_list,
            document_requests::request
        ))
        .routes(routes!(document_requests::list))
        .routes(routes!(document_requests::decide))
        .routes(routes!(
            notifications::preferences,
            notifications::set_preference
        ))
        .routes(routes!(notifications::center))
        .routes(routes!(notifications::seen))
        .routes(routes!(
            notifications::unsubscribe_info,
            notifications::unsubscribe
        ))
        .routes(routes!(access_recovery::notice))
        .routes(routes!(access_recovery::object))
}

/// Organi e cariche (F10).
fn governance_routes() -> Api {
    Api::new()
        .routes(routes!(governance::catalog))
        .routes(routes!(governance::bodies, governance::save_body))
        .routes(routes!(governance::set_published))
        .routes(routes!(governance::appoint))
        .routes(routes!(governance::end_office))
        .routes(routes!(governance::office_tasks))
        .routes(routes!(governance::task_done))
        .routes(routes!(governance::set_grants))
        .routes(routes!(governance::warnings))
}

/// Inventario, consegne e inventari periodici (F9).
fn inventory_routes() -> Api {
    Api::new()
        .routes(routes!(inventory::options))
        .routes(routes!(inventory::categories, inventory::save_category))
        .routes(routes!(inventory::list, inventory::create))
        .routes(routes!(inventory::detail))
        .routes(routes!(inventory::update))
        .routes(routes!(inventory::labels))
        .routes(routes!(inventory::add_maintenance))
        .routes(routes!(inventory::stocks, inventory::save_stock))
        .routes(routes!(loans::list, loans::create))
        .routes(routes!(loans::give_back))
        .routes(routes!(loans::accessories_back))
        .routes(routes!(loans::handover))
        .routes(routes!(loans::damage))
        .routes(routes!(loan_requests::categories))
        .routes(routes!(loan_requests::ask, loan_requests::mine))
        .routes(routes!(loan_requests::open))
        .routes(routes!(loan_requests::decide))
        .routes(routes!(loan_kits::get, loan_kits::set))
        .routes(routes!(loan_kits::pending))
        .routes(routes!(loans::signed))
        .routes(routes!(loans::pdf))
        .routes(routes!(loans::portal))
        .routes(routes!(stocktake::list, stocktake::start))
        .routes(routes!(stocktake::detail))
        .routes(routes!(stocktake::scan))
        .routes(routes!(stocktake::close))
        .routes(routes!(stocktake::report))
}

/// Prenotazioni pubbliche, ingressi e disponibilità (F8).
fn event_routes() -> Api {
    Api::new()
        .routes(routes!(public_bookings::spaces))
        .routes(routes!(public_bookings::slots))
        .routes(routes!(public_bookings::book))
        .routes(routes!(public_bookings::pay))
        .routes(routes!(public_bookings::show))
        .routes(routes!(public_bookings::cancel))
        .routes(routes!(public_bookings::claim))
        .routes(routes!(public_bookings::reschedule_slots))
        .routes(routes!(public_bookings::reschedule))
        .routes(routes!(families::signup))
        .routes(routes!(checkin::lists, checkin::save_lists))
        .routes(routes!(checkin::accesses, checkin::add_access))
        .routes(routes!(checkin::revoke))
        .routes(routes!(checkin::scan_staff))
        .routes(routes!(checkin::volunteer))
        .routes(routes!(checkin::offline_bookings))
        .routes(routes!(checkin::all_lists))
        .routes(routes!(inbound::call_get, inbound::call_post))
        .routes(routes!(checkin::sync))
}

fn routes_1() -> Api {
    Api::new()
        .routes(routes!(auth::login))
        .routes(routes!(auth::logout))
        .routes(routes!(auth::me))
        .routes(routes!(oauth::preview, oauth::decide))
        .routes(routes!(oauth::grants))
        .routes(routes!(oauth::revoke_app))
        .routes(routes!(sso::providers))
        .routes(routes!(sso::start))
        .routes(routes!(recovery::password_reset_request))
        .routes(routes!(recovery::password_reset_confirm))
        .routes(routes!(recovery::magic_link_request))
        .routes(routes!(recovery::magic_link_confirm))
        .routes(routes!(recovery::invite))
        .routes(routes!(recovery::invitation_accept))
        .routes(routes!(twofa::status))
        .routes(routes!(twofa::setup))
        .routes(routes!(twofa::enable))
        .routes(routes!(twofa::regenerate_recovery_codes))
        .routes(routes!(twofa::disable))
        .routes(routes!(twofa::verify))
        .routes(routes!(passkeys::list))
        .routes(routes!(passkeys::register_start))
        .routes(routes!(passkeys::register_finish))
        .routes(routes!(passkeys::remove))
        .routes(routes!(passkeys::login_start))
        .routes(routes!(passkeys::login_finish))
        .routes(routes!(persons::list, persons::create))
        .routes(routes!(persons::get, persons::update, trash::delete))
        .routes(routes!(persons::search))
        .routes(routes!(places::places))
        .routes(routes!(places::compute))
        .routes(routes!(merge::duplicates))
        .routes(routes!(merge::not_duplicate))
        .routes(routes!(merge::merge))
        .routes(routes!(merge::merges))
        .routes(routes!(merge::undo_merge))
        .routes(routes!(merge::set_deceased, merge::undo_deceased))
        .routes(routes!(person_io::export))
        .routes(routes!(person_io::labels))
        .routes(routes!(person_io::import))
        .routes(routes!(imports::upload, imports::list))
        .routes(routes!(imports::run))
        .routes(routes!(imports::undo))
        .routes(routes!(imports::mappings, imports::save_mapping))
        .routes(routes!(networks::network, networks::create))
        .routes(routes!(networks::invite))
        .routes(routes!(networks::memberships))
        .routes(routes!(networks::consent, networks::leave))
        .routes(routes!(languages::set_mine))
        .routes(routes!(gdpr::export_person))
        .routes(routes!(gdpr::anonymize_person))
        .routes(routes!(languages::tenant, languages::set_tenant))
        .routes(routes!(families::set_signup))
        .routes(routes!(families::set_modules))
        .routes(routes!(trash::list))
        .routes(routes!(trash::restore))
        .routes(routes!(notes::timeline))
        .routes(routes!(notes::create))
        .routes(routes!(notes::update, notes::remove))
        .routes(routes!(structure::get))
        .routes(routes!(conditions::person_catalog_api))
        .routes(routes!(conditions::check_person))
        .routes(routes!(terms::list, terms::set))
        .routes(routes!(terms::resolved))
        .routes(routes!(offer_types::list, offer_types::create))
        .routes(routes!(offer_types::update))
        .routes(routes!(offer_types::inherited))
        .routes(routes!(config_api::export))
        .routes(routes!(config_api::import))
        .routes(routes!(config_api::schema))
        .routes(routes!(profiles::list))
        .routes(routes!(profiles::apply))
        .routes(routes!(members::types, members::create_type))
}

fn routes_2() -> Api {
    Api::new()
        .routes(routes!(members::update_type))
        .routes(routes!(members::rules))
        .routes(routes!(members::set_rules))
        .routes(routes!(members::list, members::admit))
        .routes(routes!(members::detail))
        .routes(routes!(members::add_period))
        .routes(routes!(members::add_fee))
        .routes(routes!(members::change_number))
        .routes(routes!(members::set_status))
        .routes(routes!(admissions::list, admissions::create))
        .routes(routes!(admissions::decide))
        .routes(routes!(admissions::pay))
        .routes(routes!(admissions::to_ratify))
        .routes(routes!(admissions::lapsing))
        .routes(routes!(admissions::ratify))
        .routes(routes!(admissions::book))
        .routes(routes!(admissions::coming_of_age))
        .routes(routes!(admissions::change_category))
        .routes(routes!(admissions::renew))
        .routes(routes!(affiliations::bodies, affiliations::save_body))
        .routes(routes!(affiliations::cards, affiliations::create))
        .routes(routes!(affiliations::of_person))
        .routes(routes!(affiliations::set_number))
        .routes(routes!(affiliations::export))
        .routes(routes!(consents::notices, consents::create_notice))
        .routes(routes!(consents::update_notice))
        .routes(routes!(consents::publish_notice))
        .routes(routes!(consents::of_person, consents::record))
        .routes(routes!(signatures::sign_document))
        .routes(routes!(enrollment_bulk::bulk))
        .routes(routes!(waitlist::accept))
        .routes(routes!(addons::list, addons::put))
        .routes(routes!(prices::natures))
        .routes(routes!(prices::categories, prices::save_category))
        .routes(routes!(prices::list, prices::put))
        .routes(routes!(charges::plans, charges::put_plan))
        .routes(routes!(charges::of_person, charges::create_manual))
        .routes(routes!(payments::record))
        .routes(routes!(payments::of_person))
        .routes(routes!(receipts::create))
        .routes(routes!(receipts::reissue))
        .routes(routes!(receipts::pdf))
        .routes(routes!(receipts::verify))
        .routes(routes!(receipts::tax_rules))
        .routes(routes!(fiscal::credit_note))
        .routes(routes!(fiscal::tax_summary))
        .routes(routes!(fiscal::tax_document))
        .routes(routes!(stripe::onboarding))
        .routes(routes!(fiscal::entity_tax_summary))
        .routes(routes!(fiscal::export_tax_summary))
        .routes(routes!(providers::checkout))
        .routes(routes!(providers::fake_webhook))
        .routes(routes!(providers::fake_checkout))
        .routes(routes!(payments::void))
        .routes(routes!(donations::record))
        .routes(routes!(portal::family_of_me))
        .routes(routes!(families::add_child))
        .routes(routes!(families::invite_guardian))
        .routes(routes!(portal::person))
}

fn routes_3() -> Api {
    Api::new()
        .routes(routes!(portal::tax_summary))
        .routes(routes!(portal::document))
        .routes(routes!(portal::pay))
        .routes(routes!(portal::cards))
        .routes(routes!(portal::card_pdf))
        .routes(routes!(portal::documents, portal::add_document))
        .routes(routes!(portal::offers))
        .routes(routes!(portal::enroll))
        .routes(routes!(portal::notices))
        .routes(routes!(portal::public_offers))
        .routes(routes!(portal::public_calendar))
        .routes(routes!(widgets::list, widgets::put))
        .routes(routes!(widgets::public_list))
        .routes(routes!(widgets::widgets, widgets::create))
        .routes(routes!(widgets::update, widgets::remove))
        .routes(routes!(widgets::public_widget))
        .routes(routes!(spaces::list, spaces::create))
        .routes(routes!(spaces::update))
        .routes(routes!(spaces::close))
        .routes(routes!(spaces::reopen))
        .routes(routes!(spaces::occupations))
        .routes(routes!(register::schedules, register::add_schedule))
        .routes(routes!(register::remove_schedule))
        .routes(routes!(register::generate))
        .routes(routes!(register::list))
        .routes(routes!(register::detail, register::remove_extra))
        .routes(routes!(register::add_extra))
        .routes(routes!(teaching::teachers, teaching::set_teachers))
        .routes(routes!(teaching::mine))
        .routes(routes!(holidays::list, holidays::create))
        .routes(routes!(holidays::add_national))
        .routes(routes!(holidays::remove))
        .routes(routes!(register::record))
        .routes(routes!(register::recover))
        .routes(routes!(register::staff_hours))
        .routes(routes!(assignments::list, assignments::assign))
        .routes(routes!(portal::register))
        .routes(routes!(portal::absence))
        .routes(routes!(portal::recoveries))
        .routes(routes!(recoveries::grant))
        .routes(routes!(section_revenue::by_section))
        .routes(routes!(section_revenue::export))
        .routes(routes!(section_revenue::overview))
        .routes(routes!(webhooks::list, webhooks::create))
        .routes(routes!(webhooks::update))
        .routes(routes!(webhooks::test))
        .routes(routes!(api_v1::enrollments))
        .routes(routes!(api_v1::offers))
        .routes(routes!(api_v1::keys, api_v1::create_key))
        .routes(routes!(api_v1::revoke))
        .routes(routes!(console::handoff))
        .routes(routes!(console::accesses))
        .routes(routes!(gdpr::export))
        .routes(routes!(bookings::settings, bookings::save_settings))
        .routes(routes!(bookings::slots))
        .routes(routes!(bookings::bookable))
        .routes(routes!(bookings::book, bookings::list))
        .routes(routes!(bookings::cancel))
        .routes(routes!(bookings::confirm))
        .routes(routes!(bookings::reject))
        .routes(routes!(bookings::change))
        .routes(routes!(bookings::set_status))
        .routes(routes!(bookings::export))
        .routes(routes!(price_lists::list, price_lists::create))
        .routes(routes!(inbound::list, inbound::create))
        .routes(routes!(inbound::set_active, inbound::remove))
        .routes(routes!(price_lists::update, price_lists::remove))
        .routes(routes!(passes::rule, passes::set_rule))
        .routes(routes!(passes::of_person))
}

fn routes_4() -> Api {
    Api::new()
        .routes(routes!(portal::check_card))
        .merge(event_routes())
        .merge(inventory_routes())
        .merge(governance_routes())
        .merge(staff_routes())
        .merge(ledger_routes())
        .routes(routes!(invoices::issue))
        .routes(routes!(invoices::of_organization))
        .routes(routes!(estimates::create))
        .routes(routes!(estimates::update))
        .routes(routes!(estimates::set_status))
        .routes(routes!(estimates::to_invoice))
        .routes(routes!(estimates::of_organization))
        .routes(routes!(estimates::pdf))
        .routes(routes!(invoices::xml))
        .routes(routes!(bank::accounts))
        .routes(routes!(bank::import))
        .routes(routes!(bank::list))
        .routes(routes!(bank::confirm))
        .routes(routes!(bank_assign::assign))
        .routes(routes!(cash::open))
        .routes(routes!(cash::close, cash::closings))
        .routes(routes!(dunning::due))
        .routes(routes!(credit::of_person))
        .routes(routes!(credit::refund))
        .routes(routes!(price_rules::list, price_rules::put))
        .routes(routes!(price_rules::catalog))
        .routes(routes!(price_rules::preview))
        .routes(routes!(price_rules::delete))
        .routes(routes!(transfers::transfer))
        .routes(routes!(suspensions::suspend))
        .routes(routes!(suspensions::resume))
        .routes(routes!(dunning::entity_policy, dunning::set_entity))
        .routes(routes!(dunning::set_offer))
        .routes(routes!(offers::list, offers::create))
        .routes(routes!(offers::detail, offers::update))
        .routes(routes!(offers::set_options))
        .routes(routes!(offers::set_requirements))
        .routes(routes!(enrollment_rules::preview))
        .routes(routes!(offers::set_type_requirements))
        .routes(routes!(enrollments::list, enrollments::create))
        .routes(routes!(enrollments::withdraw))
        .routes(routes!(credit::withdrawal_preview))
        .routes(routes!(modifications::change))
        .routes(routes!(enrollments::approve))
        .routes(routes!(enrollments::sign))
        .routes(routes!(groups::list, groups::create))
        .routes(routes!(groups::update))
        .routes(routes!(groups::members, groups::join))
        .routes(routes!(groups::of_person))
        .routes(routes!(groups::change))
        .routes(routes!(groups::leave))
        .routes(routes!(documents::types, documents::create_type))
        .routes(routes!(documents::update_type))
        .routes(routes!(documents::of_person, documents::create))
        .routes(routes!(documents::verify))
        .routes(routes!(documents::remove))
        .routes(routes!(
            document_templates::list,
            document_templates::create
        ))
        .routes(routes!(checks::list, checks::create))
        .routes(routes!(checks::update))
        .routes(routes!(checks::people))
        .routes(routes!(checks::of_person))
        .routes(routes!(branding::list))
        .routes(routes!(branding::set_colors))
        .routes(routes!(branding::set_logo, branding::remove_logo))
        .routes(routes!(branding::set_signature, branding::remove_signature))
}

fn routes_5() -> Api {
    Api::new()
        .routes(routes!(document_templates::detail))
        .routes(routes!(document_templates::new_version))
        .routes(routes!(document_templates::preview))
        .routes(routes!(
            document_templates::of_person,
            document_templates::issue
        ))
        .routes(routes!(document_templates::issue_preview))
        .routes(routes!(emails::notices))
        .routes(routes!(emails::customize))
        .routes(routes!(document_templates::pdf))
        .routes(routes!(
            custom_fields::option_lists,
            custom_fields::create_option_list
        ))
        .routes(routes!(custom_fields::update_option_list))
        .routes(routes!(custom_fields::fields, custom_fields::create_field))
        .routes(routes!(custom_fields::update_field))
        .routes(routes!(custom_fields::create_group))
        .routes(routes!(
            custom_fields::person_values,
            custom_fields::update_person_values
        ))
        .routes(routes!(structure::create_entity))
        .routes(routes!(structure::update_entity))
        .routes(routes!(structure::create_unit_type))
        .routes(routes!(structure::units, structure::create_unit))
        .routes(routes!(structure::update_unit))
        .routes(routes!(structure::seasons, structure::create_season))
        .routes(routes!(structure::update_season))
        .routes(routes!(roles::list, roles::create))
        .routes(routes!(roles::get, roles::update))
        .routes(routes!(roles::access))
        .routes(routes!(roles::assign))
        .routes(routes!(roles::end))
        .routes(routes!(relationships::types, relationships::create_type))
        .routes(routes!(relationships::update_type))
        .routes(routes!(relationships::of_person))
        .routes(routes!(relationships::open))
        .routes(routes!(relationships::end))
        .routes(routes!(relationships::set_custom))
        .routes(routes!(
            relations::organizations,
            relations::create_organization
        ))
        .routes(routes!(relations::update_organization))
        .routes(routes!(
            relations::relation_types,
            relations::create_relation_type
        ))
        .routes(routes!(relations::of_person))
        .routes(routes!(relations::create))
        .routes(routes!(relations::end))
        .routes(routes!(guardianships::family))
        .routes(routes!(guardianships::create))
        .routes(routes!(guardianships::update))
        .routes(routes!(guardianships::end))
        .routes(routes!(domains::list, domains::add))
        .routes(routes!(domains::verify))
        .routes(routes!(domains::remove, domains::update))
        .routes(routes!(domains::site))
        .routes(routes!(domains::handoff, domains::handoff_redeem))
}

/// Rotte fuori dalla risoluzione dell'ente: webhook dei provider, SSO e console della piattaforma.
fn platform_routes() -> Api {
    Api::new()
        .routes(routes!(domains::tls_ask))
        .routes(routes!(stripe::webhook))
        .routes(routes!(notifications::bounce))
        .routes(routes!(console::login))
        .routes(routes!(console::me))
        .routes(routes!(console::logout))
        .routes(routes!(console::tenants))
        .routes(routes!(console::set_status))
        .routes(routes!(console::accounts))
        .routes(routes!(console::support))
        .routes(routes!(console::login_failures))
        .routes(routes!(signup::signup))
        .routes(routes!(access_recovery::open))
        .routes(routes!(access_recovery::list))
        .routes(routes!(access_recovery::complete))
        .routes(routes!(sso::callback))
        .routes(routes!(sso::dev_form))
}

// Le rotte stanno in più funzioni: in debug una sola catena fa una cornice di stack che non sta
// nei 2 MB dei thread dei test.
fn api_router() -> Api {
    Api::with_openapi(ApiDoc::openapi())
        .merge(routes_1())
        .merge(routes_2())
        .merge(routes_3())
        .merge(routes_4())
        .merge(routes_5())
        .merge(document_files::routes())
        .merge(asset_files::routes())
}

/// Il contratto delle sole rotte dell'ente (per i tool MCP).
pub(crate) fn tenant_openapi() -> utoipa::openapi::OpenApi {
    api_router().doc.into_openapi()
}

pub fn openapi() -> utoipa::openapi::OpenApi {
    let mut spec = api_router().doc.into_openapi();
    spec.merge(platform_routes().doc.into_openapi());
    spec
}

/// Le rotte dell'ente come router axum, con la risoluzione dell'ente: i tool MCP le chiamano dentro
/// il processo. Lo stato arriva dal container di Laravel a ogni richiesta, quindi basta un router
/// per tutto il processo.
pub(crate) fn tenant_router() -> axum::Router {
    static ROUTER: OnceLock<axum::Router> = OnceLock::new();
    ROUTER
        .get_or_init(|| {
            axum::Router::from(api_router().doc)
                .route_layer(axum::middleware::from_fn(tenancy::resolve_tenant))
        })
        .clone()
}

/// Tutta l'API sotto `/api` come router axum, chiamata dentro il processo per creare gli enti
/// d'esempio (`seed-examples`) come farebbe la segreteria dalle pagine.
pub fn axum_app() -> axum::Router {
    let tenant = axum::Router::from(api_router().doc)
        .merge(oauth_axum())
        .route(
            "/mcp",
            axum::routing::post(mcp::handle)
                .get(mcp::no_stream)
                .delete(mcp::no_stream),
        )
        .route_layer(axum::middleware::from_fn(tenancy::resolve_tenant));
    let api = tenant
        .merge(axum::Router::from(platform_routes().doc))
        .route("/sso/dev/authorize", axum::routing::post(sso::dev_login));
    axum::Router::new().nest("/api", api)
}

fn oauth_axum() -> axum::Router {
    use axum::routing::{get, post};
    axum::Router::new()
        .route(
            "/.well-known/oauth-authorization-server",
            get(oauth::server_metadata),
        )
        .route(
            "/.well-known/oauth-protected-resource",
            get(oauth::resource_metadata),
        )
        .route("/oauth/register", post(oauth::register))
        .route("/oauth/token", post(oauth::token))
        .route("/oauth/revoke", post(oauth::revoke))
}

/// Il file delle rotte API di Laravel (prefisso `/api`).
pub fn api(route: &mut Router) {
    // rotte dell'ente: prima si risolve l'ente dal dominio della richiesta
    api_router().register(route, true);
    route.middleware(in_tenant()).group(|route| {
        route.get(
            "/.well-known/oauth-authorization-server",
            oauth::server_metadata,
        );
        route.get(
            "/.well-known/oauth-protected-resource",
            oauth::resource_metadata,
        );
        route.post("/oauth/register", oauth::register);
        route.post("/oauth/token", oauth::token);
        route.post("/oauth/revoke", oauth::revoke);
        route.post("/mcp", mcp::handle);
        route.get("/mcp", mcp::no_stream);
        route.delete("/mcp", mcp::no_stream);
    });
    // fuori dall'ente: webhook dei provider, SSO, console della piattaforma, documentazione
    platform_routes().register(route, false);
    route.post("/sso/dev/authorize", sso::dev_login);
    route.get("/docs", docs_page);
    route.get("/openapi.json", openapi_json);
}

/// L'ente della richiesta dal dominio, con la sua transazione (`tenancy::resolve_tenant`).
fn in_tenant() -> impl laravel::http::IntoMiddleware {
    layer(axum::middleware::from_fn(tenancy::resolve_tenant))
}

/// Documentazione navigabile (`/api/docs`), uguale per ogni ente.
async fn docs_page() -> axum::response::Html<String> {
    use utoipa_scalar::{Scalar, Servable};
    static HTML: OnceLock<String> = OnceLock::new();
    axum::response::Html(
        HTML.get_or_init(|| {
            Scalar::with_url("/docs", openapi())
                .custom_html(include_str!("docs.html"))
                .to_html()
        })
        .clone(),
    )
}

/// Il contratto (`/api/openapi.json`).
async fn openapi_json() -> axum::response::Response {
    use axum::response::IntoResponse;
    static JSON: OnceLock<String> = OnceLock::new();
    let json = JSON.get_or_init(|| {
        openapi()
            .to_json()
            .expect("contratto OpenAPI serializzabile")
    });
    (
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        json.clone(),
    )
        .into_response()
}
