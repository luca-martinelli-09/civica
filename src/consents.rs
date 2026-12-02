//! Informative e consensi (analisi M2, §13.3.1, §14.1). L'informativa è versionata per lingua:
//! si scrive in bozza, si pubblica (e la versione precedente nella stessa lingua si ritira) e da
//! lì non cambia più. Il consenso è una sequenza di atti, consensi e revoche, ognuno con chi l'ha
//! dato: l'interessato o un tutore. Lo stato si calcola dagli atti, dall'età dell'interessato e
//! dalla regola delle firme dell'informativa; chi ha raggiunto l'età per decidere da sé e ha solo
//! il consenso del tutore lo deve confermare.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PERSON_READ, PERSON_WRITE, STRUCTURE_MANAGE};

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
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<NoticesQuery>,
) -> Result<Json<Vec<Notice>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(
        "select id, legal_entity_id, kind, version, locale, title, body, self_consent_age,
                guardian_signature_rule, published_at, retired_at
         from notice where $1::uuid is null or legal_entity_id = $1
         order by kind, created_at desc",
    )
    .bind(q.legal_entity_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(n): Json<NoticeInput>,
) -> Result<Json<NoticeSaved>, AppError> {
    check_notice(&n)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into notice (legal_entity_id, kind, version, locale, title, body, self_consent_age, guardian_signature_rule)
         values ($1, $2, $3, $4, $5, $6, $7, $8)
         on conflict (tenant_id, legal_entity_id, kind, version, locale) do nothing returning id",
    )
    .bind(n.legal_entity_id)
    .bind(&n.kind)
    .bind(n.version.trim())
    .bind(n.locale.trim())
    .bind(n.title.trim())
    .bind(&n.body)
    .bind(n.self_consent_age)
    .bind(&n.guardian_signature_rule)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NoticeVersionTaken)?;
    tx.commit().await?;
    Ok(Json(NoticeSaved { id }))
}

/// Modifica di un'informativa ancora in bozza: una pubblicata non cambia più, se ne fa una nuova
/// versione. Permesso `structure.manage`.
#[utoipa::path(put, path = "/notices/{id}", tag = "persons", request_body = NoticeInput,
    params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`notice.invalid`"),
              (status = 409, body = ErrorBody, description = "`notice.published`, `notice.version_taken`")))]
pub async fn update_notice(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(n): Json<NoticeInput>,
) -> Result<axum::http::StatusCode, AppError> {
    check_notice(&n)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let published: Option<bool> =
        sqlx::query_scalar("select published_at is not null from notice where id = $1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    match published {
        None => return Err(AppError::NotFound),
        Some(true) => return Err(AppError::NoticePublished),
        Some(false) => {}
    }
    let taken: bool = sqlx::query_scalar(
        "select exists (select 1 from notice where id <> $1 and legal_entity_id = $2 and kind = $3
                         and version = $4 and locale = $5)",
    )
    .bind(id)
    .bind(n.legal_entity_id)
    .bind(&n.kind)
    .bind(n.version.trim())
    .bind(n.locale.trim())
    .fetch_one(&mut *tx)
    .await?;
    if taken {
        return Err(AppError::NoticeVersionTaken);
    }
    sqlx::query(
        "update notice set legal_entity_id = $2, kind = $3, version = $4, locale = $5, title = $6, body = $7,
                self_consent_age = $8, guardian_signature_rule = $9
         where id = $1",
    )
    .bind(id)
    .bind(n.legal_entity_id)
    .bind(&n.kind)
    .bind(n.version.trim())
    .bind(n.locale.trim())
    .bind(n.title.trim())
    .bind(&n.body)
    .bind(n.self_consent_age)
    .bind(&n.guardian_signature_rule)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// Pubblica l'informativa e ritira la versione precedente dello stesso tipo nella stessa lingua.
