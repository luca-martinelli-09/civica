//! Pagamenti online con provider modulari (analisi M7). L'incasso nasce "in attesa", già ripartito
//! sulle rate (così non si paga due volte la stessa rata), e l'esito arriva dal webhook del
//! provider. Ogni evento si elabora una volta sola (`platform.webhook_event`) e uno stato finale
//! non torna indietro: eventi ripetuti o fuori ordine non creano doppi incassi. Le commissioni del
//! provider si registrano a parte sull'incasso.
//!
//! Il provider finto (`fake`), per sviluppo e test, è attivo solo con `FAKE_PAYMENTS=true`; Stripe
//! Connect (`stripe.rs`) usa lo stesso percorso quando l'entità ha collegato il suo account.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::PAYMENT_RECORD;
use crate::tenancy::{Tenant, begin};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CheckoutInput {
    pub payer_person_id: Uuid,
    pub installment_ids: Vec<Uuid>,
    /// `stripe`, `fake` (sviluppo) o `auto`: Stripe se l'entità ha un account attivo, altrimenti
    /// il provider finto se è acceso.
    pub provider: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Checkout {
    pub payment_id: Uuid,
    pub provider_ref: String,
    /// Pagina del provider dove chi paga completa il pagamento.
    pub checkout_url: String,
    pub amount_cents: i64,
}

/// Avvia un pagamento online del residuo delle rate scelte. Permesso `payment.record`.
#[utoipa::path(post, path = "/payments/online", tag = "money", request_body = CheckoutInput,
    security(("session" = [])),
    responses((status = 201, body = Checkout), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)")))]
pub async fn checkout(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Json(c): Json<CheckoutInput>,
) -> Result<(StatusCode, Json<Checkout>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let out = start(
        &state,
        &mut tx,
        current.tenant.id,
        Some(current.id),
        c.payer_person_id,
        &c.installment_ids,
        &c.provider,
        &origin,
        crate::stripe::longest_expiry(),
    )
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}

/// Avvia il pagamento online del residuo delle rate, nella transazione del chiamante: dallo
/// sportello o dal portale.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn start(
    state: &AppState,
    tx: &mut sqlx::PgConnection,
    tenant: Uuid,
    // chi avvia il pagamento; nessuno per chi compra senza account
    by_account: Option<Uuid>,
    payer: Uuid,
    installment_ids: &[Uuid],
    provider_choice: &str,
    origin: &str,
    // fino a quando si può pagare (la Checkout Session scade allora)
    expires: DateTime<Utc>,
) -> Result<Checkout, AppError> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    match provider_choice {
        "fake" if state.fake_payments => {}
        "fake" => return Err(invalid("provider finto spento")),
        "stripe" if state.stripe.is_some() => {}
        "auto" => {}
        _ => return Err(invalid("provider non collegato")),
    }
    if installment_ids.is_empty() {
        return Err(invalid("rate"));
    }
    let open: Vec<(Uuid, i64, Uuid)> = sqlx::query_as(
        "select i.id,
                i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                           join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                           where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint,
                c.legal_entity_id
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where i.id = any($1) and i.cancelled_at is null and c.cancelled_at is null
         order by i.due_date for update of i",
    )
    .bind(installment_ids)
    .fetch_all(&mut *tx)
    .await?;
    if open.len() != installment_ids.len() || open.iter().any(|o| o.2 != open[0].2) {
        return Err(invalid("rate annullate, sconosciute o di entità diverse"));
    }
    let amount: i64 = open.iter().map(|o| o.1).sum();
    if amount <= 0 {
        return Err(invalid("niente da pagare"));
    }
    let id = Uuid::new_v4();
    let account = match state.stripe {
        Some(_) if provider_choice != "fake" => {
            let ready = crate::stripe::ready_account(&mut *tx, tenant, open[0].2).await;
            match ready {
                Err(_) if provider_choice == "auto" => None,
                other => Some(other?),
            }
        }
        _ => None,
    };
    let provider = match &account {
        Some(_) => "stripe",
        None if state.fake_payments => "fake",
        None => return Err(invalid("l'entità non ha un account Stripe attivo")),
    };
    let (reference, checkout_url) = match (account, state.stripe.as_deref()) {
        (Some(account), Some(stripe)) => {
            crate::stripe::checkout_session(stripe, &account, tenant, id, amount, origin, expires)
                .await?
        }
        _ => {
            let reference = format!("fake_{}", Uuid::new_v4().simple());
            let url = format!("{origin}/pagamento-finto/{reference}");
            (reference, url)
        }
    };
    sqlx::query(
        "insert into payment (id, legal_entity_id, payer_person_id, method, amount_cents, status, provider, provider_ref,
                              recorded_by_account_id)
         values ($7, $1, $2, 'card', $3, 'pending', $4, $5, $6)",
    )
    .bind(open[0].2)
    .bind(payer)
    .bind(amount)
    .bind(provider)
    .bind(&reference)
    .bind(by_account)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    for (installment, due, _) in open.iter().filter(|o| o.1 > 0) {
        sqlx::query("insert into payment_allocation (payment_id, installment_id, amount_cents) values ($1, $2, $3)")
            .bind(id)
            .bind(installment)
            .bind(due)
            .execute(&mut *tx)
            .await?;
    }
    Ok(Checkout {
        payment_id: id,
        checkout_url,
        provider_ref: reference,
        amount_cents: amount,
    })
}

