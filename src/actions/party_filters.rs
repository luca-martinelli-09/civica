//! I filtri dell'anagrafica, gli stessi per `/parties`, `/persons` e `/organizations`: ogni filtro
//! è una condizione `id in (…)` sul soggetto, così vale per la tabella di ognuno dei tre elenchi.
//! I valori sono sempre parametri; la RLS fa il resto.

use laravel::db::{self, Condition, Raw};
use laravel::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::custom_fields::{FieldType, PrivacyClass, defs_of, readable};
use crate::auth::CurrentAccount;
use crate::pagination::empty_filters;

#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AgeGroup {
    Minor,
    Adult,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PartyFilters {
    /// Solo i soci (un rapporto non cessato) o, con `false`, solo chi non lo è.
    #[param(nullable)]
    pub member: Option<bool>,
    /// Lo stato del socio (codice), fra i rapporti non cessati.
    #[param(nullable)]
    pub member_status: Option<String>,
    /// La categoria del socio, fra i rapporti non cessati.
    #[param(nullable)]
    pub member_category: Option<String>,
    /// Minorenni o maggiorenni oggi (solo persone con la data di nascita).
    #[param(nullable, inline)]
    pub age: Option<AgeGroup>,
    /// Il comune di residenza (solo persone), senza badare alle maiuscole.
    #[param(nullable)]
    pub city: Option<String>,
    /// Iscritti a questa attività (iscrizioni non ritirate, trasferite o rifiutate).
    #[param(nullable)]
    pub offer: Option<Uuid>,
    /// Con almeno una rata ancora da pagare (`false`: nessuna).
    #[param(nullable)]
    pub balance_due: Option<bool>,
    /// Con l'ultimo consenso di questo tipo (codice del tipo) dato.
    #[param(nullable)]
    pub consent_given: Option<String>,
    /// Senza un consenso dato di questo tipo (codice del tipo).
    #[param(nullable)]
    pub consent_missing: Option<String>,
    /// Nel gruppo stabile, oggi.
    #[param(nullable)]
    pub group: Option<Uuid>,
    /// Con questo tag, senza badare alle maiuscole (solo persone).
    #[param(nullable)]
    pub tag: Option<String>,
    /// Campi personalizzati a scelta o sì/no: `chiave:valore`, più d'uno separati da virgola (tutti
    /// devono valere); `chiave:` senza valore sono i soggetti che non ce l'hanno. Solo i campi che l'account può leggere, niente dati particolari.
    #[param(nullable)]
    pub custom: Option<String>,
    /// Inserito dal giorno (italiano), compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub created_from: Option<laravel::time::civil::Date>,
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub created_to: Option<laravel::time::civil::Date>,
    /// Modificato dal giorno (italiano), compreso: dal registro delle modifiche.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub changed_from: Option<laravel::time::civil::Date>,
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub changed_to: Option<laravel::time::civil::Date>,
    /// Senza email (`false`: con l'email).
    #[param(nullable)]
    pub without_email: Option<bool>,
    /// Senza telefono (`false`: con il telefono).
    #[param(nullable)]
    pub without_phone: Option<bool>,
    /// Con una richiesta di revisione dei dati non ancora confermata (`false`: senza).
    #[param(nullable)]
    pub data_review_open: Option<bool>,
    /// Filtri chiesti vuoti, coi nomi separati da virgola: `member_status`, `member_category` (chi non
    /// è socio non ne ha), `age` (senza data di nascita), `city`, `offer`, `group`, `tag`; gli
    /// ultimi cinque solo sulle persone.
    #[param(nullable)]
    pub empty: Option<String>,
}

/// I filtri che si possono chiedere vuoti.
const EMPTY_FILTERS: &[&str] = &[
    "member_status",
    "member_category",
    "age",
    "city",
    "offer",
    "group",
    "tag",
];

/// Un valore che non si usa (un campo personalizzato che non c'è o non si legge) è un 400 come
/// gli altri valori illeggibili della query.
fn invalid() -> laravel::Error {
    laravel::abort_with(StatusCode::BAD_REQUEST, "request.invalid")
}

/// La condizione `id in (…)` com'è, o negata (le sottoquery non danno mai `null`).
fn within(yes: bool, cond: Raw) -> Condition {
    if yes { cond.into() } else { !cond }
}

