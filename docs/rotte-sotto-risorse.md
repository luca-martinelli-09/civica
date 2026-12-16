# Rotte: verbi diventati sotto-risorse (13/12/2026)

Punto 13 della [revisione del backend](reports/revisione-backend-2026-12-13.md), branch `revisione-backend-2`.
Ogni operazione fuori da `index`/`show`/`store`/`update`/`destroy` è diventata un modulo di risorsa
in `src/http/handlers/` (es. `bookings::confirm` → `booking_confirmations::store`), come chiede lo
standard di Laravel Rust. Cambiano l'`operationId` e, dove l'ultimo segmento era un verbo, il percorso;
metodo, corpo e risposte restano uguali. Web, test, limiti per IP (`guard.rs`) sono aggiornati.

Restano com'erano, perché chiamati da fuori o già stampati/condivisi: `public_bookings.cancel`/`claim`/`reschedule`,
`public_checkin.bookings`/`sync` (app di ingresso offline già installate), `public_offers.calendar` (calendari `.ics` sottoscritti),
`public_space_slots.days`, `public_access_recoveries.object`, `sso_logins.start`/`callback` (URL registrati presso il fornitore),
e le rotte OAuth della RFC e i webhook in arrivo, che non avevano verbi.

Chi chiama l'API da fuori (chiavi `gak_…`, connettore MCP) con i percorsi vecchi riceve 404: va aggiornato con questa tabella.
Le aree dei permessi di MCP e delle chiavi non cambiano per nessun percorso.

