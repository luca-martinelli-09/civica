//! Configurazione dell'ente in YAML (analisi §17.9): una sezione per ogni tabella di
//! configurazione, riferimenti per codice e mai per UUID, niente dati delle persone. L'import
//! prova tutto in un'unica transazione: a vuoto mostra le differenze, applicato le scrive tutte o
//! nessuna. Le rimozioni restano proposte; i permessi delicati dei ruoli vogliono una conferma
//! ciascuno. Lo stesso formato serve ai profili.

use crate::sql::Fetch as _;
use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use laravel::db::{self, col, values};
use laravel::model::{create, row, update};
use laravel::time::civil::Date;

use crate::actions::branding;
use crate::actions::charges;
use crate::actions::conditions;
use crate::actions::consents;
use crate::actions::document_templates;
use crate::actions::offers::{OfferOption, Requirement, save_options, save_requirements};
use crate::actions::prices;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::{Branding, DocumentTemplate, LegalEntityRegistration, Role, TermLabel};
use crate::permissions::{CATALOG, CONFIG_IMPORT, HEALTH_DATA_READ, ROLE_MANAGE, TEMPLATE_CODE};

pub const FORMAT_VERSION: &str = "1";
/// Permessi che un import assegna a un ruolo solo con una conferma esplicita.
const SENSITIVE: [&str; 4] = [HEALTH_DATA_READ, TEMPLATE_CODE, ROLE_MANAGE, CONFIG_IMPORT];

/// Colonna che punta a un'altra tabella, scritta nel file col codice della riga puntata.
struct Ref {
    column: &'static str,
    field: &'static str,
    table: &'static str,
    key: &'static str,
}

/// Righe figlie che viaggiano dentro il genitore (es. le voci di un elenco).
struct Child {
    field: &'static str,
    table: &'static str,
    parent: &'static str,
    key: &'static str,
    conflict: &'static str,
    columns: &'static [&'static str],
    refs: &'static [Ref],
}

/// Sezione semplice: una tabella con un codice, colonne copiate così come sono.
struct Plain {
    table: &'static str,
    key: &'static str,
    conflict: &'static str,
    columns: &'static [&'static str],
    refs: &'static [Ref],
    children: &'static [Child],
    /// Ordine delle righe nel file, prima del codice: chi è richiamato viene prima.
    order: Option<&'static str>,
}

enum Kind {
    Plain(Plain),
    LegalEntities,
    Branding,
    Terms,
    Roles,
    DocumentTemplates,
    Offers,
    Notices,
    InstallmentPlans,
}

struct Section {
    name: &'static str,
    kind: Kind,
}

const fn plain(table: &'static str, columns: &'static [&'static str]) -> Plain {
    Plain {
        table,
        key: "code",
        conflict: "(tenant_id, code)",
        columns,
        refs: &[],
        children: &[],
        order: None,
    }
}

/// Le sezioni, nell'ordine in cui si importano (prima ciò che altri richiamano per codice).
const SECTIONS: &[Section] = &[
    Section {
        name: "legal_entities",
        kind: Kind::LegalEntities,
    },
    Section {
        name: "branding",
        kind: Kind::Branding,
    },
    Section {
        name: "consent_kinds",
        kind: Kind::Plain(plain(
            "consent_kind",
            &["name_i18n", "required", "archived_at"],
        )),
    },
    Section {
        name: "notices",
        kind: Kind::Notices,
    },
    Section {
        name: "unit_types",
        kind: Kind::Plain(plain("unit_type", &["name_i18n", "modules", "defaults"])),
    },
    Section {
        name: "units",
        kind: Kind::Plain(Plain {
            refs: &[
                Ref {
                    column: "legal_entity_id",
                    field: "legal_entity",
                    table: "legal_entity",
                    key: "code",
                },
                Ref {
                    column: "unit_type_id",
                    field: "unit_type",
                    table: "unit_type",
                    key: "code",
                },
            ],
            ..plain("section", &["name_i18n", "active"])
        }),
    },
    Section {
        name: "price_lists",
        kind: Kind::Plain(Plain {
            children: &[Child {
                field: "items",
                table: "price_list_item",
                parent: "price_list_id",
                key: "code",
                conflict: "(tenant_id, price_list_id, code)",
                columns: &["label", "amount_cents", "condition", "sort", "capacity"],
                refs: &[],
            }],
            ..plain("price_list", &["name", "revenue_nature_code"])
        }),
    },
    Section {
        name: "spaces",
        kind: Kind::Plain(Plain {
            refs: &[
                Ref {
                    column: "section_id",
                    field: "unit",
                    table: "section",
                    key: "code",
                },
                Ref {
                    column: "parent_space_id",
                    field: "parent",
                    table: "space",
                    key: "code",
                },
                Ref {
                    column: "price_list_id",
                    field: "price_list",
                    table: "price_list",
                    key: "code",
                },
            ],
            // lo spazio che contiene viene prima delle sue parti
            order: Some(
                "(with recursive up(id, depth) as (select t.parent_space_id, 1 union all
                   select s.parent_space_id, up.depth + 1 from space s join up on s.id = up.id
                   where s.parent_space_id is not null and up.depth < 100)
                  select count(*) from up where id is not null)",
            ),
            children: &[
                Child {
                    field: "rates",
                    table: "space_rate",
                    parent: "space_id",
                    key: "code",
                    conflict: "(tenant_id, space_id, code) where retired_at is null",
                    columns: &[
                        "label",
                        "pricing_mode",
                        "amount_cents",
                        "days",
                        "from_time",
                        "to_time",
                        "sort",
                        "revenue_nature_code",
                        "condition",
                        "formula",
                        "max_amount_cents",
                    ],
                    refs: &[],
                },
                Child {
                    field: "periods",
                    table: "space_period",
                    parent: "space_id",
                    key: "code",
                    conflict: "(tenant_id, space_id, code)",
                    columns: &[
                        "name",
                        "kind",
                        "starts_on",
                        "ends_on",
                        "yearly",
                        "hours",
                        "sort",
                    ],
                    refs: &[Ref {
                        column: "price_list_id",
                        field: "price_list",
                        table: "price_list",
                        key: "code",
                    }],
                },
            ],
            ..plain(
                "space",
                &[
                    "name_i18n",
                    "capacity",
                    "active",
                    "booking_status",
                    "kind",
                    "description",
                    "location",
                    "tags",
                    "party_min",
                    "party_max",
                    "opening_hours",
                    "booking_rules",
                    "booking_form",
                    "booking_access",
                    "booking_condition",
                    "shared_capacity",
                    "closed_on_holidays",
                    "codes_per_person",
                    "featured",
                ],
            )
        }),
    },
    Section {
        name: "terms",
        kind: Kind::Terms,
    },
    Section {
        name: "widgets",
        kind: Kind::Plain(plain("widget", &["name", "kind", "target", "style"])),
    },
    Section {
        name: "seasons",
        kind: Kind::Plain(plain("season", &["starts_on", "ends_on", "status"])),
    },
    Section {
        name: "affiliation_bodies",
        kind: Kind::Plain(plain("affiliation_body", &["name", "kind"])),
    },
    Section {
        name: "option_lists",
        kind: Kind::Plain(Plain {
            children: &[Child {
                field: "items",
                table: "option_item",
                parent: "option_list_id",
                key: "code",
                conflict: "(tenant_id, option_list_id, code)",
                columns: &["label_i18n", "sort", "active", "attrs"],
                refs: &[],
            }],
            ..plain("option_list", &["name_i18n"])
        }),
    },
    Section {
        name: "asset_categories",
        kind: Kind::Plain(Plain {
            refs: &[Ref {
                column: "variant_option_list_id",
                field: "variant_list",
                table: "option_list",
                key: "code",
            }],
            ..plain("asset_category", &["name_i18n", "mode", "active"])
        }),
    },
    Section {
        name: "custom_fields",
        kind: Kind::Plain(Plain {
            children: &[Child {
                field: "fields",
                table: "custom_field_def",
                parent: "group_id",
                key: "key",
                conflict: "(tenant_id, key)",
                columns: &[
                    "label_i18n",
                    "help_i18n",
                    "type",
                    "required",
                    "privacy_class",
                    "read_roles",
                    "sort",
                    "active",
                ],
                refs: &[Ref {
                    column: "option_list_id",
                    field: "option_list",
                    table: "option_list",
                    key: "code",
                }],
            }],
            refs: &[Ref {
                column: "asset_category_id",
                field: "asset_category",
                table: "asset_category",
                key: "code",
            }],
            ..plain(
                "custom_field_group",
                &["entity", "name_i18n", "sort", "active"],
            )
        }),
    },
    Section {
        name: "standing_groups",
        kind: Kind::Plain(Plain {
            refs: &[
                Ref {
                    column: "section_id",
                    field: "unit",
                    table: "section",
                    key: "code",
                },
                Ref {
                    column: "position_list_id",
                    field: "position_list",
                    table: "option_list",
                    key: "code",
                },
            ],
            ..plain("standing_group", &["name_i18n", "active"])
        }),
    },
    Section {
        name: "body_types",
        kind: Kind::Plain(plain("body_type", &["name_i18n", "members_from"])),
    },
    Section {
        name: "practice_types",
        kind: Kind::Plain(plain(
            "practice_type",
            &["name_i18n", "states", "public_grant"],
        )),
    },
    Section {
        name: "bodies",
        kind: Kind::Plain(Plain {
            refs: &[
                Ref {
                    column: "legal_entity_id",
                    field: "legal_entity",
                    table: "legal_entity",
                    key: "code",
                },
                Ref {
                    column: "body_type_id",
                    field: "type",
                    table: "body_type",
                    key: "code",
                },
            ],
            ..plain("body", &["name_i18n"])
        }),
    },
    Section {
        name: "relation_types",
        kind: Kind::Plain(plain(
            "relation_type",
            &[
                "name_i18n",
                "target",
                "source",
                "requires_document",
                "active",
            ],
        )),
    },
    Section {
        name: "relationship_types",
        kind: Kind::Plain(plain(
            "relationship_type",
            &[
                "name_i18n",
                "min_age",
                "guardian_consent_under",
                "guardian_consent_rule",
                "active",
            ],
        )),
    },
    Section {
        name: "document_types",
        kind: Kind::Plain(plain(
            "document_type",
            &[
                "name_i18n",
                "has_expiry",
                "privacy_class",
                "needs_verification",
                "reminder_days",
                "active",
            ],
        )),
    },
    Section {
        name: "roles",
        kind: Kind::Roles,
    },
    Section {
        name: "revenue_categories",
        kind: Kind::Plain(plain(
            "revenue_category",
            &["name_i18n", "revenue_nature_code", "active"],
        )),
    },
    Section {
        name: "price_rules",
        kind: Kind::Plain(plain(
            "price_rule",
            &[
                "name_i18n",
                "condition",
                "effect",
                "combinable",
                "priority",
                "valid_from",
                "valid_to",
                "active",
            ],
        )),
    },
    Section {
        name: "installment_plans",
        kind: Kind::InstallmentPlans,
    },
    Section {
        name: "offer_types",
        kind: Kind::Plain(Plain {
            children: &[Child {
                field: "requirements",
                table: "requirement_rule",
                parent: "offer_type_id",
                key: "code",
                conflict: "(tenant_id, offer_type_id, offer_id, code)",
                columns: &[
                    "name_i18n",
                    "category",
                    "condition",
                    "severity",
                    "sort",
                    "script",
                ],
                refs: &[],
            }],
            ..plain(
                "offer_type",
                &[
                    "name_i18n",
                    "delivery",
                    "attendance_states",
                    "occurrence_states",
                    "active",
                    "guardian_signature_rule",
                    "dunning_policy",
                    "suspension_policy",
                    "refund_policy",
                    "occurrence_policy",
                    "deduction_rule_code",
                ],
            )
        }),
    },
    Section {
        name: "document_templates",
        kind: Kind::DocumentTemplates,
    },
    Section {
        name: "offers",
        kind: Kind::Offers,
    },
    Section {
        name: "consistency_checks",
        kind: Kind::Plain(plain(
            "consistency_check",
            &[
                "name_i18n",
                "entity",
                "condition",
                "params",
                "severity",
                "enforce_on",
                "message_i18n",
                "active",
            ],
        )),
    },
];

