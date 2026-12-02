//! I modelli di Laravel sulle tabelle dell'ente. Le query passano dalla transazione dell'ente
//! (`tenancy`), quindi la RLS vede solo le sue righe: nessun filtro su `tenant_id` a mano.

mod account;
mod person;

pub use account::Account;
pub use person::{Person, PersonFactory, PersonPolicy, Sex};