/// Evento del provider finto, nella forma di quelli veri.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct FakeEvent {
    /// Identificativo dell'evento: lo stesso evento due volte conta una.
    pub event_id: String,
    pub provider_ref: String,
    /// `payment.succeeded` o `payment.failed`.
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub fee_cents: i64,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct WebhookOutcome {
    /// `applied`, `duplicate` (evento già visto), `ignored` (incasso già concluso o sconosciuto).
    pub result: String,
}

/// Webhook del provider finto: nessun accesso, ma solo con `FAKE_PAYMENTS=true`.
#[utoipa::path(post, path = "/webhooks/fake", tag = "public", request_body = FakeEvent,
    responses((status = 200, body = WebhookOutcome), (status = 404, body = ErrorBody, description = "provider finto spento")))]
pub async fn fake_webhook(
    State(state): State<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Json(e): Json<FakeEvent>,
) -> Result<Json<WebhookOutcome>, AppError> {
    if !state.fake_payments {
        return Err(AppError::NotFound);
    }
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let event = Event {
        provider: "fake",
        event_id: &e.event_id,
        provider_ref: &e.provider_ref,
        kind: &e.kind,
        created_at: e.created_at,
        fee_cents: e.fee_cents,
    };
    let result = apply_event(&state.pool, &tenant, &event, &origin).await?;
    Ok(Json(WebhookOutcome {
        result: result.into(),
    }))
}

/// Esito di un pagamento come lo manda un provider.
pub(crate) struct Event<'a> {
    pub provider: &'static str,
    pub event_id: &'a str,
    pub provider_ref: &'a str,
    /// `payment.succeeded`, `payment.failed` o `payment.cancelled` (sessione scaduta).
    pub kind: &'a str,
    pub created_at: DateTime<Utc>,
    pub fee_cents: i64,
}

/// Applica l'esito a un incasso online in attesa (o annullato per scadenza, se `late`).
async fn apply_outcome(
    tx: &mut PgConnection,
    tenant: &Tenant,
    e: &Event<'_>,
    origin: &str,
    id: Uuid,
    amount: i64,
    late: bool,
) -> Result<&'static str, AppError> {
    match e.kind {
        "payment.succeeded" => {
            if late {
                // le rate che nel frattempo un altro incasso ha coperto restano sue: questa parte
                // dell'importo resta libera, da rimborsare o tenere a credito
                sqlx::query(
                    "delete from payment_allocation pa
                     using installment i
                     where pa.payment_id = $1 and i.tenant_id = pa.tenant_id and i.id = pa.installment_id
                       and (i.cancelled_at is not null
                            or pa.amount_cents > i.amount_cents - (
                                select coalesce(sum(o.amount_cents), 0) from payment_allocation o
                                join payment p on p.tenant_id = o.tenant_id and p.id = o.payment_id
                                where o.installment_id = i.id and o.payment_id <> $1
                                  and p.status not in ('failed', 'cancelled')))",
                )
                .bind(id)
                .execute(&mut *tx)
                .await?;
            }
            sqlx::query(
                "update payment set status = 'succeeded', received_on = ($2 at time zone 'Europe/Rome')::date,
                        fee_cents = $3 where id = $1",
            )
            .bind(id)
            .bind(e.created_at)
            .bind(e.fee_cents.clamp(0, amount))
            .execute(&mut *tx)
            .await?;
            // la ricevuta usa il modello dell'ente: se non si emette, l'incasso resta registrato
            // e la ricevuta si emette dopo dalla scheda dell'incasso
            let mut receipt: sqlx::Transaction<'_, sqlx::Postgres> =
                sqlx::Connection::begin(&mut *tx).await?;
            match crate::receipts::issue(&mut receipt, tenant, id, origin).await {
                Ok(_) => receipt.commit().await?,
                Err(err) => {
                    receipt.rollback().await?;
                    tracing::error!(payment = %id, error = %err, "ricevuta dell'incasso online non emessa");
                }
            }
            crate::booking_flow::confirm_paid(&mut *tx, id).await?;
            crate::membership_fees::confirm_paid(&mut *tx, id).await?;
            Ok("applied")
        }
        // le ripartizioni di un incasso fallito o scaduto non contano più: le rate tornano da pagare
        "payment.failed" | "payment.cancelled" => {
            sqlx::query("update payment set status = $2 where id = $1")
                .bind(id)
                .bind(if e.kind == "payment.failed" {
                    "failed"
                } else {
                    "cancelled"
                })
                .execute(&mut *tx)
                .await?;
            Ok("applied")
        }
        _ => Ok("ignored"),
    }
}