/// Tabelle di configurazione coperte dalle sezioni (il test di copertura le confronta col database).
pub const TABLES: &[&str] = &[
    "legal_entity",
    "legal_entity_registration",
    "membership_type",
    "membership_status_rule",
    "branding",
    "unit_type",
    "section",
    "space",
    "space_rate",
    "price_list",
    "price_list_item",
    "space_period",
    "term_label",
    "season",
    "affiliation_body",
    "option_list",
    "option_item",
    "custom_field_group",
    "custom_field_def",
    "relation_type",
    "relationship_type",
    "document_type",
    "role",
    "role_permission",
    "offer_type",
    "document_template",
    "consistency_check",
    "offer",
    "offer_option",
    "offer_option_choice",
    "requirement_rule",
    "standing_group",
    "asset_category",
    "body_type",
    "body",
    "practice_type",
    "consent_kind",
    "notice",
    "revenue_category",
    "offer_price",
    "installment_plan",
    "installment_plan_line",
    "price_rule",
    "widget",
];

pub fn section_names() -> Vec<&'static str> {
    SECTIONS.iter().map(|s| s.name).collect()
}

fn invalid(section: &str, key: &str, why: impl std::fmt::Display) -> AppError {
    AppError::ConfigInvalid(format!("{section} {key}: {why}"))
}

// ───────────────────────── Esportazione ─────────────────────────

/// Nome della colonna nel file: i testi tradotti senza `_i18n`.
fn yaml_name(column: &str) -> &str {
    column.strip_suffix("_i18n").unwrap_or(column)
}

/// Un testo tradotto scritto come stringa vale per la lingua dell'ente.
fn i18n_value(column: &str, v: &Value, locale: &str) -> Value {
    match v {
        Value::String(text) if column.ends_with("_i18n") => json!({ locale: text }),
        other => other.clone(),
    }
}

fn object_sql(
    alias: &str,
    key: &str,
    columns: &[&str],
    refs: &[Ref],
    children: &[Child],
) -> String {
    let mut parts = vec![format!("'{key}', {alias}.{key}")];
    // nel file i testi tradotti perdono il suffisso: `name_i18n` → `name` (schema §5.2)
    parts.extend(
        columns
            .iter()
            .map(|c| format!("'{}', {alias}.{c}", yaml_name(c))),
    );
    parts.extend(refs.iter().map(|r| {
        format!(
            "'{}', (select x.{} from {} x where x.tenant_id = {alias}.tenant_id and x.id = {alias}.{})",
            r.field, r.key, r.table, r.column
        )
    }));
    parts.extend(children.iter().map(|c| {
        // delle tariffe viaggiano solo quelle in vigore: le versioni ritirate restano nello storico
        let live = if c.table == "space_rate" {
            " and c.retired_at is null"
        } else {
            ""
        };
        format!(
            "'{}', (select coalesce(jsonb_agg({} order by c.{}), '[]'::jsonb) from {} c
                    where c.tenant_id = {alias}.tenant_id and c.{} = {alias}.id{live})",
            c.field,
            object_sql("c", c.key, c.columns, c.refs, &[]),
            c.key,
            c.table,
            c.parent
        )
    }));
    format!("jsonb_build_object({})", parts.join(", "))
}

/// Toglie i campi vuoti in cima a ogni riga e alle righe figlie: vuoto = predefinito o ereditato.
fn strip(mut v: Value) -> Value {
    if let Value::Object(map) = &mut v {
        map.retain(|_, x| !x.is_null());
        for x in map.values_mut() {
            if let Value::Array(items) = x {
                for item in items.iter_mut() {
                    if let Value::Object(child) = item {
                        child.retain(|_, y| !y.is_null());
                    }
                }
            }
        }
    }
    v
}

