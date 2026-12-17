//! Contabilità per cassa (analisi M12): conti di cassa e banca con saldo d'apertura, giroconti,
//! movimenti a mano, spese con giustificativo, tag e centri di costo, prima nota esportabile.
//! La prima nota si legge dalle origini (incassi con le commissioni, rimborsi, distinte dei
//! compensi e dei rimborsi spese, spese, movimenti a mano, giroconti) e un movimento va sul conto
//! su cui è arrivato (i bonifici dell'estratto conto) o su quello che dichiara il suo metodo.
//! Classificazione e voci del modello D le decide l'ente; il rendiconto che ne esce
//! (`actions::cash_statement`) lo verifica il commercialista [S].

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::db::{self, col, values};
use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;
use crate::support::time::to_naive;
use crate::tabular::{Cell, FileFormat, Table};

pub(crate) fn invalid(why: impl Into<String>) -> AppError {
    AppError::LedgerInvalid(why.into())
}

/// Ogni movimento della prima nota, prima dei filtri. `$1` è la lingua.
pub(crate) const MOVEMENTS: &str = "with mv as (
    select 'payment' as source, p.id as source_id, p.legal_entity_id, p.received_on as day, p.method,
           p.amount_cents, false as transfer, p.cash_account_id as account_id, p.id as payment_id,
           coalesce(pp.first_name || ' ' || pp.last_name, po.name) as counterpart,
           coalesce(p.note, '') as description, null::text as section_name, p.payer_person_id as person_id,
           coalesce(p.payer_person_id, p.payer_organization_id) as party_id
    from payment p
    left join person pp on pp.tenant_id = p.tenant_id and pp.id = p.payer_person_id
    left join organization po on po.tenant_id = p.tenant_id and po.id = p.payer_organization_id
    where p.status = 'succeeded' and p.method <> 'credit'
    union all
    select 'payment_fee', p.id, p.legal_entity_id, p.received_on, p.method, -p.fee_cents, false, p.cash_account_id, p.id,
           null, '', null, null, null
    from payment p where p.status = 'succeeded' and p.fee_cents > 0 and p.method <> 'credit'
    union all
    select 'refund', r.id, p.legal_entity_id, r.refunded_on,
           case r.method when 'provider' then p.method else r.method end, -r.amount_cents, false, null, p.id,
           coalesce(pp.first_name || ' ' || pp.last_name, po.name), r.reason, null, p.payer_person_id,
           coalesce(p.payer_person_id, p.payer_organization_id)
    from refund r join payment p on p.tenant_id = r.tenant_id and p.id = r.payment_id
    left join person pp on pp.tenant_id = p.tenant_id and pp.id = p.payer_person_id
    left join organization po on po.tenant_id = p.tenant_id and po.id = p.payer_organization_id
    where r.method <> 'credit'
    union all
    select 'compensation', c.id, b.legal_entity_id, b.execution_date, 'bank_transfer', -c.amount_cents, false, null, null,
           cp.first_name || ' ' || cp.last_name,
           'compenso ' || to_char(c.period_start, 'DD/MM/YYYY') || ' – ' || to_char(c.period_end, 'DD/MM/YYYY'),
           coalesce(u.name_i18n ->> $1, u.name_i18n ->> 'it'), g.person_id, g.person_id
    from compensation c
    join payout_batch b on b.tenant_id = c.tenant_id and b.id = c.payout_batch_id
    join engagement g on g.tenant_id = c.tenant_id and g.id = c.engagement_id
    join person cp on cp.tenant_id = g.tenant_id and cp.id = g.person_id
    join section u on u.tenant_id = g.tenant_id and u.id = g.section_id
    where c.amount_cents > 0
    union all
    select 'expense_claim', x.id, x.legal_entity_id, b.execution_date, 'bank_transfer', -x.amount_cents, false, null, null,
           xp.first_name || ' ' || xp.last_name, 'rimborso spese: ' || x.description, null, x.person_id, x.person_id
    from expense_claim x
    join payout_batch b on b.tenant_id = x.tenant_id and b.id = x.payout_batch_id
    join person xp on xp.tenant_id = x.tenant_id and xp.id = x.person_id
    union all
    select 'expense', e.id, a.legal_entity_id, e.paid_on, null, -e.amount_cents, false, e.cash_account_id, null,
           coalesce(o.display_name, e.supplier), e.description, null, null, e.party_id
    from expense e join cash_account a on a.tenant_id = e.tenant_id and a.id = e.cash_account_id
    left join party o on o.tenant_id = e.tenant_id and o.id = e.party_id
    union all
    select 'cash_entry', n.id, a.legal_entity_id, n.entry_date, null, n.amount_cents, false, n.cash_account_id, null,
           null, n.description, null, null, null
    from cash_entry n join cash_account a on a.tenant_id = n.tenant_id and a.id = n.cash_account_id
    union all
    select 'cash_transfer', t.id, a.legal_entity_id, t.transferred_on, null, -t.amount_cents, true, t.from_cash_account_id, null,
           d.name, coalesce(t.note, ''), null, null, null
    from cash_transfer t
    join cash_account a on a.tenant_id = t.tenant_id and a.id = t.from_cash_account_id
    join cash_account d on d.tenant_id = t.tenant_id and d.id = t.to_cash_account_id
    union all
    select 'cash_transfer', t.id, d.legal_entity_id, t.transferred_on, null, t.amount_cents, true, t.to_cash_account_id, null,
           a.name, coalesce(t.note, ''), null, null, null
    from cash_transfer t
    join cash_account a on a.tenant_id = t.tenant_id and a.id = t.from_cash_account_id
    join cash_account d on d.tenant_id = t.tenant_id and d.id = t.to_cash_account_id

)
select m.source, m.source_id, m.legal_entity_id, ca.id as cash_account_id, ca.name as cash_account_name, m.day, m.method,
       m.amount_cents, m.transfer, m.counterpart, m.person_id, m.party_id, m.description,
       pn.nature, coalesce(m.section_name, pn.sections) as sections,
       cc.id as cost_center_id, cc.name as cost_center_name,
       coalesce(tg.tags, '{}') as tags, coalesce(tg.tag_ids, '{}') as tag_ids, tg.report_lines,
       pn.category_codes
