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
use crate::actions::consents::{ConsentInput, age_of, decides, record_act};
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
    /// `missing`, `granted`, `revoked`, `pending_signature` (manca un tutore), `to_confirm`
    /// (l'interessato decide ormai da sé e c'è solo il consenso del tutore).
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
    /// Tutti gli atti, anche sulle versioni precedenti, dal più vecchio.
    pub history: Vec<ConsentAct>,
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
    Ok(out)
}

/// Registra un consenso o una revoca allo sportello. Finché la persona non ha l'età per decidere da
/// sé lo dà un tutore che può firmare; con la regola `one_with_declaration` e più tutori serve la
/// dichiarazione. Permesso `person.write`.
#[utoipa::path(post, path = "/persons/{person}/consents", tag = "persons", request_body = ConsentInput,
    params(("person" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody,
        description = "`consent.guardian_required`, `consent.declaration_required`, `enrollment.signature_not_allowed`, `notice.not_published`")))]
pub async fn store(
    current: CurrentAccount,
    person: Person,
    Valid(c): Valid<ConsentInput>,
) -> laravel::Result<NoContent> {
    current.authorize(ConsentPolicy::create, ()).await?;
    record_act(person.id, &c, "desk", None).await?;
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