async fn rows(sql: &str) -> Result<Vec<Value>, AppError> {
    // SQL: export generico per tabella, ogni riga come oggetto jsonb con i riferimenti per codice
    let rows: Vec<Value> = crate::sql::query_built(sql).scalar_all().await?;
    Ok(rows.into_iter().map(strip).collect())
}

async fn export_section(section: &Section) -> Result<Vec<Value>, AppError> {
    match &section.kind {
        Kind::Plain(p) => {
            let sql = format!(
                "select {} from {} t order by {}t.{}",
                object_sql("t", p.key, p.columns, p.refs, p.children),
                p.table,
                p.order.map(|o| format!("{o}, ")).unwrap_or_default(),
                p.key
            );
            rows(&sql).await
        }
        Kind::LegalEntities => {
            rows(
                "select jsonb_build_object('code', e.code, 'name', e.name, 'legal_form', e.legal_form,
                        'ets_branch', e.ets_branch, 'tax_code', e.tax_code, 'vat_number', e.vat_number,
                        'address', e.address, 'fiscal_year_start_month', e.fiscal_year_start_month,
                        'dunning_policy', e.dunning_policy, 'stamp_duty', e.stamp_duty,
                        'stamp_duty_text', e.stamp_duty_text, 'credit_validity_months', e.credit_validity_months,
                        'sepa_iban', e.sepa_iban, 'payment_instructions', e.payment_instructions,
                        'payment_methods', e.payment_methods,
                        'registrations', (select coalesce(jsonb_agg(jsonb_build_object('registry', r.registry,
                            'number', r.number, 'since', r.since, 'until', r.until) order by r.registry, r.number), '[]')
                            from legal_entity_registration r where r.legal_entity_id = e.id),
                        'membership_types', (select coalesce(jsonb_agg(jsonb_build_object('code', t.code,
                            'name', t.name_i18n, 'period_kind', t.period_kind, 'duration', make_interval(months => t.duration_months),
                            'fixed_start', t.fixed_start, 'rollover_day', t.rollover_day, 'categories', t.categories,
                            'category_names', t.category_names, 'minor_categories', t.minor_categories, 'adult_category', t.adult_category,
                            'admission_mode', t.admission_mode, 'active', t.active, 'fee_cents', t.fee_cents,
                            'guardian_signature_rule', t.guardian_signature_rule) order by t.code), '[]')
                            from membership_type t where t.legal_entity_id = e.id),
                        'membership_status_rules', (select coalesce(jsonb_agg(jsonb_build_object(
                            'membership_type', (select x.code from membership_type x where x.id = r.membership_type_id),
                            'code', r.code, 'label', r.label_i18n, 'start_anchor', r.start_anchor,
                            'start_offset', make_interval(months => r.start_offset_months, days => r.start_offset_days),
                            'end_anchor', r.end_anchor,
                            'end_offset', make_interval(months => r.end_offset_months, days => r.end_offset_days),
                            'is_manual', r.is_manual, 'ends_membership', r.ends_membership,
                            'end_reason_code', r.end_reason_code, 'counts_as_member', r.counts_as_member,
                            'can_vote', r.can_vote, 'portal_access', r.portal_access, 'card_valid', r.card_valid,
                            'renewal_reminders', r.renewal_reminders, 'sort', r.sort)
                            order by r.is_manual, r.sort, r.code), '[]')
                            from membership_status_rule r where r.legal_entity_id = e.id))
                 from legal_entity e order by e.code",
            )
            .await
        }
        Kind::Branding => {
            rows(
                "select jsonb_build_object('legal_entity', e.code, 'primary_color', b.primary_color,
                        'secondary_color', b.secondary_color)
                 from branding b join legal_entity e on e.tenant_id = b.tenant_id and e.id = b.legal_entity_id
                 order by e.code",
            )
            .await
        }
        Kind::InstallmentPlans => {
            rows(
                "select jsonb_build_object('code', p.code, 'name', p.name_i18n,
                        'lines', (select coalesce(jsonb_agg(jsonb_build_object('share_bp', l.share_bp, 'due_rule', l.due_rule,
                                  'min_amount_cents', l.min_amount_cents) order by l.seq), '[]')
                                  from installment_plan_line l where l.plan_id = p.id))
                 from installment_plan p order by p.code",
            )
            .await
        }
        Kind::Notices => {
            rows(
                "select jsonb_build_object('legal_entity', e.code, 'kind', n.kind, 'version', n.version,
                        'locale', n.locale, 'title', n.title, 'body', n.body, 'self_consent_age', n.self_consent_age,
                        'guardian_signature_rule', n.guardian_signature_rule, 'published', n.published_at is not null)
                 from notice n join legal_entity e on e.tenant_id = n.tenant_id and e.id = n.legal_entity_id
                 where n.retired_at is null order by e.code, n.kind, n.locale, n.created_at",
            )
            .await
        }
        Kind::Terms => {
            rows(
                "select jsonb_build_object('unit', s.code, 'term', t.term, 'labels', t.labels)
                 from term_label t left join section s on s.tenant_id = t.tenant_id and s.id = t.section_id
                 order by s.code nulls first, t.term",
            )
            .await
        }
        Kind::Roles => {
            rows(
                "select jsonb_build_object('key', r.key, 'name', r.name_i18n, 'reach', r.reach, 'permissions',
                        (select coalesce(jsonb_agg(p.permission order by p.permission), '[]')
                         from role_permission p where p.role_id = r.id))
                 from role r where not r.is_system order by r.key",
            )
            .await
        }
        Kind::Offers => {
            rows(
                "select jsonb_build_object('code', o.code, 'name', o.name_i18n, 'description', o.description_i18n,
                        'offer_type', t.code, 'unit', s.code, 'season', se.code, 'capacity', o.capacity,
                        'waitlist_enabled', o.waitlist_enabled, 'waitlist_offer_hours', o.waitlist_offer_hours,
                        'requires_approval', o.requires_approval,
                        'enrollment_windows', o.enrollment_windows, 'starts_on', o.starts_on, 'ends_on', o.ends_on,
                        'status', o.status, 'featured', o.featured, 'sort', o.sort, 'price_label', o.price_label, 'price_hidden', o.price_hidden, 'payment_methods', o.payment_methods, 'guardian_signature_rule', o.guardian_signature_rule,
                        'dunning_policy', o.dunning_policy, 'suspension_policy', o.suspension_policy, 'refund_policy', o.refund_policy,
                        'occurrence_policy', o.occurrence_policy, 'pass_rule', o.pass_rule, 'loan_kit', o.loan_kit,
                        'options', (select coalesce(jsonb_agg(jsonb_build_object('code', op.code, 'label', op.label_i18n,
                            'min_choices', op.min_choices, 'max_choices', op.max_choices, 'no_repeat', op.no_repeat,
                            'per_choice_of', (select p.code from offer_option p where p.id = op.per_choice_of_option_id),
                            'choices', (select coalesce(jsonb_agg(jsonb_build_object('code', c.code, 'label', c.label_i18n,
                                'price_cents', c.price_cents, 'capacity', c.capacity, 'min_consecutive', c.min_consecutive,
                                'in_group_lessons', c.in_group_lessons,
                                'parent', (select pc.code from offer_option_choice pc where pc.id = c.parent_choice_id))
                                order by c.sort, c.code), '[]') from offer_option_choice c where c.offer_option_id = op.id))
                            order by op.sort, op.code), '[]') from offer_option op where op.offer_id = o.id),
                        'requirements', (select coalesce(jsonb_agg(jsonb_build_object('code', r.code, 'name', r.name_i18n,
                            'category', r.category, 'condition', r.condition, 'severity', r.severity, 'sort', r.sort, 'script', r.script)
                            order by r.sort, r.code), '[]') from requirement_rule r where r.offer_id = o.id),
                        'prices', (select coalesce(jsonb_agg(jsonb_build_object('code', p.code, 'label', p.label_i18n,
                            'amount_cents', p.amount_cents, 'revenue_category', rc.code, 'revenue_nature', p.revenue_nature_code,
                            'mandatory', p.mandatory, 'discountable', p.discountable, 'refundable', p.refundable, 'deductible', p.deductible,
                            'pay_what_you_want_min_cents', p.pay_what_you_want_min_cents,
                            'participant_category', p.participant_category, 'section_split', p.section_split,
                            'membership_type', mt.code, 'membership_category', p.membership_category) order by p.sort, p.code), '[]')
                            from offer_price p left join revenue_category rc on rc.tenant_id = p.tenant_id and rc.id = p.revenue_category_id
                            left join membership_type mt on mt.tenant_id = p.tenant_id and mt.id = p.membership_type_id
                            where p.offer_id = o.id))
                 from offer o
                 join section s on s.tenant_id = o.tenant_id and s.id = o.section_id
                 left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
                 left join season se on se.tenant_id = o.tenant_id and se.id = o.season_id
                 where o.deleted_at is null and o.code is not null order by o.code",
            )
            .await
        }
        Kind::DocumentTemplates => {
            rows(
                "select jsonb_strip_nulls(jsonb_build_object('code', code, 'kind', kind, 'name', name, 'paper', paper,
                                          'parent', parent_code, 'subject', subject, 'description', description, 'html', html,
                                          'guardian_signature_rule', guardian_signature_rule,
                                          'fields', nullif(fields, '[]'::jsonb)))
                 from (select distinct on (code) * from document_template order by code, version desc) t
                 order by kind <> 'layout', code",
            )
            .await
        }
    }
}

