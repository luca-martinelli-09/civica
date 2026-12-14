//! Le query di `http::handlers::document_requests`.

use chrono::{DateTime, NaiveDate, Utc};
use laravel::db::{self, col};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::pagination::PageQuery;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct DocumentRequest {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub offer_name: Option<String>,
    /// `attendance_certificate` o `tax_summary`.
    pub kind: String,
    /// Anno del riepilogo per il 730.
    pub year: Option<i16>,
    pub purpose: Option<String>,
    /// `requested`, `approved`, `rejected`.
    pub status: String,
    pub rejection_reason: Option<String>,
    pub issued_document_id: Option<Uuid>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
}

pub(crate) const ROWS: &str = "select r.id, r.person_id, p.first_name || ' ' || p.last_name as person_name,
        coalesce(f.name_i18n ->> $1, f.name_i18n ->> 'it') as offer_name, r.kind, r.year, r.purpose, r.status,
        r.rejection_reason, r.issued_document_id, r.created_at
     from document_request r
     join person p on p.tenant_id = r.tenant_id and p.id = r.person_id
     left join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
     left join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id";

/// L'ordine dell'elenco; `-` davanti per l'inverso.
#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
pub enum DocumentRequestSort {
    #[serde(rename = "person")]
    Person,
    #[serde(rename = "-person")]
    PersonDesc,
    #[serde(rename = "date")]
    Date,
    #[serde(rename = "-date")]
    DateDesc,
    #[serde(rename = "status")]
    Status,
    #[serde(rename = "-status")]
    StatusDesc,
}

impl DocumentRequestSort {
    /// Sulle colonne di `ROWS` (`x`), sempre chiuso da `x.id`, per pagine stabili.
    fn sql(self) -> &'static str {
        match self {
            Self::Person => "lower(x.person_name), x.created_at desc, x.id",
            Self::PersonDesc => "lower(x.person_name) desc, x.created_at desc, x.id",
            Self::Date => "x.created_at, x.id",
            Self::DateDesc => "x.created_at desc, x.id",
            Self::Status => "x.status, x.created_at desc, x.id",
            Self::StatusDesc => "x.status desc, x.created_at desc, x.id",
        }
    }
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: DocumentRequest,
    total: i64,
}

/// I filtri dell'elenco delle richieste.
pub struct DocumentRequestFilters<'a> {
    pub status: Option<&'a str>,
    pub kind: Option<&'a str>,
    pub q: Option<&'a str>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub sort: Option<DocumentRequestSort>,
}

/// Le richieste della pagina, filtrate e ordinate (predefinito: quelle in attesa per prime, poi le
/// più recenti), con il totale.
pub async fn list(
    locale: &str,
    f: &DocumentRequestFilters<'_>,
    page: &PageQuery,
) -> laravel::Result<(Vec<DocumentRequest>, i64)> {
    let order = f.sort.map_or(
        "x.status = 'requested' desc, x.created_at desc, x.id",
        DocumentRequestSort::sql,
    );
    // SQL: le stesse join di `ROWS`, filtri facoltativi, conteggio a finestra, ordine da un elenco fisso
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query_built(&format!(
        "select x.*, count(*) over () as total from (
         {ROWS} where ($2::text is null or r.status = $2)
           and ($3::text is null or r.kind = $3)
           and (p.first_name || ' ' || p.last_name) ilike all($4::text[])
           and ($5::date is null or ((r.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date >= $5)
           and ($6::date is null or ((r.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date <= $6)) x
         order by {order}
         limit $7 offset $8"
    ))
    .bind(locale)
    .bind(f.status)
    .bind(f.kind)
    .bind(crate::actions::persons::search_words(f.q))
    .bind(f.from)
    .bind(f.to)
    .bind(limit)
    .bind(offset)
        },
        |r: &Counted| r.total,
    )
    .await?;
    Ok((rows.into_iter().map(|r| r.row).collect(), total))
}

/// La richiesta in attesa, bloccata: persona, scopo, offerta, sezione, iscritto dal, account che
/// l'ha chiesta, tipo, anno.
pub type OpenRequest = (
    Uuid,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<NaiveDate>,
    Uuid,
    String,
    Option<i16>,
);

/// La richiesta in attesa, bloccata (`for update`); `None` se non c'è o è già decisa.
pub async fn lock_open(id: Uuid) -> laravel::Result<Option<OpenRequest>> {
    // SQL: `for update of r` su una join a sinistra con iscrizione, offerta e sezione
    crate::sql::query(
        "select r.person_id, r.purpose, coalesce(f.name_i18n ->> 'it', f.code), coalesce(s.name_i18n ->> 'it', s.code),
                ((e.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date, r.requested_by_account_id, r.kind, r.year
         from document_request r
         left join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
         left join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id
         left join section s on s.tenant_id = f.tenant_id and s.id = f.section_id
         where r.id = $1 and r.status = 'requested' for update of r",
    )
    .bind(id).optional()
    .await
}

/// L'iscrizione in corso più recente della persona, per l'attestato emesso dalla scheda: offerta,
/// sezione e giorno d'inizio, come per una richiesta.
pub async fn current_enrollment(
    person: Uuid,
) -> laravel::Result<Option<(String, String, chrono::NaiveDate)>> {
    // SQL: join con offerta e sezione, nomi nella lingua italiana come la richiesta
    crate::sql::query(
        "select coalesce(f.name_i18n ->> 'it', f.code), coalesce(s.name_i18n ->> 'it', s.code),
                ((e.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date
         from enrollment e
         join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id
         join section s on s.tenant_id = f.tenant_id and s.id = f.section_id
         where e.person_id = $1 and e.status in ('active', 'trial', 'suspended')
         order by e.created_at desc, e.id desc limit 1",
    )
    .bind(person)
    .optional()
    .await
}

/// La persona, l'email e il nome dell'account che ha fatto la richiesta.
pub async fn requester_contact(account: Uuid) -> laravel::Result<Option<(Uuid, String, String)>> {
    db::table("account as a")
        .join(
            "person as p",
            col("p.tenant_id").eq(col("a.tenant_id")) & col("p.id").eq(col("a.person_id")),
        )
        .select(["p.id", "a.email", "p.first_name"])
        .filter(col("a.id").eq(account))
        .first()
        .await
}