from mv m
left join lateral (
    select a.id, a.name from cash_account a
    where a.id = m.account_id
       or (m.account_id is null and a.legal_entity_id = m.legal_entity_id and a.methods @> jsonb_build_array(m.method::text))
    order by a.id = m.account_id desc, a.active desc, a.id limit 1) ca on true
left join lateral (
    select string_agg(distinct coalesce(n.name_i18n ->> $1, n.name_i18n ->> 'it'), ', ') as nature,
           string_agg(distinct coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it'), ', ') as sections,
           array_agg(distinct rc.code) filter (where rc.code is not null) as category_codes
    from payment_allocation pa
    join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
    join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
    left join revenue_category rc on rc.tenant_id = c.tenant_id and rc.id = c.revenue_category_id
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
    /// Il soggetto dietro il movimento (persona od organizzazione), per filtrare.
    pub party_id: Option<Uuid>,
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

#[laravel::query]
#[derive(Default, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MovementQuery {
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
    #[param(nullable)]
    pub legal_entity_id: Option<Uuid>,
    #[param(nullable)]
    pub cash_account_id: Option<Uuid>,
    #[param(nullable)]
    pub tag_id: Option<Uuid>,
    #[param(nullable)]
    pub cost_center_id: Option<Uuid>,
    /// Solo un tipo di movimento (`payment`, `expense`…, come `Movement.source`).
    #[param(nullable)]
    pub source: Option<String>,
    /// Testo cercato in controparte e descrizione.
    #[param(nullable)]
    pub q: Option<String>,
    /// Solo un metodo di pagamento (`cash`, `pos`…).
    #[param(nullable)]
    pub method: Option<String>,
    /// Solo il movimento con questo id d'origine (con `source`, per aprirne il dettaglio).
    #[param(nullable)]
    pub source_id: Option<Uuid>,
    /// `in` entrate, `out` uscite, `transfer` giroconti.
    #[param(nullable)]
    pub direction: Option<String>,
    /// Solo i movimenti di questo soggetto (persona od organizzazione).
    #[param(nullable)]
    pub party_id: Option<Uuid>,
    /// Solo gli incassi di addebiti con questa voce d'entrata (`RevenueCategory.code`).
    #[param(nullable)]
    pub category: Option<String>,
    /// Importo minimo in centesimi, entrate e uscite insieme (valore assoluto).
    #[param(nullable)]
    pub amount_min: Option<i64>,
    /// Importo massimo in centesimi (valore assoluto).
    #[param(nullable)]
    pub amount_max: Option<i64>,
    /// Abbinati (o no) a una riga dell'estratto conto.
    #[param(nullable)]
    pub matched: Option<bool>,
    /// Incassi con (o senza) ricevuta o fattura.
    #[param(nullable)]
    pub has_document: Option<bool>,
    /// Filtri chiesti vuoti, coi nomi separati da virgola: `cash_account_id`, `tag_id`, `cost_center_id`,
    /// `method`, `party_id`, `category`.
    #[param(nullable)]
    pub empty: Option<String>,
    /// `date` (predefinito), `subject`, `description`, `account`, `amount` (in valore assoluto);
    /// `-` davanti per l'ordine inverso.
    #[param(nullable)]
    pub sort: Option<String>,
    /// `csv`, `xlsx` o `pdf`; senza, JSON.
    #[param(nullable, value_type = Option<String>)]
    pub format: Option<FileFormat>,
}

/// L'`order by` di un elenco da `?sort=` (`campo` o `-campo`) fra quelli ammessi, con `tie` in
/// fondo per un ordine stabile. Un ordine che non c'è è un 400, come ogni valore che non si legge.
pub(crate) fn order_by(
    sort: Option<&str>,
    default: &str,
    allowed: &[(&str, &str)],
    tie: &str,
) -> laravel::Result<String> {
    let sort = sort.filter(|s| !s.is_empty()).unwrap_or(default);
    let (name, dir) = match sort.strip_prefix('-') {
        Some(name) => (name, "desc"),
        None => (sort, "asc"),
    };
    let expr = allowed
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, e)| *e)
        .ok_or_else(|| {
            laravel::abort_with(axum::http::StatusCode::BAD_REQUEST, "request.invalid")
        })?;
    Ok(format!("{expr} {dir} nulls last, {tie}"))
}

