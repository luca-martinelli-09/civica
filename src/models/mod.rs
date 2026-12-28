//! I modelli di Laravel sulle tabelle dell'ente. Le query passano dalla transazione dell'ente
//! (`tenancy`), quindi la RLS vede solo le sue righe: nessun filtro su `tenant_id` a mano.

mod account;
mod affiliation_body;
mod asset;
mod asset_loan;
mod auth_token;
mod bank_transaction;
mod body;
mod booking;
mod brand_asset;
mod branding;
mod card;
mod charge;
mod consent;
mod contact_log;
mod contact_point;
mod custom_field_group;
mod document_bundle;
mod document_email;
mod document_request;
mod document_template;
mod engagement;
mod enrollment;
mod enrollment_suspension;
mod estimate;
mod export_run;
mod fiscal_document;
mod guardian_signature;
mod guardianship;
mod holiday;
mod import_run;
mod injury;
mod inventory_session;
mod invoice_draft;
mod issued_document;
mod ledger;
mod legal_entity;
mod legal_entity_registration;
mod legal_form;
mod loan_request;
mod mail_server;
mod media;
mod membership;
mod membership_application;
mod membership_period;
mod membership_status_change;
mod message;
mod notice;
mod oauth_grant;
mod occurrence;
mod offer;
mod offer_addon;
mod offer_option;
mod offer_option_choice;
mod offer_price;
mod offer_type;
mod option_item;
mod option_list;
mod organization;
mod organization_relation;
mod party;
mod passkey;
mod payment;
mod payment_provider_account;
mod person;
mod person_document;
mod person_merge;
mod person_note;
mod person_relation;
mod person_relationship;
mod practice;
mod prepaid;
mod price_list;
mod price_rule;
mod project;
mod relation_type;
mod relationship_type;
mod requirement_rule;
mod role;
mod role_assignment;
mod safeguarding;
mod season;
mod section;
mod space;
mod standing_group;
mod standing_group_membership;
mod task;
mod tenant_domain;
mod tenant_profile;
mod term_label;
mod unit_type;
mod webhook;
mod widget;

