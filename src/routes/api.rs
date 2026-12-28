//! Le rotte dell'API (prefisso `/api`): gli handler di ogni risorsa, coi percorsi e i metodi dei
//! loro `#[utoipa::path]`, e il contratto OpenAPI che ne viene.

use std::sync::OnceLock;

use laravel::routing::Router;
use utoipa::OpenApi;

use super::{Api, in_tenant, routes};
use crate::http::handlers::{
    access_recoveries, access_recovery_completions, account_email_changes, account_invitations,
    account_passwords, affiliation_bodies, announcement_previews, announcements, api_enrollments,
    api_key_revocations, api_keys, api_offers, asset_batches, asset_categories, asset_files,
    asset_labels, asset_loan_accessory_returns, asset_loan_damages, asset_loan_handovers,
    asset_loan_pdfs, asset_loan_returns, asset_loan_signatures, asset_loans, asset_maintenance,
    asset_options, asset_stocks, assets, bank_accounts, bank_imports, bank_transaction_assignments,
    bank_transaction_matches, bank_transactions, billing_document_lines, billing_documents, bodies,
    body_publications, bookable_space_hours, bookable_spaces, booking_activity,
    booking_cancellations, booking_confirmations, booking_notes, booking_pages, booking_payments,
    booking_rejections, booking_signatures, booking_statuses, booking_tags, bookings, branding,
    branding_logos, branding_signatures, bulk_change_reversals, bulk_change_runs, bulk_changes,
    card_batches, card_exports, card_numbers, card_types, cards, cash_account_openings,
    cash_accounts, cash_closings, cash_entries, cash_statement_movements, cash_statements,
    cash_transfers, charge_amounts, charge_cancellations, charge_installments,
    checkin_access_revocations, checkin_accesses, checkin_lists, checkin_scans, children,
    co_guardians, coming_of_age, compensation_declarations, compensation_previews, compensations,
    conduct_acceptances, conduct_codes, conduct_pending, config_exports, config_imports,
    config_schema, consent_kinds, consistency_check_people, consistency_checks, contact_channels,
    contact_logs, contact_points, cost_centers, custom_field_group_names, custom_field_groups,
    custom_fields, data_reviews, deceased, document_bundle_files, document_bundles, document_files,
    document_issuances, document_request_bulk_decisions, document_request_decisions,
    document_requests, document_template_previews, document_template_versions, document_templates,
    document_types, document_verifications, documents, domain_verifications, domains, donations,
    due_installments, dunning_policies, duplicates, email_bounces, email_change_confirmations,
    email_notice_customizations, email_notices, engagement_compensations,
    engagement_letter_previews, engagement_letters, engagements, enrollment_acceptances,
    enrollment_activity, enrollment_approvals, enrollment_assignments, enrollment_attendance,
    enrollment_batches, enrollment_choices, enrollment_dates, enrollment_facets,
    enrollment_signatures, enrollment_summary_documents, enrollment_suspensions,
    enrollment_transfers, enrollment_withdrawal_previews, enrollment_withdrawals, enrollments,
    estimate_emails, estimate_invoices, estimate_pdfs, estimate_statuses, estimates,
    expense_attachments, expense_claim_decisions, expense_claims, expenses, export_run_files,
    export_runs, export_template_files, export_templates, exports, fake_checkouts, fake_webhooks,
    family_signup_flows, family_signup_settings, family_signups, fiscal_credit_notes,
    fiscal_document_archives, fiscal_document_bulk_emails, fiscal_document_emails,
    fiscal_document_reissues, fiscal_documents, fiscal_series, five_per_thousand_statements,
    fundraising_statements, governance_catalog, governance_warnings, guardianship_endings,
    guardianships, handoff_checks, handoff_redemptions, handoffs, holidays, home, home_layout,
    import_mappings, import_reversals, import_runs, imports, inbound_hook_calls, inbound_hooks,
    inherited_offer_types, injuries, injury_files, installment_batches, installment_due_dates,
    installment_merges, installment_plans, insurance_policies, inventory_scans,
    inventory_session_closures, inventory_session_reports, inventory_sessions,
    invitation_acceptances, invoice_counters, invoice_draft_issuances, invoice_draft_pdfs,
    invoice_drafts, invoice_xmls, invoices, issued_document_pdfs, issued_document_previews,
    issued_document_signatures, lapsing_memberships, legal_entities, lesson_checkin_codes,
    list_files, list_previews, lists, loan_request_decisions, loan_requests, login_failures,
    magic_link_confirmations, magic_links, mail_reply_tos, mail_server_tests, mail_servers, me,
    members, membership_application_bulk_decisions, membership_application_decisions,
    membership_application_flows, membership_application_payments,
    membership_application_signatures, membership_applications, membership_book,
    membership_categories, membership_custom_values, membership_fees, membership_numbers,
    membership_period_charge_candidates, membership_period_charges, membership_period_exemptions,
    membership_periods, membership_ratifications, membership_renewals, membership_status_changes,
    membership_status_rules, membership_statuses, membership_types, memberships, merge_reversals,
    merges, movement_classifications, movement_edits, movement_impacts, movements, my_locale,
    national_holidays, not_duplicates, notes, notice_drafts, notice_pages, notice_publications,
    notices, notification_attachments, notification_preferences, notifications, oauth,
    oauth_authorizations, oauth_connections, oauth_grants, occurrence_pages, occurrence_records,
    occurrence_recoveries, occurrences, offer_addons, offer_dunning_policies,
    offer_enrollment_bulk, offer_enrollments, offer_loan_kits, offer_occurrence_generations,
    offer_occurrences, offer_options, offer_order, offer_pass_rules, offer_prices,
    offer_requirements, offer_rule_previews, offer_schedules, offer_teachers,
    offer_type_requirements, offer_types, offers, office_endings, office_role_grants, offices,
    online_payments, open_cash, operator_actions, operator_invitation_acceptances,
    operator_invitations, operator_statuses, operator_two_factor_resets, option_lists,
    organization_charges, organization_contact_points, organization_duplicates,
    organization_estimates, organization_invoices, organization_payments, organization_photos,
    organization_relation_endings, organization_relations, organization_restorations,
    organizations, parties, party_activity, party_cities, party_estimates, party_invoices,
    passkey_challenges, passkey_login_challenges, passkey_logins, passkeys,
    password_reset_confirmations, password_resets, payee_account_verifications,
    payment_bulk_receipts, payment_methods, payment_receipts, payment_refunds, payment_voids,
    payments, payout_batch_xmls, payout_batches, paypal_accounts, paypal_returns,
    pending_loan_kits, person_access, person_anonymizations, person_archives, person_cards,
    person_charges, person_checks, person_condition_checks, person_conditions,
    person_consent_batches, person_consents, person_contact_points, person_credit,
    person_custom_values, person_data_exports, person_documents, person_enrollments,
    person_expense_claims, person_exports, person_imports, person_issued_document_previews,
    person_issued_documents, person_labels, person_passes, person_payee_accounts, person_payments,
    person_photos, person_register, person_relation_endings, person_relations,
    person_relationship_customs, person_relationship_endings, person_relationships,
    person_restorations, person_standing_groups, person_summaries, person_tags, person_tax_summary,
    person_tax_summary_documents, persons, places, platform_operators, platform_other_sessions,
    platform_passkey_challenges, platform_passkey_login_challenges, platform_passkey_logins,
    platform_passkeys, platform_profile, platform_profile_passwords, platform_profile_sessions,
    platform_recovery_codes, platform_sessions, platform_tenant_archives, platform_tenant_exports,
    platform_tenant_restorations, platform_tenant_statuses, platform_tenants,
    platform_two_factor_confirmations, platform_two_factor_setups,
    platform_two_factor_verifications, portal_absences, portal_announcements,
    portal_asset_categories, portal_asset_loans, portal_booking_needs, portal_bookings,
    portal_card_pdfs, portal_card_wallets, portal_cards, portal_conduct,
    portal_conduct_acceptances, portal_consents, portal_contact_points, portal_custom_values,
    portal_document_files, portal_document_requests, portal_documents,
    portal_engagement_acknowledgements, portal_engagements, portal_enrollments, portal_family,
    portal_family_signups, portal_fiscal_documents, portal_issued_document_signatures,
    portal_issued_documents, portal_lesson_checkins, portal_lessons, portal_loan_requests,
    portal_membership_applications, portal_memberships, portal_notices, portal_offer_notices,
    portal_offers, portal_payment_options, portal_payments, portal_people, portal_person_documents,
    portal_person_photos, portal_primary_contact_points, portal_profile_gaps, portal_profiles,
    portal_recoveries, portal_register, portal_reviews, portal_safeguarding_reports,
    portal_tax_summary, practice_types, practices, price_lists, price_rule_catalog,
    price_rule_previews, price_rules, profile_applications, profiles, project_images,
    project_statuses, project_tasks, projects, public_access_recoveries, public_bookable_spaces,
    public_booking_payments, public_booking_slots, public_bookings, public_cards, public_checkin,
    public_documents, public_exports, public_notices, public_offers, public_places,
    public_space_slots, public_tax_codes, public_transparency, public_unsubscribes,
    public_widget_origins, public_widgets, query_catalog, query_files, query_previews,
    rasd_records, receipt_counters, recovery_grants, relation_types, relationship_types,
    reminder_previews, report_lines, resolved_terms, revenue_categories, revenue_natures,
    revenue_overview, role_assignment_endings, role_assignments, roles, safeguarding,
    safeguarding_channels, safeguarding_officers, safeguarding_report_statuses,
    safeguarding_reports, search, seasons, section_revenue, section_revenue_exports,
    seen_notifications, sent_email_cancellations, sent_email_resends, sent_email_retries,
    sent_emails, sessions, signups, site, site_icon, site_manifest, site_wallet_images,
    space_booking_exports, space_booking_settings, space_checkin_lists, space_closures, space_days,
    space_occupations, space_slots, spaces, sso_dev, sso_logins, sso_providers, staff_hours,
    staff_roles, staff_thresholds, standing_group_member_batches, standing_group_member_changes,
    standing_group_member_endings, standing_group_members, standing_groups, stripe_accounts,
    stripe_returns, structure, tags, task_files, task_moves, task_statuses, tax_codes, tax_rules,
    tax_summaries, tax_summary_exports, teaching, template_texts, tenant_exports, tenant_icons,
    tenant_language, tenant_modules, tenant_theme, terms, timeline, tls_ask, trash_restorations,
    trashed_organizations, trashed_persons, two_factor, two_factor_activations,
    two_factor_deactivations, two_factor_recovery_codes, two_factor_setups,
    two_factor_verifications, unit_types, units, volunteer_coverage, wallet_pass_heroes,
    wallet_pass_issuers, wallet_passes, webhook_tests, webhooks, widget_origins, widgets,
};
use crate::http::handlers::{notification_channels, portal_notification_channels, telegram_bots};
use crate::*;

