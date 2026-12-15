//! Metodi con cui paga chi è fuori dalla segreteria (portale, pagine pubbliche, widget): carta
//! (Stripe), PayPal, carta di prova (solo dove ci sono i pagamenti finti), bonifico, contanti. Ogni entità accende i suoi; la singola offerta o
//! il singolo spazio può tenerne solo alcuni. Un metodo si vede solo se è anche pronto: un
//! provider non collegato o un bonifico senza IBAN non compare.

use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::sql::Fetch as _;

/// Nell'ordine in cui si mostrano.
pub const ALL: [&str; 5] = ["card", "paypal", "card_test", "bank_transfer", "cash"];

/// Si paga subito sulla pagina di un provider: la prenotazione resta trattenuta finché non è pagata.
pub fn is_online(method: &str) -> bool {
    ["online", "card", "paypal", "card_test"].contains(&method)
}

/// Come si salva sulla prenotazione il metodo scelto: il provider si sceglie (e si cambia) quando
/// si paga, quindi conta solo se è online.
pub fn of_booking(method: &str) -> Option<&'static str> {
    match method {
        m if is_online(m) => Some("online"),
        "on_site" | "cash" => Some("on_site"),
        "bank_transfer" => Some("bank_transfer"),
        _ => None,
    }
}

/// I metodi ammessi da un'offerta o da uno spazio, nell'ordine di `ALL` e senza doppioni; i nomi
/// di prima (`online`, `on_site`) valgono ancora. Un nome sconosciuto è un errore.
pub fn clean(list: &[String]) -> Result<Vec<String>, String> {
    // i due nomi di prima insieme erano «tutti»: vale anche per i metodi arrivati dopo
    if ["online", "on_site"]
        .iter()
        .all(|old| list.iter().any(|m| m == old))
    {
        return Ok(vec![]);
    }
    let mut picked: Vec<&str> = vec![];
    for m in list {
        match m.as_str() {
            "online" => picked.extend(["card", "paypal", "card_test"]),
            "on_site" => picked.push("cash"),
            m if ALL.contains(&m) => picked.push(m),
            other => return Err(format!("metodo di pagamento sconosciuto: {other}")),
        }
    }
    Ok(ALL
        .iter()
        .filter(|m| picked.contains(m))
        .map(|m| (*m).to_owned())
        .collect())
}

/// Quelli dell'entità ristretti alla scelta dell'offerta o dello spazio; vuota = tutti.
pub(crate) fn narrow(active: Vec<String>, chosen: &[String]) -> Vec<String> {
    active
        .into_iter()
        .filter(|m| chosen.is_empty() || chosen.contains(m))
        .collect()
}

fn list(value: Value) -> Vec<String> {
    serde_json::from_value(value).unwrap_or_default()
}

/// Un metodo di un'entità: acceso, e pronto a incassare.
#[derive(Serialize, utoipa::ToSchema)]
pub struct MethodState {
    /// `card`, `paypal`, `card_test` (carta simulata), `bank_transfer` o `cash`.
    pub code: String,
    pub enabled: bool,
    /// Configurato: provider collegato, IBAN presente. Chi paga lo vede solo se è anche acceso.
    pub ready: bool,
}

/// Tutti i metodi dell'entità con il loro stato; la carta di prova solo dove si può usare.
pub async fn states(entity: Uuid) -> Result<Vec<MethodState>, AppError> {
    let state = laravel::resolve::<AppState>().await?;
    // SQL: presenza di IBAN e conti dei provider come `exists`
    let (enabled, stripe, paypal, iban): (Value, bool, bool, bool) = crate::sql::query(
        "select l.payment_methods,
                exists (select 1 from payment_provider_account a where a.tenant_id = l.tenant_id
                          and a.legal_entity_id = l.id and a.provider = 'stripe'),
                exists (select 1 from payment_provider_account a where a.tenant_id = l.tenant_id
                          and a.legal_entity_id = l.id and a.provider = 'paypal'),
                l.sepa_iban is not null
         from legal_entity l where l.id = $1",
    )
    .bind(entity)
    .optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let enabled = list(enabled);
    Ok(ALL
        .iter()
        .filter(|code| **code != "card_test" || state.fake_payments)
        .map(|code| MethodState {
            code: (*code).into(),
            enabled: enabled.iter().any(|e| e == code),
            ready: match *code {
                "card" => stripe,
                "paypal" => paypal,
                "card_test" => state.fake_payments,
                "bank_transfer" => iban,
                _ => true,
            },
        })
        .collect())
}

/// I metodi dell'entità accesi e pronti.
pub async fn active(entity: Uuid) -> Result<Vec<String>, AppError> {
    Ok(states(entity)
        .await?
        .into_iter()
        .filter(|m| m.enabled && m.ready)
        .map(|m| m.code)
        .collect())
}