/// Tutta la configurazione (o le sezioni chieste), pronta per il file YAML.
pub async fn export(only: &[String]) -> Result<Value, AppError> {
    let mut doc = Map::new();
    doc.insert("format_version".into(), json!(FORMAT_VERSION));
    doc.insert("format".into(), json!(crate::support::EXPORT_FORMAT));
    for section in SECTIONS {
        if only.is_empty() || only.iter().any(|s| s == section.name) {
            doc.insert(
                section.name.into(),
                Value::Array(export_section(section).await?),
            );
        }
    }
    Ok(Value::Object(doc))
}

// ───────────────────────── Importazione ─────────────────────────

#[derive(Serialize, utoipa::ToSchema)]
pub struct SectionDiff {
    pub section: String,
    pub added: Vec<String>,
    pub changed: Vec<String>,
    /// Presenti nell'ente e non nel file: solo proposte, mai applicate.
    pub removed: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ConfigImportReport {
    pub sections: Vec<SectionDiff>,
    /// Permessi delicati (`ruolo:permesso`) non assegnati perché manca la conferma.
    pub pending_permissions: Vec<String>,
    /// Chiavi del file scartate (es. `examples`).
    pub ignored: Vec<String>,
}

fn key_of(section: &Section, row: &Value) -> String {
    let field = |f: &str| {
        row.get(f)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    match &section.kind {
        Kind::Plain(p) => field(p.key),
        Kind::Branding => field("legal_entity"),
        Kind::Terms => format!(
            "{}/{}",
            row.get("unit").and_then(Value::as_str).unwrap_or("*"),
            field("term")
        ),
        Kind::Roles => field("key"),
        Kind::LegalEntities | Kind::DocumentTemplates | Kind::Offers | Kind::InstallmentPlans => {
            field("code")
        }
        Kind::Notices => ["legal_entity", "kind", "version", "locale"]
            .map(field)
            .join("/"),
    }
}

/// Il valore del file non cambia nulla rispetto a quello dell'ente: gli elenchi di righe con un
/// codice si confrontano riga per riga, gli altri a meno dell'ordine; il resto esatto.
fn same(file: &Value, current: &Value) -> bool {
    let id = |v: &Value| v.get("code").or_else(|| v.get("key")).cloned();
    match (file, current) {
        // righe figlie: come le righe, contano solo le colonne presenti nel file
        (Value::Array(f), Value::Array(c)) if f.iter().all(|v| id(v).is_some()) => {
            f.iter().all(|fv| {
                c.iter().find(|cv| id(cv) == id(fv)).is_some_and(|cv| {
                    fv.as_object().is_some_and(|m| {
                        m.iter()
                            .all(|(k, v)| same(v, cv.get(k).unwrap_or(&Value::Null)))
                    })
                })
            })
        }
        (Value::Array(f), Value::Array(c)) => {
            let sort = |v: &Vec<Value>| {
                let mut s: Vec<String> = v.iter().map(|i| strip(i.clone()).to_string()).collect();
                s.sort();
                s
            };
            sort(f) == sort(c)
        }
        _ => file == current,
    }
}

/// Il file come lo scriverebbe l'export: i testi tradotti dati come stringa diventano
/// `{ lingua: testo }`, così le differenze non segnalano cambi che non ci sono.
fn normalize(section: &Section, row: &Value, locale: &str) -> Value {
    let fix = |row: &Value, columns: &[&str]| {
        let mut row = row.clone();
        if let Value::Object(map) = &mut row {
            for c in columns.iter().filter(|c| c.ends_with("_i18n")) {
                if let Some(v) = map.get_mut(yaml_name(c)) {
                    *v = i18n_value(c, v, locale);
                }
            }
        }
        row
    };
    match &section.kind {
        Kind::Plain(p) => {
            let mut row = fix(row, p.columns);
            for c in p.children {
                if let Some(Value::Array(items)) = row.get_mut(c.field) {
                    for item in items.iter_mut() {
                        *item = fix(item, c.columns);
                    }
                }
            }
            row
        }
        Kind::Roles => fix(row, &["name_i18n"]),
        _ => row.clone(),
    }
}

fn diff(section: &Section, before: &[Value], file: &[Value]) -> SectionDiff {
    let old: BTreeMap<String, &Value> = before.iter().map(|r| (key_of(section, r), r)).collect();
    let new: BTreeMap<String, &Value> = file.iter().map(|r| (key_of(section, r), r)).collect();
    let mut d = SectionDiff {
        section: section.name.into(),
        added: vec![],
        changed: vec![],
        removed: vec![],
    };
    for (key, row) in &new {
        match old.get(key) {
            None => d.added.push(key.clone()),
            Some(prev) => {
                let differs = row.as_object().is_some_and(|m| {
                    m.iter()
                        .any(|(f, v)| !same(v, prev.get(f).unwrap_or(&Value::Null)))
                });
                if differs {
                    d.changed.push(key.clone());
                }
            }
        }
    }
    d.removed = old
        .keys()
        .filter(|k| !new.contains_key(*k))
        .cloned()
        .collect();
    d
}

async fn lookup(r: &Ref, code: &Value, section: &str) -> Result<Value, AppError> {
    let Some(code) = code.as_str() else {
        return Ok(Value::Null);
    };
    let id: Option<Uuid> = db::table(r.table)
        .filter(col(r.key).eq(code))
        .value("id")
        .await?;
    id.map(|id| json!(id))
        .ok_or_else(|| invalid(section, code, format!("{} sconosciuto", r.field)))
}

/// Inserisce o aggiorna una riga per codice, solo con le colonne presenti nel file (le altre
/// restano come sono o prendono il predefinito).
#[allow(clippy::too_many_arguments)]
async fn upsert(
    locale: &str,
    section: &str,
    table: &str,
    key: &str,
    conflict: &str,
    columns: &[&str],
    refs: &[Ref],
    row: &Value,
    extra: &[(&str, Value)],
) -> Result<Uuid, AppError> {
    let code = row
        .get(key)
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
        .ok_or_else(|| invalid(section, "?", format!("manca `{key}`")))?;
    let mut rec = Map::new();
    let mut cols = vec![key.to_owned()];
    rec.insert(key.into(), json!(code));
    for c in columns {
        if let Some(v) = row.get(yaml_name(c)).or_else(|| row.get(*c)) {
            rec.insert((*c).into(), i18n_value(c, v, locale));
            cols.push((*c).into());
        }
    }
    for r in refs {
        if let Some(v) = row.get(r.field) {
            rec.insert(r.column.into(), lookup(r, v, section).await?);
            cols.push(r.column.into());
        }
    }
    for (c, v) in extra {
        rec.insert((*c).into(), v.clone());
        cols.push((*c).into());
    }
    let list = cols.join(", ");
    let updates = cols
        .iter()
        .map(|c| format!("{c} = excluded.{c}"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "insert into {table} ({list}) select {list} from jsonb_populate_record(null::{table}, $1)
         on conflict {conflict} do update set {updates} returning id"
    );
    // SQL: upsert generico di una sezione, solo con le colonne presenti nel file
    crate::sql::query_built(&sql)
        .bind(Value::Object(rec))
        .scalar_one()
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) => invalid(section, code, db.message()),
            None => e.into(),
        })
}