/// Contratto dell'API: generato dalle annotazioni degli handler, da cui il frontend genera i tipi
/// (`cargo run -- openapi`, poi `npm run gen:api` in web/).
#[derive(utoipa::OpenApi)]
#[openapi(
    info(title = "Civica", description = "API di un ente: ogni richiesta appartiene all'ente del dominio. \
Accesso con la sessione delle pagine o con una chiave dell'ente (`Authorization: Bearer gak_…`, senza cookie): \
`/v1` vuole la lettura in Iscrizioni e attività; le altre rotte girano come l'account che ha creato la chiave, \
con i permessi dei suoi ruoli e al più il livello della chiave nell'area del percorso (GET lettura, il resto \
scrittura), 120 richieste al minuto."),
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
        .routes(routes!(engagements::index, engagements::store))
        .routes(routes!(
            engagements::show,
            engagements::update,
            engagements::destroy
        ))
        .routes(routes!(engagement_letters::store))
        .routes(routes!(engagement_letter_previews::store))
        .routes(routes!(portal_engagements::index))
        .routes(routes!(portal_engagement_acknowledgements::store))
        .routes(routes!(compensation_previews::show))
        .routes(routes!(engagement_compensations::store))
        .routes(routes!(compensations::index))
        .routes(routes!(compensations::update, compensations::destroy))
        .routes(routes!(
            person_payee_accounts::show,
            person_payee_accounts::store
        ))
        .routes(routes!(payee_account_verifications::store))
        .routes(routes!(payout_batches::index, payout_batches::store))
        .routes(routes!(payout_batch_xmls::show))
        .routes(routes!(staff_roles::index))
        .routes(routes!(expense_claims::index))
        .routes(routes!(expense_claims::update, expense_claims::destroy))
        .routes(routes!(person_expense_claims::store))
        .routes(routes!(expense_claim_decisions::store))
        .routes(routes!(
            insurance_policies::index,
            insurance_policies::store
        ))
        .routes(routes!(
            insurance_policies::update,
            insurance_policies::destroy
        ))
        .routes(routes!(volunteer_coverage::show))
        .routes(routes!(staff_thresholds::index))
        .routes(routes!(compensation_declarations::update))
        .routes(routes!(safeguarding::index))
        .routes(routes!(safeguarding_officers::update))
        .routes(routes!(conduct_codes::store))
        .routes(routes!(conduct_codes::update, conduct_codes::destroy))
        .routes(routes!(conduct_pending::index))
        .routes(routes!(conduct_acceptances::store))
        .routes(routes!(portal_conduct::index))
        .routes(routes!(portal_conduct_acceptances::store))
        .routes(routes!(safeguarding_channels::index))
        .routes(routes!(portal_safeguarding_reports::store))
        .routes(routes!(safeguarding_reports::index))
        .routes(routes!(safeguarding_reports::show))
        .routes(routes!(safeguarding_report_statuses::store))
}

