//! Regole di stato dei soci di un'entità, con l'anteprima di chi cambia stato prima di salvarle.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::db::{self, col};
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::memberships::{conflict, slug_ok};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::membership::{self, StatusChange};
use crate::models::MembershipPolicy;

const ANCHORS: [&str; 4] = ["application", "admission", "period_start", "period_end"];

/// Scarto dall'ancora, in mesi e giorni (es. 5 mesi di tolleranza dopo la fine del periodo).
#[laravel::input]
#[derive(Serialize, Clone, Copy, Default, utoipa::ToSchema)]
pub struct Offset {
    pub months: i32,
    pub days: i32,
}

#[laravel::input]
#[derive(Serialize, utoipa::ToSchema)]
pub struct StatusRule {
    /// Tipo di tessera; assente = vale per tutti i tipi dell'entità.
    pub membership_type_id: Option<Uuid>,
    pub code: String,
    pub label: String,
    /// `application`, `admission`, `period_start`, `period_end`; assente nelle regole manuali.
    pub start_anchor: Option<String>,
    #[serde(default)]
    pub start_offset: Offset,
    /// Assente = senza fine.
    pub end_anchor: Option<String>,
    #[serde(default)]
    pub end_offset: Offset,
    #[serde(default)]
    pub is_manual: bool,
    #[serde(default)]
    pub ends_membership: bool,
    pub end_reason_code: Option<String>,
    #[serde(default)]
    pub counts_as_member: bool,
    #[serde(default)]
    pub can_vote: bool,
    #[serde(default)]
    pub portal_access: bool,
    #[serde(default)]
    pub card_valid: bool,
    #[serde(default = "crate::support::yes")]
    pub renewal_reminders: bool,
    #[serde(default)]
    pub sort: i32,
}

#[derive(sqlx::FromRow)]
struct RuleRow {
    membership_type_id: Option<Uuid>,
    code: String,
    label: String,
    start_anchor: Option<String>,
    start_months: i32,
    start_days: i32,
    end_anchor: Option<String>,
    end_months: i32,
    end_days: i32,
    is_manual: bool,
    ends_membership: bool,
    end_reason_code: Option<String>,
    counts_as_member: bool,
    can_vote: bool,
    portal_access: bool,
    card_valid: bool,
    renewal_reminders: bool,
    sort: i32,
}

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
    // SQL: etichetta dal jsonb della lingua, con ripiego sulla prima
    let rows: Vec<RuleRow> = crate::sql::query(
        "select membership_type_id, code,
                coalesce(label_i18n ->> $2, label_i18n ->> 'it', (select value from jsonb_each_text(label_i18n) limit 1)) as label,
                start_anchor, start_offset_months as start_months,
                start_offset_days as start_days, end_anchor,
                end_offset_months as end_months,
                end_offset_days as end_days, is_manual, ends_membership, end_reason_code,
                counts_as_member, can_vote, portal_access, card_valid, renewal_reminders, sort
         from membership_status_rule where legal_entity_id = $1
         order by is_manual, membership_type_id is null, sort, code",
    )
    .bind(q.legal_entity_id)
    .bind(&current.tenant.default_locale).all()
    .await?;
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
}

async fn describe(changes: &[StatusChange]) -> Result<Vec<ChangedMember>, AppError> {
    let mut out = Vec::with_capacity(changes.len());
    for c in changes {
        // un socio può essere una persona o un ente: dell'ente si mostra il nome come cognome
        let (member_number, first_name, last_name, org_name): (
            i32,
            Option<String>,
            Option<String>,
            Option<String>,
        ) = db::table("membership as m")
            .left_join(
                "person as p",
                col("p.tenant_id").eq(col("m.tenant_id")) & col("p.id").eq(col("m.person_id")),
            )
            .left_join(
                "organization as o",
                col("o.tenant_id").eq(col("m.tenant_id"))
                    & col("o.id").eq(col("m.organization_id")),
            )
            .select(["m.member_number", "p.first_name", "p.last_name", "o.name"])
            .filter(col("m.id").eq(c.membership_id))
            .sole()
            .await?;
        let first_name = first_name.unwrap_or_default();
        let last_name = last_name.or(org_name).unwrap_or_default();
        out.push(ChangedMember {
            membership_id: c.membership_id,
            member_number,
            first_name,
            last_name,
            from_code: c.from_code.clone(),
            to_code: c.to_code.clone(),
        });
    }
    Ok(out)
}

/// Sostituisce le regole di stato di un'entità. Con `preview` mostra chi cambierebbe stato e non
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
        db::table("membership_status_rule")
            .filter(col("legal_entity_id").eq(entity))
            .delete()
            .await?;
        for r in &input.rules {
            // SQL: nome nel jsonb della lingua
            crate::sql::query(
                "insert into membership_status_rule (legal_entity_id, membership_type_id, code, label_i18n,
                        start_anchor, start_offset_months, start_offset_days, end_anchor, end_offset_months,
                        end_offset_days, is_manual, ends_membership, end_reason_code,
                        counts_as_member, can_vote, portal_access, card_valid, renewal_reminders, sort)
                 values ($1, $2, $3, jsonb_build_object($4::text, $5::text), $6, $7, $8,
                         $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20)",
            )
            .bind(entity)
            .bind(r.membership_type_id)
            .bind(&r.code)
            .bind(&current.tenant.default_locale)
            .bind(r.label.trim())
            .bind(&r.start_anchor)
            .bind(r.start_offset.months)
            .bind(r.start_offset.days)
            .bind(&r.end_anchor)
            .bind(r.end_offset.months)
            .bind(r.end_offset.days)
            .bind(r.is_manual)
            .bind(r.ends_membership)
            .bind(&r.end_reason_code)
            .bind(r.counts_as_member)
            .bind(r.can_vote)
            .bind(r.portal_access)
            .bind(r.card_valid)
            .bind(r.renewal_reminders)
            .bind(r.sort).exec()
            .await
            .map_err(conflict)?;
        }
        let today = crate::tenancy::today().await?;
        let changes = membership::recompute(None, today, "modifica della regola").await?;
        let described = describe(&changes).await?;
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
