//! Informative e consensi (analisi M2, §13.3.1, §14.1). L'informativa è versionata per lingua:
//! si scrive in bozza, si pubblica (e la versione precedente nella stessa lingua si ritira) e da
//! lì non cambia più. Il consenso è una sequenza di atti, consensi e revoche, ognuno con chi l'ha
//! dato: l'interessato o un tutore. Lo stato si calcola dagli atti, dall'età dell'interessato e
//! dalla regola delle firme dell'informativa; chi ha raggiunto l'età per decidere da sé e ha solo
//! il consenso del tutore lo deve confermare.

use chrono::{DateTime, NaiveDate, Utc};
use laravel::db::{self, col};
use laravel::model::{create, update};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::signatures::RULES;
use crate::error::AppError;
use crate::models;
use crate::rich_text;
use crate::support::time::to_utc;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Notice {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// Codice del tipo di consenso (`GET /consent-kinds`).
    pub kind: String,
    pub version: String,
    pub locale: String,
    pub title: String,
    /// In HTML sicuro, anche se è stato scritto come testo semplice.
    #[serde(serialize_with = "rich_text::serialize")]
    pub body: String,
    /// Da quest'età l'interessato decide da sé; assente = fino ai 18 anni decide il tutore.
    pub self_consent_age: Option<i16>,
    /// `one`, `one_with_declaration`, `both`: quanti tutori servono finché decide il tutore.
    pub guardian_signature_rule: String,
    /// Assente finché è in bozza.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub published_at: Option<DateTime<Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub retired_at: Option<DateTime<Utc>>,
}