pub use account::Account;
pub use affiliation_body::{AffiliationBody, AffiliationBodyPolicy};
pub use asset::{Asset, AssetCategory, AssetMaintenance, AssetStock, InventoryPolicy};
pub use asset_loan::AssetLoan;
pub use auth_token::AuthToken;
pub use bank_transaction::BankTransaction;
pub use body::{Body, GovernancePolicy, Office};
pub use booking::{
    Booking, BookingParticipant, BookingPass, BookingPolicy, Checkin, CheckinAccess, CheckinList,
    InboundHook, InboundHookPolicy, PassUse,
};
pub use brand_asset::BrandAsset;
pub use branding::Branding;
pub use card::{Card, CardPolicy};
pub use charge::{Charge, ChargeAdjustment, Installment, InstallmentPlan};
pub use consent::{Consent, ConsentPolicy};
pub use contact_log::{ContactLog, ContactLogParty};
pub use contact_point::{ContactPoint, ContactPointFactory, ContactPolicy};
pub use custom_field_group::{CustomFieldGroup, CustomFieldGroupPolicy};
pub use document_bundle::DocumentBundle;
pub use document_email::DocumentEmail;
pub use document_request::{DocumentRequest, DocumentRequestPolicy, RequestKind, RequestStatus};
pub use document_template::{DocumentTemplate, DocumentTemplatePolicy};
pub use engagement::{
    Compensation, Engagement, ExpenseClaim, PayeeBankAccount, PayoutBatch, StaffPolicy,
};
pub use enrollment::{Enrollment, EnrollmentPolicy};
pub use enrollment_suspension::EnrollmentSuspension;
pub use estimate::Estimate;
pub use export_run::{ExportPolicy, ExportRun};
pub use fiscal_document::FiscalDocument;
pub use guardian_signature::GuardianSignature;
pub use guardianship::{EndReason, GuardianKind, Guardianship, GuardianshipPolicy};
pub use holiday::{Holiday, HolidayPolicy};
pub use import_run::{ImportPolicy, ImportRun};
pub use injury::{Injury, InjuryPolicy};
pub use inventory_session::{InventoryCheck, InventorySession};
pub use invoice_draft::InvoiceDraft;
pub use issued_document::IssuedDocument;
pub use ledger::{CashEntry, CashTransfer, CostCenter, Expense, LedgerPolicy, Tag};
pub use legal_entity::{LegalEntity, LegalEntityPolicy};
pub use legal_entity_registration::LegalEntityRegistration;
pub use legal_form::LegalForm;
pub use loan_request::LoanRequest;
pub use mail_server::MailServer;
pub use media::{Media, Mediable};
pub use membership::{Membership, MembershipPolicy};
pub use membership_application::MembershipApplication;
pub use membership_period::MembershipPeriod;
pub use membership_status_change::MembershipStatusChange;
pub use message::Message;
pub use notice::{Notice, NoticePolicy};
pub use oauth_grant::OauthGrant;
pub use occurrence::{Assignment, Occurrence, OccurrencePolicy, RecoveryCredit};
pub use offer::{Offer, OfferPolicy};
pub use offer_addon::OfferAddon;
pub use offer_option::OfferOption;
pub use offer_option_choice::OfferOptionChoice;
pub use offer_price::{OfferPrice, PricePolicy};
pub use offer_type::{OfferType, OfferTypePolicy};
pub use option_item::OptionItem;
pub use option_list::{OptionList, OptionListPolicy};
pub use organization::{Organization, OrganizationPolicy};
pub use organization_relation::{OrganizationRelation, OrganizationRelationPolicy};
pub use party::Party;
pub use passkey::{AccountPasskey, WebauthnChallenge};
pub use payment::{CashClosing, Payment, PaymentPolicy, Refund};
pub use payment_provider_account::PaymentProviderAccount;
pub use person::{Person, PersonFactory, PersonPolicy, Sex};
pub use person_document::{DocumentStatus, PersonDocument, PersonDocumentPolicy};
pub use person_merge::{PersonMerge, PersonMergePolicy};
pub use person_note::{PersonNote, PersonNotePolicy, Visibility};
pub use person_relation::{PersonRelation, PersonRelationPolicy};
pub use person_relationship::{PersonRelationship, PersonRelationshipPolicy};
pub use practice::{Practice, PracticePolicy};
pub use prepaid::{PrepaidAccount, PrepaidEntry};
pub use price_list::{PriceList, PriceListItem};
pub use price_rule::PriceRule;
pub use project::{Project, ProjectPolicy};
pub use relation_type::{RelationTarget, RelationType, RelationTypePolicy};
pub use relationship_type::{RelationshipType, RelationshipTypePolicy};
pub use requirement_rule::RequirementRule;
pub use role::{Role, RolePolicy};
pub use role_assignment::RoleAssignment;
pub use safeguarding::{
    ConductAcceptance, ConductCode, SafeguardingOfficer, SafeguardingPolicy, SafeguardingReport,
};
pub use season::{Season, SeasonPolicy, SeasonStatus};
pub use section::{Section, SectionPolicy};
pub use space::{Space, SpacePeriod, SpacePolicy};
pub use standing_group::{StandingGroup, StandingGroupPolicy};
pub use standing_group_membership::{StandingGroupMembership, StandingGroupMembershipPolicy};
pub use task::{Task, TaskAssignee, TaskContact, TaskStatus};
pub use tenant_domain::{TenantDomain, TenantDomainPolicy};
pub use tenant_profile::TenantProfile;
pub use term_label::{TERMS, TermLabel, TermLabelPolicy};
pub use unit_type::UnitType;
pub use webhook::{WebhookDelivery, WebhookPolicy, WebhookSubscription};
pub use widget::{Widget, WidgetOrigin, WidgetPolicy, WidgetStyle};

/// Il testo di una colonna `…_i18n` nella lingua `locale`, altrimenti in italiano, altrimenti il
/// primo che c'è (come `name_in`, ma in Rust: i jsonb arrivano con le chiavi nel loro ordine).
pub fn localized(texts: &serde_json::Value, locale: &str) -> Option<String> {
    let text = |key: &str| texts.get(key).and_then(|t| t.as_str());
    text(locale)
        .or_else(|| text("it"))
        .or_else(|| texts.as_object()?.values().next()?.as_str())
        .map(str::to_owned)
}

/// Il nome della colonna `name_i18n` nella lingua `locale`, altrimenti in italiano, altrimenti
/// il primo che c'è: per le `select` e gli ordinamenti del query builder.
pub fn name_in(locale: &str) -> laravel::db::Raw {
    laravel::db::raw!(
        "coalesce(name_i18n ->> {locale}, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))"
    )
}
