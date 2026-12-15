//! Pagamenti online con provider modulari (analisi M7). L'incasso nasce "in attesa", già ripartito
//! sulle rate (così non si paga due volte la stessa rata), e l'esito arriva dal webhook del
//! provider. Ogni evento si elabora una volta sola (`platform.webhook_event`) e uno stato finale
//! non torna indietro: eventi ripetuti o fuori ordine non creano doppi incassi. Le commissioni del
//! provider si registrano a parte sull'incasso.
//!
//! Il provider finto (`fake`), per sviluppo e test, è attivo solo con `FAKE_PAYMENTS=true`; Stripe
//! Connect (`stripe.rs`) usa lo stesso percorso quando l'entità ha collegato il suo account.

use crate::sql::Fetch as _;
use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use laravel::db::{self, col, values};
use laravel::model::{create, update};

use crate::AppState;
use crate::error::AppError;
use crate::models;
use crate::tenancy::Tenant;

#[derive(Serialize, utoipa::ToSchema)]
pub struct Checkout {
    pub payment_id: Uuid,
    pub provider_ref: String,
    /// Pagina del provider dove chi paga completa il pagamento.
    pub checkout_url: String,
    pub amount_cents: i64,
}

/// Avvia il pagamento online del residuo delle rate, nella transazione del chiamante: dallo
/// sportello o dal portale.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn start(
    state: &AppState,
    tenant: Uuid,
    // chi avvia il pagamento; nessuno per chi compra senza account
    by_account: Option<Uuid>,
    payer: Uuid,
    installment_ids: &[Uuid],
    provider_choice: &str,
    origin: &str,
    // la pagina dell'ente dove si torna dopo il pagamento, come percorso (vedi `back_path`)
    back: &str,
    // fino a quando si può pagare (la Checkout Session scade allora)
    expires: DateTime<Utc>,
) -> Result<Checkout, AppError> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    match provider_choice {
        "fake" if !state.fake_payments => return Err(invalid("provider finto spento")),
        "stripe" if state.stripe.is_none() => return Err(invalid("provider non collegato")),
        "fake" | "stripe" | "card" | "paypal" | "auto" => {}
        _ => return Err(invalid("provider non collegato")),
    }
    if installment_ids.is_empty() {
        return Err(invalid("rate"));
    }
    // un pagamento online lasciato a metà (si è tornati indietro dal provider) lascia il posto al
    // nuovo: se poi arrivasse lo stesso, lo tratta l'esito in ritardo (la parte in più a credito)
    // SQL: `exists` sulle ripartizioni delle rate
    crate::sql::query(
        "update payment p set status = 'cancelled'
         where p.status = 'pending' and p.provider is not null
           and exists (select 1 from payment_allocation pa
                       where pa.tenant_id = p.tenant_id and pa.payment_id = p.id and pa.installment_id = any($1))",
    )
    .bind(installment_ids)
    .exec()
    .await?;
    // SQL: lucchetto sulle rate (`for update of i`) col residuo dagli incassi validi
    let open: Vec<(Uuid, i64, Uuid)> = crate::sql::query(
        "select i.id,
                i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                           join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                           where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint,
                c.legal_entity_id
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where i.id = any($1) and i.cancelled_at is null and c.cancelled_at is null
         order by i.due_date for update of i",
    )
    .bind(installment_ids).all()
    .await?;
    if open.len() != installment_ids.len() || open.iter().any(|o| o.2 != open[0].2) {
        return Err(invalid("rate annullate, sconosciute o di entità diverse"));
    }
    let amount: i64 = open.iter().map(|o| o.1).sum();
    if amount <= 0 {
        return Err(invalid("niente da pagare"));
    }
    let id = Uuid::new_v4();
    let entity = open[0].2;
    // `auto`: la carta se l'entità la incassa, se no PayPal
    let paypal = match provider_choice {
        "paypal" => true,
        "auto" => {
            let active = crate::actions::payment_methods::active(entity).await?;
            match active
                .iter()
                .find(|m| crate::actions::payment_methods::is_online(m))
            {
                Some(first) => first == "paypal",
                None => return Err(invalid("l'entità non ha un metodo online attivo")),
            }
        }
        _ => false,
    };
    let (provider, (reference, checkout_url)) = if paypal {
        let keys = crate::actions::paypal::keys_of(state, entity)
            .await?
            .ok_or_else(|| invalid("l'entità non ha collegato PayPal"))?;
        let order =
            crate::actions::paypal::create_order(state, &keys, id, amount, origin, back).await?;
        ("paypal", order)
    } else {
        let account = match state.stripe {
            Some(_) if provider_choice != "fake" => {
                let ready = crate::actions::stripe::ready_account(tenant, entity).await;
                match ready {
                    Err(_) if provider_choice != "stripe" => None,
                    other => Some(other?),
                }
            }
            _ => None,
        };
        match (account, state.stripe.as_deref()) {
            (Some(account), Some(stripe)) => (
                "stripe",
                crate::actions::stripe::checkout_session(
                    stripe, &account, tenant, id, amount, origin, back, expires,
                )
                .await?,
            ),
            _ if state.fake_payments => {
                let reference = format!("fake_{}", Uuid::new_v4().simple());
                let url = format!("{origin}/pagamento-finto/{reference}?back={}", encode(back));
                ("fake", (reference, url))
            }
            _ => return Err(invalid("l'entità non ha un account Stripe attivo")),
        }
    };
    create!(models::Payment {
        id,
        legal_entity_id: entity,
        payer_person_id: payer,
        method: if paypal { "paypal" } else { "card" },
        amount_cents: amount,
        status: "pending",
        provider,
        provider_ref: &reference,
        recorded_by_account_id: by_account,
    })
    .await?;
    let parts: Vec<(Uuid, i64)> = open
        .iter()
        .filter(|o| o.1 > 0)
        .map(|(installment, due, _)| (*installment, *due))
        .collect();
    crate::actions::payments::allocate_to(id, &parts).await?;
    Ok(Checkout {
        payment_id: id,
        checkout_url,
        provider_ref: reference,
        amount_cents: amount,
    })
}

