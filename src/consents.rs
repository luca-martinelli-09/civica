//! Informative e consensi (analisi M2, §13.3.1, §14.1). L'informativa è versionata per lingua:
//! si scrive in bozza, si pubblica (e la versione precedente nella stessa lingua si ritira) e da
//! lì non cambia più. Il consenso è una sequenza di atti, consensi e revoche, ognuno con chi l'ha
//! dato: l'interessato o un tutore. Lo stato si calcola dagli atti, dall'età dell'interessato e
//! dalla regola delle firme dell'informativa; chi ha raggiunto l'età per decidere da sé e ha solo
//! il consenso del tutore lo deve confermare.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::{Path, Query};
use chrono::{DateTime, Utc};
use laravel::auth::Authorizable as _;
use laravel::db::{self, col};
use laravel::model::{create, update};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, ConsentPolicy, NoticePolicy};
use crate::support::time::to_utc;

const KINDS: [&str; 5] = [
    "privacy",
    "images",
    "regulation",
    "marketing",
    "code_of_conduct",
];
use crate::signatures::RULES;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Notice {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// `privacy`, `images`, `regulation`, `marketing`, `code_of_conduct`.
    pub kind: String,
    pub version: String,
    pub locale: String,
    pub title: String,
    pub body: String,
    /// Da quest'età l'interessato decide da sé; assente = fino ai 18 anni decide il tutore.
    pub self_consent_age: Option<i16>,
    /// `one`, `one_with_declaration`, `both`: quanti tutori servono finché decide il tutore.
    pub guardian_signature_rule: String,
    /// Assente finché è in bozza.
    pub published_at: Option<DateTime<Utc>>,
    pub retired_at: Option<DateTime<Utc>>,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct NoticesQuery {
    pub legal_entity_id: Option<Uuid>,
}

/// Informative di tutte le versioni, le più recenti prima. Permesso `person.read`.
#[utoipa::path(get, path = "/notices", tag = "persons", params(NoticesQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Notice>)))]
pub async fn notices(
    current: CurrentAccount,
    Query(q): Query<NoticesQuery>,
) -> Result<Json<Vec<Notice>>, AppError> {
    current.authorize(NoticePolicy::view_any, ()).await?;
    let rows = models::Notice::query()
        .filter(
            q.legal_entity_id
                .map(|entity| models::Notice::legal_entity_id.eq(entity)),
        )
        .order_by(models::Notice::kind)
        .order_by(models::Notice::created_at.desc())
        .get()
        .await?;
    Ok(Json(rows.into_iter().map(Notice::from).collect()))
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

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NoticeInput {
    pub legal_entity_id: Uuid,
    pub kind: String,
    pub version: String,
    pub locale: String,
    pub title: String,
    pub body: String,
    pub self_consent_age: Option<i16>,
    pub guardian_signature_rule: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct NoticeSaved {
    pub id: Uuid,
}

fn check_notice(n: &NoticeInput) -> Result<(), AppError> {
    let blank = [&n.version, &n.locale, &n.title, &n.body]
        .iter()
        .any(|s| s.trim().is_empty());
    if blank
        || !KINDS.contains(&n.kind.as_str())
        || !RULES.contains(&n.guardian_signature_rule.as_str())
        || n.self_consent_age.is_some_and(|a| !(0..=18).contains(&a))
    {
        return Err(AppError::NoticeInvalid);
    }
    Ok(())
}

/// Nuova informativa in bozza. Permesso `structure.manage`.
#[utoipa::path(post, path = "/notices", tag = "persons", request_body = NoticeInput,
    security(("session" = [])),
    responses((status = 200, body = NoticeSaved), (status = 400, body = ErrorBody, description = "`notice.invalid`"),
              (status = 409, body = ErrorBody, description = "`notice.version_taken`")))]
pub async fn create_notice(
    current: CurrentAccount,
    Json(n): Json<NoticeInput>,
) -> Result<Json<NoticeSaved>, AppError> {
    check_notice(&n)?;
    current.authorize(NoticePolicy::create, ()).await?;
    let id = insert(&n)
        .await
        .map_err(|e| match crate::sql::is_unique_violation(&e) {
            true => AppError::NoticeVersionTaken,
            false => e.into(),
        })?;
    Ok(Json(NoticeSaved { id }))
}

/// Una nuova informativa in bozza.
async fn insert(n: &NoticeInput) -> laravel::Result<Uuid> {
    Ok(create!(models::Notice {
        legal_entity_id: n.legal_entity_id,
        kind: &n.kind,
        version: n.version.trim(),
        locale: n.locale.trim(),
        title: n.title.trim(),
        body: &n.body,
        self_consent_age: n.self_consent_age,
        guardian_signature_rule: &n.guardian_signature_rule,
    })
    .await?
    .id)
}

/// Modifica di un'informativa ancora in bozza: una pubblicata non cambia più, se ne fa una nuova
/// versione. Permesso `structure.manage`.
#[utoipa::path(put, path = "/notices/{notice}", tag = "persons", request_body = NoticeInput,
    params(("notice" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`notice.invalid`"),
              (status = 409, body = ErrorBody, description = "`notice.published`, `notice.version_taken`")))]