/// Un intervallo del file (`"1 year 6 mons"`, `"5 mons 10 days"`) nelle colonne intere della
/// tabella: anni e mesi diventano mesi, i giorni restano giorni (ore e minuti non servono).
/// Un campo assente resta assente, così l'upsert lascia la colonna com'è.
async fn with_interval(
    section: &str,
    row: &Value,
    field: &str,
    months: &str,
    days: Option<&str>,
) -> Result<Value, AppError> {
    let Some(text) = row.get(field).and_then(Value::as_str) else {
        return Ok(row.clone());
    };
    // SQL: l'intervallo si legge con le regole di PostgreSQL (`extract` su `interval`)
    let (m, d): (i32, i32) = crate::sql::query_built(
        "select (extract(year from $1::interval) * 12 + extract(month from $1::interval))::int,
                extract(day from $1::interval)::int",
    )
    .bind(text)
    .one()
    .await
    .map_err(|e| invalid(section, field, e))?;
    let mut row = row.clone();
    row[months] = json!(m);
    if let Some(days) = days {
        row[days] = json!(d);
    }
    Ok(row)
}

fn list<'a>(row: &'a Value, field: &str) -> &'a [Value] {
    row.get(field)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

async fn import_rows(
    current: &CurrentAccount,
    section: &Section,
    file: &[Value],
    confirm: &[String],
    pending: &mut Vec<String>,
) -> Result<(), AppError> {
    let name = section.name;
    for row in file {
        if !row.is_object() {
            return Err(invalid(name, "?", "ogni elemento è un oggetto"));
        }
        match &section.kind {
            Kind::Plain(p) => {
                let id = upsert(
                    &current.tenant.default_locale,
                    name,
                    p.table,
                    p.key,
                    p.conflict,
                    p.columns,
                    p.refs,
                    row,
                    &[],
                )
                .await?;
                for c in p.children {
                    for child in list(row, c.field) {
                        upsert(
                            &current.tenant.default_locale,
                            name,
                            c.table,
                            c.key,
                            c.conflict,
                            c.columns,
                            c.refs,
                            child,
                            &[(c.parent, json!(id))],
                        )
                        .await?;
                    }
                }
            }
            Kind::LegalEntities => {
                let columns = [
                    "name",
                    "legal_form",
                    "ets_branch",
                    "tax_code",
                    "vat_number",
                    "address",
                    "fiscal_year_start_month",
                    "dunning_policy",
                    "stamp_duty",
                    "stamp_duty_text",
                    "credit_validity_months",
                    "sepa_iban",
                    "payment_instructions",
                    "payment_methods",
                ];
                // senza nome la riga completa un'entità che c'è già (così fanno i profili):
                // l'insert dell'upsert fallirebbe sul nome anche quando l'entità esiste
                let id = if row.get("name").is_none() {
                    let code = key_of(section, row);
                    let found: Option<Uuid> = db::table("legal_entity")
                        .filter(col("code").eq(code.as_str()))
                        .value("id")
                        .await?;
                    found.ok_or_else(|| invalid(name, &code, "entità sconosciuta"))?
                } else {
                    upsert(
                        &current.tenant.default_locale,
                        name,
                        "legal_entity",
                        "code",
                        "(tenant_id, code)",
                        &columns,
                        &[],
                        row,
                        &[],
                    )
                    .await?
                };
                if let Some(regs) = row.get("registrations") {
                    // i registri sono un attributo dell'entità: il file li sostituisce
                    #[derive(serde::Deserialize)]
                    struct Registration {
                        registry: String,
                        number: String,
                        since: Option<Date>,
                        until: Option<Date>,
                    }
                    let regs: Vec<Registration> = serde_json::from_value(regs.clone())
                        .map_err(|e| invalid(name, &key_of(section, row), e))?;
                    LegalEntityRegistration::query()
                        .filter(LegalEntityRegistration::legal_entity_id.eq(id))
                        .delete()
                        .await?;
                    for r in regs {
                        create!(LegalEntityRegistration {
                            legal_entity_id: id,
                            registry: r.registry,
                            number: r.number,
                            since: r.since,
                            until: r.until,
                        })
                        .await
                        .map_err(|e| invalid(name, &key_of(section, row), e))?;
                    }
                }
                let locale = &current.tenant.default_locale;
                let entity = json!(id);
                for t in list(row, "membership_types") {
                    // nel file la durata resta un intervallo ("1 year"), in tabella sono i mesi
                    let t = &with_interval(name, t, "duration", "duration_months", None).await?;
                    upsert(
                        locale,
                        name,
                        "membership_type",
                        "code",
                        "(tenant_id, legal_entity_id, code)",
                        &[
                            "name_i18n",
                            "period_kind",
                            "duration_months",
                            "fixed_start",
                            "rollover_day",
                            "categories",
                            "category_names",
                            "minor_categories",
                            "adult_category",
                            "admission_mode",
                            "active",
                            "fee_cents",
                            "guardian_signature_rule",
                        ],
                        &[],
                        t,
                        &[("legal_entity_id", entity.clone())],
                    )
                    .await?;
                }
                for r in list(row, "membership_status_rules") {
                    // il tipo di tessera si cerca fra quelli di questa entità
                    let type_id = match r.get("membership_type").and_then(Value::as_str) {
                        Some(code) => {
                            let found: Option<Uuid> = db::table("membership_type")
                                .filter(col("legal_entity_id").eq(id) & col("code").eq(code))
                                .value("id")
                                .await?;
                            json!(found.ok_or_else(|| invalid(
                                name,
                                code,
                                "tipo di tessera sconosciuto"
                            ))?)
                        }
                        None => Value::Null,
                    };
                    let r = &with_interval(
                        name,
                        r,
                        "start_offset",
                        "start_offset_months",
                        Some("start_offset_days"),
                    )
                    .await?;
                    let r = &with_interval(
                        name,
                        r,
                        "end_offset",
                        "end_offset_months",
                        Some("end_offset_days"),
                    )
                    .await?;
                    upsert(
                        locale,
                        name,
                        "membership_status_rule",
                        "code",
                        "(tenant_id, legal_entity_id, membership_type_id, code)",
                        &[
                            "label_i18n",
                            "start_anchor",
                            "start_offset_months",
                            "start_offset_days",
                            "end_anchor",
                            "end_offset_months",
                            "end_offset_days",
                            "is_manual",
                            "ends_membership",
                            "end_reason_code",
                            "counts_as_member",
                            "can_vote",
                            "portal_access",
                            "card_valid",
                            "renewal_reminders",
                            "sort",
                        ],
                        &[],
                        r,
                        &[
                            ("legal_entity_id", entity.clone()),
                            ("membership_type_id", type_id),
                        ],
                    )
                    .await?;
                }
            }
            Kind::InstallmentPlans => {
                let key = key_of(section, row);
                let locale = &current.tenant.default_locale;
                let mut r = row.clone();
                r["name"] = json!(text_of(&r["name"], locale));
                let plan: charges::InstallmentPlan =
                    serde_json::from_value(r).map_err(|e| invalid(name, &key, e))?;
                charges::save_plan(locale, &plan)
                    .await
                    .map_err(|e| invalid(name, &key, e))?;
            }
            Kind::Notices => {
                let key = key_of(section, row);
                let entity = lookup(
                    &Ref {
                        column: "",
                        field: "legal_entity",
                        table: "legal_entity",
                        key: "code",
                    },
                    &row["legal_entity"],
                    name,
                )
                .await?;
                let mut r = row.clone();
                r["legal_entity_id"] = entity;
                r["guardian_signature_rule"] = r
                    .get("guardian_signature_rule")
                    .filter(|v| !v.is_null())
                    .cloned()
                    .unwrap_or(json!("one"));
                let published = r.get("published").and_then(Value::as_bool).unwrap_or(false);
                let notice: consents::NoticeInput =
                    serde_json::from_value(r).map_err(|e| invalid(name, &key, e))?;
                consents::import(&notice, published)
                    .await
                    .map_err(|e| invalid(name, &key, e))?;
            }
            Kind::Branding => {
                let key = key_of(section, row);
                let entity = lookup(
                    &Ref {
                        column: "",
                        field: "legal_entity",
                        table: "legal_entity",
                        key: "code",
                    },
                    &json!(key),
                    name,
                )
                .await?;
                let color = |f: &str| row.get(f).and_then(Value::as_str).map(str::to_lowercase);
                let (primary, secondary) = (color("primary_color"), color("secondary_color"));
                if primary
                    .as_deref()
                    .is_some_and(|p| branding::contrast(p, "#ffffff") < 3.0)
                {
                    return Err(invalid(
                        name,
                        &key,
                        "il colore principale si legge poco sul bianco",
                    ));
                }
                let entity = entity
                    .as_str()
                    .and_then(|s| s.parse::<Uuid>().ok())
                    .ok_or_else(|| invalid(name, &key, "entità sconosciuta"))?;
                // i colori assenti dal file restano come sono (o prendono il predefinito)
                let saved = Branding::query()
                    .filter(Branding::legal_entity_id.eq(entity))
                    .first()
                    .await?;
                match saved {
                    Some(mut b) => {
                        update!(b {
                            primary_color: primary.unwrap_or_else(|| b.primary_color.clone()),
                            secondary_color: secondary.unwrap_or_else(|| b.secondary_color.clone()),
                        })
                        .await
                    }
                    None => create!(Branding {
                        legal_entity_id: entity,
                        primary_color: primary.unwrap_or_else(|| "#1f1d1a".into()),
                        secondary_color: secondary.unwrap_or_else(|| "#6b655c".into()),
                    })
                    .await
                    .map(|_| ()),
                }
                .map_err(|e| invalid(name, &key, e))?;
            }
            Kind::Terms => {
                let key = key_of(section, row);
                let term = row.get("term").and_then(Value::as_str).unwrap_or_default();
                if !crate::models::TERMS.contains(&term)
                    || !row.get("labels").is_some_and(Value::is_object)
                {
                    return Err(invalid(name, &key, "termine o etichette non validi"));
                }
                let unit = match row.get("unit") {
                    Some(code) if !code.is_null() => Some(
                        lookup(
                            &Ref {
                                column: "",
                                field: "unit",
                                table: "section",
                                key: "code",
                            },
                            code,
                            name,
                        )
                        .await?
                        .as_str()
                        .and_then(|s| s.parse::<Uuid>().ok()),
                    )
                    .flatten(),
                    _ => None,
                };
                TermLabel::upsert(
                    [row!(TermLabel {
                        section_id: unit,
                        term,
                        labels: &row["labels"],
                    })],
                    (TermLabel::tenant_id, TermLabel::section_id, TermLabel::term),
                    [TermLabel::labels],
                )
                .await
                .map_err(|e| invalid(name, &key, e))?;
            }
            Kind::Roles => {
                let key = key_of(section, row);
                let system = Role::query()
                    .filter(Role::key.eq(&key) & Role::is_system.eq(true))
                    .exists()
                    .await?;
                if system {
                    return Err(invalid(name, &key, "i ruoli di sistema non si importano"));
                }
                // un ruolo nuovo, più permessi o un'altra portata: come dalla pagina dei ruoli
                let before: Option<(Uuid, String)> = Role::query()
                    .filter(Role::key.eq(&key))
                    .first()
                    .await?
                    .map(|r| (r.id, r.reach));
                let reach = row.get("reach").and_then(Value::as_str).unwrap_or("all");
                let had: Vec<String> = match &before {
                    Some((id, _)) => {
                        db::table("role_permission")
                            .filter(col("role_id").eq(*id))
                            .pluck("permission")
                            .await?
                    }
                    None => vec![],
                };
                let moved = before.as_ref().is_none_or(|(_, r)| r != reach);
                let given: Vec<&str> = list(row, "permissions")
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|p| CATALOG.contains(p) && (moved || !had.iter().any(|h| h == p)))
                    .collect();
                if moved || !given.is_empty() {
                    current.require(ROLE_MANAGE).await?;
                    crate::permissions::may_give(current.id, &given).await?;
                }
                let id = upsert(
                    &current.tenant.default_locale,
                    name,
                    "role",
                    "key",
                    "(tenant_id, key)",
                    &["name_i18n", "reach"],
                    &[],
                    row,
                    &[],
                )
                .await?;
                let limited = row
                    .get("reach")
                    .and_then(Value::as_str)
                    .is_some_and(|r| r != "all");
                for perm in list(row, "permissions").iter().filter_map(Value::as_str) {
                    if !CATALOG.contains(&perm) {
                        return Err(invalid(name, &key, format!("permesso sconosciuto: {perm}")));
                    }
                    if limited && !crate::permissions::LIMITED.contains(&perm) {
                        return Err(invalid(
                            name,
                            &key,
                            format!("{perm} non si dà a un ruolo limitato"),
                        ));
                    }
                    let permission = db::table("role_permission")
                        .filter(col("role_id").eq(id) & col("permission").eq(perm));
                    let held = permission.exists().await?;
                    let label = format!("{key}:{perm}");
                    if !held && SENSITIVE.contains(&perm) && !confirm.contains(&label) {
                        pending.push(label);
                        continue;
                    }
                    if !held {
                        db::table("role_permission")
                            .insert(values! { role_id: id, permission: perm })
                            .await?;
                    }
                }
            }
            Kind::Offers => {
                let key = key_of(section, row);
                let locale = &current.tenant.default_locale;
                let id = upsert(
                    locale,
                    name,
                    "offer",
                    "code",
                    "(tenant_id, code)",
                    &[
                        "name_i18n",
                        "description_i18n",
                        "capacity",
                        "waitlist_enabled",
                        "waitlist_offer_hours",
                        "requires_approval",
                        "enrollment_windows",
                        "starts_on",
                        "ends_on",
                        "status",
                        "guardian_signature_rule",
                        "dunning_policy",
                        "suspension_policy",
                        "refund_policy",
                        "occurrence_policy",
                        "pass_rule",
                        "loan_kit",
                        "payment_methods",
                        "featured",
                        "sort",
                        "price_label",
                        "price_hidden",
                    ],
                    &[
                        Ref {
                            column: "offer_type_id",
                            field: "offer_type",
                            table: "offer_type",
                            key: "code",
                        },
                        Ref {
                            column: "section_id",
                            field: "unit",
                            table: "section",
                            key: "code",
                        },
                        Ref {
                            column: "season_id",
                            field: "season",
                            table: "season",
                            key: "code",
                        },
                    ],
                    row,
                    &[],
                )
                .await?;
                // opzioni e requisiti passano dalle stesse funzioni dell'API, con le loro validazioni
                let options: Vec<OfferOption> = list(row, "options")
                    .iter()
                    .map(|o| offer_option(o, locale))
                    .collect::<Result<_, _>>()
                    .map_err(|e| invalid(name, &key, e))?;
                save_options(locale, id, &options)
                    .await
                    .map_err(|e| invalid(name, &key, e))?;
                let requirements: Vec<Requirement> = list(row, "requirements")
                    .iter()
                    .map(|r| {
                        let mut r = r.clone();
                        r["name"] = json!(text_of(&r["name"], locale));
                        serde_json::from_value(r)
                    })
                    .collect::<Result<_, _>>()
                    .map_err(|e| invalid(name, &key, e))?;
                save_requirements(current, ("offer_id", id), &requirements)
                    .await
                    .map_err(|e| invalid(name, &key, e))?;
                let prices: Vec<prices::OfferPrice> = list(row, "prices")
                    .iter()
                    .map(|p| {
                        let mut p = p.clone();
                        p["label"] = json!(text_of(&p["label"], locale));
                        serde_json::from_value(p)
                    })
                    .collect::<Result<_, _>>()
                    .map_err(|e| invalid(name, &key, e))?;
                prices::save_prices(locale, id, &prices)
                    .await
                    .map_err(|e| invalid(name, &key, e))?;
            }
            Kind::DocumentTemplates => {
                let key = key_of(section, row);
                let text = |f: &str| {
                    row.get(f)
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned()
                };
                let (kind, tname, html) = (text("kind"), text("name"), text("html"));
                // formato e template vuoti si ereditano
                let given = |f: &str| Some(text(f)).filter(|v| !v.trim().is_empty());
                let (paper, parent, subject) = (given("paper"), given("parent"), given("subject"));
                let description = given("description");
                let rule = row
                    .get("guardian_signature_rule")
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                if rule
                    .as_deref()
                    .is_some_and(|r| !crate::actions::signatures::RULES.contains(&r))
                {
                    return Err(invalid(name, &key, "regola delle firme non ammessa"));
                }
                let fields: Vec<document_templates::TemplateField> = match row.get("fields") {
                    None | Some(Value::Null) => vec![],
                    Some(v) => {
                        serde_json::from_value(v.clone()).map_err(|e| invalid(name, &key, e))?
                    }
                };
                document_templates::check_fields(&fields).map_err(|e| invalid(name, &key, e))?;
                let draft = document_templates::Draft {
                    name: &tname,
                    description: description.as_deref(),
                    subject: subject.as_deref(),
                    paper: paper.as_deref(),
                    parent: parent.as_deref(),
                    html: &html,
                    rule: rule.as_deref(),
                    fields: &fields,
                };
                document_templates::check(&kind, &draft).map_err(|e| invalid(name, &key, e))?;
                document_templates::validate(current, &key, &kind, &draft)
                    .await
                    .map_err(|e| invalid(name, &key, e))?;
                let fields = serde_json::to_value(&fields).map_err(|e| invalid(name, &key, e))?;
                let last = DocumentTemplate::query()
                    .filter(DocumentTemplate::code.eq(&key))
                    .order_by(DocumentTemplate::version.desc())
                    .first()
                    .await?;
                let version = match last {
                    Some(t) if t.kind != kind => {
                        return Err(invalid(name, &key, "tipo diverso da quello del modello"));
                    }
                    Some(t)
                        if (
                            &t.name,
                            &t.paper,
                            &t.parent_code,
                            &t.subject,
                            &t.html,
                            &t.guardian_signature_rule,
                            &t.fields,
                        ) != (&tname, &paper, &parent, &subject, &html, &rule, &fields) =>
                    {
                        t.version + 1
                    }
                    // stessa versione: la descrizione si aggiorna lì, senza pubblicarne un'altra
                    Some(mut t) => {
                        update!(t { description }).await?;
                        continue;
                    }
                    None => 1,
                };
                // un modello importato è una nuova versione: i documenti emessi non cambiano
                create!(DocumentTemplate {
                    code: &key,
                    kind,
                    version,
                    name: tname,
                    paper,
                    parent_code: parent,
                    html,
                    created_by_account_id: current.id,
                    guardian_signature_rule: rule,
                    fields,
                    subject,
                    description,
                })
                .await
                .map_err(|e| invalid(name, &key, e))?;
            }
        }
    }
    Ok(())
}