/// Dove si torna dal provider: la pagina `back` dello stesso ente, con `pagamento=ok` o `annullato`.
pub(crate) fn return_url(origin: &str, back: &str, outcome: &str) -> String {
    let sep = if back.contains('?') { '&' } else { '?' };
    format!("{origin}{back}{sep}pagamento={outcome}")
}

/// Un percorso di ritorno scelto da chi paga: solo una pagina del portale di questo ente, mai un
/// altro sito (niente redirect aperto).
pub(crate) fn back_path(asked: Option<&str>) -> Result<String, AppError> {
    let Some(path) = asked else {
        return Ok("/portale/pagamenti".into());
    };
    let ok = path.len() <= 200
        && (path == "/portale" || path.starts_with("/portale/"))
        && !path.contains("//")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-_".contains(&b));
    if ok {
        Ok(path.into())
    } else {
        Err(AppError::PaymentInvalid("pagina di ritorno".into()))
    }
}

/// Dove torna chi paga da un link: la pagina della prenotazione (firmata, vale anche senza
/// accesso) se le rate sono di una prenotazione, altrimenti i pagamenti del portale.
pub(crate) async fn link_back(tenant: Uuid, installments: &[Uuid]) -> Result<String, AppError> {
    // SQL: la prenotazione che ha l'addebito di una delle rate
    let code: Option<(String,)> = crate::sql::query(
        "select b.code from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         join booking b on b.tenant_id = c.tenant_id and b.charge_id = c.id
         where i.id = any($1) limit 1",
    )
    .bind(installments)
    .optional()
    .await?;
    Ok(match code {
        Some((code,)) => format!(
            "/prenotazione/{code}?f={}",
            crate::crypto::sign_link(tenant, crate::booking_flow::LINK, &code)
        ),
        None => "/portale/pagamenti".into(),
    })
}