/// Contabilità per cassa: conti, saldi, spese, giroconti, tag, centri di costo, prima nota (F10).
fn ledger_routes() -> Api {
    Api::new()
        .routes(routes!(movements::index))
        .routes(routes!(cash_accounts::index, cash_accounts::store))
        .routes(routes!(cash_accounts::update, cash_accounts::destroy))
        .routes(routes!(cash_account_openings::update))
        .routes(routes!(cash_transfers::store))
        .routes(routes!(cash_transfers::destroy))
        .routes(routes!(charge_cancellations::store))
        .routes(routes!(charge_amounts::update))
        .routes(routes!(charge_installments::update))
        .routes(routes!(installment_due_dates::update))
        .routes(routes!(installment_merges::store))
        .routes(routes!(cash_entries::store))
        .routes(routes!(cash_entries::update, cash_entries::destroy))
        .routes(routes!(expenses::index, expenses::store))
        .routes(routes!(expenses::update, expenses::destroy))
        .routes(routes!(
            expense_attachments::update,
            expense_attachments::show
        ))
        .routes(routes!(tags::index, tags::store))
        .routes(routes!(tags::update, tags::destroy))
        .routes(routes!(report_lines::index))
        .routes(routes!(cash_statements::index))
        .routes(routes!(cash_statements::show, cash_statements::update))
        .routes(routes!(cash_statement_movements::index))
        .routes(routes!(five_per_thousand_statements::index))
        .routes(routes!(
            five_per_thousand_statements::show,
            five_per_thousand_statements::update,
            five_per_thousand_statements::destroy
        ))
        .routes(routes!(fundraising_statements::index))
        .routes(routes!(
            fundraising_statements::show,
            fundraising_statements::update
        ))
        .routes(routes!(cost_centers::index, cost_centers::store))
        .routes(routes!(cost_centers::update, cost_centers::destroy))
        .routes(routes!(movement_classifications::store))
        .routes(routes!(movement_impacts::store))
        .routes(routes!(movement_edits::update, movement_edits::destroy))
        .routes(routes!(practice_types::index))
        .routes(routes!(practices::index, practices::store))
        .routes(routes!(
            practices::show,
            practices::update,
            practices::destroy
        ))
        .routes(routes!(public_transparency::show))
        .routes(routes!(public_notices::show))
        .routes(routes!(home::show))
        .routes(routes!(home_layout::update))
        .routes(routes!(announcements::index, announcements::store))
        .routes(routes!(
            announcements::show,
            announcements::update,
            announcements::destroy
        ))
        .routes(routes!(announcement_previews::store))
        .routes(routes!(portal_announcements::index))
        .routes(routes!(injuries::index, injuries::store))
        .routes(routes!(injuries::show, injuries::update, injuries::destroy))
        .routes(routes!(injury_files::index, injury_files::store))
        .routes(routes!(injury_files::show, injury_files::destroy))
        .routes(routes!(lesson_checkin_codes::show))
        .routes(routes!(
            portal_lesson_checkins::show,
            portal_lesson_checkins::store
        ))
        .routes(routes!(rasd_records::index))
        .routes(routes!(rasd_records::store))
        .routes(routes!(rasd_records::update, rasd_records::destroy))
        .routes(routes!(template_texts::store))
        .routes(routes!(lists::index))
        .routes(routes!(list_previews::show))
        .routes(routes!(list_files::show))
        .routes(routes!(query_catalog::index))
        .routes(routes!(query_previews::show))
        .routes(routes!(query_files::show))
        .routes(routes!(exports::index))
        .routes(routes!(export_templates::store))
        .routes(routes!(export_templates::update, export_templates::destroy))
        .routes(routes!(export_template_files::show))
        .routes(routes!(export_runs::store))
        .routes(routes!(export_run_files::show))
        .routes(routes!(public_exports::show))
        .routes(routes!(
            portal_document_requests::index,
            portal_document_requests::store
        ))
        .routes(routes!(document_requests::index))
        .routes(routes!(document_request_decisions::store))
        .routes(routes!(document_request_bulk_decisions::store))
        .routes(routes!(
            notification_preferences::index,
            notification_preferences::update
        ))
        .routes(routes!(notifications::index))
        .routes(routes!(notification_attachments::show))
        .routes(routes!(seen_notifications::store))
        .routes(routes!(
            public_unsubscribes::show,
            public_unsubscribes::store
        ))
        .routes(routes!(public_access_recoveries::show))
        .routes(routes!(public_access_recoveries::object))
}

/// Organi e cariche (F10).
fn governance_routes() -> Api {
    Api::new()
        .routes(routes!(governance_catalog::show))
        .routes(routes!(bodies::index, bodies::update))
        .routes(routes!(bodies::destroy))
        .routes(routes!(body_publications::update))
        .routes(routes!(offices::store))
        .routes(routes!(offices::update, offices::destroy))
        .routes(routes!(office_endings::store))
        .routes(routes!(office_role_grants::update))
        .routes(routes!(governance_warnings::show))
}

/// Punti di contatto di persone e organizzazioni.
fn contact_routes() -> Api {
    Api::new()
        .routes(routes!(person_contact_points::index))
        .routes(routes!(organization_contact_points::index))
        .routes(routes!(contact_points::store))
        .routes(routes!(contact_points::update, contact_points::destroy))
        .routes(routes!(contact_channels::index))
        .routes(routes!(contact_logs::index, contact_logs::store))
        .routes(routes!(contact_logs::update, contact_logs::destroy))
        .routes(routes!(organizations::show))
        .routes(routes!(
            organization_photos::show,
            organization_photos::update,
            organization_photos::destroy
        ))
        .routes(routes!(
            person_photos::show,
            person_photos::update,
            person_photos::destroy
        ))
        .routes(routes!(organization_relations::index))
        .routes(routes!(organization_relations::store))
        .routes(routes!(
            organization_relations::update,
            organization_relations::destroy
        ))
        .routes(routes!(organization_relation_endings::store))
}