/// Testo nella lingua dell'ente da un valore del file: una stringa, o `{ lingua: testo }`.
fn text_of(v: &Value, locale: &str) -> String {
    match v {
        Value::String(t) => t.clone(),
        Value::Object(m) => m
            .get(locale)
            .or_else(|| m.values().next())
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        _ => String::new(),
    }
}

/// Un'opzione del file nella forma dell'API (etichette nella lingua dell'ente).
fn offer_option(v: &Value, locale: &str) -> Result<OfferOption, serde_json::Error> {
    let mut v = v.clone();
    v["label"] = json!(text_of(&v["label"], locale));
    if let Some(Value::Array(choices)) = v.get_mut("choices") {
        for c in choices {
            c["label"] = json!(text_of(&c["label"], locale));
        }
    }
    serde_json::from_value(v)
}

/// Le condizioni (controlli, requisiti, tariffari, tariffe, spazi) si validano dopo, quando i campi
/// personalizzati sono già al loro posto.
async fn validate_checks(current: &CurrentAccount) -> Result<(), AppError> {
    let catalog = conditions::catalog(&current.tenant.default_locale).await?;
    let checks: Vec<(String, Value, Value)> = db::table("consistency_check")
        .select(["code", "condition", "params"])
        .get()
        .await?;
    let requirements: Vec<(String, Value, Option<String>)> = db::table("requirement_rule")
        .select(["code", "condition", "script"])
        .filter(col("offer_type_id").is_not_null())
        .get()
        .await?;
    for (code, condition, script) in requirements {
        match script {
            Some(script) => crate::actions::enrollment_rules::check(&script, &catalog)
                .map_err(|e| invalid("offer_types", &code, e))?,
            None => conditions::validate(&condition, &catalog)
                .map_err(|e| invalid("offer_types", &code, format!("{} {}", e.path, e.code)))?,
        }
    }
    // le condizioni di tariffari, tariffe e spazi, come le valida chi le scrive dalle pagine: una
    // condizione malformata non deve arrivare a chi prenota
    let lists: Vec<(String, String, Value)> = db::table("price_list_item as i")
        .join(
            "price_list as l",
            col("l.tenant_id").eq(col("i.tenant_id")) & col("l.id").eq(col("i.price_list_id")),
        )
        .select(["l.code", "i.code", "i.condition"])
        .filter(col("i.condition").is_not_null())
        .get()
        .await?;
    let lists = lists
        .into_iter()
        .map(|(list, item, condition)| (format!("{list}.{item}"), condition));
    for (code, condition) in lists {
        conditions::validate(&condition, &catalog)
            .map_err(|e| invalid("price_lists", &code, format!("{} {}", e.path, e.code)))?;
    }
    let full = crate::actions::price_rules::full_catalog(&current.tenant.default_locale).await?;
    let effects: Vec<(String, Value)> = db::table("price_rule")
        .select(["code", "effect"])
        .get()
        .await?;
    for (code, effect) in effects {
        crate::actions::price_rules::check_effect(&effect, &full)
            .map_err(|e| invalid("price_rules", &code, e))?;
    }
    let formulas: Vec<(String, String)> = db::table("space_rate")
        .select(["code", "formula"])
        .filter(col("formula").is_not_null() & col("pricing_mode").eq("formula"))
        .get()
        .await?;
    for (code, formula) in formulas {
        crate::actions::price_rules::check_formula(&formula, &crate::space_rates::catalog())
            .map_err(|e| invalid("spaces", &code, e))?;
    }
    let spaces: Vec<(String, Value)> = db::table("space")
        .select(["code", "booking_condition"])
        .filter(col("booking_condition").is_not_null())
        .get()
        .await?;
    for (code, condition) in spaces {
        conditions::validate(&condition, &catalog)
            .map_err(|e| invalid("spaces", &code, format!("{} {}", e.path, e.code)))?;
    }
    let rates: Vec<(String, String, Value)> = db::table("space_rate as r")
        .join(
            "space as s",
            col("s.tenant_id").eq(col("r.tenant_id")) & col("s.id").eq(col("r.space_id")),
        )
        .select(["s.code", "r.code", "r.condition"])
        .filter(col("r.condition").is_not_null() & col("r.retired_at").is_null())
        .get()
        .await?;
    let rates = rates
        .into_iter()
        .map(|(space, rate, condition)| (format!("{space}.{rate}"), condition));
    let rate_catalog = crate::space_rates::catalog();
    for (code, condition) in rates {
        conditions::validate(&condition, &rate_catalog)
            .map_err(|e| invalid("spaces", &code, format!("{} {}", e.path, e.code)))?;
    }
    for (code, condition, params) in checks {
        conditions::bind_params(&condition, &params)
            .and_then(|bound| conditions::validate(&bound, &catalog))
            .map_err(|e| {
                invalid(
                    "consistency_checks",
                    &code,
                    format!("{} {}", e.path, e.code),
                )
            })?;
    }
    Ok(())
}