/// Un valore fuori dall'elenco ammesso è un 400, come quelli che non si leggono.
pub(crate) fn one_of(value: Option<&str>, allowed: &[&str]) -> laravel::Result<()> {
    match value {
        Some(v) if !v.is_empty() && !allowed.contains(&v) => Err(laravel::abort_with(
            axum::http::StatusCode::BAD_REQUEST,
            "request.invalid",
        )),
        _ => Ok(()),
    }
}

/// Le origini dei movimenti, come `Movement.source`.
pub(crate) const SOURCES: &[&str] = &[
    "payment",
    "payment_fee",
    "refund",
    "compensation",
    "expense_claim",
    "expense",
    "cash_entry",
    "cash_transfer",
];

/// I filtri di `MovementQuery` sulle righe di `MOVEMENTS`, coi parametri da `$2` a `$19`.
const MOVEMENT_FILTERS: &str =
    "where m.day >= coalesce($2, '-infinity'::date) and m.day <= coalesce($3, 'infinity'::date)
   and ($4::uuid is null or m.legal_entity_id = $4)
   and ($5::uuid is null or ca.id = $5)
   and ($6::uuid is null or $6 = any(tg.tag_ids))
   and ($7::uuid is null or cc.id = $7)
   and ($8::text is null or m.source = $8)
   and concat_ws(' ', m.counterpart, m.description) ilike all($9::text[])
   and ($10::text is null or m.method = $10)
   and ($11::uuid is null or m.source_id = $11)
   and ($12::text is null or case $12 when 'transfer' then m.transfer
                                      when 'in' then not m.transfer and m.amount_cents > 0
                                      else not m.transfer and m.amount_cents < 0 end)
   and ($13::uuid is null or m.party_id = $13)
   and ($14::text is null or $14 = any(pn.category_codes))
   and ($15::bigint is null or abs(m.amount_cents) >= $15)
   and ($16::bigint is null or abs(m.amount_cents) <= $16)
   and ($17::bool is null or $17 = exists (
         select 1 from bank_transaction b
         where (m.source = 'payment' and b.payment_id = m.source_id)
            or (m.source = 'expense' and b.expense_id = m.source_id)
            or (m.source = 'cash_entry' and b.cash_entry_id = m.source_id)
            or (m.source = 'cash_transfer' and b.cash_transfer_id = m.source_id)))
   and ($18::bool is null or $18 = (m.source = 'payment' and exists (
         select 1 from fiscal_document d
         where d.payment_id = m.source_id and d.kind <> 'credit_note')))
   and ('cash_account_id' <> all($19::text[]) or ca.id is null)
   and ('tag_id' <> all($19) or coalesce(cardinality(tg.tag_ids), 0) = 0)
   and ('cost_center_id' <> all($19) or cc.id is null)
   and ('method' <> all($19) or m.method is null)
   and ('party_id' <> all($19) or m.party_id is null)
   and ('category' <> all($19) or coalesce(cardinality(pn.category_codes), 0) = 0)";