/// Applica un evento una volta sola: `applied`, `duplicate` (già visto) o `ignored` (incasso
/// già concluso o sconosciuto).
pub(crate) async fn apply_event(
    pool: &sqlx::PgPool,
    tenant: &Tenant,
    e: &Event<'_>,
    origin: &str,
) -> Result<&'static str, AppError> {
    let mut tx = begin(pool, tenant.id).await?;
    let fresh: Option<String> = sqlx::query_scalar(
        "insert into platform.webhook_event (provider, event_id) values ($1, $2)
         on conflict do nothing returning event_id",
    )
    .bind(e.provider)
    .bind(e.event_id)
    .fetch_optional(&mut *tx)
    .await?;
    if fresh.is_none() {
        return Ok("duplicate");
    }
    let payment: Option<(Uuid, String, i64, bool)> = sqlx::query_as(
        "select id, status, amount_cents, voided_at is not null from payment
         where provider = $1 and provider_ref = $2 for update",
    )
    .bind(e.provider)
    .bind(e.provider_ref)
    .fetch_optional(&mut *tx)
    .await?;
    let result = match payment {
        Some((id, status, amount, voided)) => {
            // Un successo dopo l'annullo per scadenza (SEPA e Klarna arrivano dopo giorni, o il
            // webhook è rimasto fermo): i soldi sono arrivati, quindi l'incasso vale.
            let late = status == "cancelled" && !voided && e.kind == "payment.succeeded";
            if status != "pending" && !late {
                // un incasso concluso non cambia più: l'evento è vecchio o ripetuto con un altro id
                "ignored"
            } else {
                apply_outcome(&mut tx, tenant, e, origin, id, amount, late).await?
            }
        }
        None => "ignored",
    };
    sqlx::query("update platform.webhook_event set processed_at = now() where provider = $1 and event_id = $2")
        .bind(e.provider)
        .bind(e.event_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(result)
}

/// Lo stato di un pagamento come lo vede il provider.
pub enum Outcome {
    Pending,
    Succeeded {
        fee_cents: i64,
    },
    Failed,
    /// La sessione di pagamento è scaduta senza pagare.
    Cancelled,
}

pub type OutcomeFuture = std::pin::Pin<Box<dyn Future<Output = Result<Outcome, String>> + Send>>;

/// Un provider di pagamento online. Il suo nome è quello salvato sull'incasso (`payment.provider`,
/// con `provider_ref`): così si sa sempre con quale piattaforma si è incassato o si aspetta
/// l'esito. Oltre al webhook, ogni provider sa dire lo stato di un suo pagamento: serve quando il
/// webhook non arriva.
pub trait PaymentProvider: Send + Sync {
    fn name(&self) -> &'static str;
    /// Stato del pagamento `reference`; `account` è l'account dell'entità presso il provider.
    fn status(&self, reference: String, account: Option<String>) -> OutcomeFuture;
}

/// L'indirizzo dell'ente per i link nelle ricevute degli esiti che non arrivano da una pagina.
// shortcut: la ricevuta punta al sottodominio dell'ente, senza porta; i domini propri arrivano dopo
pub(crate) fn site_origin(tenant: &Tenant, base_domain: &str, secure: bool) -> String {
    let scheme = if secure { "https" } else { "http" };
    format!("{scheme}://{}.{base_domain}", tenant.slug)
}

/// Un incasso è «in attesa» almeno così prima di chiederlo al provider: l'esito di solito arriva
/// prima col webhook.
const POLL_AFTER: &str = "2 minutes";

