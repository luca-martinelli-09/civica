//! Correggere un'informativa pubblicata senza riscriverla: la bozza copiata con la versione dopo,
//! le sostituzioni puntuali del testo e, prima di pubblicare, le email che non sono dell'ente.

use laravel::model::create;
use uuid::Uuid;

use crate::actions::consents::same_version;
use crate::error::AppError;
use crate::models;
use crate::sql::Fetch as _;

/// La versione dopo: l'ultimo numero cresce di uno (`2` → `3`, `1.2` → `1.3`, `2026` → `2027`);
/// senza numeri in fondo si aggiunge `.1`.
pub fn next_version(version: &str) -> String {
    let v = version.trim();
    let head = v.trim_end_matches(|c: char| c.is_ascii_digit());
    match v[head.len()..].parse::<u64>() {
        Ok(n) => format!("{head}{}", n + 1),
        Err(_) => format!("{v}.1"),
    }
}

/// Una bozza con il testo di `id` e la prima versione dopo libera, nella stessa lingua.
pub async fn draft_from(id: Uuid) -> Result<Uuid, AppError> {
    let n = models::Notice::find(id).await?.ok_or(AppError::NotFound)?;
    let mut version = next_version(&n.version);
    // la versione dopo può esserci già (un'altra bozza): si va avanti
    for _ in 0..50 {
        let taken = models::Notice::query()
            .filter(same_version(
                n.legal_entity_id,
                &n.kind,
                &version,
                &n.locale,
            ))
            .exists()
            .await?;
        if !taken {
            let copy = create!(models::Notice {
                legal_entity_id: n.legal_entity_id,
                kind: &n.kind,
                version: &version,
                locale: &n.locale,
                title: &n.title,
                body: &n.body,
                self_consent_age: n.self_consent_age,
                guardian_signature_rule: &n.guardian_signature_rule,
            })
            .await?;
            return Ok(copy.id);
        }
        version = next_version(&version);
    }
    Err(AppError::NoticeVersionTaken)
}

/// Applica le sostituzioni in ordine: ogni testo vecchio deve comparire una volta sola nel testo
/// com'è a quel punto, altrimenti l'errore dice quale.
pub fn replace(text: &str, replacements: &[(String, String)]) -> Result<String, AppError> {
    let mut out = text.to_owned();
    for (old, new) in replacements {
        if old.is_empty() || out.matches(old.as_str()).count() != 1 {
            return Err(AppError::NoticeReplacementInvalid(old.clone()));
        }
        out = out.replacen(old.as_str(), new, 1);
    }
    Ok(out)
}

/// Gli indirizzi email nel testo, in minuscolo, senza ripetizioni, nell'ordine in cui compaiono.
pub fn emails_in(text: &str) -> Vec<String> {
    let local = |c: char| c.is_ascii_alphanumeric() || "._%+-".contains(c);
    let domain = |c: char| c.is_ascii_alphanumeric() || ".-".contains(c);
    let mut out: Vec<String> = vec![];
    for (at, _) in text.match_indices('@') {
        let before = &text[..at];
        let start = before.len() - before.chars().rev().take_while(|c| local(*c)).count();
        let after = &text[at + 1..];
        let end = after.chars().take_while(|c| domain(*c)).count();
        let (user, host) = (&before[start..], after[..end].trim_end_matches(['.', '-']));
        let user = user.trim_start_matches('.');
        if user.is_empty() || !host.contains('.') || host.starts_with('.') {
            continue;
        }
        let email = format!("{user}@{host}").to_lowercase();
        if !out.contains(&email) {
            out.push(email);
        }
    }
    out
}

/// Le email del testo che non sono dell'ente: né il suo indirizzo delle risposte, del server di
/// posta o del responsabile della tutela, né di un dominio dell'ente.
pub async fn foreign_emails(body: &str) -> Result<Vec<String>, AppError> {
    let found = emails_in(body);
    if found.is_empty() {
        return Ok(found);
    }
    // SQL: gli indirizzi e i domini dell'ente, da tabelle diverse
    let own: Vec<String> = crate::sql::query(
        "select lower(trim(a)) from (
             select reply_to as a from platform.tenant where id = app_tenant()
             union all select from_address from mail_server
             union all select contact_email from safeguarding_officer) x
         where a is not null",
    )
    .scalar_all()
    .await?;
    let hosts: Vec<String> = crate::sql::query(
        "select lower(host) from platform.tenant_domain where tenant_id = app_tenant()",
    )
    .scalar_all()
    .await?;
    Ok(found
        .into_iter()
        .filter(|e| {
            let domain = e.rsplit('@').next().unwrap_or_default();
            !own.contains(e)
                && !hosts
                    .iter()
                    .any(|h| h == domain || h.ends_with(&format!(".{domain}")))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versioni_dopo() {
        assert_eq!(next_version("2"), "3");
        assert_eq!(next_version("1.2"), "1.3");
        assert_eq!(next_version("2026"), "2027");
        assert_eq!(next_version("v9"), "v10");
        assert_eq!(next_version("bozza"), "bozza.1");
    }

    #[test]
    fn sostituzioni() {
        let r = |o: &str, n: &str| (o.to_owned(), n.to_owned());
        assert_eq!(
            replace("<p>a b c</p>", &[r("b", "B"), r("c", "C")]).unwrap(),
            "<p>a B C</p>"
        );
        assert!(replace("<p>a a</p>", &[r("a", "b")]).is_err());
        assert!(replace("<p>a</p>", &[r("z", "b")]).is_err());
        assert!(replace("<p>a</p>", &[r("", "b")]).is_err());
    }

    #[test]
    fn email_nel_testo() {
        assert_eq!(
            emails_in(
                "<p>Scrivi a <a href=\"mailto:Info@Ente.it\">info@ente.it</a> o a dpo@altro.org.</p> @ x@y"
            ),
            vec!["info@ente.it", "dpo@altro.org"]
        );
    }
}