/// Progetti e stati delle cose da fare.
fn project_routes() -> Api {
    Api::new()
        .routes(routes!(projects::index, projects::store))
        .routes(routes!(projects::show, projects::update, projects::destroy))
        .routes(routes!(project_statuses::update))
        .routes(routes!(
            project_images::show,
            project_images::update,
            project_images::destroy
        ))
        .routes(routes!(task_statuses::index, task_statuses::update))
        .routes(routes!(project_tasks::index, project_tasks::store))
        .routes(routes!(
            project_tasks::show,
            project_tasks::update,
            project_tasks::destroy
        ))
        .routes(routes!(task_moves::store))
        .routes(routes!(task_files::index, task_files::store))
        .routes(routes!(task_files::show, task_files::destroy))
}

/// Inventario, consegne e inventari periodici (F9).
fn inventory_routes() -> Api {
    Api::new()
        .routes(routes!(asset_options::index))
        .routes(routes!(asset_categories::index, asset_categories::update))
        .routes(routes!(assets::index, assets::store))
        .routes(routes!(assets::show))
        .routes(routes!(assets::update, assets::destroy))
        .routes(routes!(asset_labels::index))
        .routes(routes!(asset_maintenance::store))
        .routes(routes!(
            asset_maintenance::update,
            asset_maintenance::destroy
        ))
        .routes(routes!(asset_stocks::index, asset_stocks::update))
        .routes(routes!(asset_loans::index, asset_loans::store))
        .routes(routes!(asset_loan_returns::store))
        .routes(routes!(asset_loan_accessory_returns::store))
        .routes(routes!(asset_loan_handovers::store))
        .routes(routes!(asset_loan_damages::store))
        .routes(routes!(portal_asset_categories::index))
        .routes(routes!(
            portal_loan_requests::store,
            portal_loan_requests::index
        ))
        .routes(routes!(loan_requests::index))
        .routes(routes!(loan_request_decisions::store))
        .routes(routes!(offer_loan_kits::show, offer_loan_kits::update))
        .routes(routes!(pending_loan_kits::index))
        .routes(routes!(asset_loan_signatures::store))
        .routes(routes!(asset_loan_pdfs::show))
        .routes(routes!(portal_asset_loans::index))
        .routes(routes!(
            inventory_sessions::index,
            inventory_sessions::store
        ))
        .routes(routes!(
            inventory_sessions::show,
            inventory_sessions::update,
            inventory_sessions::destroy
        ))
        .routes(routes!(inventory_scans::store))
        .routes(routes!(inventory_session_closures::store))
        .routes(routes!(inventory_session_reports::show))
}

/// Prenotazioni pubbliche, ingressi e disponibilità (F8).
fn event_routes() -> Api {
    Api::new()
        .routes(routes!(public_bookable_spaces::index))
        .routes(routes!(public_space_slots::index))
        .routes(routes!(public_space_slots::days))
        .routes(routes!(public_bookings::store))
        .routes(routes!(public_booking_payments::store))
        .routes(routes!(public_bookings::show))
        .routes(routes!(public_bookings::cancel))
        .routes(routes!(public_bookings::claim))
        .routes(routes!(public_booking_slots::index))
        .routes(routes!(public_bookings::reschedule))
        .routes(routes!(family_signups::show, family_signups::store))
        .routes(routes!(
            space_checkin_lists::index,
            space_checkin_lists::update
        ))
        .routes(routes!(checkin_accesses::index, checkin_accesses::store))
        .routes(routes!(checkin_access_revocations::store))
        .routes(routes!(checkin_scans::store))
        .routes(routes!(public_checkin::store))
        .routes(routes!(public_checkin::bookings))
        .routes(routes!(checkin_lists::index))
        .routes(routes!(inbound_hook_calls::show, inbound_hook_calls::store))
        .routes(routes!(public_checkin::sync))
}

/// I file dei documenti della persona, col limite del corpo alzato per loro sole.
fn document_file_routes() -> Api {
    Api::new()
        .routes(routes!(document_files::update, document_files::show))
        .routes(routes!(
            portal_document_files::update,
            portal_document_files::show
        ))
        .body_limit(crate::actions::document_files::MAX_BYTES + (64 << 10))
}

/// I file dei beni, col limite del corpo alzato per loro soli.
fn asset_file_routes() -> Api {
    Api::new()
        .routes(routes!(asset_files::index, asset_files::store))
        .routes(routes!(asset_files::show, asset_files::destroy))
        .body_limit(crate::actions::document_files::MAX_BYTES + (64 << 10))
}