/// Applica il file nella transazione data: chi chiama decide se confermarla o annullarla (prova a vuoto).
pub async fn import(
    current: &CurrentAccount,
    doc: &Value,
    confirm: &[String],
) -> Result<ConfigImportReport, AppError> {
    let Value::Object(doc) = doc else {
        return Err(AppError::ConfigInvalid(
            "il file non è una mappa di sezioni".into(),
        ));
    };
    // prima di leggere o scrivere altro: i file vecchi non si leggono
    if doc.get("format") != Some(&json!(crate::support::EXPORT_FORMAT)) {
        return Err(AppError::ConfigFormatObsolete);
    }
    if doc
        .get("format_version")
        .map(|v| v.to_string().trim_matches('"').to_owned())
        .as_deref()
        != Some(FORMAT_VERSION)
    {
        return Err(AppError::ConfigInvalid(format!(
            "serve format_version: {FORMAT_VERSION}"
        )));
    }
    let mut ignored = vec![];
    for key in doc.keys() {
        match key.as_str() {
            "format_version" | "format" | "exported_at" => {}
            "examples" => ignored.push(key.clone()),
            k if SECTIONS.iter().any(|s| s.name == k) => {}
            k => return Err(AppError::ConfigInvalid(format!("sezione sconosciuta: {k}"))),
        }
    }
    let mut report = ConfigImportReport {
        sections: vec![],
        pending_permissions: vec![],
        ignored,
    };
    for section in SECTIONS {
        let Some(rows) = doc.get(section.name) else {
            continue;
        };
        let rows = rows
            .as_array()
            .ok_or_else(|| AppError::ConfigInvalid(format!("{}: serve un elenco", section.name)))?;
        let before = export_section(section).await?;
        let normalized: Vec<Value> = rows
            .iter()
            .map(|r| normalize(section, r, &current.tenant.default_locale))
            .collect();
        for (key, permission) in [
            ("html", TEMPLATE_CODE),
            ("script", crate::permissions::RULE_SCRIPT),
            ("formula", crate::permissions::RATE_FORMULA),
            ("run_formula", crate::permissions::RATE_FORMULA),
        ] {
            let had = texts(&before, key);
            if texts(&normalized, key).iter().any(|t| !had.contains(t)) {
                current.require(permission).await?;
            }
        }
        if section.name == "option_lists" && grants(&before, &normalized)
            || loosened(&before, &normalized)
        {
            current.require(ROLE_MANAGE).await?;
        }
        report.sections.push(diff(section, &before, &normalized));
        import_rows(
            current,
            section,
            rows,
            confirm,
            &mut report.pending_permissions,
        )
        .await?;
        if section.name == "spaces" {
            no_space_cycles().await?;
        }
    }
    validate_checks(current).await?;
    Ok(report)
}

