//! L'emissione in blocco dei documenti che prendono un numero o restano agli atti: ricevute degli
//! incassi, fatture dalle bozze, riepiloghi per il 730. Ogni record passa dalla stessa funzione
//! dell'emissione singola, nel suo savepoint; niente email né invii a SDI. L'anteprima fa la stessa
//! emissione e poi la annulla tutta, così numeri e motivi sono quelli veri.

use laravel::db::{self, col};
use laravel::prelude::Authorizable as _;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::actions::batch;
use crate::actions::document_bundles::{BundleItem, BundleKind};
use crate::actions::fiscal::{TAX_TEMPLATE, tax_document_data, year_or_last};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::{IssuedDocument, PaymentPolicy, Person};
use crate::permissions::PERSON_WRITE;

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Serialize,
    Deserialize,
    laravel::prelude::Enum,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum IssuanceKind {
    /// La ricevuta di un incasso.
    Receipt,
    /// La fattura da una bozza, con la data di oggi.
    Invoice,
    /// Il riepilogo per il 730 di chi paga, per un anno.
    TaxSummary,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct IssuedItem {
    pub id: Uuid,
    /// Il numero preso; assente per i documenti senza numero.
    pub number: Option<String>,
    /// Il documento emesso, da stampare con `/document-bundles`.
    pub document: BundleItem,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct IssuanceSkip {
    pub id: Uuid,
    /// Il codice dell'errore che l'emissione avrebbe dato sul record da solo.
    pub reason: String,
    /// Cosa manca, quando il codice da solo non basta.
    pub detail: Option<String>,
}

#[derive(Default, Serialize, utoipa::ToSchema)]
pub struct IssuanceOutcome {
    /// In ordine di emissione, cioè di data.
    pub issued: Vec<IssuedItem>,
    pub skipped: Vec<IssuanceSkip>,
}

pub struct Issuance<'a> {
    pub kind: IssuanceKind,
    pub ids: &'a [Uuid],
    /// Per il 730; senza, l'anno scorso.
    pub year: Option<i16>,
    pub origin: &'a str,
}

/// Emette i documenti, coi permessi dell'emissione singola; con `preview` non resta niente.
pub async fn run(
    current: &CurrentAccount,
    issuance: Issuance<'_>,
    preview: bool,
) -> laravel::Result<IssuanceOutcome> {
    match issuance.kind {
        IssuanceKind::Receipt | IssuanceKind::Invoice => {
            current.authorize(PaymentPolicy::record, ()).await?;
        }
        IssuanceKind::TaxSummary => current.require(PERSON_WRITE).await?,
    }
    let ids = in_date_order(issuance.kind, batch::ids(issuance.ids)?).await?;
    let mut shown = None;
    let done = crate::sql::savepoint(async || {
        let out = each(current, &issuance, ids).await?;
        if preview {
            shown = Some(out);
            return Err(AppError::BulkChangeInvalid("issuance.preview"));
        }
        Ok(out)
    })
    .await;
    match shown {
        Some(out) => Ok(out),
        None => Ok(done?),
    }
}

/// I numeri seguono le date: incassi per giorno, bozze per nascita. Chi non c'è va in fondo.
async fn in_date_order(kind: IssuanceKind, ids: Vec<Uuid>) -> laravel::Result<Vec<Uuid>> {
    let (table, day) = match kind {
        IssuanceKind::Receipt => ("payment", "received_on"),
        IssuanceKind::Invoice => ("invoice_draft", "created_at"),
        IssuanceKind::TaxSummary => return Ok(ids),
    };
    let found: Vec<Uuid> = db::table(table)
        .filter(col("id").is_in(&ids))
        .order_by(col(day).asc())
        .order_by(col("created_at").asc())
        .order_by(col("id").asc())
        .pluck("id")
        .await?;
    let gone = ids.into_iter().filter(|id| !found.contains(id));
    Ok(found.iter().copied().chain(gone).collect())
}

async fn each(
    current: &CurrentAccount,
    issuance: &Issuance<'_>,
    ids: Vec<Uuid>,
) -> Result<IssuanceOutcome, AppError> {
    let mut out = IssuanceOutcome::default();
    for id in ids {
        match crate::sql::savepoint(async || one(current, issuance, id).await).await {
            Ok(issued) => out.issued.push(issued),
            Err(e) => match e.client_code() {
                Some(reason) => out.skipped.push(IssuanceSkip {
                    id,
                    reason,
                    detail: e.detail(),
                }),
                None => return Err(e),
            },
        }
    }
    Ok(out)
}

async fn one(
    current: &CurrentAccount,
    issuance: &Issuance<'_>,
    id: Uuid,
) -> Result<IssuedItem, AppError> {
    let (number, kind, document) = match issuance.kind {
        IssuanceKind::Receipt => {
            let receipt =
                crate::actions::receipts::issue(&current.tenant, id, issuance.origin).await?;
            (Some(receipt.number), BundleKind::FiscalDocument, receipt.id)
        }
        IssuanceKind::Invoice => {
            let invoice = crate::actions::invoices::issue_draft(id).await?;
            (Some(invoice.number), BundleKind::FiscalDocument, invoice.id)
        }
        IssuanceKind::TaxSummary => {
            let document = tax_summary(current, issuance, id).await?;
            (None, BundleKind::IssuedDocument, document)
        }
    };
    Ok(IssuedItem {
        id,
        number,
        document: BundleItem { kind, id: document },
    })
}

/// Il riepilogo dell'anno, una volta sola per persona: rifarlo si fa dalla sua scheda.
async fn tax_summary(
    current: &CurrentAccount,
    issuance: &Issuance<'_>,
    payer: Uuid,
) -> Result<Uuid, AppError> {
    let year = year_or_last(issuance.year);
    // il lucchetto sulla persona: due emissioni insieme non fanno due riepiloghi
    Person::query()
        .filter(Person::id.eq(payer))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let shown_year = year.to_string();
    let exists = IssuedDocument::query()
        .filter(IssuedDocument::person_id.eq(payer))
        .filter(db::raw!("data -> 'tax' ->> 'year' = {shown_year}"))
        .exists()
        .await?;
    if exists {
        return Err(AppError::BulkChangeInvalid("issuance.tax_exists"));
    }
    let extra = tax_document_data(payer, year, &current.tenant.default_locale)
        .await
        .map_err(|e| match e {
            AppError::RequestInvalid(_) => AppError::BulkChangeInvalid("issuance.tax_empty"),
            other => other,
        })?;
    crate::actions::document_templates::issue_verifiable(
        current,
        TAX_TEMPLATE,
        payer,
        extra,
        issuance.origin,
    )
    .await
}