/// Il percorso di ritorno nell'indirizzo della pagina di un provider.
pub(crate) fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct WebhookOutcome {
    /// `applied`, `duplicate` (evento già visto), `ignored` (incasso già concluso o sconosciuto).
    pub result: String,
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
                // SQL: `delete … using` con il residuo di ogni rata, in una sola istruzione
                crate::sql::query(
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
                .bind(id).exec()
                .await?;
            }
            // SQL: il giorno dell'incasso dall'istante dell'evento nel fuso dell'ente
            crate::sql::query(
                "update payment set status = 'succeeded', received_on = ($2 at time zone 'Europe/Rome')::date,
                        fee_cents = $3 where id = $1",
            )
            .bind(id)
            .bind(e.created_at)
            .bind(e.fee_cents.clamp(0, amount)).exec()
            .await?;
            // la ricevuta usa il modello dell'ente: se non si emette, l'incasso resta registrato
            // e la ricevuta si emette dopo dalla scheda dell'incasso
            let receipt = crate::sql::savepoint(async || {
                crate::actions::receipts::issue(tenant, id, origin).await
            })
            .await;
            if let Err(err) = receipt {
                tracing::error!(payment = %id, error = %err, "ricevuta dell'incasso online non emessa");
            }
            crate::booking_flow::confirm_paid(id).await?;
            crate::membership_fees::confirm_paid(id).await?;
            Ok("applied")
        }
        // le ripartizioni di un incasso fallito o scaduto non contano più: le rate tornano da pagare
        "payment.failed" | "payment.cancelled" => {
            let status = if e.kind == "payment.failed" {
                "failed"
            } else {
                "cancelled"
            };
            update!(models::Payment::query().filter(models::Payment::id.eq(id)) { status }).await?;
            Ok("applied")
        }
        _ => Ok("ignored"),
    }
}

/// Applica un evento una volta sola: `applied`, `duplicate` (già visto) o `ignored` (incasso
/// già concluso o sconosciuto).
pub(crate) async fn apply_event(
    tenant: &Tenant,
    e: &Event<'_>,
    origin: &str,
) -> Result<&'static str, AppError> {
    crate::tenancy::run(tenant.id, async || {
        // `on conflict do nothing`: lo stesso evento due volte ne inserisce uno
        let fresh = db::table("platform.webhook_event")
            .insert_or_ignore(values! { provider: e.provider, event_id: e.event_id })
            .await?;
        if fresh == 0 {
            return Ok("duplicate");
        }
        let payment = models::Payment::query()
            .filter(models::Payment::provider.eq(e.provider))
            .filter(models::Payment::provider_ref.eq(e.provider_ref))
            .lock_for_update()
            .first()
            .await?
            .map(|p| (p.id, p.status, p.amount_cents, p.voided_at.is_some()));
        let result = match payment {
            Some((id, status, amount, voided)) => {
                // Un successo dopo l'annullo per scadenza (SEPA e Klarna arrivano dopo giorni, o il
                // webhook è rimasto fermo): i soldi sono arrivati, quindi l'incasso vale.
                let late = status == "cancelled" && !voided && e.kind == "payment.succeeded";
                if status != "pending" && !late {
                    // un incasso concluso non cambia più: l'evento è vecchio o ripetuto con un altro id
                    "ignored"
                } else {
                    apply_outcome(tenant, e, origin, id, amount, late).await?
                }
            }
            None => "ignored",
        };
        db::table("platform.webhook_event")
            .filter(col("provider").eq(e.provider) & col("event_id").eq(e.event_id))
            .update(values! { processed_at: laravel::now().timestamp() })
            .await?;
        Ok(result)
    })
    .await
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

