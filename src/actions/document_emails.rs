//! Invio per email di un documento emesso (fattura, nota di credito elettronica, preventivo) col
//! PDF allegato: parte dalla coda dei messaggi come ogni email dell'ente, e l'invio resta in
//! `document_email` (quando, a chi, chi), che l'audit porta nel registro delle modifiche.

use crate::sql::Fetch as _;
use base64::Engine as _;
use chrono::NaiveDate;
use laravel::model::create;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models;

/// Il documento da inviare.
#[derive(Clone, Copy)]
pub(crate) enum Sendable {
    Fiscal(Uuid),
    Estimate(Uuid),
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct DocumentEmailInput {
    pub recipient: String,
    pub subject: String,
    pub body: String,
}

/// Destinatario, oggetto e testo proposti, da correggere prima di inviare.
#[derive(Serialize, utoipa::ToSchema)]
pub struct DocumentEmailDraft {
    /// L'email del destinatario in anagrafica, se c'è.
    pub recipient: Option<String>,
    pub subject: String,
    pub body: String,
}

/// Un invio registrato.
#[derive(Serialize, utoipa::ToSchema)]
pub struct DocumentEmail {
    pub id: Uuid,
    pub recipient: String,
    pub subject: String,
}

#[derive(sqlx::FromRow)]
struct About {
    label: String,
    date: NaiveDate,
    total_cents: i64,
    party_id: Option<Uuid>,
    person_id: Option<Uuid>,
    email: Option<String>,
    issuer: String,
}

async fn about(doc: Sendable) -> Result<About, AppError> {
    // SQL: nome del documento, destinatario e la sua email in anagrafica, chi emette (join e `case`)
    let found = match doc {
        Sendable::Fiscal(id) => crate::sql::query(
            "select case d.kind when 'invoice' then 'Fattura ' else 'Nota di credito NC' end
                    || d.year || '/' || lpad(d.number::text, greatest(4, length(d.number::text)), '0') as label,
                    d.issued_on as date, abs(d.total_cents) as total_cents, d.recipient_party_id as party_id,
                    p.id as person_id, coalesce(p.email, o.email) as email, d.issuer ->> 'name' as issuer
             from fiscal_document d
             left join person p on p.id = d.recipient_party_id and p.deleted_at is null
             left join organization o on o.id = d.recipient_party_id
             where d.id = $1 and (d.kind = 'invoice' or (d.kind = 'credit_note' and d.series = $2))",
        )
        .bind(id)
        .bind(crate::actions::invoices::CREDIT_NOTE_SERIES),
        Sendable::Estimate(id) => crate::sql::query(
            "select 'Preventivo P' || x.year || '/' || lpad(x.number::text, greatest(4, length(x.number::text)), '0') as label, x.issued_on as date,
                    x.total_cents, x.party_id, p.id as person_id, coalesce(p.email, o.email) as email, e.name as issuer
             from estimate x
             join legal_entity e on e.id = x.legal_entity_id
             left join person p on p.id = x.person_id and p.deleted_at is null
             left join organization o on o.id = x.organization_id
             where x.id = $1",
        )
        .bind(id),
    };
    if let Some(found) = found.optional().await? {
        return Ok(found);
    }
    let draft = match doc {
        Sendable::Fiscal(id) => {
            models::InvoiceDraft::query()
                .filter(models::InvoiceDraft::id.eq(id))
                .exists()
                .await?
        }
        Sendable::Estimate(_) => false,
    };
    Err(if draft {
        AppError::InvoiceInvalid("la bozza si invia dopo averla emessa".into())
    } else {
        AppError::NotFound
    })
}

/// Destinatario, oggetto e testo proposti per inviare il documento.
pub(crate) async fn draft(doc: Sendable) -> Result<DocumentEmailDraft, AppError> {
    let a = about(doc).await?;
    let euros = format!("{},{:02} €", a.total_cents / 100, a.total_cents % 100);
    Ok(DocumentEmailDraft {
        recipient: a.email,
        subject: format!("{} · {}", a.label, a.issuer),
        body: format!(
            "Buongiorno,\n\nin allegato {} del {}, di {euros}.\n\nCordiali saluti\n{}",
            // «Nota di credito NC2026/0002» → «nota di credito NC2026/0002»: il numero resta com'è
            a.label
                .char_indices()
                .map(|(i, c)| if i == 0 { c.to_ascii_lowercase() } else { c })
                .collect::<String>(),
            a.date.format("%d/%m/%Y"),
            a.issuer
        ),
    })
}

/// Accoda l'email col PDF allegato e registra l'invio. Nella transazione di chi chiama, che
/// controlla il permesso.
pub(crate) async fn send(
    state: &AppState,
    current: &CurrentAccount,
    doc: Sendable,
    input: DocumentEmailInput,
) -> Result<DocumentEmail, AppError> {
    let invalid = |d: &str| AppError::RequestInvalid(d.into());
    let recipient = input.recipient.trim().to_lowercase();
    let (subject, body) = (input.subject.trim(), input.body.trim());
    if !crate::actions::persons::valid_email(&recipient) {
        return Err(AppError::ContactEmailInvalid);
    }
    if subject.is_empty() || subject.chars().count() > 200 {
        return Err(invalid("oggetto: da 1 a 200 caratteri"));
    }
    if body.is_empty() || body.chars().count() > 5000 {
        return Err(invalid("testo: da 1 a 5000 caratteri"));
    }
    let a = about(doc).await?;
    let (pdf, name) = match doc {
        Sendable::Fiscal(id) => crate::actions::receipts::document_file(state, id).await?,
        Sendable::Estimate(id) => {
            crate::http::handlers::estimates::file(state, &current.tenant, id).await?
        }
    };
    let message_id = crate::messages::enqueue_email(crate::messages::NewEmail {
        source: Some(match doc {
            Sendable::Fiscal(id) => ("fiscal_document", id),
            Sendable::Estimate(id) => ("estimate", id),
        }),
        person_id: a.person_id,
        recipient: &recipient,
        template: "document-email",
        locale: &current.tenant.default_locale,
        payload: json!({
            "subject": subject, "body": body, "tenant": current.tenant.name,
            crate::delivery::ATTACHMENT_NAME: name,
            crate::delivery::ATTACHMENT: base64::engine::general_purpose::STANDARD.encode(pdf),
        }),
    })
    .await?
    .ok_or_else(|| invalid("l'indirizzo non riceve email (rimbalzi o persona deceduta)"))?;
    let (fiscal_document_id, estimate_id) = match doc {
        Sendable::Fiscal(id) => (Some(id), None),
        Sendable::Estimate(id) => (None, Some(id)),
    };
    let sent = create!(models::DocumentEmail {
        fiscal_document_id,
        estimate_id,
        party_id: a.party_id,
        document: &a.label,
        recipient: &recipient,
        subject: subject,
        message_id,
        sent_by_account_id: current.id,
    })
    .await?;
    Ok(DocumentEmail {
        id: sent.id,
        recipient: sent.recipient,
        subject: sent.subject,
    })
}
