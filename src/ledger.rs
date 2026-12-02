//! Contabilità per cassa (analisi M12): conti di cassa e banca con saldo d'apertura, giroconti,
//! movimenti a mano, spese con giustificativo, tag e centri di costo, prima nota esportabile.
//! La prima nota si legge dalle origini (incassi con le commissioni, rimborsi, distinte dei
//! compensi e dei rimborsi spese, spese, movimenti a mano, giroconti) e un movimento va sul conto
//! su cui è arrivato (i bonifici dell'estratto conto) o su quello che dichiara il suo metodo.
//! Strumenti, non rendiconti: classificazione e voci del modello D le decide l'ente, il rendiconto
//! lo fa il commercialista [S].

use crate::State;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::LEDGER_MANAGE;
use crate::tabular::{Cell, FileFormat, Table};

fn invalid(why: impl Into<String>) -> AppError {
    AppError::LedgerInvalid(why.into())
}

/// Metodi che un conto può raccogliere: quelli degli incassi e dei rimborsi.
const METHODS: &[&str] = &[
    "cash",
    "bank_transfer",
    "card",
    "pos",
    "check",
    "voucher",
    "other",
];

/// Ogni movimento della prima nota, prima dei filtri. `$1` è la lingua.
const MOVEMENTS: &str = "with mv as (
    select 'payment' as source, p.id as source_id, p.legal_entity_id, p.received_on as day, p.method,
           p.amount_cents, false as transfer, p.cash_account_id as account_id, p.id as payment_id,
           coalesce(pp.first_name || ' ' || pp.last_name, po.name) as counterpart,
           coalesce(p.note, '') as description, null::text as section_name, p.payer_person_id as person_id
    from payment p
    left join person pp on pp.tenant_id = p.tenant_id and pp.id = p.payer_person_id
    left join organization po on po.tenant_id = p.tenant_id and po.id = p.payer_organization_id
    where p.status = 'succeeded' and p.method <> 'credit'
    union all
    select 'payment_fee', p.id, p.legal_entity_id, p.received_on, p.method, -p.fee_cents, false, p.cash_account_id, p.id,
           null, '', null, null
    from payment p where p.status = 'succeeded' and p.fee_cents > 0 and p.method <> 'credit'
    union all
    select 'refund', r.id, p.legal_entity_id, r.refunded_on,
           case r.method when 'provider' then p.method else r.method end, -r.amount_cents, false, null, p.id,
           coalesce(pp.first_name || ' ' || pp.last_name, po.name), r.reason, null, p.payer_person_id
    from refund r join payment p on p.tenant_id = r.tenant_id and p.id = r.payment_id
    left join person pp on pp.tenant_id = p.tenant_id and pp.id = p.payer_person_id
    left join organization po on po.tenant_id = p.tenant_id and po.id = p.payer_organization_id
    where r.method <> 'credit'
    union all
    select 'compensation', c.id, b.legal_entity_id, b.execution_date, 'bank_transfer', -c.amount_cents, false, null, null,
           cp.first_name || ' ' || cp.last_name,
           'compenso ' || to_char(c.period_start, 'DD/MM/YYYY') || ' – ' || to_char(c.period_end, 'DD/MM/YYYY'),
           coalesce(u.name_i18n ->> $1, u.name_i18n ->> 'it'), g.person_id
    from compensation c
    join payout_batch b on b.tenant_id = c.tenant_id and b.id = c.payout_batch_id
    join engagement g on g.tenant_id = c.tenant_id and g.id = c.engagement_id
    join person cp on cp.tenant_id = g.tenant_id and cp.id = g.person_id
    join section u on u.tenant_id = g.tenant_id and u.id = g.section_id
    where c.amount_cents > 0
    union all
    select 'expense_claim', x.id, x.legal_entity_id, b.execution_date, 'bank_transfer', -x.amount_cents, false, null, null,
           xp.first_name || ' ' || xp.last_name, 'rimborso spese: ' || x.description, null, x.person_id
    from expense_claim x
    join payout_batch b on b.tenant_id = x.tenant_id and b.id = x.payout_batch_id
    join person xp on xp.tenant_id = x.tenant_id and xp.id = x.person_id
    union all
    select 'expense', e.id, a.legal_entity_id, e.paid_on, null, -e.amount_cents, false, e.cash_account_id, null,
           coalesce(o.name, e.supplier), e.description, null, null
    from expense e join cash_account a on a.tenant_id = e.tenant_id and a.id = e.cash_account_id
    left join organization o on o.tenant_id = e.tenant_id and o.id = e.organization_id
    union all
    select 'cash_entry', n.id, a.legal_entity_id, n.entry_date, null, n.amount_cents, false, n.cash_account_id, null,
           null, n.description, null, null
    from cash_entry n join cash_account a on a.tenant_id = n.tenant_id and a.id = n.cash_account_id
    union all
    select 'cash_transfer', t.id, a.legal_entity_id, t.transferred_on, null, -t.amount_cents, true, t.from_cash_account_id, null,
           d.name, coalesce(t.note, ''), null, null
    from cash_transfer t
    join cash_account a on a.tenant_id = t.tenant_id and a.id = t.from_cash_account_id
    join cash_account d on d.tenant_id = t.tenant_id and d.id = t.to_cash_account_id
    union all
    select 'cash_transfer', t.id, d.legal_entity_id, t.transferred_on, null, t.amount_cents, true, t.to_cash_account_id, null,
           a.name, coalesce(t.note, ''), null, null
    from cash_transfer t
    join cash_account a on a.tenant_id = t.tenant_id and a.id = t.from_cash_account_id
    join cash_account d on d.tenant_id = t.tenant_id and d.id = t.to_cash_account_id

)
select m.source, m.source_id, m.legal_entity_id, ca.id as cash_account_id, ca.name as cash_account_name, m.day, m.method,
       m.amount_cents, m.transfer, m.counterpart, m.person_id, m.description,
       pn.nature, coalesce(m.section_name, pn.sections) as sections,
       cc.id as cost_center_id, cc.name as cost_center_name,
       coalesce(tg.tags, '{}') as tags, coalesce(tg.tag_ids, '{}') as tag_ids, tg.report_lines