/// Chiede al provider lo stato di un incasso e applica l'esito. Niente se è ancora in attesa o se
/// qualcosa non va: si scrive nei log e il prossimo giro riprova.
pub async fn settle(
    tenant: &Tenant,
    provider: &dyn PaymentProvider,
    reference: &str,
    account: Option<String>,
    origin: &str,
) -> Option<&'static str> {
    let (kind, fee_cents) = match provider.status(reference.to_owned(), account).await {
        Ok(Outcome::Succeeded { fee_cents }) => ("payment.succeeded", fee_cents),
        Ok(Outcome::Failed) => ("payment.failed", 0),
        Ok(Outcome::Cancelled) => ("payment.cancelled", 0),
        Ok(Outcome::Pending) => return None,
        Err(e) => {
            tracing::warn!(provider = provider.name(), error = %e, "stato del pagamento non letto");
            return None;
        }
    };
    let event = Event {
        provider: provider.name(),
        event_id: &format!("poll:{reference}:{kind}"),
        provider_ref: reference,
        kind,
        created_at: crate::support::time::now_utc(),
        fee_cents,
    };
    match apply_event(tenant, &event, origin).await {
        Ok(result) => Some(result),
        Err(e) => {
            tracing::error!(payment = reference, error = %e, "esito del pagamento non registrato");
            None
        }
    }
}

/// Un incasso è «in attesa» almeno così prima di chiederlo al provider: l'esito di solito arriva
/// prima col webhook.
const POLL_AFTER: &str = "2 minutes";

/// Chiede ai provider lo stato degli incassi online ancora in attesa e applica gli esiti come se
/// fossero arrivati dal webhook, una volta sola: se poi arriva anche il webhook, trova l'incasso
/// concluso e si ignora (e viceversa). Restituisce gli esiti applicati.
pub async fn poll_pending(
    providers: &[std::sync::Arc<dyn PaymentProvider>],
    base_domain: &str,
    secure: bool,
) -> Result<u64, AppError> {
    if providers.is_empty() {
        return Ok(0);
    }
    let names: Vec<&str> = providers.iter().map(|p| p.name()).collect();
    let tenants = active_tenants().await?;
    let mut applied = 0;
    for id in tenants {
        let Some(tenant) = crate::tenancy::by_id(id).await? else {
            continue;
        };
        crate::tenancy::run(id, async || {
            // shortcut: l'account presso il provider si legge dagli account Stripe; un altro provider
            // con account per entità avrà la sua tabella
            // SQL: provider da un array (`any`), finestre di tempo come `interval` e l'account Stripe dell'entità
            let pending: Vec<(String, String, Option<String>)> = crate::sql::query_built(&format!(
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
            .all()
            .await?;
            for (name, reference, account) in pending {
                let Some(provider) = providers.iter().find(|p| p.name() == name) else {
                    continue;
                };
                let origin = site_origin(&tenant, base_domain, secure);
                if settle(&tenant, provider.as_ref(), &reference, account, &origin).await
                    == Some("applied")
                {
                    applied += 1;
                }
            }
            Ok::<_, AppError>(())
        })
        .await?;
    }
    Ok(applied)
}

/// Gli enti attivi, per il lavoro periodico ente per ente.
async fn active_tenants() -> laravel::Result<Vec<Uuid>> {
    db::table("platform.tenant")
        .filter(col("status").eq("active"))
        .pluck("id")
        .await
}

/// Un incasso online in attesa da più di tanto si annulla. Le sessioni dei provider durano 24 ore
/// (le Checkout Session di Stripe): l'ora in più lascia arrivare gli esiti in ritardo.
const SESSION_EXPIRES: &str = "25 hours";

/// Annulla gli incassi online mai conclusi: le loro ripartizioni non contano più e le rate tornano
/// pagabili; un esito che arriva dopo trova l'incasso concluso e si ignora.
pub async fn expire_sessions() -> Result<u64, AppError> {
    let tenants = active_tenants().await?;
    let mut expired = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || {
            let expires = SESSION_EXPIRES;
            let stale = models::Payment::query()
                .filter(models::Payment::status.eq("pending"))
                .filter(models::Payment::provider.is_not_null())
                .filter(db::raw!("created_at < now() - {expires}::interval"));
            expired += update!(stale {
                status: "cancelled"
            })
            .await?;
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "sessioni di pagamento scadute", one);
    }
    Ok(expired)
}
