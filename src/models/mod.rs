//! I modelli di Laravel sulle tabelle dell'ente. Le query passano dalla transazione dell'ente
//! (`tenancy`), quindi la RLS vede solo le sue righe: nessun filtro su `tenant_id` a mano.

mod account;
mod guardianship;
mod organization;
mod person;
mod person_note;
mod person_relation;
mod person_relationship;
mod relation_type;
mod relationship_type;

pub use account::Account;
pub use guardianship::{EndReason, GuardianKind, Guardianship, GuardianshipPolicy};
pub use organization::{Organization, OrganizationPolicy};
pub use person::{Person, PersonFactory, PersonPolicy, Sex};
pub use person_note::{PersonNote, PersonNotePolicy};
pub use person_relation::{PersonRelation, PersonRelationPolicy};
pub use person_relationship::{PersonRelationship, PersonRelationshipPolicy};
pub use relation_type::{RelationTarget, RelationType, RelationTypePolicy};
pub use relationship_type::{RelationshipType, RelationshipTypePolicy};

/// Il nome della colonna `name_i18n` nella lingua `locale`, altrimenti in italiano, altrimenti
/// il primo che c'è: per le `select` e gli ordinamenti del query builder.
pub fn name_in(locale: &str) -> laravel::db::Raw {
    laravel::db::raw!(
        "coalesce(name_i18n ->> {locale}, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))"
    )
}
