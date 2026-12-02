//! Consegne dei beni (analisi M16): un bene singolo o pezzi di un articolo a quantità a una
//! persona o a un'organizzazione, col tipo dall'elenco `loan_kinds`, le date, la condizione e gli
//! accessori; la cauzione è un addebito con natura "deposito cauzionale" (non un'entrata); il
//! verbale si compone dal modello `verbale-consegna`. Gli avvisi elencano le consegne scadute e
//! quelle di chi ha lasciato il corso o non è più socio. Permesso `loan.manage`.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::inventory::{ensure_lists, in_list};
use crate::permissions::{LOAN_MANAGE, PERSON_READ};

fn invalid(why: impl Into<String>) -> AppError {
    AppError::AssetInvalid(why.into())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoanInput {
    pub asset_id: Option<Uuid>,
    pub asset_stock_id: Option<Uuid>,
    #[serde(default = "one")]
    pub quantity: i32,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    /// Codice dell'elenco `loan_kinds`.
    pub kind: String,
    pub enrollment_id: Option<Uuid>,
    pub starts_on: Option<NaiveDate>,
    pub due_on: Option<NaiveDate>,
    pub condition_out: Option<String>,
    #[serde(default)]
    pub accessories: Vec<String>,
    /// Cauzione da versare: diventa un addebito con natura "deposito cauzionale".
    pub deposit_cents: Option<i64>,
    pub note: Option<String>,
}

fn one() -> i32 {
    1
}

/// Consegna un bene. Un bene singolo è consegnato a una persona alla volta e solo se è
/// disponibile; un articolo a quantità solo entro i pezzi disponibili. Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans", tag = "inventory", request_body = LoanInput, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody, description = "`asset.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`asset.on_loan`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(l): Json<LoanInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LOAN_MANAGE).await?;
    let id = insert(&mut tx, &l, current.id, &current.tenant.default_locale).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

/// Registra la consegna con i controlli di disponibilità; la usano anche gli import.
pub(crate) async fn insert(
    tx: &mut sqlx::PgConnection,
    l: &LoanInput,
    account_id: Uuid,
    locale: &str,
) -> Result<Uuid, AppError> {
    if l.asset_id.is_some() == l.asset_stock_id.is_some()
        || l.person_id.is_some() == l.organization_id.is_some()
        || l.quantity < 1
        || (l.asset_id.is_some() && l.quantity != 1)
        || l.deposit_cents.is_some_and(|d| d < 0)
    {
        return Err(invalid(
            "un bene o un articolo, a una persona o a un'organizzazione",
        ));
    }
    let starts = l.starts_on.unwrap_or(crate::tenancy::today(tx).await?);
    if l.due_on.is_some_and(|d| d < starts) {
        return Err(invalid("restituzione prima della consegna"));
    }
    ensure_lists(&mut *tx, locale).await?;
    if !in_list(&mut *tx, "loan_kinds", &l.kind).await? {
        return Err(invalid("tipo di consegna fuori dall'elenco"));
    }
    // la sezione proprietaria dà l'entità che incassa la cauzione
    let (section, condition) = if let Some(asset) = l.asset_id {
        let (section, condition, status, disposed): (Uuid, String, String, bool) = sqlx::query_as(
            "select section_id, condition, status, disposed_on is not null from asset where id = $1 for update",
        )
        .bind(asset)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
        let behavior: Option<String> = sqlx::query_scalar(
            "select i.attrs ->> 'behavior' from option_item i join option_list o on o.tenant_id = i.tenant_id and o.id = i.option_list_id
             where o.code = 'asset_statuses' and i.code = $1",
        )
        .bind(&status)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
        if behavior.as_deref() == Some("on_loan") {
            return Err(AppError::AssetOnLoan);
        }
        if disposed || matches!(behavior.as_deref(), Some("repair" | "lost" | "retired")) {
            return Err(invalid("il bene non è disponibile"));
        }
        (section, Some(condition))
    } else {
        let (section, available): (Uuid, i64) = sqlx::query_as(
            "select s.section_id, s.quantity_total - coalesce((select sum(x.quantity) from asset_loan x
                        where x.asset_stock_id = s.id and x.returned_on is null), 0)
             from asset_stock s where s.id = $1 for update",
        )
        .bind(l.asset_stock_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
        if available < i64::from(l.quantity) {
            return Err(invalid(format!("ne restano {available}")));
        }
        (section, None)
    };
    let condition_out = l.condition_out.clone().or(condition);
    if let Some(c) = &condition_out
        && !in_list(&mut *tx, "asset_conditions", c).await?
    {
        return Err(invalid("condizione fuori dall'elenco"));
    }
    let deposit = match l.deposit_cents.filter(|d| *d > 0) {
        Some(amount) => {
            let person = l
                .person_id
                .ok_or_else(|| invalid("la cauzione si chiede a una persona"))?;
            let charge: Uuid = sqlx::query_scalar(
                "insert into charge (legal_entity_id, section_id, person_id, source, description, fiscal_year,
                                     list_amount_cents, revenue_nature_code, created_by_account_id)
                 select u.legal_entity_id, u.id, $2, 'loan', 'Cauzione', $3, $4, 'security_deposit', $5
                 from section u where u.id = $1 returning id",
            )
            .bind(section)
            .bind(person)
            .bind(starts.year() as i16)
            .bind(amount)
            .bind(account_id)
            .fetch_one(&mut *tx)
            .await?;
            sqlx::query("insert into installment (charge_id, seq, due_date, amount_cents) values ($1, 1, $2, $3)")
                .bind(charge)
                .bind(starts)
                .bind(amount)
                .execute(&mut *tx)
                .await?;
            Some(charge)
        }
        None => None,
    };
    let id: Uuid = sqlx::query_scalar(
        "insert into asset_loan (asset_id, asset_stock_id, quantity, person_id, organization_id, kind, enrollment_id,
                                 starts_on, due_on, condition_out, accessories, deposit_charge_id, note, by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14) returning id",
    )
    .bind(l.asset_id)
    .bind(l.asset_stock_id)
    .bind(l.quantity)
    .bind(l.person_id)
    .bind(l.organization_id)
    .bind(&l.kind)
    .bind(l.enrollment_id)
    .bind(starts)
    .bind(l.due_on)
    .bind(&condition_out)
    .bind(json!(l.accessories.iter().map(|a| a.trim()).filter(|a| !a.is_empty()).collect::<Vec<_>>()))
    .bind(deposit)
    .bind(l.note.as_deref().map(str::trim).filter(|n| !n.is_empty()))
    .bind(account_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_unique_violation() => AppError::AssetOnLoan,
        _ => e.into(),
    })?;
    if let Some(asset) = l.asset_id {
        set_status(&mut *tx, asset, "on_loan").await?;
    }
    Ok(id)
}

