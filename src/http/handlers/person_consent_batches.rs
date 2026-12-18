//! Più consensi di un modulo in una chiamata: le caselle del modulo, con lo stesso giorno, canale,
//! tutore, documento e nota.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::consents::{ActSource, ConsentInput, record_act};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::person_consents::desk_channel;
use crate::models::{ConsentPolicy, Person};

#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct ConsentAnswer {
    pub notice_id: Uuid,
    /// Falso per una casella non spuntata (o una revoca).
    pub granted: bool,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PersonConsentBatchInput {
    /// Le caselle del modulo, una per informativa.
    pub consents: Vec<ConsentAnswer>,
    /// Il tutore che firma il modulo; assente = l'interessato.
    pub given_by_person_id: Option<Uuid>,
    #[serde(default)]
    pub declaration: bool,
    /// Il giorno della firma; assente = oggi.
    #[schema(value_type = Option<NaiveDate>)]
    pub given_on: Option<laravel::time::civil::Date>,
    /// Come in `POST /persons/{person}/consents`; predefinito `desk`.
    pub channel: Option<String>,
    /// Il modulo firmato, fra i documenti della persona.
    pub document_id: Option<Uuid>,
    pub note: Option<String>,
}

/// Registra in una volta i consensi di un modulo, con le regole di `POST /persons/{person}/consents`:
/// tutti o nessuno. Permesso `person.write`.
#[utoipa::path(post, path = "/persons/{person}/consents/batch", tag = "persons",
    request_body = PersonConsentBatchInput, params(("person" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody,
        description = "Come `POST /persons/{person}/consents`")))]
pub async fn store(
    current: CurrentAccount,
    person: Person,
    Valid(b): Valid<PersonConsentBatchInput>,
) -> laravel::Result<NoContent> {
    let channel = desk_channel(b.channel.as_deref())?;
    current.authorize(ConsentPolicy::create, ()).await?;
    let source = ActSource {
        given_on: b.given_on.map(crate::support::time::to_naive),
        document_id: b.document_id,
        note: b.note,
    };
    // la transazione della richiesta annulla tutto al primo errore
    for c in &b.consents {
        let act = ConsentInput {
            notice_id: c.notice_id,
            granted: c.granted,
            given_by_person_id: b.given_by_person_id,
            declaration: b.declaration,
        };
        record_act(person.id, &act, channel, None, &source).await?;
    }
    Ok(NoContent)
}