fn routes_1() -> Api {
    Api::new()
        .routes(routes!(sessions::store))
        .routes(routes!(sessions::destroy))
        .routes(routes!(me::show))
        .routes(routes!(account_passwords::update))
        .routes(routes!(account_email_changes::store))
        .routes(routes!(email_change_confirmations::store))
        .routes(routes!(
            oauth_authorizations::show,
            oauth_authorizations::store
        ))
        .routes(routes!(oauth_grants::index))
        .routes(routes!(oauth_grants::destroy))
        .routes(routes!(oauth_connections::index))
        .routes(routes!(oauth_connections::destroy))
        .routes(routes!(sso_providers::index))
        .routes(routes!(sso_logins::start))
        .routes(routes!(password_resets::store))
        .routes(routes!(password_reset_confirmations::store))
        .routes(routes!(magic_links::store))
        .routes(routes!(magic_link_confirmations::store))
        .routes(routes!(account_invitations::store))
        .routes(routes!(invitation_acceptances::store))
        .routes(routes!(two_factor::show))
        .routes(routes!(two_factor_setups::store))
        .routes(routes!(two_factor_activations::store))
        .routes(routes!(two_factor_recovery_codes::store))
        .routes(routes!(two_factor_deactivations::store))
        .routes(routes!(two_factor_verifications::store))
        .routes(routes!(passkeys::index))
        .routes(routes!(passkey_challenges::store))
        .routes(routes!(passkeys::store))
        .routes(routes!(passkeys::update, passkeys::destroy))
        .routes(routes!(passkey_login_challenges::store))
        .routes(routes!(passkey_logins::store))
        .routes(routes!(persons::index, persons::store))
        .routes(routes!(persons::show, persons::update, persons::destroy))
        .routes(routes!(person_archives::update, person_archives::destroy))
        .routes(routes!(person_tags::index))
        .routes(routes!(person_tags::update))
        .routes(routes!(search::index))
        .routes(routes!(parties::index))
        .routes(routes!(party_cities::index))
        .routes(routes!(party_estimates::index))
        .routes(routes!(party_activity::index))
        .routes(routes!(party_invoices::index))
        .routes(routes!(places::index))
        .routes(routes!(public_places::index))
        .routes(routes!(public_tax_codes::store))
        .routes(routes!(tax_codes::store))
        .routes(routes!(duplicates::index))
        .routes(routes!(not_duplicates::store))
        .routes(routes!(merges::store))
        .routes(routes!(merges::index))
        .routes(routes!(merge_reversals::store))
        .routes(routes!(deceased::store, deceased::destroy))
        .routes(routes!(person_exports::show))
        .routes(routes!(person_labels::index))
        .routes(routes!(person_imports::store))
        .routes(routes!(imports::store, imports::index))
        .routes(routes!(imports::destroy))
        .routes(routes!(import_runs::store))
        .routes(routes!(import_reversals::store))
        .routes(routes!(bulk_changes::store, bulk_changes::index))
        .routes(routes!(bulk_changes::show))
        .routes(routes!(bulk_change_runs::store))
        .routes(routes!(bulk_change_reversals::store))
        .routes(routes!(import_mappings::index, import_mappings::update))
        .routes(routes!(my_locale::update))
        .routes(routes!(person_data_exports::show))
        .routes(routes!(person_anonymizations::store))
        .routes(routes!(tenant_language::show, tenant_language::update))
        .routes(routes!(
            family_signup_settings::show,
            family_signup_settings::update
        ))
        .routes(routes!(family_signup_flows::update))
        .routes(routes!(tenant_modules::update))
        .routes(routes!(tenant_theme::update))
        .routes(routes!(tenant_icons::update, tenant_icons::destroy))
        .routes(routes!(trashed_persons::index))
        .routes(routes!(person_restorations::store))
        .routes(routes!(trash_restorations::store))
        .routes(routes!(trashed_organizations::index))
        .routes(routes!(organization_restorations::store))
        .routes(routes!(organization_duplicates::index))
        .routes(routes!(organization_duplicates::store))
        .routes(routes!(timeline::index))
        .routes(routes!(notes::index, notes::store))
        .routes(routes!(notes::update, notes::destroy))
        .routes(routes!(structure::show))
        .routes(routes!(person_conditions::index))
        .routes(routes!(person_condition_checks::store))
        .routes(routes!(terms::index, terms::update))
        .routes(routes!(resolved_terms::index))
        .routes(routes!(offer_types::index, offer_types::store))
        .routes(routes!(offer_types::update, offer_types::destroy))
        .routes(routes!(inherited_offer_types::index))
        .routes(routes!(config_exports::show))
        .routes(routes!(config_imports::store))
        .routes(routes!(config_schema::show))
        .routes(routes!(profiles::index))
        .routes(routes!(profile_applications::store))
        .routes(routes!(membership_types::index, membership_types::store))
}

fn routes_2() -> Api {
    Api::new()
        .routes(routes!(membership_types::update, membership_types::destroy))
        .routes(routes!(wallet_passes::show, wallet_passes::update))
        .routes(routes!(
            wallet_pass_issuers::update,
            wallet_pass_issuers::destroy
        ))
        .routes(routes!(
            wallet_pass_heroes::update,
            wallet_pass_heroes::destroy
        ))
        .routes(routes!(membership_status_rules::index))
        .routes(routes!(membership_status_rules::update))
        .routes(routes!(memberships::index, memberships::store))
        .routes(routes!(memberships::show, memberships::destroy))
        .routes(routes!(membership_periods::store))
        .routes(routes!(
            membership_periods::update,
            membership_periods::destroy
        ))
        .routes(routes!(membership_period_charge_candidates::index))
        .routes(routes!(
            membership_period_charges::store,
            membership_period_charges::update,
            membership_period_charges::destroy
        ))
        .routes(routes!(
            membership_period_exemptions::update,
            membership_period_exemptions::destroy
        ))
        .routes(routes!(membership_fees::store))
        .routes(routes!(membership_numbers::update))
        .routes(routes!(membership_statuses::update))
        .routes(routes!(membership_status_changes::store))
        .routes(routes!(
            membership_status_changes::update,
            membership_status_changes::destroy
        ))
        .routes(routes!(
            membership_applications::index,
            membership_applications::store
        ))
        .routes(routes!(
            membership_application_flows::show,
            membership_application_flows::update
        ))
        .routes(routes!(membership_application_decisions::store))
        .routes(routes!(membership_application_bulk_decisions::store))
        .routes(routes!(membership_application_signatures::store))
        .routes(routes!(membership_application_payments::store))
        .routes(routes!(membership_ratifications::index))
        .routes(routes!(members::index))
        .routes(routes!(lapsing_memberships::index))
        .routes(routes!(lapsing_memberships::store))
        .routes(routes!(membership_ratifications::store))
        .routes(routes!(membership_book::show))
        .routes(routes!(coming_of_age::index))
        .routes(routes!(membership_categories::update))
        .routes(routes!(membership_custom_values::update))
        .routes(routes!(membership_renewals::store))
        .routes(routes!(
            affiliation_bodies::index,
            affiliation_bodies::update
        ))
        .routes(routes!(cards::index, cards::store))
        .routes(routes!(card_types::index))
        .routes(routes!(person_cards::index))
        .routes(routes!(card_numbers::update))
        .routes(routes!(card_batches::store))
        .routes(routes!(cards::update, cards::destroy))
        .routes(routes!(card_exports::show))
        .routes(routes!(consent_kinds::index, consent_kinds::store))
        .routes(routes!(consent_kinds::update, consent_kinds::destroy))
        .routes(routes!(notices::index, notices::store))
        .routes(routes!(notices::update, notices::destroy, notices::amend))
        .routes(routes!(notice_drafts::store))
        .routes(routes!(notice_publications::store))
        .routes(routes!(notice_pages::index, notice_pages::update))
        .routes(routes!(person_consents::index, person_consents::store))
        .routes(routes!(person_consent_batches::store))
        .routes(routes!(issued_document_signatures::store))
        .routes(routes!(offer_enrollment_bulk::store))
        .routes(routes!(enrollment_batches::store))
        .routes(routes!(installment_batches::store))
        .routes(routes!(installment_batches::preview))
        .routes(routes!(asset_batches::store))
        .routes(routes!(enrollment_acceptances::store))
        .routes(routes!(offer_addons::index, offer_addons::update))
        .routes(routes!(revenue_natures::index))
        .routes(routes!(
            revenue_categories::index,
            revenue_categories::update
        ))
        .routes(routes!(offer_prices::index, offer_prices::update))
        .routes(routes!(installment_plans::index, installment_plans::update))
        .routes(routes!(person_charges::index, person_charges::store))
        .routes(routes!(payments::index, payments::store))
        .routes(routes!(payments::destroy))
        .routes(routes!(person_payments::index))
        .routes(routes!(payment_receipts::store))
        .routes(routes!(payment_bulk_receipts::store))
        .routes(routes!(document_issuances::store))
        .routes(routes!(fiscal_document_reissues::store))
        .routes(routes!(fiscal_documents::show))
        .routes(routes!(fiscal_document_archives::show))
        .routes(routes!(public_documents::show))
        .routes(routes!(tax_rules::index))
        .routes(routes!(fiscal_credit_notes::store))
        .routes(routes!(person_tax_summary::show))
        .routes(routes!(person_tax_summary_documents::store))
        .routes(routes!(tax_summaries::index))
        .routes(routes!(tax_summary_exports::show))
        .routes(routes!(online_payments::store))
        .routes(routes!(payment_methods::index))
        .routes(routes!(payment_methods::update))
        .routes(routes!(paypal_accounts::update, paypal_accounts::destroy))
        .routes(routes!(paypal_returns::show))
        .routes(routes!(stripe_accounts::update, stripe_accounts::destroy))
        .routes(routes!(stripe_returns::show))
        .routes(routes!(fake_webhooks::store))
        .routes(routes!(fake_checkouts::show))
        .routes(routes!(payment_voids::store))
        .routes(routes!(donations::store))
        .routes(routes!(portal_family::index))
        .routes(routes!(
            portal_family_signups::show,
            portal_family_signups::store,
            portal_family_signups::destroy
        ))
        .routes(routes!(children::store))
        .routes(routes!(co_guardians::store))
        .routes(routes!(portal_people::index))
        .routes(routes!(portal_people::show))
        .routes(routes!(portal_bookings::index))
        .routes(routes!(portal_bookings::show))
        .routes(routes!(portal_booking_needs::show))
        .routes(routes!(
            portal_person_photos::show,
            portal_person_photos::update,
            portal_person_photos::destroy
        ))
}

