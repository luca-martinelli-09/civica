//! Il registro delle email inviate (Impostazioni → Email inviate): cosa si può rivedere e
//! rinviare di un messaggio, e la traccia delle azioni a mano nell'audit.
//!
//! Il contenuto di alcune email vale una volta sola (un link con token): non si rimostra e non si
//! rinvia, se ne chiede uno nuovo dalla sua pagina (accesso, invito, prenotazione, esportazione).
//! L'invio di un documento si rinvia rifacendolo dall'origine, col PDF rigenerato.

use laravel::db::{self, values};
use serde_json::Value;
use uuid::Uuid;

use crate::messages::without_secrets;

/// Le email il cui contenuto è un link segreto, che vale solo nell'email: oltre a quelle d'accesso
/// (`auth-*`), la gestione della prenotazione, l'esportazione pronta, il recupero dell'accesso e il
/// link del pagamento online (scade con la pagina di pagamento).
const ONE_TIME: &[&str] = &[
    "booking",
    "booking-place-free",
    "booking-moved",
    "payment-link",
    "export-ready",
    "access-recovery-notice",
];

/// Il contenuto è un link che vale una volta sola: non si mostra né si rinvia.
pub fn one_time(template: &str) -> bool {
    template.starts_with("auth-") || ONE_TIME.contains(&template)
}

/// Come si rinvia un'email.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Resend {
    /// Una copia col suo testo, senza segreti.
    Copy,
    /// Si rifà l'invio del documento, col PDF rigenerato.
    Document,
    /// Non si rinvia: un link che valeva una volta, o un riepilogo di quel giorno con la disiscrizione.
    No,
}

pub fn resend_mode(template: &str) -> Resend {
    match template {
        "document-email" => Resend::Document,
        "enrollments-digest" | "announcement" => Resend::No,
        t if one_time(t) => Resend::No,
        _ => Resend::Copy,
    }
}

/// L'email com'è partita, in HTML, senza segreti (link con token, allegato); niente per quelle il
/// cui contenuto è un link segreto, o se non si compone più.
pub async fn preview(template: &str, locale: &str, payload: &Value) -> Option<String> {
    if one_time(template) {
        return None;
    }
    let clean = without_secrets(payload);
    crate::actions::emails::compose(template, locale, &clean, None)
        .await
        .ok()
        .map(|c| c.html)
}

/// Un'azione a mano sul messaggio nel registro delle modifiche (la tabella `message` non ha il
/// trigger d'audit: il payload porta i segreti).
pub async fn audit(account: Uuid, action: &str, id: Uuid, after: Value) -> laravel::Result<()> {
    db::table("audit_log")
        .insert(values! {
            account_id: account,
            action: action,
            entity: "message",
            entity_id: id,
            after: after,
        })
        .await?;
    Ok(())
}

/// Segna `bounced` il messaggio di un rimbalzo: quello col riferimento del provider o, senza,
/// l'ultimo inviato all'indirizzo negli ultimi tre giorni, in qualunque ente (il webhook non ne ha
/// uno: lo cerca la funzione `message_bounce`, migrazione 0027). Dice se l'ha trovato.
pub async fn mark_bounced(
    email: &str,
    provider_ref: Option<&str>,
    error: &str,
) -> laravel::Result<bool> {
    use crate::sql::Fetch as _;
    // SQL: la funzione del database che guarda ente per ente
    crate::sql::query("select message_bounce($1, $2, $3)")
        .bind(email)
        .bind(provider_ref)
        .bind(error)
        .scalar_one()
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosa_si_rinvia() {
        assert!(resend_mode("auth-magic-link") == Resend::No);
        assert!(resend_mode("booking") == Resend::No);
        assert!(resend_mode("document-email") == Resend::Document);
        assert!(resend_mode("installment-due") == Resend::Copy);
        assert!(one_time("auth-invite") && !one_time("enrollments-digest"));
    }
}