/// I consensi dati alla versione ritirata restano, segnati come "versione precedente".
/// Permesso `structure.manage`.
#[utoipa::path(post, path = "/notices/{id}/publish", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 409, body = ErrorBody, description = "`notice.published`")))]
pub async fn publish_notice(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<axum::http::StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let published: Option<bool> =
        sqlx::query_scalar("select published_at is not null from notice where id = $1 for update")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    match published {
        None => return Err(AppError::NotFound),
        Some(true) => return Err(AppError::NoticePublished),
        Some(false) => {}
    }
    publish(&mut tx, id).await?;
    tx.commit().await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// Pubblica l'informativa e ritira la versione in vigore dello stesso tipo nella stessa lingua.
pub(crate) async fn publish(conn: &mut sqlx::PgConnection, id: Uuid) -> Result<(), AppError> {
    sqlx::query(
        "update notice o set retired_at = now()
         from notice n
         where n.id = $1 and o.id <> n.id and o.legal_entity_id = n.legal_entity_id and o.kind = n.kind
           and o.locale = n.locale and o.published_at is not null and o.retired_at is null",
    )
    .bind(id)
    .execute(&mut *conn)
    .await?;
    sqlx::query("update notice set published_at = now() where id = $1")
        .bind(id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Un'informativa dal file di configurazione: nuova, o bozza da aggiornare, ed eventualmente da
/// pubblicare. Una versione già pubblicata non cambia: per un testo diverso serve una versione nuova.
pub(crate) async fn import(
    conn: &mut sqlx::PgConnection,
    n: &NoticeInput,
    published: bool,
) -> Result<(), String> {
    check_notice(n).map_err(|e| e.to_string())?;
    let existing: Option<(Uuid, bool, String, String, Option<i16>, String)> = sqlx::query_as(
        "select id, published_at is not null, title, body, self_consent_age, guardian_signature_rule
         from notice where legal_entity_id = $1 and kind = $2 and version = $3 and locale = $4",
    )
    .bind(n.legal_entity_id)
    .bind(&n.kind)
    .bind(n.version.trim())
    .bind(n.locale.trim())
    .fetch_optional(&mut *conn)
    .await
    .map_err(|e| e.to_string())?;
    let id = match existing {
        Some((_, true, title, body, age, rule)) => {
            let same = (title.as_str(), body.as_str(), age, rule.as_str())
                == (n.title.trim(), n.body.as_str(), n.self_consent_age, n.guardian_signature_rule.as_str());
            return if same {
                Ok(())
            } else {
                Err(format!("la versione {} è già pubblicata: per un testo diverso serve una versione nuova", n.version))
            };
        }
        Some((id, false, ..)) => {
            sqlx::query(
                "update notice set title = $2, body = $3, self_consent_age = $4, guardian_signature_rule = $5 where id = $1",
            )
            .bind(id)
            .bind(n.title.trim())
            .bind(&n.body)
            .bind(n.self_consent_age)
            .bind(&n.guardian_signature_rule)
            .execute(&mut *conn)
            .await
            .map_err(|e| e.to_string())?;
            id
        }
        None => sqlx::query_scalar(
            "insert into notice (legal_entity_id, kind, version, locale, title, body, self_consent_age, guardian_signature_rule)
             values ($1, $2, $3, $4, $5, $6, $7, $8) returning id",
        )
        .bind(n.legal_entity_id)
        .bind(&n.kind)
        .bind(n.version.trim())
        .bind(n.locale.trim())
        .bind(n.title.trim())
        .bind(&n.body)
        .bind(n.self_consent_age)
        .bind(&n.guardian_signature_rule)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| e.to_string())?,
    };
    if published {
        publish(conn, id).await.map_err(|e| e.to_string())?;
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

async fn age_of(tx: &mut sqlx::PgConnection, person: Uuid) -> Result<Option<i32>, AppError> {
    let row: Option<(Option<i32>,)> = sqlx::query_as(
        "select extract(year from age(current_date, birth_date))::int from person where id = $1",
    )
    .bind(person)
    .fetch_optional(tx)
    .await?;
    row.map(|(a,)| a).ok_or(AppError::NotFound)
}

/// Consensi della persona per ogni informativa in vigore, con lo stato e lo storico.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{id}/consents", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PersonConsent>)))]
pub async fn of_person(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<PersonConsent>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let age = age_of(&mut tx, id).await?;
    let current_notices: Vec<CurrentNotice> = sqlx::query_as(
        "select distinct on (n.legal_entity_id, n.kind)
                n.id, n.legal_entity_id, n.kind, n.version, n.title, n.self_consent_age, n.guardian_signature_rule
         from notice n, person p
         where p.id = $1 and n.published_at is not null and n.retired_at is null
         order by n.legal_entity_id, n.kind, (n.locale = coalesce(p.preferred_locale, 'it')) desc, n.locale",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let acts: Vec<ConsentAct> = sqlx::query_as(
        "select c.id, c.notice_id, n.legal_entity_id, n.kind, n.version, c.granted, c.given_by_person_id,
                g.first_name || ' ' || g.last_name as given_by_name, c.declaration, c.channel, c.recorded_at
         from consent c
         join notice n on n.tenant_id = c.tenant_id and n.id = c.notice_id
         left join person g on g.tenant_id = c.tenant_id and g.id = c.given_by_person_id
         where c.person_id = $1 order by c.recorded_at, c.id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    let guardians: Vec<(Uuid, String)> = sqlx::query_as(
        "select g.id, g.first_name || ' ' || g.last_name
         from guardianship t join person g on g.tenant_id = t.tenant_id and g.id = t.guardian_id
         where t.ward_id = $1 and t.can_sign
           and t.valid_from <= current_date and (t.valid_to is null or t.valid_to >= current_date)
         order by g.last_name, g.first_name",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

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
#[utoipa::path(post, path = "/persons/{id}/consents", tag = "persons", request_body = ConsentInput,
    params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody,
        description = "`consent.guardian_required`, `consent.declaration_required`, `enrollment.signature_not_allowed`, `notice.not_published`")))]
pub async fn record(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(c): Json<ConsentInput>,
) -> Result<axum::http::StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    record_act(&mut tx, id, &c, "desk", None).await?;
    tx.commit().await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

/// Registra l'atto di consenso o di revoca con le sue regole: allo sportello o dal portale.
pub(crate) async fn record_act(
    tx: &mut sqlx::PgConnection,
    id: Uuid,
    c: &ConsentInput,
    channel: &str,
    account: Option<Uuid>,
) -> Result<(), AppError> {
    let notice: Option<(Option<i16>, String, bool)> = sqlx::query_as(
        "select self_consent_age, guardian_signature_rule, published_at is not null from notice where id = $1",
    )
    .bind(c.notice_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (self_age, rule, published) = notice.ok_or(AppError::NotFound)?;
    if !published {
        return Err(AppError::NoticeNotPublished);
    }
    let age = age_of(&mut *tx, id).await?;
    let guardians = crate::signatures::signing_guardians(&mut *tx, id).await?;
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
    sqlx::query(
        "insert into consent (person_id, notice_id, granted, given_by_person_id, declaration, channel, given_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(id)
    .bind(c.notice_id)
    .bind(c.granted)
    .bind(c.given_by_person_id)
    .bind(c.declaration)
    .bind(channel)
    .bind(account)
    .execute(&mut *tx)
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