fn routes_3() -> Api {
    Api::new()
        .routes(routes!(portal_tax_summary::show))
        .routes(routes!(portal_profile_gaps::index))
        .routes(routes!(portal_profiles::show, portal_profiles::update))
        .routes(routes!(
            portal_custom_values::show,
            portal_custom_values::update
        ))
        .routes(routes!(portal_contact_points::store))
        .routes(routes!(
            portal_contact_points::update,
            portal_contact_points::destroy
        ))
        .routes(routes!(portal_primary_contact_points::store))
        .routes(routes!(portal_consents::store))
        .routes(routes!(portal_reviews::index))
        .routes(routes!(portal_reviews::store))
        .routes(routes!(data_reviews::index, data_reviews::store))
        .routes(routes!(data_reviews::update, data_reviews::destroy))
        .routes(routes!(portal_notices::show))
        .routes(routes!(portal_fiscal_documents::show))
        .routes(routes!(portal_payments::store))
        .routes(routes!(portal_payment_options::show))
        .routes(routes!(portal_cards::index))
        .routes(routes!(portal_memberships::index))
        .routes(routes!(portal_card_pdfs::show))
        .routes(routes!(portal_card_wallets::show))
        .routes(routes!(
            portal_person_documents::index,
            portal_person_documents::store
        ))
        .routes(routes!(portal_documents::index))
        .routes(routes!(portal_issued_documents::index))
        .routes(routes!(portal_issued_document_signatures::store))
        .routes(routes!(portal_offers::index))
        .routes(routes!(portal_enrollments::store))
        .routes(routes!(
            portal_membership_applications::index,
            portal_membership_applications::store
        ))
        .routes(routes!(portal_offer_notices::index))
        .routes(routes!(public_offers::index))
        .routes(routes!(public_offers::calendar))
        .routes(routes!(widget_origins::index, widget_origins::update))
        .routes(routes!(public_widget_origins::index))
        .routes(routes!(widgets::index, widgets::store))
        .routes(routes!(widgets::update, widgets::destroy))
        .routes(routes!(public_widgets::show))
        .routes(routes!(spaces::index, spaces::store))
        .routes(routes!(spaces::update, spaces::destroy))
        .routes(routes!(space_closures::store))
        .routes(routes!(space_closures::update, space_closures::destroy))
        .routes(routes!(space_occupations::index))
        .routes(routes!(offer_schedules::index, offer_schedules::store))
        .routes(routes!(offer_schedules::update, offer_schedules::destroy))
        .routes(routes!(offer_occurrence_generations::store))
        .routes(routes!(occurrences::index))
        .routes(routes!(occurrence_pages::index))
        .routes(routes!(occurrences::show, occurrences::destroy))
        .routes(routes!(offer_occurrences::store))
        .routes(routes!(offer_teachers::index, offer_teachers::update))
        .routes(routes!(teaching::show))
        .routes(routes!(teaching::index))
        .routes(routes!(holidays::index, holidays::store))
        .routes(routes!(national_holidays::store))
        .routes(routes!(holidays::update, holidays::destroy))
        .routes(routes!(occurrence_records::update))
        .routes(routes!(occurrence_recoveries::store))
        .routes(routes!(
            enrollment_attendance::index,
            enrollment_attendance::update
        ))
        .routes(routes!(staff_hours::index))
        .routes(routes!(
            enrollment_assignments::index,
            enrollment_assignments::store
        ))
        .routes(routes!(portal_lessons::index))
        .routes(routes!(portal_register::index))
        .routes(routes!(portal_absences::store))
        .routes(routes!(portal_recoveries::index))
        .routes(routes!(recovery_grants::store))
        .routes(routes!(section_revenue::index))
        .routes(routes!(fiscal_series::index))
        .routes(routes!(section_revenue_exports::show))
        .routes(routes!(revenue_overview::show))
        .routes(routes!(webhooks::index, webhooks::store))
        .routes(routes!(webhooks::update, webhooks::destroy))
        .routes(routes!(webhook_tests::store))
        .routes(routes!(
            mail_servers::show,
            mail_servers::update,
            mail_servers::destroy
        ))
        .routes(routes!(
            telegram_bots::show,
            telegram_bots::update,
            telegram_bots::destroy
        ))
        .routes(routes!(
            notification_channels::show,
            notification_channels::update
        ))
        .routes(routes!(
            portal_notification_channels::show,
            portal_notification_channels::update
        ))
        .routes(routes!(portal_notification_channels::verify))
        .routes(routes!(mail_reply_tos::update))
        .routes(routes!(mail_server_tests::store))
        .routes(routes!(sent_emails::index))
        .routes(routes!(sent_emails::show))
        .routes(routes!(sent_email_retries::store))
        .routes(routes!(sent_email_cancellations::store))
        .routes(routes!(sent_email_resends::store))
        .routes(routes!(api_enrollments::index))
        .routes(routes!(api_offers::index))
        .routes(routes!(api_keys::index, api_keys::store))
        .routes(routes!(api_key_revocations::store))
        .routes(routes!(tenant_exports::show))
        .routes(routes!(
            space_booking_settings::show,
            space_booking_settings::update
        ))
        .routes(routes!(space_slots::index))
        .routes(routes!(space_days::index))
        .routes(routes!(bookable_spaces::index))
        .routes(routes!(bookable_space_hours::index))
        .routes(routes!(bookings::store, bookings::index))
        .routes(routes!(booking_pages::index))
        .routes(routes!(booking_tags::index))
        .routes(routes!(booking_cancellations::store))
        .routes(routes!(booking_confirmations::store))
        .routes(routes!(booking_rejections::store))
        .routes(routes!(bookings::show, bookings::update))
        .routes(routes!(booking_statuses::store))
        .routes(routes!(booking_activity::index))
        .routes(routes!(booking_payments::index))
        .routes(routes!(booking_notes::index, booking_notes::store))
        .routes(routes!(
            booking_signatures::index,
            booking_signatures::store
        ))
        .routes(routes!(space_booking_exports::show))
        .routes(routes!(price_lists::index, price_lists::store))
        .routes(routes!(inbound_hooks::index, inbound_hooks::store))
        .routes(routes!(inbound_hooks::update, inbound_hooks::destroy))
        .routes(routes!(price_lists::update, price_lists::destroy))
        .routes(routes!(offer_pass_rules::show, offer_pass_rules::update))
        .routes(routes!(person_passes::index))
        .routes(routes!(person_enrollments::index))
        .routes(routes!(person_register::index))
}