/// I filtri della prima nota che si possono chiedere vuoti.
pub(crate) const EMPTY_FILTERS: &[&str] = &[
    "cash_account_id",
    "tag_id",
    "cost_center_id",
    "method",
    "party_id",
    "category",
];

/// La query `outer` sui movimenti filtrati, che le arrivano come CTE `f` (colonne di `Movement`),
/// coi valori dei filtri già legati; `outer` continua da `$20`.
pub(crate) fn filtered(
    locale: &str,
    q: &MovementQuery,
    outer: &str,
) -> laravel::Result<crate::sql::Query> {
    one_of(q.direction.as_deref(), &["in", "out", "transfer"])?;
    one_of(q.source.as_deref(), SOURCES)?;
    let empty = crate::pagination::empty_filters(q.empty.as_deref(), EMPTY_FILTERS)?;
    // SQL: CTE di tutte le origini dei movimenti, coi filtri sugli array dei tag; `outer` è un
    // testo fisso del codice
    Ok(crate::sql::query_built(&format!(
        "with f as ({MOVEMENTS} {MOVEMENT_FILTERS}) {outer}"
    ))
    .bind(locale)
    .bind(q.from.map(to_naive))
    .bind(q.to.map(to_naive))
    .bind(q.legal_entity_id)
    .bind(q.cash_account_id)
    .bind(q.tag_id)
    .bind(q.cost_center_id)
    .bind(q.source.as_deref().filter(|s| !s.is_empty()))
    .bind(crate::actions::persons::search_words(q.q.as_deref()))
    .bind(q.method.as_deref().filter(|m| !m.is_empty()))
    .bind(q.source_id)
    .bind(q.direction.as_deref().filter(|d| !d.is_empty()))
    .bind(q.party_id)
    .bind(q.category.as_deref().filter(|c| !c.is_empty()))
    .bind(q.amount_min)
    .bind(q.amount_max)
    .bind(q.matched)
    .bind(q.has_document)
    .bind(empty))
}

/// L'ordine dei movimenti filtrati (`f`) da `?sort=`.
fn movement_order(q: &MovementQuery) -> laravel::Result<String> {
    order_by(
        q.sort.as_deref(),
        "date",
        &[
            ("date", "f.day"),
            ("subject", "lower(f.counterpart)"),
            ("description", "lower(f.description)"),
            ("account", "lower(f.cash_account_name)"),
            // come il filtro: l'importo in valore assoluto, entrate e uscite insieme
            ("amount", "abs(f.amount_cents)"),
        ],
        "f.day, f.source, f.source_id, f.amount_cents",
    )
}

pub(crate) async fn movements_of(
    locale: &str,
    q: &MovementQuery,
) -> laravel::Result<Vec<Movement>> {
    let order = movement_order(q)?;
    filtered(locale, q, &format!("select f.* from f order by {order}"))?
        .all()
        .await
}

/// I conti con l'apertura in vigore e il saldo alla fine del giorno (apertura più i movimenti da
/// allora), e quanti movimenti fino a quel giorno non finiscono su nessun conto.
pub(crate) async fn balances(
    locale: &str,
    on: NaiveDate,
) -> laravel::Result<(Vec<(super::data::cash_accounts::AccountRow, i64)>, i64)> {
    let rows = super::data::cash_accounts::list(on).await?;
    let moves = movements_of(
        locale,
        &MovementQuery {
            to: Some(crate::support::time::from_naive(on)),
            ..Default::default()
        },
    )
    .await?;
    let unassigned = moves.iter().filter(|m| m.cash_account_id.is_none()).count() as i64;
    let rows = rows
        .into_iter()
        .map(|row| {
            let (id, opening_on, opening) = (row.0, row.6, row.7.unwrap_or(0));
            let moved: i64 = moves
                .iter()
                .filter(|m| m.cash_account_id == Some(id) && opening_on.is_none_or(|o| m.day >= o))
                .map(|m| m.amount_cents)
                .sum();
            (row, opening + moved)
        })
        .collect();
    Ok((rows, unassigned))
}

/// Un soggetto dei movimenti filtrati, per il filtro «Soggetto».
#[derive(Serialize, utoipa::ToSchema)]
pub struct MovementSubject {
    pub id: Uuid,
    pub name: String,
}