impl From<models::Notice> for Notice {
    fn from(n: models::Notice) -> Self {
        Self {
            id: n.id,
            legal_entity_id: n.legal_entity_id,
            kind: n.kind,
            version: n.version,
            locale: n.locale,
            title: n.title,
            body: n.body,
            self_consent_age: n.self_consent_age,
            guardian_signature_rule: n.guardian_signature_rule,
            published_at: n.published_at.map(to_utc),
            retired_at: n.retired_at.map(to_utc),
        }
    }
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NoticeInput {
    pub legal_entity_id: Uuid,
    pub kind: String,
    pub version: String,
    pub locale: String,
    pub title: String,
    /// HTML coi tag dell'editor (paragrafi, titoli `h2` e `h3`, grassetto, corsivo, elenchi, link,
    /// tabelle), ripulito dal resto, o testo semplice.
    pub body: String,
    pub self_consent_age: Option<i16>,
    pub guardian_signature_rule: String,
}

/// `allow_archived`: l'importazione accetta anche un tipo archiviato (le informative in vigore restano);
/// i gestori no, a un tipo archiviato non si aggiungono informative.
pub(crate) async fn check_notice(n: &NoticeInput, allow_archived: bool) -> Result<(), AppError> {
    // la lingua serve solo al nome del tipo, qui conta il codice
    let kind_ok = crate::actions::consent_kinds::all("it")
        .await?
        .iter()
        .any(|k| k.code == n.kind && (allow_archived || !k.archived));
    let blank = [&n.version, &n.locale, &n.title]
        .iter()
        .any(|s| s.trim().is_empty())
        || rich_text::is_blank(&n.body);
    if blank
        || !kind_ok
        || !RULES.contains(&n.guardian_signature_rule.as_str())
        || n.self_consent_age.is_some_and(|a| !(0..=18).contains(&a))
    {
        return Err(AppError::NoticeInvalid);
    }
    Ok(())
}

/// Una nuova informativa in bozza.
pub(crate) async fn insert(n: &NoticeInput) -> laravel::Result<Uuid> {
    Ok(create!(models::Notice {
        legal_entity_id: n.legal_entity_id,
        kind: &n.kind,
        version: n.version.trim(),
        locale: n.locale.trim(),
        title: n.title.trim(),
        body: rich_text::html(&n.body),
        self_consent_age: n.self_consent_age,
        guardian_signature_rule: &n.guardian_signature_rule,
    })
    .await?
    .id)
}

/// La stessa versione di un'informativa: ente, tipo, versione e lingua.
pub(crate) fn same_version(entity: Uuid, kind: &str, version: &str, locale: &str) -> db::Condition {
    models::Notice::legal_entity_id.eq(entity)
        & models::Notice::kind.eq(kind)
        & models::Notice::version.eq(version.trim())
        & models::Notice::locale.eq(locale.trim())
}

/// Pubblica l'informativa e ritira la versione in vigore dello stesso tipo nella stessa lingua.
pub(crate) async fn publish(id: Uuid) -> Result<(), AppError> {
    let mut notice = models::Notice::find_or_fail(id).await?;
    let now = laravel::now().timestamp();
    update!(models::Notice::query()
        .filter(models::Notice::id.ne(id))
        .filter(models::Notice::legal_entity_id.eq(notice.legal_entity_id))
        .filter(models::Notice::kind.eq(&notice.kind) & models::Notice::locale.eq(&notice.locale))
        .filter(models::Notice::published_at.is_not_null() & models::Notice::retired_at.is_null()) {
        retired_at: now,
    })
    .await?;
    update!(notice { published_at: now }).await?;
    Ok(())
}

/// Un'informativa dal file di configurazione: nuova, o bozza da aggiornare, ed eventualmente da
/// pubblicare. Una versione già pubblicata non cambia: per un testo diverso serve una versione nuova.
pub(crate) async fn import(n: &NoticeInput, published: bool) -> Result<(), String> {
    check_notice(n, true).await.map_err(|e| e.to_string())?;
    let existing = models::Notice::query()
        .filter(same_version(
            n.legal_entity_id,
            &n.kind,
            &n.version,
            &n.locale,
        ))
        .first()
        .await
        .map_err(|e| e.to_string())?;
    let id = match existing {
        Some(old) if old.published_at.is_some() => {
            let same = (
                old.title.as_str(),
                rich_text::html(&old.body),
                old.self_consent_age,
                old.guardian_signature_rule.as_str(),
            ) == (
                n.title.trim(),
                rich_text::html(&n.body),
                n.self_consent_age,
                n.guardian_signature_rule.as_str(),
            );
            return if same {
                Ok(())
            } else {
                Err(format!(
                    "la versione {} è già pubblicata: per un testo diverso serve una versione nuova",
                    n.version
                ))
            };
        }
        Some(mut draft) => {
            update!(draft {
                title: n.title.trim(),
                body: rich_text::html(&n.body),
                self_consent_age: n.self_consent_age,
                guardian_signature_rule: &n.guardian_signature_rule,
            })
            .await
            .map_err(|e| e.to_string())?;
            draft.id
        }
        None => insert(n).await.map_err(|e| e.to_string())?,
    };
    if published {
        publish(id).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// L'età per decidere da sé: senza data di nascita si considera adulto.
pub(crate) fn decides(age: Option<i32>, self_consent_age: Option<i16>) -> bool {
    age.is_none_or(|a| a >= i32::from(self_consent_age.unwrap_or(18)))
}

pub(crate) async fn age_of(person: Uuid) -> Result<Option<i32>, AppError> {
    let age: Option<Option<i32>> = db::table("person")
        .select([db::raw!(
            "extract(year from age((now() at time zone 'Europe/Rome')::date, birth_date))::int"
        )
        .alias("age")])
        .filter(col("id").eq(person))
        .first()
        .await?;
    age.ok_or(AppError::NotFound)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ConsentInput {
    pub notice_id: Uuid,
    /// Falso per una revoca.
    pub granted: bool,
    /// Il tutore che dà o revoca il consenso; assente = l'interessato.
    pub given_by_person_id: Option<Uuid>,
    /// Con la regola `one_with_declaration`: il tutore dichiara che l'altro è d'accordo.
    #[serde(default)]
    pub declaration: bool,
}

/// Da dove viene un atto registrato allo sportello: il giorno della firma, il modulo firmato fra i
/// documenti della persona e una nota. Vuoto per gli atti dati online, oggi.
#[derive(Default)]
pub(crate) struct ActSource {
    pub given_on: Option<NaiveDate>,
    pub document_id: Option<Uuid>,
    pub note: Option<String>,
}

/// Registra l'atto di consenso o di revoca con le sue regole: allo sportello o dal portale.
/// Il giorno della firma (assente = oggi) può venire prima della pubblicazione dell'informativa,
/// non dopo oggi; il documento dev'essere della persona.
pub(crate) async fn record_act(
    id: Uuid,
    c: &ConsentInput,
    channel: &str,
    account: Option<Uuid>,
    source: &ActSource,
) -> Result<(), AppError> {
    let today = crate::tenancy::today().await?;
    let given_on = source.given_on.unwrap_or(today);
    if given_on > today {
        return Err(AppError::ConsentFutureDate);
    }
    if let Some(d) = source.document_id
        && models::PersonDocument::find(d)
            .await?
            .is_none_or(|d| d.person_id != id)
    {
        return Err(AppError::ConsentDocumentInvalid);
    }
    let note = source
        .note
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    let notice = models::Notice::find(c.notice_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let (self_age, rule) = (notice.self_consent_age, notice.guardian_signature_rule);
    if notice.published_at.is_none() {
        return Err(AppError::NoticeNotPublished);
    }
    let age = age_of(id).await?;
    let guardians = crate::actions::signatures::signing_guardians(id).await?;
    match c.given_by_person_id {
        None if !decides(age, self_age) => return Err(AppError::ConsentGuardianRequired),
        Some(g) if !guardians.contains(&g) => return Err(AppError::SignatureNotAllowed),
        Some(_)
            if c.granted
                && rule == "one_with_declaration"
                && guardians.len() > 1
                && !c.declaration =>
        {
            return Err(AppError::ConsentDeclarationRequired);
        }
        _ => {}
    }
    create!(models::Consent {
        person_id: id,
        notice_id: c.notice_id,
        granted: c.granted,
        given_by_person_id: c.given_by_person_id,
        declaration: c.declaration,
        channel,
        given_by_account_id: account,
        given_on: crate::support::time::from_naive(given_on),
        document_id: source.document_id,
        note,
    })
    .await?;
    Ok(())
}
