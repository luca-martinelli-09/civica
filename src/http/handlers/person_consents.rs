//! Consensi della persona: una sequenza di atti, consensi e revoche, ognuno con chi l'ha dato
//! (l'interessato o un tutore). Lo stato si calcola dagli atti, dall'età dell'interessato e dalla
//! regola delle firme dell'informativa; chi ha raggiunto l'età per decidere da sé e ha solo il
//! consenso del tutore lo deve confermare.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::consent_kinds::all;
use crate::actions::consents::{ActSource, ConsentInput, age_of, decides, record_act};
use crate::actions::data::person_consents::{self as data, ConsentAct, CurrentNotice};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{ConsentPolicy, Person};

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
    /// `missing`, `granted`, `revoked`, `denied` (negato senza un consenso prima, come una casella
    /// non spuntata sul modulo), `pending_signature` (manca un tutore), `to_confirm` (l'interessato
    /// decide ormai da sé e c'è solo il consenso del tutore).
    pub status: String,
    /// L'ultimo consenso è stato dato a una versione precedente dell'informativa.
    pub older_version: bool,
    /// L'interessato ha l'età per decidere da sé.
    pub subject_decides: bool,
    pub guardian_signature_rule: String,
    /// Il tipo è obbligatorio per iscriversi dal portale: lì non si revoca.
    pub required: bool,
    /// Tutori che possono firmare, con chi ha già dato il consenso.
    pub guardians: Vec<GuardianConsent>,
    /// Tutti gli atti, anche sulle versioni precedenti, dal più vecchio per giorno della firma.
    pub history: Vec<ConsentAct>,
}

/// Gli atti dall'ultima revoca in poi (tutti, se non ce n'è).
fn since_last_revoke(acts: &[ConsentAct]) -> &[ConsentAct] {
    let from = acts.iter().rposition(|a| !a.granted).map_or(0, |i| i + 1);
    &acts[from..]
}

/// Stato del consenso dagli atti in ordine cronologico. Un no senza un consenso prima è `denied`.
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
        return if acts.iter().any(|a| a.granted) {
            "revoked"
        } else {
            "denied"
        };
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

/// Consensi della persona per ogni informativa in vigore, con lo stato e lo storico.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/consents", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PersonConsent>)))]
pub async fn index(
    current: CurrentAccount,
    person: Person,
) -> laravel::Result<Json<Vec<PersonConsent>>> {
    current.authorize(ConsentPolicy::view_any, ()).await?;
    Ok(Json(
        consents_of(person.id, &current.tenant.default_locale).await?,
    ))
}

/// Consensi della persona per ogni informativa in vigore, con lo stato e lo storico: per lo
/// sportello e per il portale. `locale` è la lingua dei nomi dei tipi.
pub(crate) async fn consents_of(id: Uuid, locale: &str) -> Result<Vec<PersonConsent>, AppError> {
    let age = age_of(id).await?;
    let current_notices = data::current_notices(id).await?;
    let acts = data::acts(id).await?;
    let guardians = data::guardians(id).await?;
    let kinds = all(locale).await?;
    let archived: Vec<&str> = kinds
        .iter()
        .filter(|k| k.archived)
        .map(|k| k.code.as_str())
        .collect();
    // un tipo archiviato resta solo dove la persona ha uno storico
    let current_notices: Vec<CurrentNotice> = current_notices
        .into_iter()
        .filter(|n| {
            !archived.contains(&n.kind.as_str())
                || acts
                    .iter()
                    .any(|a| a.legal_entity_id == n.legal_entity_id && a.kind == n.kind)
        })
        .collect();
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
            let required = kinds.iter().any(|k| k.code == n.kind && k.required);
            PersonConsent {
                required,
                notice_id: n.id,
                legal_entity_id: n.legal_entity_id,
                kind: n.kind,
                version: n.version,
                title: n.title,
                status: st.to_owned(),
                older_version: history.iter().rev().find(|a| a.granted).is_some_and(|a| {
                    a.notice_id != n.id && history.last().is_some_and(|l| l.granted)
                }),
                subject_decides,
                guardian_signature_rule: n.guardian_signature_rule,
                guardians: guardians
                    .iter()
                    .map(|(g, name)| GuardianConsent {
                        id: *g,
                        name: name.clone(),
                        given: history.last().is_some_and(|l| l.granted)
                            && given.iter().any(|a| a.given_by_person_id == Some(*g)),
                    })
                    .collect(),
                history,
            }
        })
        .collect();
    Ok(out)
}