/// Lo stato del bene passa alla prima voce col comportamento dato, se l'elenco ne ha una.
pub(crate) async fn set_status(
    conn: &mut sqlx::PgConnection,
    asset: Uuid,
    behavior: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "update asset set status = i.code
         from option_item i join option_list o on o.tenant_id = i.tenant_id and o.id = i.option_list_id
         where asset.id = $1 and o.code = 'asset_statuses' and i.active and i.attrs ->> 'behavior' = $2
           and i.sort = (select min(j.sort) from option_item j where j.option_list_id = o.id and j.active
                         and j.attrs ->> 'behavior' = $2)",
    )
    .bind(asset)
    .bind(behavior)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoanReturnInput {
    pub returned_on: Option<NaiveDate>,
    pub condition_in: Option<String>,
    pub note: Option<String>,
    /// Accessori della consegna che non rientrano adesso: restano negli avvisi.
    #[serde(default)]
    pub missing_accessories: Vec<String>,
}

/// Restituzione: il bene torna disponibile con la condizione al rientro. La cauzione si rende
/// come gli altri incassi (rimborso o credito). Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{id}/return", tag = "inventory", params(("id" = Uuid, Path)),
    request_body = LoanReturnInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn give_back(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(r): Json<LoanReturnInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LOAN_MANAGE).await?;
    if let Some(c) = &r.condition_in
        && !in_list(&mut tx, "asset_conditions", c).await?
    {
        return Err(invalid("condizione fuori dall'elenco"));
    }
    let accessories: Vec<String> = sqlx::query_scalar::<_, sqlx::types::Json<Vec<String>>>(
        "select accessories from asset_loan where id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?
    .0;
    if let Some(odd) = r
        .missing_accessories
        .iter()
        .find(|a| !accessories.contains(a))
    {
        return Err(invalid(format!(
            "{odd} non è fra gli accessori della consegna"
        )));
    }
    let asset: Option<Option<Uuid>> = sqlx::query_scalar(
        "update asset_loan set returned_on = coalesce($2, current_date), condition_in = $3,
                note = coalesce(note || E'\\n', '') || coalesce($4, ''), accessories_missing = $5
         where id = $1 and returned_on is null and coalesce($2, current_date) >= starts_on
         returning asset_id",
    )
    .bind(id)
    .bind(r.returned_on)
    .bind(&r.condition_in)
    .bind(r.note.as_deref().map(str::trim).filter(|n| !n.is_empty()))
    .bind(json!(r.missing_accessories))
    .fetch_optional(&mut *tx)
    .await?;
    let asset = asset.ok_or(AppError::NotFound)?;
    if let Some(asset) = asset {
        set_status(&mut tx, asset, "available").await?;
        if let Some(c) = &r.condition_in {
            sqlx::query("update asset set condition = $2 where id = $1")
                .bind(asset)
                .bind(c)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AccessoriesBack {
    /// Gli accessori mancanti che sono rientrati.
    pub accessories: Vec<String>,
}

/// Rientro di accessori mancanti di una consegna già restituita, con la data nella nota.
/// Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{id}/accessories", tag = "inventory", params(("id" = Uuid, Path)),
    request_body = AccessoriesBack, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn accessories_back(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(a): Json<AccessoriesBack>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LOAN_MANAGE).await?;
    let missing: Vec<String> = sqlx::query_scalar::<_, sqlx::types::Json<Vec<String>>>(
        "select accessories_missing from asset_loan where id = $1 for update",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?
    .0;
    if a.accessories.is_empty() || a.accessories.iter().any(|x| !missing.contains(x)) {
        return Err(invalid("accessori non mancanti in questa consegna"));
    }
    let left: Vec<&String> = missing
        .iter()
        .filter(|x| !a.accessories.contains(x))
        .collect();
    let today = crate::tenancy::today(&mut tx).await?;
    sqlx::query(
        "update asset_loan set accessories_missing = $2,
                note = coalesce(note || E'\\n', '') || $3
         where id = $1",
    )
    .bind(id)
    .bind(json!(left))
    .bind(format!(
        "Rientrati il {}: {}",
        today.format("%d/%m/%Y"),
        a.accessories.join(", ")
    ))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoanHandover {
    /// Chi lo riceve adesso.
    pub person_id: Uuid,
    /// Tipo della nuova consegna; predefinito quello di prima.
    pub kind: Option<String>,
    pub enrollment_id: Option<Uuid>,
    pub due_on: Option<NaiveDate>,
    /// Condizione vista al passaggio: chiude la consegna di prima e apre la nuova.
    pub condition: Option<String>,
    pub deposit_cents: Option<i64>,
}

/// Passaggio diretto a un'altra persona (da un allievo all'altro): chiude la consegna di oggi con la
/// condizione vista e ne apre una nuova con gli stessi accessori, con i controlli di sempre. La
/// cauzione di prima resta di chi l'ha versata e si rende come gli altri incassi.
/// Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{id}/handover", tag = "inventory", params(("id" = Uuid, Path)),
    request_body = LoanHandover, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn handover(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(h): Json<LoanHandover>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LOAN_MANAGE).await?;
    let (asset, stock, quantity, holder, kind, accessories): Handed = sqlx::query_as(
        "select l.asset_id, l.asset_stock_id, l.quantity, l.person_id, l.kind, l.accessories
         from asset_loan l where l.id = $1 and l.returned_on is null for update",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    if holder == Some(h.person_id) {
        return Err(invalid("è già suo"));
    }
    let name: String =
        sqlx::query_scalar("select first_name || ' ' || last_name from person where id = $1")
            .bind(h.person_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::NotFound)?;
    if let Some(c) = &h.condition
        && !in_list(&mut tx, "asset_conditions", c).await?
    {
        return Err(invalid("condizione fuori dall'elenco"));
    }
    let today = crate::tenancy::today(&mut tx).await?;
    sqlx::query(
        "update asset_loan set returned_on = $2, condition_in = coalesce($3, condition_out),
                note = coalesce(note || E'\\n', '') || $4
         where id = $1",
    )
    .bind(id)
    .bind(today)
    .bind(&h.condition)
    .bind(format!("Passato a {name}"))
    .execute(&mut *tx)
    .await?;
    if let Some(asset) = asset {
        set_status(&mut tx, asset, "available").await?;
    }
    let new = insert(
        &mut tx,
        &LoanInput {
            asset_id: asset,
            asset_stock_id: stock,
            quantity,
            person_id: Some(h.person_id),
            organization_id: None,
            kind: h.kind.unwrap_or(kind),
            enrollment_id: h.enrollment_id,
            starts_on: Some(today),
            due_on: h.due_on,
            condition_out: h.condition,
            accessories: accessories.0,
            deposit_cents: h.deposit_cents,
            note: Some("Passaggio diretto dalla consegna precedente".into()),
        },
        current.id,
        &current.tenant.default_locale,
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::structure::Saved { id: new }),
    ))
}

/// Bene singolo o articolo, quantità, chi lo ha, tipo e accessori della consegna da passare.
type Handed = (
    Option<Uuid>,
    Option<Uuid>,
    i32,
    Option<Uuid>,
    String,
    sqlx::types::Json<Vec<String>>,
);

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoanDamage {
    /// Cosa è danneggiato o mancante.
    pub description: String,
    pub amount_cents: i64,
}

/// Addebito dei danni (o di un accessorio perso) a chi ha avuto il bene: un addebito con natura
/// «rimborso spese» nella sezione del bene, dovuto subito, e la nota sulla consegna.
/// [S] natura da far rivedere a un commercialista. Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{id}/damage", tag = "inventory", params(("id" = Uuid, Path)),
    request_body = LoanDamage, security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn damage(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(d): Json<LoanDamage>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let what = d.description.trim();
    if what.is_empty() || what.chars().count() > 200 || d.amount_cents <= 0 {
        return Err(invalid("descrizione e importo dei danni"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LOAN_MANAGE).await?;
    let (person, section, item): (Option<Uuid>, Uuid, String) = sqlx::query_as(
        "select l.person_id, coalesce(a.section_id, s.section_id), coalesce(a.code || ' ' || a.name, 'articolo')
         from asset_loan l
         left join asset a on a.tenant_id = l.tenant_id and a.id = l.asset_id
         left join asset_stock s on s.tenant_id = l.tenant_id and s.id = l.asset_stock_id
         where l.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let person = person.ok_or_else(|| invalid("i danni si addebitano a una persona"))?;
    let today = crate::tenancy::today(&mut tx).await?;
    let entity: Uuid = sqlx::query_scalar("select legal_entity_id from section where id = $1")
        .bind(section)
        .fetch_one(&mut *tx)
        .await?;
    let charge = crate::booking_shares::charge(
        &mut tx,
        "loan",
        entity,
        section,
        person,
        &format!("Danni · {item}: {what}"),
        today,
        d.amount_cents,
        "reimbursement",
        Some(current.id),
    )
    .await?;
    sqlx::query("update asset_loan set note = coalesce(note || E'\\n', '') || $2 where id = $1")
        .bind(id)
        .bind(format!(
            "Addebitati i danni il {}: {what}",
            today.format("%d/%m/%Y")
        ))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::structure::Saved { id: charge }),
    ))
}

/// Segna che la copia firmata del verbale è tornata in segreteria. Permesso `loan.manage`.
#[utoipa::path(post, path = "/asset-loans/{id}/signed", tag = "inventory", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn signed(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, LOAN_MANAGE).await?;
    let done = sqlx::query(
        "update asset_loan set signed_received_on = current_date where id = $1 and signed_received_on is null",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Loan {
    pub id: Uuid,
    pub asset_id: Option<Uuid>,
    pub asset_stock_id: Option<Uuid>,
    /// Il bene o l'articolo (con la variante).
    pub item: String,
    pub code: Option<String>,
    pub quantity: i32,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub holder_name: String,
    pub kind: String,
    pub kind_label: String,
    pub starts_on: NaiveDate,
    pub due_on: Option<NaiveDate>,
    pub returned_on: Option<NaiveDate>,
    pub condition_out: Option<String>,
    pub condition_in: Option<String>,
    #[sqlx(json)]
    pub accessories: Vec<String>,
    /// Accessori non ancora rientrati dopo la restituzione.
    #[sqlx(json)]
    pub accessories_missing: Vec<String>,
    pub deposit_cents: Option<i64>,
    /// La cauzione risulta versata.
    pub deposit_paid: bool,
    pub signed_received_on: Option<NaiveDate>,
    pub note: Option<String>,
    /// Perché è negli avvisi: `overdue`, `left_course`, `not_member`, `missing_accessories` (in
    /// lettura).
    #[sqlx(json)]
    pub alerts: Vec<String>,
}

/// Le consegne con i motivi d'avviso: scaduta; ritirato dal corso (l'iscrizione della consegna o,
/// senza, tutte le sue iscrizioni chiuse dopo la consegna); non più socio dopo la consegna.
const LOANS: &str = "select l.id, l.asset_id, l.asset_stock_id,
        coalesce(a.name, coalesce(c.name_i18n ->> $1, c.name_i18n ->> 'it') || coalesce(' ' || nullif(s.variant, ''), '')) as item,
        a.code, l.quantity, l.person_id, l.organization_id,
        coalesce(p.first_name || ' ' || p.last_name, o.name) as holder_name, l.kind,
        coalesce((select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') from option_item i
                  join option_list ol on ol.tenant_id = i.tenant_id and ol.id = i.option_list_id
                  where ol.code = 'loan_kinds' and i.code = l.kind), l.kind) as kind_label,
        l.starts_on, l.due_on, l.returned_on, l.condition_out, l.condition_in, l.accessories,
        l.accessories_missing, ch.list_amount_cents as deposit_cents,
        coalesce((select sum(pa.amount_cents) from installment it join payment_allocation pa on pa.installment_id = it.id
                  join payment py on py.id = pa.payment_id and py.status = 'succeeded'
                  where it.charge_id = ch.id), 0) >= coalesce(ch.list_amount_cents, 1) as deposit_paid,
        l.signed_received_on, l.note,
        to_jsonb(array_remove(array[
            case when l.returned_on is null and l.due_on < current_date then 'overdue' end,
            case when l.returned_on is null and l.person_id is not null and (
                     exists (select 1 from enrollment e where e.id = l.enrollment_id
                             and (e.status in ('withdrawn', 'transferred') or e.ended_on <= current_date))
                  or (l.enrollment_id is null
                      and exists (select 1 from enrollment e where e.person_id = l.person_id
                                  and (e.status = 'withdrawn' or e.ended_on is not null)
                                  and coalesce(e.ended_on, e.withdrawn_at::date) >= l.starts_on)
                      and not exists (select 1 from enrollment e where e.person_id = l.person_id
                                      and e.status in ('active', 'trial', 'suspended')
                                      and (e.ended_on is null or e.ended_on > current_date))))
                 then 'left_course' end,
            case when l.returned_on is null and l.person_id is not null
                  and exists (select 1 from membership m where m.person_id = l.person_id and m.ended_on >= l.starts_on)
                  and not exists (select 1 from membership m where m.person_id = l.person_id
                                  and (m.ended_on is null or m.ended_on > current_date))
                 then 'not_member' end,
            case when jsonb_array_length(l.accessories_missing) > 0 then 'missing_accessories' end], null)) as alerts
     from asset_loan l
     left join asset a on a.tenant_id = l.tenant_id and a.id = l.asset_id
     left join asset_stock s on s.tenant_id = l.tenant_id and s.id = l.asset_stock_id
     left join asset_category c on c.tenant_id = s.tenant_id and c.id = s.asset_category_id
     left join person p on p.tenant_id = l.tenant_id and p.id = l.person_id
     left join organization o on o.tenant_id = l.tenant_id and o.id = l.organization_id
     left join charge ch on ch.tenant_id = l.tenant_id and ch.id = l.deposit_charge_id";

#[derive(Deserialize, utoipa::IntoParams)]
pub struct LoanQuery {
    /// Solo quelle ancora fuori.
    #[serde(default)]
    pub open: bool,
    /// Solo quelle con un avviso.
    #[serde(default)]
    pub alerts: bool,
    pub person_id: Option<Uuid>,
}

/// Le consegne, con gli avvisi. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-loans", tag = "inventory", params(LoanQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Loan>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<LoanQuery>,
) -> Result<Json<Vec<Loan>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!(
        "select * from ({LOANS}) x
         where (not $2 or x.returned_on is null) and (not $3 or jsonb_array_length(x.alerts) > 0)
           and ($4::uuid is null or x.person_id = $4)
         order by x.returned_on is not null, x.starts_on desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(q.open)
    .bind(q.alerts)
    .bind(q.person_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// I beni in consegna a chi accede e ai figli. Basta l'accesso.
#[utoipa::path(get, path = "/portal/asset-loans", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<Loan>)))]
pub async fn portal(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Loan>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let family: Vec<Uuid> = crate::portal::family(&mut tx, current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    let rows = sqlx::query_as(&format!(
        "select * from ({LOANS}) x where x.person_id = any($2) and x.returned_on is null order by x.starts_on"
    ))
    .bind(&current.tenant.default_locale)
    .bind(&family)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Il verbale di consegna in PDF, dal modello `verbale-consegna`; per un minore firma il tutore
/// che lo ha in tutela. Permesso `person.read`.
#[utoipa::path(get, path = "/asset-loans/{id}/pdf", tag = "inventory", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "PDF", content_type = "application/pdf"), (status = 404, body = ErrorBody)))]
pub async fn pdf(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let loan: Loan = sqlx::query_as(&format!("{LOANS} where l.id = $2"))
        .bind(&current.tenant.default_locale)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    let (entity, serial, condition): (Uuid, Option<String>, Option<String>) = sqlx::query_as(
        "select u.legal_entity_id, a.serial_number,
                (select coalesce(i.label_i18n ->> $2, i.label_i18n ->> 'it') from option_item i
                 join option_list ol on ol.tenant_id = i.tenant_id and ol.id = i.option_list_id
                 where ol.code = 'asset_conditions' and i.code = l.condition_out)
         from asset_loan l
         left join asset a on a.tenant_id = l.tenant_id and a.id = l.asset_id
         left join asset_stock s on s.tenant_id = l.tenant_id and s.id = l.asset_stock_id
         join section u on u.tenant_id = l.tenant_id and u.id = coalesce(a.section_id, s.section_id)
         where l.id = $1",
    )
    .bind(id)
    .bind(&current.tenant.default_locale)
    .fetch_one(&mut *tx)
    .await?;
    crate::document_templates::ensure_defaults(&mut tx).await?;
    let mut data = crate::document_templates::context_for(
        &mut tx,
        &current.tenant,
        "loan",
        loan.person_id,
        Some(entity),
        &id.simple().to_string()[..12],
    )
    .await?;
    if loan.person_id.is_none() {
        data["person"] = json!({"full_name": loan.holder_name});
    }
    // un minore: firma il tutore che ne ha la tutela
    let guardian: Option<String> = sqlx::query_scalar(
        "select g.first_name || ' ' || g.last_name from person w
         join guardianship gs on gs.tenant_id = w.tenant_id and gs.ward_id = w.id and gs.valid_to is null
         join person g on g.tenant_id = gs.tenant_id and g.id = gs.guardian_id
         where w.id = $1 and w.birth_date > current_date - interval '18 years' order by gs.can_sign desc limit 1",
    )
    .bind(loan.person_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(g) = guardian {
        data["guardian"] = json!({ "full_name": g });
    }
    data["loan"] = json!({
        "starts_on": loan.starts_on.to_string(), "kind": loan.kind_label.to_lowercase(), "asset": loan.item,
        "code": loan.code, "serial": serial, "quantity": loan.quantity, "accessories": loan.accessories,
        "condition": condition, "due_on": loan.due_on.map(|d| d.to_string()), "deposit": loan.deposit_cents,
    });
    let (page, paper) = crate::layouts::render_latest(&mut tx, "verbale-consegna", &data).await?;
    tx.commit().await?;
    let bytes = crate::pdf::render(state.pdf_service.as_deref(), page, paper, false).await?;
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/pdf".to_owned(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"verbale-consegna-{}.pdf\"",
                    loan.code.unwrap_or_else(|| "articolo".into())
                ),
            ),
        ],
        bytes,
    )
        .into_response())
}