/// I metodi con cui si paga una prenotazione dello spazio, con le sue regole (`chosen`).
pub async fn of_space(space: Uuid, chosen: &[String]) -> Result<Vec<String>, AppError> {
    // SQL: l'entità dell'unità dello spazio
    let entity: Uuid = crate::sql::query(
        "select u.legal_entity_id from space s join section u on u.tenant_id = s.tenant_id and u.id = s.section_id
         where s.id = $1",
    )
    .bind(space)
    .scalar_one()
    .await?;
    Ok(narrow(active(entity).await?, chosen))
}

/// Come si può pagare un dovuto, con i dati che servono a chi non paga online.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PaymentOptions {
    /// Quanto manca.
    pub amount_cents: i64,
    /// `card`, `paypal`, `card_test`, `bank_transfer`, `cash`: solo quelli attivi per tutto il dovuto; vuoto =
    /// ci si accorda con la segreteria.
    pub methods: Vec<String>,
    /// Con il bonifico: l'IBAN, a chi è intestato e la causale da scrivere.
    pub iban: Option<String>,
    pub holder: String,
    pub reference: String,
    /// Le istruzioni scritte dall'ente.
    pub instructions: Option<String>,
}

/// Una rata col suo addebito: manca, entità, chi deve, descrizione, scelta dell'offerta, spazio e
/// stato della prenotazione.
type Due = (
    i64,
    Uuid,
    String,
    String,
    Option<Value>,
    Option<Uuid>,
    Option<String>,
);

/// Come si pagano queste rate: i metodi ammessi da tutte. Una prenotazione trattenuta si paga solo
/// online, se no scade.
pub async fn of_installments(installments: &[Uuid]) -> Result<PaymentOptions, AppError> {
    // SQL: residuo dagli incassi validi; la prenotazione di chi prenota o della quota divisa
    let dues: Vec<Due> = crate::sql::query(
        "select i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                    join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                    where pa.installment_id = i.id and p.status = 'succeeded'), 0)::bigint,
                c.legal_entity_id,
                coalesce((select p.first_name || ' ' || p.last_name from person p
                          where p.tenant_id = c.tenant_id and p.id = c.person_id), ''),
                c.description, o.payment_methods, b.space_id, b.status
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         left join enrollment e on e.tenant_id = c.tenant_id and e.id = c.enrollment_id
         left join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         left join lateral (
             select k.space_id, k.status from booking k where k.tenant_id = c.tenant_id and (k.charge_id = c.id
                 or k.id in (select bp.booking_id from booking_participant bp where bp.share_charge_id = c.id))
             limit 1) b on true
         where i.id = any($1) and i.cancelled_at is null and c.cancelled_at is null
         order by i.due_date, i.id",
    )
    .bind(installments)
    .all()
    .await?;
    let Some(first) = dues.first() else {
        return Err(AppError::PaymentInvalid("rate".into()));
    };
    let mut methods: Vec<String> = ALL.iter().map(|m| (*m).to_owned()).collect();
    for (_, entity, _, _, offer, space, status) in &dues {
        let chosen = match (offer, space) {
            (Some(own), _) => list(own.clone()),
            (None, Some(space)) => {
                crate::actions::bookings::rules_of(*space)
                    .await?
                    .payment_methods
            }
            _ => vec![],
        };
        let here = narrow(active(*entity).await?, &chosen);
        let held = status.as_deref() == Some("held");
        methods.retain(|m| here.contains(m) && (!held || is_online(m)));
    }
    let entity = crate::models::LegalEntity::find_or_fail(first.1).await?;
    let mut parts: Vec<&str> = vec![];
    for text in dues.iter().flat_map(|d| [d.2.as_str(), d.3.as_str()]) {
        if !text.is_empty() && !parts.contains(&text) {
            parts.push(text);
        }
    }
    Ok(PaymentOptions {
        amount_cents: dues.iter().map(|d| d.0.max(0)).sum(),
        iban: entity
            .sepa_iban
            .filter(|_| methods.iter().any(|m| m == "bank_transfer")),
        holder: entity.name,
        // la causale di un bonifico SEPA ha 140 caratteri
        reference: parts.join(" - ").chars().take(140).collect(),
        instructions: entity.payment_instructions,
        methods,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn nomi_vecchi_ordine_e_doppioni() {
        assert_eq!(
            clean(&v(&["on_site", "card", "card"])).unwrap(),
            v(&["card", "cash"])
        );
        assert_eq!(
            clean(&v(&["online"])).unwrap(),
            v(&["card", "paypal", "card_test"])
        );
        assert_eq!(clean(&v(&["online", "on_site"])).unwrap(), v(&[]), "tutti");
        assert!(clean(&v(&["assegno"])).is_err());
        assert_eq!(of_booking("paypal"), Some("online"));
        assert_eq!(of_booking("assegno"), None);
    }

    #[test]
    fn la_scelta_restringe_e_non_accende() {
        let active = v(&["card", "cash"]);
        assert_eq!(narrow(active.clone(), &[]), active, "vuota: come l'entità");
        assert_eq!(narrow(active, &v(&["paypal", "cash"])), v(&["cash"]));
    }
}