/// Chiede ai provider lo stato degli incassi online ancora in attesa e applica gli esiti come se
/// fossero arrivati dal webhook, una volta sola: se poi arriva anche il webhook, trova l'incasso
/// concluso e si ignora (e viceversa). Restituisce gli esiti applicati.
pub async fn poll_pending(
    pool: &PgPool,
    providers: &[std::sync::Arc<dyn PaymentProvider>],
    base_domain: &str,
    secure: bool,
) -> Result<u64, AppError> {
    if providers.is_empty() {
        return Ok(0);
    }
    let names: Vec<&str> = providers.iter().map(|p| p.name()).collect();
    let tenants: Vec<Uuid> =
        sqlx::query_scalar("select id from platform.tenant where status = 'active'")
            .fetch_all(pool)
            .await?;
    let mut applied = 0;
    for id in tenants {
        let Some(tenant) = crate::tenancy::by_id(pool, id).await? else {
            continue;
        };
        let mut tx = begin(pool, id).await?;
        // shortcut: l'account presso il provider si legge dagli account Stripe; un altro provider
        // con account per entità avrà la sua tabella
        let pending: Vec<(String, String, Option<String>)> = sqlx::query_as(&format!(
            "select p.provider, p.provider_ref,
                    (select a.account_id from platform.stripe_account a
                     where a.tenant_id = p.tenant_id and a.legal_entity_id = p.legal_entity_id)
             from payment p
             where p.status = 'pending' and p.provider = any($1) and p.provider_ref is not null
               and p.created_at < now() - interval '{POLL_AFTER}'
               and p.created_at > now() - interval '{SESSION_EXPIRES}'
             order by p.created_at limit 100"
        ))
        .bind(&names)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        for (name, reference, account) in pending {
            let Some(provider) = providers.iter().find(|p| p.name() == name) else {
                continue;
            };
            let (kind, fee_cents) = match provider.status(reference.clone(), account).await {
                Ok(Outcome::Succeeded { fee_cents }) => ("payment.succeeded", fee_cents),
                Ok(Outcome::Failed) => ("payment.failed", 0),
                Ok(Outcome::Cancelled) => ("payment.cancelled", 0),
                Ok(Outcome::Pending) => continue,
                Err(e) => {
                    tracing::warn!(provider = name, error = %e, "stato del pagamento non letto");
                    continue;
                }
            };
            let event = Event {
                provider: provider.name(),
                event_id: &format!("poll:{reference}:{kind}"),
                provider_ref: &reference,
                kind,
                created_at: Utc::now(),
                fee_cents,
            };
            let origin = site_origin(&tenant, base_domain, secure);
            // un incasso che non si registra non ferma gli altri: il prossimo giro riprova
            match apply_event(pool, &tenant, &event, &origin).await {
                Ok("applied") => applied += 1,
                Ok(_) => {}
                Err(e) => {
                    tracing::error!(payment = reference, error = %e, "esito del pagamento non registrato")
                }
            }
        }
    }
    Ok(applied)
}

/// Un incasso online in attesa da più di tanto si annulla. Le sessioni dei provider durano 24 ore
/// (le Checkout Session di Stripe): l'ora in più lascia arrivare gli esiti in ritardo.
const SESSION_EXPIRES: &str = "25 hours";

/// Annulla gli incassi online mai conclusi: le loro ripartizioni non contano più e le rate tornano
/// pagabili; un esito che arriva dopo trova l'incasso concluso e si ignora.
pub async fn expire_sessions(pool: &PgPool) -> Result<u64, AppError> {
    let tenants: Vec<Uuid> =
        sqlx::query_scalar("select id from platform.tenant where status = 'active'")
            .fetch_all(pool)
            .await?;
    let mut expired = 0;
    for tenant in tenants {
        let one = async {
            let mut tx = begin(pool, tenant).await?;
            expired += sqlx::query(&format!(
                "update payment set status = 'cancelled'
                 where status = 'pending' and provider is not null and created_at < now() - interval '{SESSION_EXPIRES}'"
            ))
            .execute(&mut *tx)
            .await?
            .rows_affected();
            tx.commit().await?;
            Ok::<_, AppError>(())
        }
        .await;
        crate::tenancy::logged(tenant, "sessioni di pagamento scadute", one);
    }
    Ok(expired)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FakeCheckout {
    pub amount_cents: i64,
    pub issuer: String,
    /// `pending`, `succeeded`, `failed`, `cancelled`.
    pub status: String,
}

/// Pagina di pagamento del provider finto: importo, chi incassa e stato. Solo con `FAKE_PAYMENTS=true`.
#[utoipa::path(get, path = "/public/fake-checkout/{reference}", tag = "public",
    params(("reference" = String, Path)),
    responses((status = 200, body = FakeCheckout), (status = 404, body = ErrorBody)))]
pub async fn fake_checkout(
    State(state): State<AppState>,
    tenant: Tenant,
    Path(reference): Path<String>,
) -> Result<Json<FakeCheckout>, AppError> {
    if !state.fake_payments {
        return Err(AppError::NotFound);
    }
    let mut tx = begin(&state.pool, tenant.id).await?;
    let found: Option<(i64, String, String)> = sqlx::query_as(
        "select p.amount_cents, e.name, p.status from payment p
         join legal_entity e on e.tenant_id = p.tenant_id and e.id = p.legal_entity_id
         where p.provider = 'fake' and p.provider_ref = $1",
    )
    .bind(&reference)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    let (amount_cents, issuer, status) = found.ok_or(AppError::NotFound)?;
    Ok(Json(FakeCheckout {
        amount_cents,
        issuer,
        status,
    }))
}