pub async fn update_notice(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(n): Json<NoticeInput>,
) -> Result<axum::http::StatusCode, AppError> {
    check_notice(&n)?;
    let mut notice = models::Notice::find_or_fail(id).await?;
    current.authorize(NoticePolicy::update, &notice).await?;
    if notice.published_at.is_some() {
        return Err(AppError::NoticePublished);
    }
    let taken = models::Notice::query()
        .filter(models::Notice::id.ne(id))
        .filter(same_version(
            n.legal_entity_id,
            &n.kind,
            &n.version,
            &n.locale,
        ))
        .exists()
        .await?;
    if taken {
        return Err(AppError::NoticeVersionTaken);
    }
    update!(notice {
        legal_entity_id: n.legal_entity_id,
        kind: &n.kind,
        version: n.version.trim(),
        locale: n.locale.trim(),
        title: n.title.trim(),
        body: &n.body,
        self_consent_age: n.self_consent_age,
        guardian_signature_rule: &n.guardian_signature_rule,
    })
    .await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// La stessa versione di un'informativa: ente, tipo, versione e lingua.
fn same_version(entity: Uuid, kind: &str, version: &str, locale: &str) -> db::Condition {
    models::Notice::legal_entity_id.eq(entity)
        & models::Notice::kind.eq(kind)
        & models::Notice::version.eq(version.trim())
        & models::Notice::locale.eq(locale.trim())
}

/// Pubblica l'informativa e ritira la versione precedente dello stesso tipo nella stessa lingua.
/// I consensi dati alla versione ritirata restano, segnati come "versione precedente".
/// Permesso `structure.manage`.
#[utoipa::path(post, path = "/notices/{notice}/publish", tag = "persons", params(("notice" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 409, body = ErrorBody, description = "`notice.published`")))]
pub async fn publish_notice(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<axum::http::StatusCode, AppError> {
    let notice = models::Notice::query()
        .filter(models::Notice::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    current.authorize(NoticePolicy::update, &notice).await?;
    if notice.published_at.is_some() {
        return Err(AppError::NoticePublished);
    }
    publish(id).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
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
    check_notice(n).map_err(|e| e.to_string())?;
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
                old.body.as_str(),
                old.self_consent_age,
                old.guardian_signature_rule.as_str(),
            ) == (
                n.title.trim(),
                n.body.as_str(),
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
                body: &n.body,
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

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ConsentAct {
    pub id: Uuid,
    pub notice_id: Uuid,
    #[serde(skip)]
    pub legal_entity_id: Uuid,
    #[serde(skip)]
    pub kind: String,
    pub version: String,
    pub granted: bool,
    /// Il tutore; assente = l'interessato.
    pub given_by_person_id: Option<Uuid>,
    pub given_by_name: Option<String>,
    pub declaration: bool,
    pub channel: String,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct GuardianConsent {
    pub id: Uuid,
    pub name: String,
    /// Ha dato il consenso dopo l'ultima revoca.
    pub given: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PersonConsent {
    /// L'informativa in vigore, nella lingua della persona se c'è.
    pub notice_id: Uuid,
    pub legal_entity_id: Uuid,
    pub kind: String,
    pub version: String,
    pub title: String,
    /// `missing`, `granted`, `revoked`, `pending_signature` (manca un tutore), `to_confirm`
    /// (l'interessato decide ormai da sé e c'è solo il consenso del tutore).
    pub status: String,
    /// L'ultimo consenso è stato dato a una versione precedente dell'informativa.
    pub older_version: bool,
    /// L'interessato ha l'età per decidere da sé.
    pub subject_decides: bool,
    pub guardian_signature_rule: String,
    /// Tutori che possono firmare, con chi ha già dato il consenso.
    pub guardians: Vec<GuardianConsent>,
    /// Tutti gli atti, anche sulle versioni precedenti, dal più vecchio.
    pub history: Vec<ConsentAct>,
}

#[derive(sqlx::FromRow)]
struct CurrentNotice {
    id: Uuid,
    legal_entity_id: Uuid,
    kind: String,
    version: String,
    title: String,
    self_consent_age: Option<i16>,
    guardian_signature_rule: String,
}

/// Gli atti dall'ultima revoca in poi (tutti, se non ce n'è).
fn since_last_revoke(acts: &[ConsentAct]) -> &[ConsentAct] {
    let from = acts.iter().rposition(|a| !a.granted).map_or(0, |i| i + 1);
    &acts[from..]
}

/// Stato del consenso dagli atti in ordine cronologico.
fn status(
    acts: &[ConsentAct],
    subject_decides: bool,
    rule: &str,
    guardians: &[Uuid],
) -> &'static str {
    let Some(last) = acts.last() else {
        return "missing";
    };
    if !last.granted {
        return "revoked";
    }
    if subject_decides {
        return if last.given_by_person_id.is_none() {
            "granted"
        } else {
            "to_confirm"
        };
    }
    let given: Vec<Uuid> = since_last_revoke(acts)
        .iter()
        .filter_map(|a| a.given_by_person_id)
        .collect();
    if rule == "both" && guardians.iter().any(|g| !given.contains(g)) {
        return "pending_signature";
    }
    "granted"
}

/// L'età per decidere da sé: senza data di nascita si considera adulto.
fn decides(age: Option<i32>, self_consent_age: Option<i16>) -> bool {
    age.is_none_or(|a| a >= i32::from(self_consent_age.unwrap_or(18)))
}

async fn age_of(person: Uuid) -> Result<Option<i32>, AppError> {
    let age: Option<Option<i32>> = db::table("person")
        .select([db::raw!("extract(year from age(current_date, birth_date))::int").alias("age")])
        .filter(col("id").eq(person))
        .first()
        .await?;
    age.ok_or(AppError::NotFound)
}

/// Consensi della persona per ogni informativa in vigore, con lo stato e lo storico.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/consents", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PersonConsent>)))]
pub async fn of_person(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<PersonConsent>>, AppError> {
    current.authorize(ConsentPolicy::view_any, ()).await?;
    let age = age_of(id).await?;
    // SQL: `distinct on` per l'informativa in vigore di ogni tipo, nella lingua della persona se c'è
    let current_notices: Vec<CurrentNotice> = crate::sql::query(
        "select distinct on (n.legal_entity_id, n.kind)
                n.id, n.legal_entity_id, n.kind, n.version, n.title, n.self_consent_age, n.guardian_signature_rule
         from notice n, person p
         where p.id = $1 and n.published_at is not null and n.retired_at is null
         order by n.legal_entity_id, n.kind, (n.locale = coalesce(p.preferred_locale, 'it')) desc, n.locale",
    )
    .bind(id).all()
    .await?;
    // SQL: letta nella struttura del contratto, con le date di chrono che il query builder non decodifica
    let acts: Vec<ConsentAct> = crate::sql::query(
        "select c.id, c.notice_id, n.legal_entity_id, n.kind, n.version, c.granted, c.given_by_person_id,
                g.first_name || ' ' || g.last_name as given_by_name, c.declaration, c.channel, c.recorded_at
         from consent c
         join notice n on n.tenant_id = c.tenant_id and n.id = c.notice_id
         left join person g on g.tenant_id = c.tenant_id and g.id = c.given_by_person_id
         where c.person_id = $1 order by c.recorded_at, c.id",
    )
    .bind(id).all()
    .await?;
    let guardians: Vec<(Uuid, String)> = db::table("guardianship as t")
        .join(
            "person as g",
            col("g.tenant_id").eq(col("t.tenant_id")) & col("g.id").eq(col("t.guardian_id")),
        )
        .select(["g.id"])
        .add_select([db::raw!("g.first_name || ' ' || g.last_name").alias("name")])
        .filter(col("t.ward_id").eq(id) & col("t.can_sign").eq(true))
        .filter(db::raw!(
            "t.valid_from <= current_date and (t.valid_to is null or t.valid_to >= current_date)"
        ))
        .order_by("g.last_name")
        .order_by("g.first_name")
        .get()
        .await?;
    let mut acts = acts;
    let out = current_notices
        .into_iter()
        .map(|n| {
            let (history, rest): (Vec<_>, Vec<_>) = acts
                .drain(..)
                .partition(|a| a.legal_entity_id == n.legal_entity_id && a.kind == n.kind);
            acts = rest;
            let subject_decides = decides(age, n.self_consent_age);
            let ids: Vec<Uuid> = guardians.iter().map(|(g, _)| *g).collect();
            let st = status(&history, subject_decides, &n.guardian_signature_rule, &ids);
            let given = since_last_revoke(&history);
            PersonConsent {
                notice_id: n.id,
                legal_entity_id: n.legal_entity_id,
                kind: n.kind,
                version: n.version,
                title: n.title,
                status: st.to_owned(),
                older_version: history
                    .iter()
                    .rev()
                    .find(|a| a.granted)
                    .is_some_and(|a| st != "revoked" && a.notice_id != n.id),
                subject_decides,
                guardian_signature_rule: n.guardian_signature_rule,
                guardians: guardians
                    .iter()
                    .map(|(g, name)| GuardianConsent {
                        id: *g,
                        name: name.clone(),
                        given: st != "revoked"
                            && given.iter().any(|a| a.given_by_person_id == Some(*g)),
                    })
                    .collect(),
                history,
            }
        })
        .collect();
    Ok(Json(out))
}

#[derive(Deserialize, utoipa::ToSchema)]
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

/// Registra un consenso o una revoca allo sportello. Finché la persona non ha l'età per decidere da
/// sé lo dà un tutore che può firmare; con la regola `one_with_declaration` e più tutori serve la
/// dichiarazione. Permesso `person.write`.
#[utoipa::path(post, path = "/persons/{person}/consents", tag = "persons", request_body = ConsentInput,
    params(("person" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody,
        description = "`consent.guardian_required`, `consent.declaration_required`, `enrollment.signature_not_allowed`, `notice.not_published`")))]
pub async fn record(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(c): Json<ConsentInput>,
) -> Result<axum::http::StatusCode, AppError> {
    current.authorize(ConsentPolicy::create, ()).await?;
    record_act(id, &c, "desk", None).await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// Registra l'atto di consenso o di revoca con le sue regole: allo sportello o dal portale.
pub(crate) async fn record_act(
    id: Uuid,
    c: &ConsentInput,
    channel: &str,
    account: Option<Uuid>,
) -> Result<(), AppError> {
    let notice = models::Notice::find(c.notice_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let (self_age, rule) = (notice.self_consent_age, notice.guardian_signature_rule);
    if notice.published_at.is_none() {
        return Err(AppError::NoticeNotPublished);
    }
    let age = age_of(id).await?;
    let guardians = crate::signatures::signing_guardians(id).await?;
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
    })
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(granted: bool, by: Option<Uuid>) -> ConsentAct {
        ConsentAct {
            id: Uuid::nil(),
            notice_id: Uuid::nil(),
            legal_entity_id: Uuid::nil(),
            kind: "images".into(),
            version: "1".into(),
            granted,
            given_by_person_id: by,
            given_by_name: None,
            declaration: false,
            channel: "desk".into(),
            recorded_at: Utc::now(),
        }
    }

    #[test]
    fn stati_del_consenso() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert_eq!(status(&[], false, "one", &[a]), "missing");
        assert_eq!(
            status(&[act(true, Some(a))], false, "one", &[a, b]),
            "granted"
        );
        // entrambi: dopo la revoca non vale la firma di prima
        let acts = [act(true, Some(b)), act(false, Some(b)), act(true, Some(a))];
        assert_eq!(status(&acts, false, "both", &[a, b]), "pending_signature");
        let acts = [act(true, Some(a)), act(true, Some(b))];
        assert_eq!(status(&acts, false, "both", &[a, b]), "granted");
        assert_eq!(
            status(&[act(true, Some(a)), act(false, None)], true, "one", &[]),
            "revoked"
        );
        // a 14 o 18 anni il consenso del tutore va confermato
        assert_eq!(
            status(&[act(true, Some(a))], true, "one", &[]),
            "to_confirm"
        );
        assert_eq!(
            status(&[act(true, Some(a)), act(true, None)], true, "one", &[]),
            "granted"
        );
        assert!(decides(Some(14), Some(14)));
        assert!(!decides(Some(17), None));
        assert!(decides(None, None));
    }
}