/// Una pagina della prima nota, con i totali e i soggetti di tutti i movimenti filtrati.
#[derive(Serialize, utoipa::ToSchema)]
pub struct MovementPage {
    pub items: Vec<Movement>,
    /// Movimenti in tutto, con i filtri applicati (le due righe di un giroconto contano due).
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Entrate di tutti i filtrati, giroconti esclusi.
    pub in_cents: i64,
    /// Uscite di tutti i filtrati (positive), giroconti esclusi.
    pub out_cents: i64,
    /// Chi ha pagato o ricevuto nei movimenti filtrati, per nome.
    pub subjects: Vec<MovementSubject>,
}

/// La prima nota a pagine: conteggio, totali e soggetti su tutti i filtrati, le righe solo della pagina.
pub(crate) async fn movements_page(
    locale: &str,
    q: &MovementQuery,
    page: &crate::pagination::PageQuery,
) -> laravel::Result<MovementPage> {
    let order = movement_order(q)?;
    // SQL: somme filtrate e soggetti distinti (per nome, poi id) in array paralleli
    let (total, in_cents, out_cents, ids, names): (i64, i64, i64, Vec<Uuid>, Vec<String>) =
        filtered(
            locale,
            q,
            "select count(*),
                    coalesce(sum(f.amount_cents) filter (where not f.transfer and f.amount_cents > 0), 0)::bigint,
                    coalesce(-sum(f.amount_cents) filter (where not f.transfer and f.amount_cents < 0), 0)::bigint,
                    (select coalesce(array_agg(s.party_id order by lower(s.counterpart), s.party_id), '{}')
                     from (select distinct on (party_id) party_id, counterpart from f
                           where party_id is not null and counterpart is not null
                           order by party_id, counterpart) s),
                    (select coalesce(array_agg(s.counterpart order by lower(s.counterpart), s.party_id), '{}')
                     from (select distinct on (party_id) party_id, counterpart from f
                           where party_id is not null and counterpart is not null
                           order by party_id, counterpart) s)
             from f",
        )?
        .one()
        .await?;
    let items = filtered(
        locale,
        q,
        &format!("select f.* from f order by {order} limit $20 offset $21"),
    )?
    .bind(page.limit())
    .bind(page.offset())
    .all()
    .await?;
    Ok(MovementPage {
        items,
        total,
        page: page.page(),
        per_page: page.per_page(),
        in_cents,
        out_cents,
        subjects: ids
            .into_iter()
            .zip(names)
            .map(|(id, name)| MovementSubject { id, name })
            .collect(),
    })
}

/// Il metodo di pagamento come si legge nel file.
fn method_label(code: &str) -> String {
    match code {
        "cash" => "Contanti",
        "bank_transfer" => "Bonifico",
        "pos" => "POS",
        "card" => "Carta online",
        "paypal" => "PayPal",
        "check" => "Assegno",
        "voucher" => "Voucher",
        "sepa_debit" => "Addebito SEPA",
        "other" => "Altro",
        other => other,
    }
    .to_owned()
}

/// Le intestazioni della tabella della prima nota.
pub(crate) const MOVEMENT_HEADERS: [&str; 14] = [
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
];

/// La tabella della prima nota coi filtri dati, senza permessi né transazione.
pub(crate) async fn movements_table(locale: &str, q: &MovementQuery) -> Result<Table, AppError> {
    let rows = movements_of(locale, q).await?;
    let money = |cents: i64| {
        if cents == 0 {
            Cell::Empty
        } else {
            Cell::Money(cents)
        }
    };
    Ok(Table {
        name: "prima-nota".into(),
        headers: MOVEMENT_HEADERS.map(String::from).to_vec(),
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

pub(crate) async fn classify(
    source: &str,
    id: Uuid,
    cost_center: Option<Uuid>,
    tags: &[Uuid],
) -> laravel::Result<()> {
    if let Some(cc) = cost_center {
        db::table("cost_center_link")
            .insert(values! { source: source, source_id: id, cost_center_id: cc })
            .await?;
    }
    let links: Vec<_> = tags
        .iter()
        .map(|tag| values! { tag_id: *tag, source: source, source_id: id })
        .collect();
    if !links.is_empty() {
        db::table("tag_link").insert_or_ignore(links).await?;
    }
    Ok(())
}

/// Toglie tag e centro di costo di un movimento, prima di riclassificarlo o di toglierlo.
pub(crate) async fn unclassify(source: &str, id: Uuid) -> laravel::Result<()> {
    for table in ["cost_center_link", "tag_link"] {
        db::table(table)
            .filter(col("source").eq(source) & col("source_id").eq(id))
            .delete()
            .await?;
    }
    Ok(())
}