from mv m
left join lateral (
    select a.id, a.name from cash_account a
    where a.id = m.account_id
       or (m.account_id is null and a.legal_entity_id = m.legal_entity_id and m.method = any(a.methods))
    order by a.id = m.account_id desc, a.active desc, a.id limit 1) ca on true
left join lateral (
    select string_agg(distinct coalesce(n.name_i18n ->> $1, n.name_i18n ->> 'it'), ', ') as nature,
           string_agg(distinct coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it'), ', ') as sections
    from payment_allocation pa
    join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
    join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
    left join platform.revenue_nature n on n.code = c.revenue_nature_code
    left join section s on s.tenant_id = c.tenant_id and s.id = c.section_id
    where pa.payment_id = m.payment_id) pn on m.payment_id is not null
left join cost_center_link cl on cl.source = m.source and cl.source_id = m.source_id
left join cost_center cc on cc.tenant_id = cl.tenant_id and cc.id = cl.cost_center_id
left join lateral (
    select array_agg(t.name order by t.name) as tags, array_agg(t.id order by t.name) as tag_ids,
           string_agg(distinct t.report_line, ', ') as report_lines
    from tag_link l join tag t on t.tenant_id = l.tenant_id and t.id = l.tag_id
    where l.source = m.source and l.source_id = m.source_id) tg on true";

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Movement {
    /// `payment`, `payment_fee`, `refund`, `compensation`, `expense_claim`, `expense`,
    /// `cash_entry`, `cash_transfer`.
    pub source: String,
    pub source_id: Uuid,
    pub legal_entity_id: Uuid,
    /// Null se nessun conto dichiara il metodo di pagamento del movimento.
    pub cash_account_id: Option<Uuid>,
    pub cash_account_name: Option<String>,
    pub day: NaiveDate,
    /// Metodo dell'incasso, del rimborso o del biglietto (`cash`, `bank_transfer`, `pos`…); assente
    /// per spese, entrate e giroconti, che stanno sul loro conto.
    pub method: Option<String>,
    /// Positivo entrata, negativo uscita.
    pub amount_cents: i64,
    /// Giroconto: fuori dai totali di entrate e uscite.
    pub transfer: bool,
    pub counterpart: Option<String>,
    /// La persona dietro il movimento (chi paga, chi riceve il compenso), per aprirne la scheda.
    pub person_id: Option<Uuid>,
    pub description: String,
    /// Natura dell'entrata, dagli addebiti pagati.
    pub nature: Option<String>,
    pub sections: Option<String>,
    pub cost_center_id: Option<Uuid>,
    pub cost_center_name: Option<String>,
    pub tags: Vec<String>,
    pub tag_ids: Vec<Uuid>,
    /// Voci del modello D proposte dai tag.
    pub report_lines: Option<String>,
}

#[derive(Deserialize, Default, utoipa::IntoParams)]
pub struct MovementQuery {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub legal_entity_id: Option<Uuid>,
    pub cash_account_id: Option<Uuid>,
    pub tag_id: Option<Uuid>,
    pub cost_center_id: Option<Uuid>,
    /// Solo un tipo di movimento (`payment`, `expense`…, come `Movement.source`).
    pub source: Option<String>,
    /// Testo cercato in controparte e descrizione.
    pub q: Option<String>,
    /// Solo un metodo di pagamento (`cash`, `pos`…).
    pub method: Option<String>,
    /// `csv`, `xlsx` o `pdf`; senza, JSON.
    #[param(value_type = Option<String>)]
    pub format: Option<FileFormat>,
}

async fn movements_of(
    conn: &mut PgConnection,
    locale: &str,
    q: &MovementQuery,
) -> Result<Vec<Movement>, sqlx::Error> {
    sqlx::query_as(&format!(
        "{MOVEMENTS}
         where m.day >= coalesce($2, '-infinity'::date) and m.day <= coalesce($3, 'infinity'::date)
           and ($4::uuid is null or m.legal_entity_id = $4)
           and ($5::uuid is null or ca.id = $5)
           and ($6::uuid is null or $6 = any(tg.tag_ids))
           and ($7::uuid is null or cc.id = $7)
           and ($8::text is null or m.source = $8)
           and ($9::text is null or concat_ws(' ', m.counterpart, m.description) ilike '%' || $9 || '%')
           and ($10::text is null or m.method = $10)
         order by m.day, m.source, m.source_id, m.amount_cents"
    ))
    .bind(locale)
    .bind(q.from)
    .bind(q.to)
    .bind(q.legal_entity_id)
    .bind(q.cash_account_id)
    .bind(q.tag_id)
    .bind(q.cost_center_id)
    .bind(&q.source)
    .bind(q.q.as_deref().map(str::trim).filter(|t| !t.is_empty()))
    .bind(q.method.as_deref().filter(|m| !m.is_empty()))
    .fetch_all(conn)
    .await
}

/// Il metodo di pagamento come si legge nel file.
fn method_label(code: &str) -> String {
    match code {
        "cash" => "Contanti",
        "bank_transfer" => "Bonifico",
        "pos" => "POS",
        "card" => "Carta online",
        "check" => "Assegno",
        "voucher" => "Voucher",
        "sepa_debit" => "Addebito SEPA",
        "other" => "Altro",
        other => other,
    }
    .to_owned()
}

/// La tabella della prima nota coi filtri dati, senza permessi né transazione.
pub(crate) async fn movements_table(
    conn: &mut PgConnection,
    locale: &str,
    q: &MovementQuery,
) -> Result<Table, AppError> {
    let rows = movements_of(conn, locale, q).await?;
    let money = |cents: i64| {
        if cents == 0 {
            Cell::Empty
        } else {
            Cell::Money(cents)
        }
    };
    Ok(Table {
        name: "prima-nota".into(),
        headers: [
            "Data",
            "Conto",
            "Metodo",
            "Entrate",
            "Uscite",
            "Giroconto",
            "Controparte",
            "Descrizione",
            "Natura dell'entrata",
            "Sezione",
            "Centro di costo",
            "Tag",
            "Voce modello D",
            "Origine",
        ]
        .map(String::from)
        .to_vec(),
        rows: rows
            .into_iter()
            .map(|m| {
                let (inflow, outflow) = if m.transfer {
                    (0, 0)
                } else if m.amount_cents > 0 {
                    (m.amount_cents, 0)
                } else {
                    (0, -m.amount_cents)
                };
                vec![
                    Cell::Date(m.day),
                    m.cash_account_name.into(),
                    m.method.as_deref().map(method_label).into(),
                    money(inflow),
                    money(outflow),
                    if m.transfer {
                        Cell::Money(m.amount_cents)
                    } else {
                        Cell::Empty
                    },
                    m.counterpart.into(),
                    Cell::Text(m.description),
                    m.nature.into(),
                    m.sections.into(),
                    m.cost_center_name.into(),
                    Cell::Text(m.tags.join(", ")),
                    m.report_lines.into(),
                    Cell::Text(m.source),
                ]
            })
            .collect(),
        archival: false,
    })
}

/// La prima nota, filtrabile per periodo, entità, conto, tag, centro di costo, tipo e testo; in
/// Excel per il commercialista. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/movements", tag = "ledger", params(MovementQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Movement>)))]
pub async fn movements(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<MovementQuery>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let Some(format) = q.format else {
        let rows = movements_of(&mut tx, &current.tenant.default_locale, &q).await?;
        tx.commit().await?;
        return Ok(Json(rows).into_response());
    };
    let table = movements_table(&mut tx, &current.tenant.default_locale, &q).await?;
    tx.commit().await?;
    let period = match (q.from, q.to) {
        (Some(f), Some(t)) => format!("{} – {}", f.format("%d/%m/%Y"), t.format("%d/%m/%Y")),
        _ => String::new(),
    };
    table
        .download(
            format,
            state.pdf_service.as_deref(),
            &format!("Prima nota {period}"),
        )
        .await
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CashAccount {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// `cash` o `bank`.
    pub kind: String,
    pub name: String,
    pub methods: Vec<String>,
    pub active: bool,
    /// Il saldo d'apertura in vigore alla data chiesta.
    pub opening_on: Option<NaiveDate>,
    pub opening_cents: i64,
    /// Saldo alla fine della data chiesta: apertura più i movimenti da quel giorno.
    pub balance_cents: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CashAccounts {
    pub on: NaiveDate,
    pub accounts: Vec<CashAccount>,
    /// Movimenti fino a quella data che non finiscono su nessun conto (metodo non assegnato).
    pub unassigned: i64,
}

/// Conto con l'apertura in vigore: id, entità, tipo, nome, metodi, attivo, giorno e importo.
type AccountRow = (
    Uuid,
    Uuid,
    String,
    String,
    Vec<String>,
    bool,
    Option<NaiveDate>,
    Option<i64>,
);

#[derive(Deserialize, utoipa::IntoParams)]
pub struct BalanceQuery {
    /// Data del saldo; predefinita oggi.
    pub on: Option<NaiveDate>,
}

/// I conti con il saldo a una data, da confrontare con l'estratto. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/cash-accounts", tag = "ledger", params(BalanceQuery), security(("session" = [])),
    responses((status = 200, body = CashAccounts)))]
pub async fn accounts(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<BalanceQuery>,
) -> Result<Json<CashAccounts>, AppError> {
    let on = q.on.unwrap_or_else(crate::tenancy::today_offline);
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let rows: Vec<AccountRow> =
        sqlx::query_as(
            "select a.id, a.legal_entity_id, a.kind, a.name, a.methods, a.active, o.opening_on, o.opening_cents
             from cash_account a
             left join lateral (select opening_on, opening_cents from cash_account_opening x
                                where x.cash_account_id = a.id and x.opening_on <= $1
                                order by opening_on desc limit 1) o on true
             order by a.active desc, a.kind, a.name",
        )
        .bind(on)
        .fetch_all(&mut *tx)
        .await?;
    let moves = movements_of(
        &mut tx,
        &current.tenant.default_locale,
        &MovementQuery {
            to: Some(on),
            ..Default::default()
        },
    )
    .await?;
    tx.commit().await?;
    let unassigned = moves.iter().filter(|m| m.cash_account_id.is_none()).count() as i64;
    let accounts = rows
        .into_iter()
        .map(
            |(id, legal_entity_id, kind, name, methods, active, opening_on, opening)| {
                let moved: i64 = moves
                    .iter()
                    .filter(|m| {
                        m.cash_account_id == Some(id) && opening_on.is_none_or(|o| m.day >= o)
                    })
                    .map(|m| m.amount_cents)
                    .sum();
                CashAccount {
                    id,
                    legal_entity_id,
                    kind,
                    name,
                    methods,
                    active,
                    opening_on,
                    opening_cents: opening.unwrap_or(0),
                    balance_cents: opening.unwrap_or(0) + moved,
                }
            },
        )
        .collect();
    Ok(Json(CashAccounts {
        on,
        accounts,
        unassigned,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CashAccountInput {
    pub legal_entity_id: Uuid,
    /// `cash` o `bank`.
    pub kind: String,
    pub name: String,
    pub methods: Vec<String>,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

fn check_account(a: &CashAccountInput) -> Result<(), AppError> {
    if !["cash", "bank"].contains(&a.kind.as_str()) || a.name.trim().is_empty() {
        return Err(invalid("tipo e nome del conto"));
    }
    if let Some(m) = a.methods.iter().find(|m| !METHODS.contains(&m.as_str())) {
        return Err(invalid(format!("metodo {m}")));
    }
    Ok(())
}

/// Un conto di cassa o banca. Permesso `ledger.manage`.
#[utoipa::path(post, path = "/cash-accounts", tag = "ledger", request_body = CashAccountInput,
    security(("session" = [])), responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn create_account(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(a): Json<CashAccountInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    check_account(&a)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into cash_account (legal_entity_id, kind, name, methods, active) values ($1, $2, $3, $4, $5) returning id",
    )
    .bind(a.legal_entity_id)
    .bind(&a.kind)
    .bind(a.name.trim())
    .bind(&a.methods)
    .bind(a.active)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

/// Modifica un conto. Permesso `ledger.manage`.
#[utoipa::path(put, path = "/cash-accounts/{id}", tag = "ledger", params(("id" = Uuid, Path)),
    request_body = CashAccountInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update_account(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(a): Json<CashAccountInput>,
) -> Result<StatusCode, AppError> {
    check_account(&a)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let done = sqlx::query(
        "update cash_account set kind = $2, name = $3, methods = $4, active = $5 where id = $1",
    )
    .bind(id)
    .bind(&a.kind)
    .bind(a.name.trim())
    .bind(&a.methods)
    .bind(a.active)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct OpeningInput {
    pub opening_on: NaiveDate,
    pub opening_cents: i64,
}

/// Il saldo d'apertura di un conto a un giorno (di solito il primo dell'esercizio).
/// Permesso `ledger.manage`.
#[utoipa::path(put, path = "/cash-accounts/{id}/opening", tag = "ledger", params(("id" = Uuid, Path)),
    request_body = OpeningInput, security(("session" = [])), responses((status = 204)))]
pub async fn set_opening(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(o): Json<OpeningInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    sqlx::query(
        "insert into cash_account_opening (cash_account_id, opening_on, opening_cents, set_by_account_id)
         values ($1, $2, $3, $4)
         on conflict (tenant_id, cash_account_id, opening_on)
         do update set opening_cents = excluded.opening_cents, set_by_account_id = excluded.set_by_account_id",
    )
    .bind(id)
    .bind(o.opening_on)
    .bind(o.opening_cents)
    .bind(current.id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CashTransferInput {
    pub from_cash_account_id: Uuid,
    pub to_cash_account_id: Uuid,
    pub amount_cents: i64,
    pub transferred_on: NaiveDate,
    pub note: Option<String>,
}

/// Giroconto fra due conti (il versamento dei contanti in banca). Permesso `ledger.manage`.
#[utoipa::path(post, path = "/cash-transfers", tag = "ledger", request_body = CashTransferInput,
    security(("session" = [])), responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn transfer(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(t): Json<CashTransferInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    if t.amount_cents <= 0 || t.from_cash_account_id == t.to_cash_account_id {
        return Err(invalid("importo e conti"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into cash_transfer (from_cash_account_id, to_cash_account_id, amount_cents, transferred_on, note, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6) returning id",
    )
    .bind(t.from_cash_account_id)
    .bind(t.to_cash_account_id)
    .bind(t.amount_cents)
    .bind(t.transferred_on)
    .bind(t.note.filter(|n| !n.trim().is_empty()))
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CashEntryInput {
    pub cash_account_id: Uuid,
    pub entry_date: NaiveDate,
    /// Positivo entrata, negativo uscita.
    pub amount_cents: i64,
    pub description: String,
    pub cost_center_id: Option<Uuid>,
    #[serde(default)]
    pub tag_ids: Vec<Uuid>,
}

/// Movimento a mano (interessi, spese bancarie, un'entrata senza ricevuta). Permesso `ledger.manage`.
#[utoipa::path(post, path = "/cash-entries", tag = "ledger", request_body = CashEntryInput,
    security(("session" = [])), responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn entry(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(e): Json<CashEntryInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    if e.amount_cents == 0 || e.description.trim().is_empty() {
        return Err(invalid("importo e descrizione"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into cash_entry (cash_account_id, entry_date, amount_cents, description, created_by_account_id)
         values ($1, $2, $3, $4, $5) returning id",
    )
    .bind(e.cash_account_id)
    .bind(e.entry_date)
    .bind(e.amount_cents)
    .bind(e.description.trim())
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    classify(&mut tx, "cash_entry", id, e.cost_center_id, &e.tag_ids).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

async fn classify(
    conn: &mut PgConnection,
    source: &str,
    id: Uuid,
    cost_center: Option<Uuid>,
    tags: &[Uuid],
) -> Result<(), sqlx::Error> {
    if let Some(cc) = cost_center {
        sqlx::query(
            "insert into cost_center_link (source, source_id, cost_center_id) values ($1, $2, $3)",
        )
        .bind(source)
        .bind(id)
        .bind(cc)
        .execute(&mut *conn)
        .await?;
    }
    sqlx::query(
        "insert into tag_link (tag_id, source, source_id) select unnest($1::uuid[]), $2, $3 on conflict do nothing",
    )
    .bind(tags)
    .bind(source)
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ExpenseInput {
    pub cash_account_id: Uuid,
    pub organization_id: Option<Uuid>,
    /// Fornitore senza scheda.
    pub supplier: Option<String>,
    pub description: String,
    pub amount_cents: i64,
    pub paid_on: NaiveDate,
    pub cost_center_id: Option<Uuid>,
    #[serde(default)]
    pub tag_ids: Vec<Uuid>,
}

/// Una spesa pagata da un conto; il giustificativo si allega dopo. Permesso `ledger.manage`.
#[utoipa::path(post, path = "/expenses", tag = "ledger", request_body = ExpenseInput,
    security(("session" = [])), responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn expense(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(e): Json<ExpenseInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    if e.amount_cents <= 0 || e.description.trim().is_empty() {
        return Err(invalid("importo e descrizione"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into expense (cash_account_id, organization_id, supplier, description, amount_cents, paid_on, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(e.cash_account_id)
    .bind(e.organization_id)
    .bind(e.supplier.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()))
    .bind(e.description.trim())
    .bind(e.amount_cents)
    .bind(e.paid_on)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    classify(&mut tx, "expense", id, e.cost_center_id, &e.tag_ids).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct AttachmentQuery {
    pub name: String,
}

/// Allega il giustificativo di una spesa (il file nel corpo, il tipo nell'intestazione).
/// Permesso `ledger.manage`.
#[utoipa::path(put, path = "/expenses/{id}/attachment", tag = "ledger", params(("id" = Uuid, Path), AttachmentQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn attach(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Query(q): Query<AttachmentQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, AppError> {
    if body.is_empty() {
        return Err(invalid("file vuoto"));
    }
    let kind = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_owned();
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    sqlx::query(
        "insert into expense_attachment (expense_id, file_name, content_type, data) values ($1, $2, $3, $4)
         on conflict (tenant_id, expense_id)
         do update set file_name = excluded.file_name, content_type = excluded.content_type, data = excluded.data",
    )
    .bind(id)
    .bind(q.name.trim())
    .bind(kind)
    .bind(body.to_vec())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Il giustificativo di una spesa. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/expenses/{id}/attachment", tag = "ledger", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn attachment(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let (name, kind, data): (String, String, Vec<u8>) = sqlx::query_as(
        "select file_name, content_type, data from expense_attachment where expense_id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    let name = name.replace(['"', '\\', '\r', '\n'], "_");
    Ok((
        [
            (header::CONTENT_TYPE, kind),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        data,
    )
        .into_response())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Expense {
    pub id: Uuid,
    pub has_attachment: bool,
}

/// Quali spese hanno il giustificativo. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/expenses", tag = "ledger", security(("session" = [])),
    responses((status = 200, body = Vec<Expense>)))]
pub async fn expenses(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Expense>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let rows = sqlx::query_as(
        "select e.id, exists (select 1 from expense_attachment x where x.expense_id = e.id) as has_attachment
         from expense e order by e.paid_on desc",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Tag {
    pub id: Uuid,
    pub name: String,
    pub color: Option<String>,
    /// Voce del rendiconto per cassa (modello D) da proporre nell'esportazione.
    pub report_line: Option<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TagInput {
    pub name: String,
    pub color: Option<String>,
    pub report_line: Option<String>,
}

/// I tag dell'ente. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/tags", tag = "ledger", security(("session" = [])),
    responses((status = 200, body = Vec<Tag>)))]
pub async fn tags(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Tag>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let rows = sqlx::query_as(
        "select id, name, color, report_line from tag where archived_at is null order by lower(name)",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Un nuovo tag. Permesso `ledger.manage`.
#[utoipa::path(post, path = "/tags", tag = "ledger", request_body = TagInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn create_tag(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(t): Json<TagInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    if t.name.trim().is_empty() {
        return Err(invalid("nome del tag"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into tag (name, color, report_line) values ($1, $2, $3)
         on conflict (tenant_id, lower(name)) where archived_at is null do update set name = excluded.name
         returning id",
    )
    .bind(t.name.trim())
    .bind(t.color)
    .bind(t.report_line.filter(|r| !r.trim().is_empty()))
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CostCenter {
    pub id: Uuid,
    /// `section`, `event`, `project`, `fundraising`.
    pub kind: String,
    pub name: String,
    pub closed_on: Option<NaiveDate>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CostCenterInput {
    pub kind: String,
    pub name: String,
}

/// I centri di costo. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/cost-centers", tag = "ledger", security(("session" = [])),
    responses((status = 200, body = Vec<CostCenter>)))]
pub async fn cost_centers(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<CostCenter>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let rows = sqlx::query_as(
        "select id, kind, name, closed_on from cost_center order by closed_on is not null, lower(name)",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Un centro di costo (sezione, evento, progetto, raccolta fondi). Permesso `ledger.manage`.
#[utoipa::path(post, path = "/cost-centers", tag = "ledger", request_body = CostCenterInput,
    security(("session" = [])), responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn create_cost_center(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(c): Json<CostCenterInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    if !["section", "event", "project", "fundraising"].contains(&c.kind.as_str())
        || c.name.trim().is_empty()
    {
        return Err(invalid("tipo e nome del centro di costo"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    let id =
        sqlx::query_scalar("insert into cost_center (kind, name) values ($1, $2) returning id")
            .bind(&c.kind)
            .bind(c.name.trim())
            .fetch_one(&mut *tx)
            .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct MovementRef {
    pub source: String,
    pub source_id: Uuid,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ClassifyInput {
    pub movements: Vec<MovementRef>,
    /// Tag da aggiungere.
    #[serde(default)]
    pub add_tag_ids: Vec<Uuid>,
    /// Tag da togliere.
    #[serde(default)]
    pub remove_tag_ids: Vec<Uuid>,
    /// Centro di costo da assegnare; `clear_cost_center` per toglierlo.
    pub cost_center_id: Option<Uuid>,
    #[serde(default)]
    pub clear_cost_center: bool,
}

const SOURCES: &[&str] = &[
    "payment",
    "payment_fee",
    "refund",
    "compensation",
    "expense_claim",
    "expense",
    "cash_entry",
    "cash_transfer",
];

/// Tag e centro di costo su più movimenti insieme. Permesso `ledger.manage`.
#[utoipa::path(post, path = "/movements/classify", tag = "ledger", request_body = ClassifyInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn classify_many(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(c): Json<ClassifyInput>,
) -> Result<StatusCode, AppError> {
    if c.movements
        .iter()
        .any(|m| !SOURCES.contains(&m.source.as_str()))
    {
        return Err(invalid("origine del movimento"));
    }
    let sources: Vec<&str> = c.movements.iter().map(|m| m.source.as_str()).collect();
    let ids: Vec<Uuid> = c.movements.iter().map(|m| m.source_id).collect();
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LEDGER_MANAGE).await?;
    sqlx::query(
        "insert into tag_link (tag_id, source, source_id)
         select t, m.source, m.source_id from unnest($1::uuid[]) t, unnest($2::text[], $3::uuid[]) m(source, source_id)
         on conflict do nothing",
    )
    .bind(&c.add_tag_ids)
    .bind(&sources)
    .bind(&ids)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "delete from tag_link l using unnest($2::text[], $3::uuid[]) m(source, source_id)
         where l.tag_id = any($1) and l.source = m.source and l.source_id = m.source_id",
    )
    .bind(&c.remove_tag_ids)
    .bind(&sources)
    .bind(&ids)
    .execute(&mut *tx)
    .await?;
    if c.clear_cost_center || c.cost_center_id.is_some() {
        sqlx::query(
            "delete from cost_center_link l using unnest($1::text[], $2::uuid[]) m(source, source_id)
             where l.source = m.source and l.source_id = m.source_id",
        )
        .bind(&sources)
        .bind(&ids)
        .execute(&mut *tx)
        .await?;
    }
    if let Some(cc) = c.cost_center_id {
        sqlx::query(
            "insert into cost_center_link (source, source_id, cost_center_id)
             select m.source, m.source_id, $3 from unnest($1::text[], $2::uuid[]) m(source, source_id)",
        )
        .bind(&sources)
        .bind(&ids)
        .bind(cc)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
