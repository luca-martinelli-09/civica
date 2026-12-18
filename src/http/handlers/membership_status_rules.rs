//! Regole di stato dei soci di un'entità, con l'anteprima di chi cambia stato prima di salvarle.

use crate::http::Query;
use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::membership_status_rules as data;
use crate::actions::data::membership_status_rules::{Offset, StatusRule};
use crate::actions::memberships::slug_ok;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::membership::{self, StatusChange};
use crate::models::MembershipPolicy;

const ANCHORS: [&str; 4] = ["application", "admission", "period_start", "period_end"];

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EntityQuery {
    pub legal_entity_id: Uuid,
}

/// Regole di stato di un'entità, nell'ordine di valutazione. Permesso `person.read`.
#[utoipa::path(get, path = "/membership-status-rules", tag = "members", params(EntityQuery),
    security(("session" = [])), responses((status = 200, body = Vec<StatusRule>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<EntityQuery>,
) -> laravel::Result<Json<Vec<StatusRule>>> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    let rows = data::rules(q.legal_entity_id, &current.tenant.default_locale).await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| StatusRule {
                membership_type_id: r.membership_type_id,
                code: r.code,
                label: r.label,
                start_anchor: r.start_anchor,
                start_offset: Offset {
                    months: r.start_months,
                    days: r.start_days,
                },
                end_anchor: r.end_anchor,
                end_offset: Offset {
                    months: r.end_months,
                    days: r.end_days,
                },
                is_manual: r.is_manual,
                ends_membership: r.ends_membership,
                end_reason_code: r.end_reason_code,
                counts_as_member: r.counts_as_member,
                can_vote: r.can_vote,
                portal_access: r.portal_access,
                card_valid: r.card_valid,
                renewal_reminders: r.renewal_reminders,
                sort: r.sort,
            })
            .collect(),
    ))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RulesInput {
    /// L'insieme completo delle regole dell'entità: sostituisce quello di prima.
    pub rules: Vec<StatusRule>,
    /// `true` = solo anteprima di chi cambia stato, niente salvato.
    pub preview: bool,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ChangedMember {
    pub membership_id: Uuid,
    pub member_number: i32,
    pub first_name: String,
    pub last_name: String,
    pub from_code: Option<String>,
    pub to_code: Option<String>,
    /// `gains` o `loses` se con le nuove regole il socio acquista o perde il voto; c'è anche
    /// quando lo stato resta lo stesso ma la sua regola cambia `can_vote`.
    #[schema(value_type = Option<VoteChange>)]
    pub vote: Option<&'static str>,
}

/// Il voto acquistato o perso con le nuove regole. Solo per il contratto.
#[derive(Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum VoteChange {
    Gains,
    Loses,
}

/// Chi cambia stato e chi acquista o perde il voto, un socio per riga.
async fn describe(
    changes: &[StatusChange],
    before: &[Uuid],
    after: &[Uuid],
) -> Result<Vec<ChangedMember>, AppError> {
    let vote = |id: &Uuid| match (before.contains(id), after.contains(id)) {
        (false, true) => Some("gains"),
        (true, false) => Some("loses"),
        _ => None,
    };
    let mut ids: Vec<(Uuid, Option<String>, Option<String>)> = changes
        .iter()
        .map(|c| (c.membership_id, c.from_code.clone(), c.to_code.clone()))
        .collect();
    for id in before.iter().chain(after) {
        if vote(id).is_some() && !ids.iter().any(|(m, ..)| m == id) {
            let code = data::status_code(*id).await?;
            ids.push((*id, code.clone(), code));
        }
    }
    let mut out = Vec::with_capacity(ids.len());
    for (membership_id, from_code, to_code) in ids {
        // un socio può essere una persona o un ente: dell'ente si mostra il nome come cognome
        let (member_number, first_name, last_name, org_name): (
            i32,
            Option<String>,
            Option<String>,
            Option<String>,
        ) = data::member_names(membership_id).await?;
        let first_name = first_name.unwrap_or_default();
        let last_name = last_name.or(org_name).unwrap_or_default();
        out.push(ChangedMember {
            membership_id,
            member_number,
            first_name,
            last_name,
            from_code,
            to_code,
            vote: vote(&membership_id),
        });
    }
    Ok(out)
}

/// Sostituisce le regole di stato di un'entità. Con `preview` mostra chi cambierebbe stato o voto e non
/// salva nulla (l'anteprima è obbligatoria prima di salvare: è la stessa chiamata). I cambi si
/// registrano con motivo "modifica della regola". Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/membership-status-rules", tag = "members",
    params(("legal_entity" = Uuid, Path)), request_body = RulesInput, security(("session" = [])),
    responses((status = 200, body = Vec<ChangedMember>),
              (status = 400, body = ErrorBody, description = "`membership.invalid`")))]
pub async fn update(
    current: CurrentAccount,
    Params(entity): Params<Uuid>,
    Valid(input): Valid<RulesInput>,
) -> laravel::Result<Json<Vec<ChangedMember>>> {
    for r in &input.rules {
        let anchors_ok = [&r.start_anchor, &r.end_anchor]
            .iter()
            .all(|a| a.as_deref().is_none_or(|a| ANCHORS.contains(&a)));
        if !slug_ok(&r.code) || r.label.trim().is_empty() || !anchors_ok {
            return Err(AppError::MembershipInvalid.into());
        }
    }
    current.authorize(MembershipPolicy::manage, ()).await?;
    // l'anteprima scrive e ricalcola come il salvataggio, poi il suo savepoint si annulla
    let mut previewed = None;
    let saved = crate::sql::savepoint(async || {
        let before = data::voters(entity).await?;
        data::delete_rules(entity).await?;
        for r in &input.rules {
            data::insert_rule(entity, &current.tenant.default_locale, r).await?;
        }
        let today = crate::tenancy::today().await?;
        let changes = membership::recompute(None, today, "modifica della regola").await?;
        let after = data::voters(entity).await?;
        let described = describe(&changes, &before, &after).await?;
        if input.preview {
            previewed = Some(described);
            return Err(AppError::Internal("anteprima".into()));
        }
        Ok(described)
    })
    .await;
    let described = match (saved, previewed) {
        (Err(_), Some(described)) => described,
        (saved, _) => saved?,
    };
    Ok(Json(described))
}