/// Le condizioni da aggiungere alla query dell'elenco, sulla colonna `id` del soggetto.
pub async fn conditions(
    current: &CurrentAccount,
    f: &PartyFilters,
) -> laravel::Result<Vec<Condition>> {
    let mut out: Vec<Condition> = vec![];
    // una chiave o un assistente filtra solo su ciò che potrebbe leggere
    if let Some(client) = crate::mcp::current() {
        let member = f.member.is_some() || f.member_status.is_some() || f.member_category.is_some();
        for (asked, area) in [
            (member, "/memberships"),
            (f.offer.is_some(), "/enrollments"),
            (f.balance_due.is_some(), "/charges"),
        ] {
            if asked
                && !crate::actions::oauth::allows(&client.levels, &axum::http::Method::GET, area)
            {
                return Err(
                    crate::error::AppError::Forbidden(crate::permissions::PERSON_READ).into(),
                );
            }
        }
    }
    if let Some(yes) = f.member {
        out.push(within(
            yes,
            db::raw!("id in (select m.party_id from membership m where m.ended_on is null)"),
        ));
    }
    if let Some(code) = &f.member_status {
        out.push(db::raw!(
            "id in (select m.party_id from membership m where m.ended_on is null and m.status_code = {code})"
        ).into());
    }
    if let Some(cat) = &f.member_category {
        out.push(db::raw!(
            "id in (select m.party_id from membership m where m.ended_on is null and m.category = {cat})"
        ).into());
    }
    if let Some(age) = f.age {
        // il giorno italiano di oggi: chi compie 18 anni oggi è maggiorenne
        out.push(Condition::from(match age {
            AgeGroup::Minor => db::raw!(
                "id in (select p.id from person p where p.birth_date > ((now() at time zone 'Europe/Rome')::date - interval '18 years'))"
            ),
            AgeGroup::Adult => db::raw!(
                "id in (select p.id from person p where p.birth_date <= ((now() at time zone 'Europe/Rome')::date - interval '18 years'))"
            ),
        }));
    }
    if let Some(city) = f.city.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        out.push(
            db::raw!("id in (select p.id from person p where lower(p.city) = lower({city}))")
                .into(),
        );
    }
    if let Some(offer) = f.offer {
        out.push(
            db::raw!(
                "id in (select e.person_id from enrollment e where e.offer_id = {offer}
                    and e.status not in ('withdrawn', 'transferred', 'rejected'))"
            )
            .into(),
        );
    }
    if let Some(yes) = f.balance_due {
        out.push(within(
            yes,
            db::raw!(
                "id in (select coalesce(c.person_id, c.organization_id) from installment_status s
                 join installment i on i.tenant_id = s.tenant_id and i.id = s.id and i.cancelled_at is null
                 join charge c on c.tenant_id = s.tenant_id and c.id = s.charge_id
                 where s.open_cents > 0 and coalesce(c.person_id, c.organization_id) is not null)"
            ),
        ));
    }
    // l'ultimo consenso di ogni persona per il tipo, su qualunque versione dell'informativa
    let given = |kind: &String| {
        db::raw!(
            "id in (select x.person_id from (select distinct on (c.person_id) c.person_id, c.granted
               from consent c join notice n on n.tenant_id = c.tenant_id and n.id = c.notice_id
              where n.kind = {kind} order by c.person_id, c.given_on desc, c.recorded_at desc) x where x.granted)"
        )
    };
    if let Some(kind) = &f.consent_given {
        out.push(within(true, given(kind)));
    }
    if let Some(kind) = &f.consent_missing {
        // le organizzazioni non danno consensi: restano fuori
        out.push(db::raw!("id in (select p.id from person p)").into());
        out.push(within(false, given(kind)));
    }
    if let Some(group) = f.group {
        out.push(db::raw!(
            "id in (select g.person_id from standing_group_membership g where g.standing_group_id = {group}
                    and g.valid_from <= (now() at time zone 'Europe/Rome')::date
                    and (g.valid_to is null or g.valid_to >= (now() at time zone 'Europe/Rome')::date))"
        ).into());
    }
    if let Some(tag) = f.tag.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        out.push(
            db::raw!(
                "id in (select p.id from person p where exists (
               select 1 from jsonb_array_elements_text(p.tags) t where lower(t) = lower({tag})))"
            )
            .into(),
        );
    }
    for name in empty_filters(f.empty.as_deref(), EMPTY_FILTERS)? {
        out.push(
            match name.as_str() {
                "member_status" => db::raw!(
                    "id not in (select m.party_id from membership m where m.ended_on is null and m.status_code is not null)"
                ),
                "member_category" => db::raw!(
                    "id not in (select m.party_id from membership m where m.ended_on is null)"
                ),
                "age" => db::raw!("id in (select p.id from person p where p.birth_date is null)"),
                "city" => db::raw!(
                    "id in (select p.id from person p where coalesce(trim(p.city), '') = '')"
                ),
                "offer" => db::raw!(
                    "id in (select p.id from person p where not exists (
                       select 1 from enrollment e where e.person_id = p.id
                        and e.status not in ('withdrawn', 'transferred', 'rejected')))"
                ),
                "tag" => db::raw!("id in (select p.id from person p where p.tags = '[]'::jsonb)"),
                // `group`
                _ => db::raw!(
                    "id in (select p.id from person p where not exists (
                       select 1 from standing_group_membership g where g.person_id = p.id
                        and g.valid_from <= (now() at time zone 'Europe/Rome')::date
                        and (g.valid_to is null or g.valid_to >= (now() at time zone 'Europe/Rome')::date)))"
                ),
            }
            .into(),
        );
    }
    if let Some(custom) = f.custom.as_deref().filter(|c| !c.is_empty()) {
        for (key, want) in custom_values(current, custom).await? {
            let Some(want) = want else {
                out.push(
                    db::raw!(
                        "id in (select p.id from person p where coalesce(p.custom -> {key}, 'null') in ('null', '\"\"', '[]')
                            union all select o.id from organization o where coalesce(o.custom -> {key}, 'null') in ('null', '\"\"', '[]'))"
                    )
                    .into(),
                );
                continue;
            };
            out.push(
                db::raw!(
                    "id in (select p.id from person p where p.custom @> {want}::jsonb
                        union all select o.id from organization o where o.custom @> {want}::jsonb)"
                )
                .into(),
            );
        }
    }
    if f.created_from.is_some() || f.created_to.is_some() {
        let (from, to) = (f.created_from, f.created_to);
        out.push(db::raw!(
            "id in (select pa.id from party pa
                    where ({from}::date is null or ((pa.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date >= {from}::date)
                      and ({to}::date is null or ((pa.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date <= {to}::date))"
        ).into());
    }
    if f.changed_from.is_some() || f.changed_to.is_some() {
        let (from, to) = (f.changed_from, f.changed_to);
        out.push(db::raw!(
            "id in (select a.entity_id from audit_log a
                    where a.entity in ('person', 'organization') and a.action in ('create', 'update')
                      and ({from}::date is null or ((a.at at time zone 'UTC') at time zone 'Europe/Rome')::date >= {from}::date)
                      and ({to}::date is null or ((a.at at time zone 'UTC') at time zone 'Europe/Rome')::date <= {to}::date))"
        ).into());
    }
    if let Some(yes) = f.without_email {
        out.push(within(
            yes,
            db::raw!("id in (select pa.id from party pa where coalesce(pa.email, '') = '')"),
        ));
    }
    if let Some(yes) = f.without_phone {
        out.push(within(
            yes,
            db::raw!("id in (select pa.id from party pa where coalesce(pa.phone, '') = '')"),
        ));
    }
    if let Some(yes) = f.data_review_open {
        out.push(within(
            yes,
            db::raw!(
                "id in (select r.person_id from data_review_request r where r.completed_at is null)"
            ),
        ));
    }
    Ok(out)
}

/// Da `chiave:valore,…` alle chiavi coi valori jsonb da cercare in `custom` (`None` = vuoto), solo per i campi a scelta o sì/no
/// che l'account legge.
async fn custom_values(
    current: &CurrentAccount,
    custom: &str,
) -> laravel::Result<Vec<(String, Option<Value>)>> {
    let all = defs_of(&current.tenant.default_locale, "party").await?;
    let fields = readable(current.id, all).await?;
    custom
        .split(',')
        .map(|pair| {
            let (key, value) = pair.split_once(':').ok_or_else(invalid)?;
            let f = fields
                .iter()
                .find(|f| f.key == key && f.privacy_class != PrivacyClass::Special)
                .ok_or_else(invalid)?;
            let choice = matches!(
                f.field_type,
                FieldType::Choice | FieldType::MultiChoice | FieldType::Boolean
            );
            if value.is_empty() && choice {
                return Ok((key.to_owned(), None));
            }
            let v = match f.field_type {
                FieldType::Choice => json!(value),
                FieldType::MultiChoice => json!([value]),
                FieldType::Boolean => match value {
                    "true" => json!(true),
                    "false" => json!(false),
                    _ => return Err(invalid()),
                },
                _ => return Err(invalid()),
            };
            Ok((key.to_owned(), Some(json!({ key: v }))))
        })
        .collect()
}