| Prima | Percorso prima | Ora | Percorso ora |
|---|---|---|---|
| `access_recoveries.complete` | `POST /platform/recoveries/{recovery}/complete` | `access_recovery_completions.store` | `POST /platform/recoveries/{recovery}/completion` |
| `account_email_changes.confirm` | `POST /auth/email-change/confirm` | `email_change_confirmations.store` | `POST /auth/email-change/confirmation` |
| `account_invitations.accept` | `POST /auth/invitation/accept` | `invitation_acceptances.store` | `POST /auth/invitation/acceptance` |
| `api_keys.revoke` | `POST /api-keys/{api_key}/revoke` | `api_key_revocations.store` | `POST /api-keys/{api_key}/revocation` |
| `asset_categories.upsert` | `PUT /asset-categories` | `asset_categories.update` | `PUT /asset-categories` (uguale) |
| `asset_loans.accessories_back` | `POST /asset-loans/{asset_loan}/accessories` | `asset_loan_accessory_returns.store` | `POST /asset-loans/{asset_loan}/accessory-returns` |
| `asset_loans.charge_damage` | `POST /asset-loans/{asset_loan}/damage` | `asset_loan_damages.store` | `POST /asset-loans/{asset_loan}/damage` (uguale) |
| `asset_loans.give_back` | `POST /asset-loans/{asset_loan}/return` | `asset_loan_returns.store` | `POST /asset-loans/{asset_loan}/return` (uguale) |
| `asset_loans.handover` | `POST /asset-loans/{asset_loan}/handover` | `asset_loan_handovers.store` | `POST /asset-loans/{asset_loan}/handover` (uguale) |
| `asset_loans.mark_signed` | `POST /asset-loans/{asset_loan}/signed` | `asset_loan_signatures.store` | `POST /asset-loans/{asset_loan}/signature` |
| `asset_loans.pdf` | `GET /asset-loans/{asset_loan}/pdf` | `asset_loan_pdfs.show` | `GET /asset-loans/{asset_loan}/pdf` (uguale) |
| `asset_stocks.upsert` | `PUT /asset-stocks` | `asset_stocks.update` | `PUT /asset-stocks` (uguale) |
| `bank_transactions.import` | `POST /bank/import` | `bank_imports.store` | `POST /bank/imports` |
| `billing_documents.lines` | `GET /billing-documents/{kind}/{id}/lines` | `billing_document_lines.index` | `GET /billing-documents/{kind}/{id}/lines` (uguale) |
| `bodies.upsert` | `PUT /bodies` | `bodies.update` | `PUT /bodies` (uguale) |
| `bodies.update_published` | `PUT /bodies/{body}/published` | `body_publications.update` | `PUT /bodies/{body}/publication` |
| `bookable_spaces.hours` | `GET /bookable-spaces/hours` | `bookable_space_hours.index` | `GET /bookable-spaces/hours` (uguale) |
| `bookings.cancel` | `POST /bookings/{booking}/cancel` | `booking_cancellations.store` | `POST /bookings/{booking}/cancellation` |
| `bookings.change_status` | `POST /bookings/{booking}/status` | `booking_statuses.store` | `POST /bookings/{booking}/status` (uguale) |
| `bookings.confirm` | `POST /bookings/{booking}/confirm` | `booking_confirmations.store` | `POST /bookings/{booking}/confirmation` |
| `bookings.paged` | `GET /bookings/paged` | `booking_pages.index` | `GET /bookings/paged` (uguale) |
| `bookings.reject` | `POST /bookings/{booking}/reject` | `booking_rejections.store` | `POST /bookings/{booking}/rejection` |
| `cards.export` | `GET /cards/export` | `card_exports.show` | `GET /cards/export` (uguale) |
| `cards.set_number` | `PUT /cards/{card}/number` | `card_numbers.update` | `PUT /cards/{card}/number` (uguale) |
| `cards.types` | `GET /cards/types` | `card_types.index` | `GET /cards/types` (uguale) |
| `cash_closings.pending` | `GET /cash/open` | `open_cash.show` | `GET /cash/open` (uguale) |
| `checkin_accesses.revoke` | `POST /checkin-accesses/{checkin_access}/revoke` | `checkin_access_revocations.store` | `POST /checkin-accesses/{checkin_access}/revocation` |
| `contact_logs.channels` | `GET /contact-channels` | `contact_channels.index` | `GET /contact-channels` (uguale) |
| `contact_points.organization_index` | `GET /organizations/{organization}/contact-points` | `organization_contact_points.index` | `GET /organizations/{organization}/contact-points` (uguale) |
| `contact_points.person_index` | `GET /persons/{person}/contact-points` | `person_contact_points.index` | `GET /persons/{person}/contact-points` (uguale) |
| `document_requests.decide` | `POST /document-requests/{document_request}/decision` | `document_request_decisions.store` | `POST /document-requests/{document_request}/decision` (uguale) |
| `document_templates.preview` | `POST /document-templates/preview` | `document_template_previews.store` | `POST /document-templates/preview` (uguale) |
| `documents.verify` | `POST /documents/{document}/verify` | `document_verifications.store` | `POST /documents/{document}/verification` |
| `domains.verify` | `POST /domains/{host}/verify` | `domain_verifications.store` | `POST /domains/{host}/verification` |
| `dunning_policies.update_offer` | `PUT /offers/{offer}/dunning-policy` | `offer_dunning_policies.update` | `PUT /offers/{offer}/dunning-policy` (uguale) |
| `email_notices.customize` | `POST /email-notices/{code}/customize` | `email_notice_customizations.store` | `POST /email-notices/{code}/customization` |
| `enrollments.facets` | `GET /enrollments/facets` | `enrollment_facets.index` | `GET /enrollments/facets` (uguale) |
| `estimates.change_status` | `POST /estimates/{estimate}/status` | `estimate_statuses.store` | `POST /estimates/{estimate}/status` (uguale) |
| `estimates.invoice` | `POST /estimates/{estimate}/invoice` | `estimate_invoices.store` | `POST /estimates/{estimate}/invoice` (uguale) |
| `estimates.pdf` | `GET /estimates/{estimate}/pdf` | `estimate_pdfs.show` | `GET /estimates/{estimate}/pdf` (uguale) |
| `export_runs.download` | `GET /export-runs/{export_run}/file` | `export_run_files.show` | `GET /export-runs/{export_run}/file` (uguale) |
| `export_templates.download` | `GET /export-templates/{export_template}/file` | `export_template_files.show` | `GET /export-templates/{export_template}/file` (uguale) |
| `family_signups.set_enabled` | `PUT /tenant/family-signup` | `family_signup_settings.update` | `PUT /tenant/family-signup` (uguale) |
| `fiscal_documents.archive` | `GET /fiscal-documents/archive` | `fiscal_document_archives.show` | `GET /fiscal-documents/archive` (uguale) |
| `fiscal_documents.reissue` | `POST /fiscal-documents/{fiscal_document}/reissue` | `fiscal_document_reissues.store` | `POST /fiscal-documents/{fiscal_document}/reissues` |
| `guardianships.end` | `POST /guardianships/{guardianship}/end` | `guardianship_endings.store` | `POST /guardianships/{guardianship}/ending` |
| `handoffs.check` | `POST /auth/handoff/check` | `handoff_checks.store` | `POST /auth/handoff/checks` |
| `handoffs.redeem` | `POST /auth/handoff/redeem` | `handoff_redemptions.store` | `POST /auth/handoff/redemption` |
| `imports.run` | `POST /imports/{import}/run` | `import_runs.store` | `POST /imports/{import}/runs` |
| `imports.undo` | `POST /imports/{import}/undo` | `import_reversals.store` | `POST /imports/{import}/reversal` |
| `inventory_sessions.close` | `POST /inventory-sessions/{inventory_session}/close` | `inventory_session_closures.store` | `POST /inventory-sessions/{inventory_session}/closure` |
| `inventory_sessions.report` | `GET /inventory-sessions/{inventory_session}/report` | `inventory_session_reports.show` | `GET /inventory-sessions/{inventory_session}/report` (uguale) |
| `inventory_sessions.scan` | `POST /inventory-sessions/{inventory_session}/scan` | `inventory_scans.store` | `POST /inventory-sessions/{inventory_session}/scans` |
| `invoice_drafts.issue` | `POST /invoice-drafts/{invoice_draft}/issue` | `invoice_draft_issuances.store` | `POST /invoice-drafts/{invoice_draft}/issuance` |
| `invoice_drafts.pdf` | `GET /invoice-drafts/{invoice_draft}/pdf` | `invoice_draft_pdfs.show` | `GET /invoice-drafts/{invoice_draft}/pdf` (uguale) |
| `invoices.xml` | `GET /invoices/{invoice}/xml` | `invoice_xmls.show` | `GET /invoices/{invoice}/xml` (uguale) |
| `issued_documents.pdf` | `GET /issued-documents/{issued_document}/pdf` | `issued_document_pdfs.show` | `GET /issued-documents/{issued_document}/pdf` (uguale) |
| `lists.export` | `GET /lists/{code}/file` | `list_files.show` | `GET /lists/{code}/file` (uguale) |
| `lists.preview` | `GET /lists/{code}/preview` | `list_previews.show` | `GET /lists/{code}/preview` (uguale) |
| `loan_requests.decide` | `POST /loan-requests/{loan_request}/decision` | `loan_request_decisions.store` | `POST /loan-requests/{loan_request}/decision` (uguale) |
| `magic_links.confirm` | `POST /auth/magic-link/confirm` | `magic_link_confirmations.store` | `POST /auth/magic-link/confirmation` |
| `membership_applications.decide` | `POST /membership-applications/{membership_application}/decision` | `membership_application_decisions.store` | `POST /membership-applications/{membership_application}/decision` (uguale) |
| `membership_applications.pay` | `POST /membership-applications/{membership_application}/payment` | `membership_application_payments.store` | `POST /membership-applications/{membership_application}/payment` (uguale) |
| `membership_applications.sign` | `POST /membership-applications/{membership_application}/signatures` | `membership_application_signatures.store` | `POST /membership-applications/{membership_application}/signatures` (uguale) |
| `membership_period_charges.candidates` | `GET /memberships/{membership}/periods/{period}/charge-candidates` | `membership_period_charge_candidates.index` | `GET /memberships/{membership}/periods/{period}/charge-candidates` (uguale) |
| `memberships.change_number` | `PUT /memberships/{membership}/number` | `membership_numbers.update` | `PUT /memberships/{membership}/number` (uguale) |
| `memberships.set_status` | `PUT /memberships/{membership}/status` | `membership_statuses.update` | `PUT /memberships/{membership}/status` (uguale) |
| `merges.undo` | `POST /merges/{merge}/undo` | `merge_reversals.store` | `POST /merges/{merge}/reversal` |
| `movement_edits.impact` | `POST /movements/impact` | `movement_impacts.store` | `POST /movements/impact` (uguale) |
| `movements.classify` | `POST /movements/classify` | `movement_classifications.store` | `POST /movements/classification` |
| `notices.publish` | `POST /notices/{notice}/publish` | `notice_publications.store` | `POST /notices/{notice}/publication` |
| `notifications.mark_seen` | `POST /notifications/seen` | `seen_notifications.store` | `POST /notifications/seen` (uguale) |
| `occurrences.paged` | `GET /occurrences/paged` | `occurrence_pages.index` | `GET /occurrences/paged` (uguale) |
| `occurrences.record` | `PUT /occurrences/{occurrence}/record` | `occurrence_records.update` | `PUT /occurrences/{occurrence}/record` (uguale) |
| `offer_loan_kits.pending` | `GET /offers/{offer}/loan-kit/pending` | `pending_loan_kits.index` | `GET /offers/{offer}/loan-kit/pending` (uguale) |
| `offer_occurrences.generate` | `POST /offers/{offer}/occurrences/generate` | `offer_occurrence_generations.store` | `POST /offers/{offer}/occurrences/generation` |
| `offer_types.inherited` | `GET /offer-types/inherited` | `inherited_offer_types.index` | `GET /offer-types/inherited` (uguale) |
| `offices.end` | `POST /offices/{office}/end` | `office_endings.store` | `POST /offices/{office}/ending` |
| `organization_charges.payments` | `GET /organizations/{organization}/payments` | `organization_payments.index` | `GET /organizations/{organization}/payments` (uguale) |
| `organization_relations.end` | `POST /organization-relations/{organization_relation}/end` | `organization_relation_endings.store` | `POST /organization-relations/{organization_relation}/ending` |
| `parties.cities` | `GET /parties/cities` | `party_cities.index` | `GET /parties/cities` (uguale) |
| `passkey_logins.start` | `POST /auth/passkeys/login` | `passkey_login_challenges.store` | `POST /auth/passkeys/login/challenge` |
| `passkeys.start` | `POST /auth/passkeys/register` | `passkey_challenges.store` | `POST /auth/passkeys/register/challenge` |
| `password_resets.confirm` | `POST /auth/password-reset/confirm` | `password_reset_confirmations.store` | `POST /auth/password-reset/confirmation` |
| `payee_accounts.verify` | `POST /payee-accounts/{payee_account}/verify` | `payee_account_verifications.store` | `POST /payee-accounts/{payee_account}/verification` |
| `payout_batches.xml` | `GET /payout-batches/{payout_batch}/xml` | `payout_batch_xmls.show` | `GET /payout-batches/{payout_batch}/xml` (uguale) |
| `person_conditions.check` | `POST /conditions/person/check` | `person_condition_checks.store` | `POST /conditions/person/checks` |
| `person_issued_documents.preview` | `POST /persons/{person}/issued-documents/preview` | `person_issued_document_previews.store` | `POST /persons/{person}/issued-documents/preview` (uguale) |
| `person_relations.end` | `POST /person-relations/{person_relation}/end` | `person_relation_endings.store` | `POST /person-relations/{person_relation}/ending` |
| `person_relationships.end` | `POST /person-relationships/{person_relationship}/end` | `person_relationship_endings.store` | `POST /person-relationships/{person_relationship}/ending` |
| `person_relationships.set_custom` | `PUT /person-relationships/{person_relationship}/custom` | `person_relationship_customs.update` | `PUT /person-relationships/{person_relationship}/custom` (uguale) |
| `person_tax_summary.issue` | `POST /persons/{person}/tax-summary/document` | `person_tax_summary_documents.store` | `POST /persons/{person}/tax-summary/document` (uguale) |
| `platform_operators.accept` | `POST /platform/invitation/accept` | `operator_invitation_acceptances.store` | `POST /platform/invitation/acceptance` |
| `platform_operators.resend` | `POST /platform/operators/{operator}/invitation` | `operator_invitations.store` | `POST /platform/operators/{operator}/invitation` (uguale) |
| `platform_operators.reset_two_factor` | `POST /platform/operators/{operator}/reset-2fa` | `operator_two_factor_resets.store` | `POST /platform/operators/{operator}/2fa-reset` |
| `platform_operators.update_status` | `POST /platform/operators/{operator}/status` | `operator_statuses.store` | `POST /platform/operators/{operator}/status` (uguale) |
| `platform_profile.destroy_other_sessions` | `DELETE /platform/profile/sessions` | `platform_other_sessions.destroy` | `DELETE /platform/profile/sessions` (uguale) |
| `platform_profile.destroy_session` | `DELETE /platform/profile/sessions/{session}` | `platform_profile_sessions.destroy` | `DELETE /platform/profile/sessions/{session}` (uguale) |
| `platform_profile.password` | `POST /platform/profile/password` | `platform_profile_passwords.store` | `POST /platform/profile/password` (uguale) |
| `platform_profile.recovery_codes` | `POST /platform/profile/recovery-codes` | `platform_recovery_codes.store` | `POST /platform/profile/recovery-codes` (uguale) |
| `platform_tenant_archives.archive` | `POST /platform/tenants/{tenant}/archive` | `platform_tenant_archives.store` | `POST /platform/tenants/{tenant}/archive` (uguale) |
| `platform_tenant_archives.download` | `GET /platform/tenants/{tenant}/export` | `platform_tenant_exports.show` | `GET /platform/tenants/{tenant}/export` (uguale) |
| `platform_tenant_archives.export` | `POST /platform/tenants/{tenant}/export` | `platform_tenant_exports.store` | `POST /platform/tenants/{tenant}/export` (uguale) |
| `platform_tenant_archives.restore` | `POST /platform/tenants/{tenant}/restore` | `platform_tenant_restorations.store` | `POST /platform/tenants/{tenant}/restoration` |
| `platform_tenants.update_status` | `POST /platform/tenants/{tenant}/status` | `platform_tenant_statuses.store` | `POST /platform/tenants/{tenant}/status` (uguale) |
| `platform_two_factor.confirm` | `POST /platform/2fa/confirm` | `platform_two_factor_confirmations.store` | `POST /platform/2fa/confirmation` |
| `platform_two_factor.setup` | `GET /platform/2fa/setup` | `platform_two_factor_setups.show` | `GET /platform/2fa/setup` (uguale) |
| `platform_two_factor.verify` | `POST /platform/2fa/verify` | `platform_two_factor_verifications.store` | `POST /platform/2fa/verification` |
| `portal_cards.pdf` | `GET /portal/people/{person}/cards/{code}/pdf` | `portal_card_pdfs.show` | `GET /portal/people/{person}/cards/{code}/pdf` (uguale) |
| `portal_conduct.accept` | `POST /portal/conduct/accept` | `portal_conduct_acceptances.store` | `POST /portal/conduct/acceptance` |
| `portal_contact_points.primary` | `POST /portal/people/{person}/contact-points/{contact_point}/primary` | `portal_primary_contact_points.store` | `POST /portal/people/{person}/contact-points/{contact_point}/primary` (uguale) |
| `portal_engagements.acknowledge` | `POST /portal/engagements/{engagement}/acknowledge` | `portal_engagement_acknowledgements.store` | `POST /portal/engagements/{engagement}/acknowledgement` |
| `price_rules.catalog` | `GET /price-rules/catalog` | `price_rule_catalog.index` | `GET /price-rules/catalog` (uguale) |
| `price_rules.preview` | `POST /price-rules/preview` | `price_rule_previews.store` | `POST /price-rules/preview` (uguale) |
| `profiles.apply` | `POST /profiles/{code}/apply` | `profile_applications.store` | `POST /profiles/{code}/application` |
| `project_tasks.move_to` | `POST /tasks/{task}/move` | `task_moves.store` | `POST /tasks/{task}/move` (uguale) |
| `projects.update_statuses` | `PUT /projects/{project}/statuses` | `project_statuses.update` | `PUT /projects/{project}/statuses` (uguale) |
| `queries.catalog` | `GET /queries/catalog` | `query_catalog.index` | `GET /queries/catalog` (uguale) |
| `queries.export` | `GET /queries/file` | `query_files.show` | `GET /queries/file` (uguale) |
| `queries.preview` | `GET /queries/preview` | `query_previews.show` | `GET /queries/preview` (uguale) |
| `role_assignments.end` | `POST /role-assignments/{role_assignment}/end` | `role_assignment_endings.store` | `POST /role-assignments/{role_assignment}/ending` |
| `safeguarding_reports.update_status` | `POST /safeguarding-reports/{safeguarding_report}/status` | `safeguarding_report_statuses.store` | `POST /safeguarding-reports/{safeguarding_report}/status` (uguale) |
| `section_revenue.export` | `GET /revenue/by-section/export` | `section_revenue_exports.show` | `GET /revenue/by-section/export` (uguale) |
| `section_revenue.overview` | `GET /revenue/overview` | `revenue_overview.show` | `GET /revenue/overview` (uguale) |
| `space_bookings.export` | `GET /spaces/{space}/bookings/export` | `space_booking_exports.show` | `GET /spaces/{space}/bookings/export` (uguale) |
| `space_slots.days` | `GET /spaces/{space}/days` | `space_days.index` | `GET /spaces/{space}/days` (uguale) |
| `standing_group_members.change` | `POST /standing-group-members/{standing_group_member}/change` | `standing_group_member_changes.store` | `POST /standing-group-members/{standing_group_member}/change` (uguale) |
| `standing_group_members.end` | `POST /standing-group-members/{standing_group_member}/end` | `standing_group_member_endings.store` | `POST /standing-group-members/{standing_group_member}/ending` |
| `tax_codes.compute` | `POST /tax-code` | `tax_codes.store` | `POST /tax-code` (uguale) |
| `tax_summaries.export` | `GET /fiscal/tax-summary/export` | `tax_summary_exports.show` | `GET /fiscal/tax-summary/export` (uguale) |
| `trashed_organizations.restore` | `POST /organizations/{organization}/restore` | `organization_restorations.store` | `POST /organizations/{organization}/restoration` |
| `trashed_persons.restore` | `POST /persons/{person}/restore` | `person_restorations.store` | `POST /persons/{person}/restoration` |
| `two_factor.disable` | `POST /auth/2fa/disable` | `two_factor_deactivations.store` | `POST /auth/2fa/deactivation` |
| `two_factor.enable` | `POST /auth/2fa/enable` | `two_factor_activations.store` | `POST /auth/2fa/activation` |
| `two_factor.setup` | `POST /auth/2fa/setup` | `two_factor_setups.store` | `POST /auth/2fa/setup` (uguale) |
| `two_factor.verify` | `POST /auth/2fa/verify` | `two_factor_verifications.store` | `POST /auth/2fa/verification` |
| `webhooks.test` | `POST /webhooks/{webhook}/test` | `webhook_tests.store` | `POST /webhooks/{webhook}/tests` |