/// I canali di chi registra un atto dal gestionale; `online` resta a chi agisce dal portale con il
/// proprio account.
pub(crate) const DESK_CHANNELS: [&str; 5] = ["desk", "paper", "online_external", "email", "import"];

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PersonConsentInput {
    pub notice_id: Uuid,
    /// Falso per una revoca, o per un no senza un consenso prima (stato `denied`).
    pub granted: bool,
    /// Il tutore che dà o revoca il consenso; assente = l'interessato.
    pub given_by_person_id: Option<Uuid>,
    /// Con la regola `one_with_declaration`: il tutore dichiara che l'altro è d'accordo.
    #[serde(default)]
    pub declaration: bool,
    /// Il giorno della firma, anche prima della pubblicazione dell'informativa; assente = oggi.
    #[schema(value_type = Option<NaiveDate>)]
    pub given_on: Option<laravel::time::civil::Date>,
    /// `desk` (predefinito, allo sportello), `paper` (modulo cartaceo firmato), `online_external`
    /// (un modulo web fuori dal portale), `email` o `import` (da un altro gestionale).
    pub channel: Option<String>,
    /// Il modulo firmato, fra i documenti della persona (`GET /persons/{person}/documents`).
    pub document_id: Option<Uuid>,
    pub note: Option<String>,
}

/// Il canale, predefinito `desk`, fra quelli del gestionale.
pub(crate) fn desk_channel(channel: Option<&str>) -> Result<&str, AppError> {
    let channel = channel.unwrap_or("desk");
    if DESK_CHANNELS.contains(&channel) {
        Ok(channel)
    } else {
        Err(AppError::ConsentChannelInvalid)
    }
}

/// Registra un consenso o una revoca allo sportello, da un modulo firmato, da un modulo web
/// esterno, da un'email o da un altro gestionale. Finché la persona non ha l'età per decidere da
/// sé lo dà un tutore che può firmare; con la regola `one_with_declaration` e più tutori serve la
/// dichiarazione. Lo storico è ordinato per `given_on`; `recorded_at` resta l'ora
/// dell'inserimento. Permesso `person.write`.
#[utoipa::path(post, path = "/persons/{person}/consents", tag = "persons", request_body = PersonConsentInput,
    params(("person" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody,
        description = "`consent.guardian_required`, `consent.declaration_required`, `consent.future_date`, `consent.invalid_channel`, `consent.invalid_document`, `enrollment.signature_not_allowed`, `notice.not_published`")))]
pub async fn store(
    current: CurrentAccount,
    person: Person,
    Valid(c): Valid<PersonConsentInput>,
) -> laravel::Result<NoContent> {
    let channel = desk_channel(c.channel.as_deref())?;
    current.authorize(ConsentPolicy::create, ()).await?;
    let act = ConsentInput {
        notice_id: c.notice_id,
        granted: c.granted,
        given_by_person_id: c.given_by_person_id,
        declaration: c.declaration,
    };
    let source = ActSource {
        given_on: c.given_on.map(crate::support::time::to_naive),
        document_id: c.document_id,
        note: c.note,
    };
    record_act(person.id, &act, channel, None, &source).await?;
    Ok(NoContent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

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
            given_on: Utc::now().date_naive(),
            document_id: None,
            document_file_name: None,
            note: None,
            recorded_at: Utc::now(),
        }
    }

    #[test]
    fn stati_del_consenso() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert_eq!(status(&[], false, "one", &[a]), "missing");
        // la casella non spuntata del modulo: un no senza consenso prima
        assert_eq!(status(&[act(false, None)], true, "one", &[]), "denied");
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
