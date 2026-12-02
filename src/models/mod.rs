//! I modelli di Laravel sulle tabelle dell'ente. Le query passano dalla transazione dell'ente
//! (`tenancy`), quindi la RLS vede solo le sue righe: nessun filtro su `tenant_id` a mano.

mod account;
mod guardianship;
mod organization;
mod person;
mod person_note;

pub use account::Account;
pub use guardianship::{EndReason, GuardianKind, Guardianship, GuardianshipPolicy};
pub use organization::{Organization, OrganizationPolicy};
pub use person::{Person, PersonFactory, PersonPolicy, Sex};
pub use person_note::{PersonNote, PersonNotePolicy};