fn routes_4() -> Api {
    Api::new()
        .routes(routes!(public_cards::show))
        .merge(event_routes())
        .merge(inventory_routes())
        .merge(governance_routes())
        .merge(contact_routes())
        .merge(project_routes())
        .merge(staff_routes())
        .merge(ledger_routes())
        .routes(routes!(billing_documents::index))
        .routes(routes!(billing_document_lines::index))
        .routes(routes!(invoices::index, invoices::store))
        .routes(routes!(invoice_drafts::index, invoice_drafts::store))
        .routes(routes!(invoice_drafts::update, invoice_drafts::destroy))
        .routes(routes!(invoice_draft_issuances::store))
        .routes(routes!(invoice_draft_pdfs::show))
        .routes(routes!(organization_invoices::index))
        .routes(routes!(estimates::index, estimates::store))
        .routes(routes!(estimates::update, estimates::destroy))
        .routes(routes!(estimate_statuses::store))
        .routes(routes!(estimate_invoices::store))
        .routes(routes!(
            organization_charges::index,
            organization_charges::store
        ))
        .routes(routes!(organization_payments::index))
        .routes(routes!(organization_estimates::index))
        .routes(routes!(estimate_pdfs::show))
        .routes(routes!(estimate_emails::show, estimate_emails::store))
        .routes(routes!(
            fiscal_document_emails::show,
            fiscal_document_emails::store
        ))
        .routes(routes!(fiscal_document_bulk_emails::store))
        .routes(routes!(invoice_xmls::show))
        .routes(routes!(bank_accounts::index))
        .routes(routes!(bank_imports::store))
        .routes(routes!(bank_transactions::index))
        .routes(routes!(bank_transactions::show))
        .routes(routes!(
            bank_transaction_matches::store,
            bank_transaction_matches::destroy
        ))
        .routes(routes!(bank_transaction_assignments::store))
        .routes(routes!(open_cash::show))
        .routes(routes!(cash_closings::store, cash_closings::index))
        .routes(routes!(due_installments::index))
        .routes(routes!(reminder_previews::store))
        .routes(routes!(person_credit::index))
        .routes(routes!(payment_refunds::store))
        .routes(routes!(price_rules::index, price_rules::update))
        .routes(routes!(price_rule_catalog::index))
        .routes(routes!(price_rule_previews::store))
        .routes(routes!(price_rules::destroy))
        .routes(routes!(enrollment_transfers::store))
        .routes(routes!(enrollment_suspensions::store))
        .routes(routes!(enrollment_suspensions::destroy))
        .routes(routes!(dunning_policies::show, dunning_policies::update))
        .routes(routes!(offer_dunning_policies::update))
        .routes(routes!(offers::index, offers::store))
        .routes(routes!(offer_order::update))
        .routes(routes!(offers::show, offers::update, offers::destroy))
        .routes(routes!(offer_options::update))
        .routes(routes!(offer_requirements::update))
        .routes(routes!(offer_rule_previews::store))
        .routes(routes!(offer_type_requirements::update))
        .routes(routes!(enrollments::index))
        .routes(routes!(enrollment_facets::index))
        .routes(routes!(enrollments::show))
        .routes(routes!(enrollment_activity::index))
        .routes(routes!(offer_enrollments::index, offer_enrollments::store))
        .routes(routes!(enrollment_withdrawals::store))
        .routes(routes!(enrollment_withdrawal_previews::show))
        .routes(routes!(enrollment_choices::update))
        .routes(routes!(enrollment_dates::update))
        .routes(routes!(enrollment_summary_documents::store))
        .routes(routes!(enrollment_approvals::store))
        .routes(routes!(enrollment_signatures::store))
        .routes(routes!(standing_groups::index, standing_groups::store))
        .routes(routes!(standing_groups::update, standing_groups::destroy))
        .routes(routes!(
            standing_group_members::index,
            standing_group_members::store
        ))
        .routes(routes!(
            standing_group_members::update,
            standing_group_members::destroy
        ))
        .routes(routes!(person_standing_groups::index))
        .routes(routes!(standing_group_member_changes::store))
        .routes(routes!(standing_group_member_batches::store))
        .routes(routes!(standing_group_member_endings::store))
        .routes(routes!(document_types::index, document_types::store))
        .routes(routes!(document_types::update, document_types::destroy))
        .routes(routes!(person_documents::index, person_documents::store))
        .routes(routes!(document_verifications::store))
        .routes(routes!(documents::update, documents::destroy))
        .routes(routes!(
            document_templates::index,
            document_templates::store
        ))
        .routes(routes!(
            consistency_checks::index,
            consistency_checks::store
        ))
        .routes(routes!(
            consistency_checks::update,
            consistency_checks::destroy
        ))
        .routes(routes!(consistency_check_people::index))
        .routes(routes!(person_checks::index))
        .routes(routes!(person_summaries::show))
        .routes(routes!(branding::index))
        .routes(routes!(branding::update))
        .routes(routes!(branding_logos::update, branding_logos::destroy))
        .routes(routes!(
            branding_signatures::update,
            branding_signatures::destroy
        ))
}