/// Uno spazio non sta dentro sé stesso, nemmeno passando da altri.
async fn no_space_cycles() -> Result<(), AppError> {
    // SQL: CTE ricorsiva; `union` si ferma da sola anche su un giro
    let cycle: bool = crate::sql::query(
        "with recursive up(id, parent) as (
             select id, parent_space_id from space where parent_space_id is not null
             union select up.id, s.parent_space_id from up join space s on s.id = up.parent
                   where s.parent_space_id is not null)
         select exists (select 1 from up where id = parent)",
    )
    .scalar_one()
    .await?;
    if cycle {
        return Err(AppError::ConfigInvalid(
            "spaces: uno spazio è dentro sé stesso".into(),
        ));
    }
    Ok(())
}

/// I testi non vuoti di questa chiave, a qualunque profondità.
fn texts<'a>(rows: &'a [Value], key: &str) -> std::collections::HashSet<&'a str> {
    let mut out = std::collections::HashSet::new();
    let mut left: Vec<&Value> = rows.iter().collect();
    while let Some(v) = left.pop() {
        match v {
            Value::Array(list) => left.extend(list),
            Value::Object(map) => {
                out.extend(
                    map.get(key)
                        .and_then(Value::as_str)
                        .filter(|t| !t.trim().is_empty()),
                );
                left.extend(map.values());
            }
            _ => {}
        }
    }
    out
}

/// L'import abbassa la riservatezza di un tipo di documento o di un campo, o ne allarga i lettori.
fn loosened(before: &[Value], after: &[Value]) -> bool {
    fn classes(rows: &[Value]) -> std::collections::HashMap<String, (usize, Vec<String>)> {
        rows.iter()
            .flat_map(|r| {
                std::iter::once(r.clone())
                    .chain(r["fields"].as_array().cloned().unwrap_or_default())
            })
            .filter_map(|r| {
                let class = ["common", "restricted", "special"]
                    .iter()
                    .position(|c| r["privacy_class"] == *c)?;
                let key = r.get("key").or_else(|| r.get("code"))?.to_string();
                let roles = list(&r, "read_roles")
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect();
                Some((key, (class, roles)))
            })
            .collect()
    }
    let now = classes(after);
    classes(before).iter().any(|(key, (class, roles))| {
        now.get(key).is_some_and(|(c, r)| {
            c < class || *class > 0 && r.iter().any(|role| !roles.contains(role))
        })
    })
}

/// L'import cambia i ruoli del gestionale che una carica concede (`grants_roles`).
fn grants(before: &[Value], after: &[Value]) -> bool {
    let given = |rows: &[Value]| -> Vec<(String, Value)> {
        rows.iter()
            .filter(|l| l["code"] == "office_roles")
            .flat_map(|l| l["items"].as_array().cloned().unwrap_or_default())
            .map(|i| (i["code"].to_string(), i["attrs"]["grants_roles"].clone()))
            .filter(|(_, g)| g.as_array().is_some_and(|g| !g.is_empty()))
            .collect()
    };
    let had = given(before);
    given(after).iter().any(|g| !had.contains(g))
}

/// JSON Schema del formato: sezioni note, ognuna un elenco di oggetti col loro codice.
pub fn json_schema() -> Value {
    let mut props = Map::new();
    props.insert("format_version".into(), json!({"const": FORMAT_VERSION}));
    props.insert(
        "format".into(),
        json!({"const": crate::support::EXPORT_FORMAT}),
    );
    props.insert("exported_at".into(), json!({"type": "string"}));
    props.insert(
        "examples".into(),
        json!({"description": "Esempi: l'import li scarta"}),
    );
    for s in SECTIONS {
        let key = match &s.kind {
            Kind::Plain(p) => vec![p.key],
            Kind::Branding => vec!["legal_entity"],
            Kind::Terms => vec!["term", "labels"],
            Kind::Roles => vec!["key"],
            Kind::LegalEntities
            | Kind::DocumentTemplates
            | Kind::Offers
            | Kind::InstallmentPlans => vec!["code"],
            Kind::Notices => vec!["legal_entity", "kind", "version", "locale", "title", "body"],
        };
        props.insert(
            s.name.into(),
            json!({"type": "array", "items": {"type": "object", "required": key}}),
        );
    }
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "Configurazione dell'ente",
        "type": "object",
        "required": ["format_version", "format"],
        "additionalProperties": false,
        "properties": props,
    })
}
