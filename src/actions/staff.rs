//! Staff (analisi M11, schema §5.12): incarichi con inquadramento, ruolo dall'elenco
//! `staff_roles`, periodo e compenso; lettera d'incarico dal modello `lettera-incarico` con la
//! presa visione nel portale; compensi di un periodo calcolati dal registro (lezioni e minuti
//! svolti); IBAN del collaboratore cifrato, valido per i bonifici solo dopo la verifica del
//! tesoriere (che non è chi l'ha inserito); distinta SEPA dei bonifici (pain.001).

use crate::sql::Fetch as _;
use chrono::{DateTime, NaiveDate, Utc};
use laravel::numeric::Decimal;
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::model::create;

use crate::error::AppError;
use crate::models::OptionItem;

pub(crate) const IBAN_CONTEXT: &str = "payee_bank_account.iban";

const ROLES: [(&str, &str); 4] = [
    ("teacher", "Insegnante"),
    ("coach", "Allenatore"),
    ("conductor", "Maestro direttore"),
    ("assistant", "Assistente"),
];

pub(crate) async fn ensure_roles(locale: &str) -> Result<(), AppError> {
    // SQL: `on conflict do nothing returning id`: le voci solo a chi crea l'elenco
    let list: Option<Uuid> = crate::sql::query(
        "insert into option_list (code, name_i18n) values ('staff_roles', jsonb_build_object($1::text, 'Ruoli dello staff'))
         on conflict (tenant_id, code) do nothing returning id",
    )
    .bind(locale).scalar_optional()
    .await?;
    if let Some(list) = list {
        for (sort, (code, label)) in ROLES.iter().enumerate() {
            create!(OptionItem {
                option_list_id: list,
                code: *code,
                label_i18n: json!({ locale: label }),
                sort: sort as i32,
            })
            .await?;
        }
    }
    Ok(())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Engagement {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub section_id: Uuid,
    pub section_name: String,
    pub legal_entity_id: Uuid,
    /// `volunteer`, `sport_work`, `occasional`, `employee`, `vat`.
    pub classification: String,
    pub role: String,
    pub role_label: String,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    #[schema(value_type = Option<Object>)]
    pub rate: Option<Value>,
    pub letter_document_id: Option<Uuid>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub letter_acknowledged_at: Option<DateTime<Utc>>,
    pub note: Option<String>,
}

// SQL (con `ENGAGEMENTS`): nomi da persona, sezione ed elenco dei ruoli, e il contratto in chrono
pub(crate) const ENGAGEMENTS: &str = "select g.id, g.person_id, p.first_name || ' ' || p.last_name as person_name, g.section_id,
        coalesce(u.name_i18n ->> $1, u.name_i18n ->> 'it') as section_name, u.legal_entity_id, g.classification, g.role,
        coalesce((select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') from option_item i
                  join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
                  where l.code = 'staff_roles' and i.code = g.role), g.role) as role_label,
        g.valid_from, g.valid_to, g.rate, g.letter_document_id, g.letter_acknowledged_at, g.note
     from engagement g
     join person p on p.tenant_id = g.tenant_id and p.id = g.person_id
     join section u on u.tenant_id = g.tenant_id and u.id = g.section_id";

#[derive(Serialize, utoipa::ToSchema)]
pub struct CompensationPreview {
    /// Lezioni svolte e registrate nel periodo, nella sezione dell'incarico.
    pub lessons: i64,
    pub minutes: i64,
    /// Ore (tariffa oraria) o lezioni (per lezione); vuoto per il forfettario.
    pub units: Option<f64>,
    pub amount_cents: i64,
}

pub(crate) async fn preview_of(
    engagement: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<CompensationPreview, AppError> {
    // SQL: lezioni e minuti svolti con `filter`, nel periodo in ora locale
    let (rate, lessons, minutes): (Option<Value>, i64, i64) = crate::sql::query(
        "select g.rate,
                count(o.id) filter (where o.state is not null and o.active),
                coalesce(sum(extract(epoch from o.ends_at - o.starts_at) / 60) filter (where o.state is not null and o.active), 0)::bigint
         from engagement g
         left join offer f on f.tenant_id = g.tenant_id and f.section_id = g.section_id
         left join occurrence o on o.tenant_id = f.tenant_id and o.offer_id = f.id and o.staff_person_id = g.person_id
              and ((o.starts_at at time zone 'UTC') at time zone 'Europe/Rome')::date between greatest($2, g.valid_from) and least($3, coalesce(g.valid_to, $3))
         where g.id = $1
         group by g.rate",
    )
    .bind(engagement)
    .bind(from)
    .bind(to).optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let rate = rate.unwrap_or(Value::Null);
    let amount = rate["amount_cents"].as_i64().unwrap_or(0);
    let (units, amount_cents) = match rate["kind"].as_str() {
        // le ore si mostrano con la virgola; l'importo si calcola in centesimi esatti
        Some("hourly") => (
            Some(minutes as f64 / 60.0),
            crate::support::money::round_cents(
                &(Decimal::from(minutes * amount) / Decimal::from(60)),
            ),
        ),
        Some("per_lesson") => (Some(lessons as f64), lessons * amount),
        Some("flat") => (None, amount),
        _ => (None, 0),
    };
    Ok(CompensationPreview {
        lessons,
        minutes,
        units,
        amount_cents,
    })
}

/// La persona e i dati dell'incarico per la sua lettera, emessa o in anteprima.
pub(crate) async fn letter_data(locale: &str, id: Uuid) -> laravel::Result<(Uuid, Value)> {
    let e = crate::actions::data::engagement_letters::find(locale, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let extra = json!({"engagement": {
        "role": e.role_label, "classification": classification_label(&e.classification), "section": e.section_name,
        "valid_from": e.valid_from.to_string(), "valid_to": e.valid_to.map(|d| d.to_string()),
        "rate": e.rate.as_ref().and_then(rate_label), "note": e.note,
    }});
    Ok((e.person_id, extra))
}

fn classification_label(c: &str) -> &'static str {
    match c {
        "volunteer" => "volontario",
        "sport_work" => "lavoro sportivo",
        "occasional" => "prestazione occasionale",
        "employee" => "lavoro dipendente",
        _ => "lavoro autonomo con partita IVA",
    }
}

fn rate_label(rate: &Value) -> Option<String> {
    let amount = crate::bank_files::euros(rate["amount_cents"].as_i64()?).replace('.', ",");
    Some(match rate["kind"].as_str()? {
        "hourly" => format!("{amount} € l'ora"),
        "per_lesson" => format!("{amount} € a lezione"),
        _ => format!("{amount} € forfettari"),
    })
}