fn routes_5() -> Api {
    Api::new()
        .routes(routes!(
            document_templates::show,
            document_templates::destroy
        ))
        .routes(routes!(document_template_versions::store))
        .routes(routes!(document_template_previews::store))
        .routes(routes!(
            person_issued_documents::index,
            person_issued_documents::store
        ))
        .routes(routes!(person_issued_document_previews::store))
        .routes(routes!(email_notices::index))
        .routes(routes!(email_notice_customizations::store))
        .routes(routes!(issued_document_pdfs::show))
        .routes(routes!(issued_document_previews::show))
        .routes(routes!(document_bundles::store))
        .routes(routes!(document_bundles::show))
        .routes(routes!(document_bundle_files::show))
        .routes(routes!(option_lists::index, option_lists::store))
        .routes(routes!(option_lists::update, option_lists::destroy))
        .routes(routes!(custom_fields::index, custom_fields::store))
        .routes(routes!(custom_fields::update, custom_fields::destroy))
        .routes(routes!(custom_field_groups::store))
        .routes(routes!(custom_field_groups::update))
        .routes(routes!(custom_field_groups::destroy))
        .routes(routes!(custom_field_group_names::update))
        .routes(routes!(
            person_custom_values::show,
            person_custom_values::update
        ))
        .routes(routes!(legal_entities::store))
        .routes(routes!(legal_entities::update, legal_entities::destroy))
        .routes(routes!(receipt_counters::update))
        .routes(routes!(invoice_counters::update))
        .routes(routes!(unit_types::store))
        .routes(routes!(unit_types::update, unit_types::destroy))
        .routes(routes!(units::index, units::store))
        .routes(routes!(units::update, units::destroy))
        .routes(routes!(seasons::index, seasons::store))
        .routes(routes!(seasons::update, seasons::destroy))
        .routes(routes!(roles::index, roles::store))
        .routes(routes!(roles::show, roles::update, roles::destroy))
        .routes(routes!(person_access::show))
        .routes(routes!(role_assignments::store))
        .routes(routes!(role_assignment_endings::store))
        .routes(routes!(
            relationship_types::index,
            relationship_types::store
        ))
        .routes(routes!(
            relationship_types::update,
            relationship_types::destroy
        ))
        .routes(routes!(person_relationships::index))
        .routes(routes!(person_relationships::store))
        .routes(routes!(
            person_relationships::update,
            person_relationships::destroy
        ))
        .routes(routes!(person_relationship_endings::store))
        .routes(routes!(person_relationship_customs::update))
        .routes(routes!(organizations::index, organizations::store))
        .routes(routes!(organizations::update, organizations::destroy))
        .routes(routes!(relation_types::index, relation_types::store))
        .routes(routes!(relation_types::update, relation_types::destroy))
        .routes(routes!(person_relations::index))
        .routes(routes!(person_relations::store))
        .routes(routes!(person_relations::update, person_relations::destroy))
        .routes(routes!(person_relation_endings::store))
        .routes(routes!(guardianships::index))
        .routes(routes!(guardianships::store))
        .routes(routes!(guardianships::update))
        .routes(routes!(guardianship_endings::store))
        .routes(routes!(domains::index, domains::store))
        .routes(routes!(domain_verifications::store))
        .routes(routes!(domains::destroy, domains::update))
        .routes(routes!(site::show))
        .routes(routes!(site_icon::show))
        .routes(routes!(site_wallet_images::show))
        .routes(routes!(site_manifest::show))
        .routes(routes!(handoffs::store))
        .routes(routes!(handoff_checks::store))
        .routes(routes!(handoff_redemptions::store))
}

/// Rotte fuori dalla risoluzione dell'ente: webhook dei provider, SSO e console della piattaforma.
fn platform_routes() -> Api {
    Api::new()
        .routes(routes!(tls_ask::show))
        .routes(routes!(email_bounces::store))
        .routes(routes!(platform_sessions::store))
        .routes(routes!(platform_sessions::show))
        .routes(routes!(platform_sessions::destroy))
        .routes(routes!(platform_two_factor_setups::show))
        .routes(routes!(platform_two_factor_confirmations::store))
        .routes(routes!(platform_two_factor_verifications::store))
        .routes(routes!(platform_tenants::index, platform_tenants::store))
        .routes(routes!(
            platform_tenants::show,
            platform_tenants::update,
            platform_tenant_archives::destroy
        ))
        .routes(routes!(platform_tenant_statuses::store))
        .routes(routes!(platform_tenant_archives::store))
        .routes(routes!(platform_tenant_restorations::store))
        .routes(routes!(
            platform_tenant_exports::store,
            platform_tenant_exports::show
        ))
        .routes(routes!(
            platform_operators::index,
            platform_operators::store
        ))
        .routes(routes!(
            platform_operators::update,
            platform_operators::destroy
        ))
        .routes(routes!(operator_statuses::store))
        .routes(routes!(operator_two_factor_resets::store))
        .routes(routes!(operator_invitations::store))
        .routes(routes!(operator_invitation_acceptances::store))
        .routes(routes!(platform_profile::show, platform_profile::update))
        .routes(routes!(platform_profile_passwords::store))
        .routes(routes!(platform_recovery_codes::store))
        .routes(routes!(platform_profile_sessions::destroy))
        .routes(routes!(platform_other_sessions::destroy))
        .routes(routes!(platform_passkeys::index))
        .routes(routes!(platform_passkey_challenges::store))
        .routes(routes!(platform_passkeys::store))
        .routes(routes!(
            platform_passkeys::update,
            platform_passkeys::destroy
        ))
        .routes(routes!(platform_passkey_login_challenges::store))
        .routes(routes!(platform_passkey_logins::store))
        .routes(routes!(operator_actions::index))
        .routes(routes!(login_failures::index))
        .routes(routes!(signups::store))
        .routes(routes!(access_recoveries::store))
        .routes(routes!(access_recoveries::index))
        .routes(routes!(access_recovery_completions::store))
        .routes(routes!(sso_logins::callback))
        .routes(routes!(sso_dev::show))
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
        .merge(document_file_routes())
        .merge(asset_file_routes())
}

/// Il contratto delle sole rotte dell'ente (per i tool MCP).
pub(crate) fn tenant_openapi() -> utoipa::openapi::OpenApi {
    api_router().doc
}

pub fn openapi() -> utoipa::openapi::OpenApi {
    let mut spec = api_router().doc;
    spec.merge(platform_routes().doc);
    spec
}

/// Il file delle rotte API di Laravel (prefisso `/api`).
pub fn routes(route: &mut Router) {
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
    route.post("/sso/dev/authorize", sso_dev::authorize);
    route.get("/docs", docs_page);
    route.get("/openapi.json", openapi_json);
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
