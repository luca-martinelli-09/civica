use laravel::auth::{Access, policy};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

// solo ai fini del codice fiscale
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "text")]
pub enum Sex {
    F,
    M,
}

#[model(table = "person")]
pub struct Person {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: Option<Date>,
    pub sex: Option<Sex>,
    pub tax_code: Option<String>,
    pub birth_place: Option<String>,
    pub birth_country: Option<String>,
    pub citizenship: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub street: Option<String>,
    pub postal_code: Option<String>,
    pub city: Option<String>,
    pub province: Option<String>,
    #[default]
    pub country: String,
    pub preferred_locale: Option<String>,
    #[default]
    pub created_at: Timestamp,
    pub archived_at: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
    pub deleted_by_account_id: Option<Uuid>,
    pub merged_into_person_id: Option<Uuid>,
    pub deceased_on: Option<Date>,
    #[default]
    pub tax_code_status: String,
    #[default]
    pub custom: serde_json::Value,
    /// I tag, testi liberi; un array jsonb.
    #[default]
    pub tags: serde_json::Value,
    #[serde(skip)]
    pub custom_special_enc: Option<Vec<u8>>,
}

impl Person {
    /// Le persone dell'anagrafica: non archiviate, non nel cestino, non unite in un'altra scheda.
    pub fn is_current() -> laravel::db::Condition {
        Person::archived_at.is_null()
            & Person::deleted_at.is_null()
            & Person::merged_into_person_id.is_null()
    }
}

pub struct PersonPolicy;

#[policy]
impl PersonPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn view(account: &CurrentAccount, _person: &Person) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }

    pub async fn update(account: &CurrentAccount, person: &Person) -> laravel::Result<Access> {
        if person.deleted_at.is_some() || person.merged_into_person_id.is_some() {
            return Ok(Access::deny_as_not_found());
        }
        account.permits(PERSON_WRITE).await
    }
}

#[factory(Person)]
pub struct PersonFactory;

impl PersonFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Person> {
        create!(Person {
            first_name: fake.first_name(),
            last_name: fake.last_name(),
        })
    }
}
