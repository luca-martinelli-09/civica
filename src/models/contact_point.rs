use laravel::auth::{Access, policy};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::str::Uuid;

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

/// Un recapito (email, telefono, PEC, sito, social) di una persona o di un'organizzazione.
#[model(table = "contact_point")]
pub struct ContactPoint {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub kind: String,
    pub value: String,
    pub label: Option<String>,
    #[default]
    pub position: i32,
}

pub struct ContactPolicy;

#[policy]
impl ContactPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn write(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }
}

#[factory(ContactPoint)]
pub struct ContactPointFactory;

impl ContactPointFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ContactPoint> {
        create!(ContactPoint {
            kind: "email",
            value: fake.unique().email(),
        })
    }
}
