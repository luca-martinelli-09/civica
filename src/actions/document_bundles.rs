//! I documenti di più record in un solo PDF (la multiselezione degli elenchi). Niente si emette, si
//! numera, si invia o cambia stato, e chi non ha un documento si salta col motivo; il riepilogo
//! dell'iscrizione si compone al momento, anche se nessuno l'ha mai aperto. L'unica scrittura è il
//! codice della tessera di chi non l'ha ancora, come quando il socio la apre dal portale. Il file si prepara in background (`BuildDocumentBundle`) e dura un giorno.

use std::sync::Arc;

use laravel::db::{self, col};
use laravel::model::update;
use laravel::prelude::Authorizable as _;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use uuid::Uuid;

use crate::AppState;
use crate::actions::batch::{MAX_ITEMS, SkippedItem};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::{
    self, DocumentBundle, EnrollmentPolicy, InventoryPolicy, MembershipPolicy, PaymentPolicy,
};
use crate::pdf::Page;
use crate::permissions::PERSON_READ;
use crate::sql::Fetch as _;
use crate::tenancy::Tenant;

/// La cartella dei file sul disco dell'ente.
const FILES: &str = "stampe";
/// Conversioni insieme: il servizio PDF serve anche chi scarica un documento alla volta.
const PARALLEL: usize = 3;
/// Ogni quanti documenti si scrive l'avanzamento.
const PROGRESS_EVERY: i32 = 5;

/// Il record di un elenco; il documento da stampare lo trova il server.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    laravel::prelude::Enum,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum BundleKind {
    /// Il riepilogo dell'iscrizione, con le rate di adesso.
    Enrollment,
    /// La ricevuta in vigore di un incasso.
    Payment,
    /// Una ricevuta, una fattura o una nota di credito.
    FiscalDocument,
    Estimate,
    InvoiceDraft,
    /// Il documento nato da una richiesta approvata.
    DocumentRequest,
    /// Un documento emesso di una persona, dal suo id.
    IssuedDocument,
    /// La lettera d'incarico emessa.
    Engagement,
    /// Il verbale della consegna in corso di un bene.
    Asset,
    /// La tessera del socio.
    Membership,
}

#[laravel::input]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, utoipa::ToSchema)]
pub struct BundleItem {
    pub kind: BundleKind,
    pub id: Uuid,
}

/// Gli stessi permessi del documento scaricato da solo, per ogni tipo chiesto.
pub async fn authorize(current: &CurrentAccount, items: &[BundleItem]) -> laravel::Result<()> {
    let kinds: std::collections::HashSet<BundleKind> = items.iter().map(|i| i.kind).collect();
    for kind in kinds {
        match kind {
            BundleKind::Enrollment => current.authorize(EnrollmentPolicy::write, ()).await?,
            BundleKind::Payment
            | BundleKind::FiscalDocument
            | BundleKind::Estimate
            | BundleKind::InvoiceDraft => current.authorize(PaymentPolicy::view_any, ()).await?,
            BundleKind::DocumentRequest | BundleKind::IssuedDocument | BundleKind::Engagement => {
                current.require(PERSON_READ).await?;
            }
            BundleKind::Asset => current.authorize(InventoryPolicy::view_any, ()).await?,
            BundleKind::Membership => current.authorize(MembershipPolicy::view_any, ()).await?,
        }
    }
    Ok(())
}

/// Accoda la stampa dei record, senza doppioni e nell'ordine dato.
pub async fn queue(
    current: &CurrentAccount,
    items: &[BundleItem],
    origin: String,
) -> laravel::Result<Uuid> {
    let mut seen = std::collections::HashSet::new();
    let items: Vec<BundleItem> = items.iter().copied().filter(|i| seen.insert(*i)).collect();
    if items.is_empty() {
        return Err(AppError::BulkChangeInvalid("bulk.target_empty").into());
    }
    if items.len() > MAX_ITEMS {
        return Err(AppError::BulkChangeInvalid("bulk.too_many").into());
    }
    authorize(current, &items).await?;
    let bundle = laravel::model::create!(DocumentBundle {
        account_id: current.id,
        items: json!(items),
    })
    .await?
    .id;
    crate::jobs::BuildDocumentBundle {
        tenant: current.tenant.id,
        bundle_id: bundle,
        origin,
    }
    .dispatch()
    .await?;
    Ok(bundle)
}

/// La stampa chiesta dall'account, coi permessi di adesso.
pub async fn find(current: &CurrentAccount, id: Uuid) -> laravel::Result<DocumentBundle> {
    let bundle = DocumentBundle::query()
        .filter(DocumentBundle::id.eq(id) & DocumentBundle::account_id.eq(current.id))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    authorize(current, &items_of(&bundle)?).await?;
    Ok(bundle)
}

/// Il PDF di una stampa pronta.
pub async fn file(current: &CurrentAccount, id: Uuid) -> laravel::Result<Vec<u8>> {
    let path = find(current, id).await?.path.ok_or(AppError::NotFound)?;
    Ok(crate::files::get(current.tenant.id, FILES, &path).await?)
}

pub fn items_of(bundle: &DocumentBundle) -> Result<Vec<BundleItem>, AppError> {
    serde_json::from_value(bundle.items.clone()).map_err(|e| AppError::Internal(e.to_string()))
}

/// Il documento di un record, coi suoi dati; chi non ne ha dà un errore 4xx col motivo.
async fn page(current: &CurrentAccount, item: BundleItem, origin: &str) -> Result<Page, AppError> {
    let none = |reason| AppError::BulkChangeInvalid(reason);
    let id = item.id;
    match item.kind {
        BundleKind::Enrollment => {
            let (person, extra) =
                crate::enrollment_summary::document_data(id, &current.tenant.default_locale)
                    .await
                    .map_err(|e| match e {
                        AppError::RequestInvalid(_) => none("bundle.no_installments"),
                        other => other,
                    })?;
            // come quando si emette da solo
            crate::actions::checks::enforce(person, "document").await?;
            crate::actions::document_templates::unsaved_page(
                current,
                crate::enrollment_summary::TEMPLATE,
                person,
                extra,
                "",
            )
            .await
        }
        BundleKind::Payment => {
            // SQL: la ricevuta non sostituita, come negli elenchi degli incassi (`CURRENT`)
            let receipt: Option<Uuid> = crate::sql::query_built(&format!(
                "select d.id from fiscal_document d
                 where d.payment_id = $1 and d.kind in ('receipt', 'donation_receipt') and {}",
                crate::actions::receipts::CURRENT
            ))
            .bind(id)
            .scalar_optional()
            .await?;
            let receipt = receipt.ok_or(none("bundle.no_receipt"))?;
            Ok(crate::actions::receipts::document_page(receipt).await?.0)
        }
        BundleKind::FiscalDocument => Ok(crate::actions::receipts::document_page(id).await?.0),
        BundleKind::Estimate => Ok(crate::actions::estimates::page(&current.tenant, id)
            .await?
            .0),
        BundleKind::InvoiceDraft => crate::actions::invoices::draft_page(id).await,
        BundleKind::DocumentRequest => {
            let request = models::DocumentRequest::find(id)
                .await?
                .ok_or(AppError::NotFound)?;
            issued(request.issued_document_id).await
        }
        BundleKind::IssuedDocument => issued(Some(id)).await,
        BundleKind::Engagement => {
            let engagement = models::Engagement::find(id)
                .await?
                .ok_or(AppError::NotFound)?;
            issued(engagement.letter_document_id).await
        }
        BundleKind::Asset => {
            let loan = models::AssetLoan::query()
                .filter(models::AssetLoan::asset_id.eq(id))
                .filter(models::AssetLoan::returned_on.is_null())
                .order_by(models::AssetLoan::starts_on.desc())
                .first()
                .await?
                .ok_or(none("bundle.no_loan"))?;
            Ok(
                crate::actions::loans::handover_page(&current.tenant, loan.id)
                    .await?
                    .0,
            )
        }
        BundleKind::Membership => {
            let m = models::Membership::find(id)
                .await?
                .ok_or(AppError::NotFound)?;
            // il codice c'è (`assign_cards`), tranne a chi è cessato e alle organizzazioni
            let (Some(person), Some(code)) = (m.person_id, m.card_code) else {
                return Err(none("bundle.no_card"));
            };
            let (_, html, paper) =
                crate::actions::membership_cards::page(&current.tenant, person, &code, origin)
                    .await?
                    .ok_or(none("bundle.no_card"))?;
            Ok(Page {
                html,
                paper,
                pdfa: false,
            })
        }
    }
}

async fn issued(id: Option<Uuid>) -> Result<Page, AppError> {
    let id = id.ok_or(AppError::BulkChangeInvalid("bundle.not_issued"))?;
    let doc = crate::actions::document_templates::issued(id).await?;
    Ok(Page {
        html: doc.html,
        paper: doc.format,
        pdfa: false,
    })
}

/// Prepara il PDF (job `BuildDocumentBundle`): le pagine in una transazione dell'ente con la portata
/// di chi l'ha chiesto, la conversione fuori, il risultato in un'altra.
pub async fn build(tenant: Uuid, id: Uuid, origin: &str) -> laravel::Result<()> {
    let state = laravel::resolve::<AppState>().await?;
    let tenant = crate::tenancy::by_id(tenant)
        .await?
        .ok_or(AppError::TenantNotFound)?;
    let Some(bundle) = crate::tenancy::run(tenant.id, async || {
        DocumentBundle::query()
            .filter(DocumentBundle::id.eq(id) & DocumentBundle::status.eq("queued"))
            .first()
            .await
    })
    .await?
    else {
        return Ok(());
    };
    let (pages, skipped) = compose(tenant.clone(), &bundle, origin).await?;
    let mut processed = i32::try_from(skipped.len()).unwrap_or(i32::MAX);
    progress(tenant.id, id, processed).await?;

    let turns = Arc::new(Semaphore::new(PARALLEL));
    let mut jobs = JoinSet::new();
    for (i, page) in pages.into_iter().enumerate() {
        let (turns, service) = (turns.clone(), state.pdf_service.clone());
        jobs.spawn(async move {
            let _turn = turns.acquire_owned().await.expect("semaforo sempre aperto");
            (i, page.render(service.as_deref()).await)
        });
    }
    let mut files = vec![];
    while let Some(done) = jobs.join_next().await {
        let (i, pdf) = done.map_err(|e| AppError::Internal(e.to_string()))?;
        files.push((i, pdf?));
        processed += 1;
        if processed % PROGRESS_EVERY == 0 {
            progress(tenant.id, id, processed).await?;
        }
    }
    files.sort_unstable_by_key(|(i, _)| *i);
    let files: Vec<Vec<u8>> = files.into_iter().map(|(_, pdf)| pdf).collect();
    let pdf = match files.is_empty() {
        true => None,
        false => Some(crate::pdf::merge(state.pdf_service.as_deref(), files).await?),
    };
    crate::tenancy::run(tenant.id, async || -> Result<(), AppError> {
        let path = match &pdf {
            Some(pdf) => Some(crate::files::put(tenant.id, FILES, pdf).await?),
            None => None,
        };
        let this = DocumentBundle::query().filter(DocumentBundle::id.eq(id));
        update!(this {
            status: "done",
            processed: processed,
            skipped: json!(skipped),
            path: path
        })
        .await?;
        Ok(())
    })
    .await?;
    Ok(())
}

/// Le pagine dei record che hanno un documento, in ordine, e gli altri col motivo.
async fn compose(
    tenant: Tenant,
    bundle: &DocumentBundle,
    origin: &str,
) -> laravel::Result<(Vec<Page>, Vec<SkippedItem>)> {
    let account = bundle.account_id;
    let items = items_of(bundle)?;
    crate::tenancy::run_by(tenant.id, Some(account), None, async || {
        let person_id = db::table("account")
            .filter(col("id").eq(account) & col("status").eq("active"))
            .value::<Uuid>("person_id")
            .await?
            .ok_or(AppError::NotFound)?;
        let current = CurrentAccount {
            id: account,
            person_id,
            tenant,
            two_factor_setup_required: false,
        };
        // i permessi possono essere cambiati mentre la stampa era in coda
        authorize(&current, &items).await?;
        crate::actions::document_templates::ensure_defaults().await?;
        assign_cards(&items).await?;
        let (mut pages, mut skipped) = (vec![], vec![]);
        for item in items {
            let current = &current;
            match crate::sql::savepoint(async || page(current, item, origin).await).await {
                Ok(page) => pages.push(page),
                Err(e) => match e.client_code() {
                    Some(reason) => skipped.push(SkippedItem {
                        id: item.id,
                        reason,
                    }),
                    None => return Err(e.into()),
                },
            }
        }
        Ok((pages, skipped))
    })
    .await
}

/// Dà il codice alle tessere dei soci scelti che non l'hanno ancora. Le persone vanno sempre nello
/// stesso ordine: due stampe insieme si aspettano, senza bloccarsi a vicenda.
async fn assign_cards(items: &[BundleItem]) -> laravel::Result<()> {
    let members: Vec<Uuid> = items
        .iter()
        .filter(|i| i.kind == BundleKind::Membership)
        .map(|i| i.id)
        .collect();
    let people: Vec<Option<Uuid>> = db::table("membership")
        .filter(col("id").is_in(&members))
        .pluck("person_id")
        .await?;
    let people: std::collections::BTreeSet<Uuid> = people.into_iter().flatten().collect();
    for person in people {
        crate::actions::data::portal_cards::ensure_codes(person).await?;
    }
    Ok(())
}

async fn progress(tenant: Uuid, id: Uuid, processed: i32) -> laravel::Result<()> {
    crate::tenancy::run(tenant, async || {
        let this = DocumentBundle::query().filter(DocumentBundle::id.eq(id));
        update!(this {
            processed: processed
        })
        .await?;
        Ok(())
    })
    .await
}

pub async fn mark_failed(tenant: Uuid, id: Uuid) -> laravel::Result<()> {
    crate::tenancy::run(tenant, async || {
        let this = DocumentBundle::query()
            .filter(DocumentBundle::id.eq(id) & DocumentBundle::status.eq("queued"));
        update!(this { status: "failed" }).await?;
        Ok(())
    })
    .await
}

/// Toglie le stampe più vecchie di un giorno, col loro file. La chiama lo scheduler ogni ora.
pub async fn expire() -> Result<usize, AppError> {
    let tenants: Vec<Uuid> = db::table("platform.tenant").pluck("id").await?;
    let mut removed = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || {
            let old = DocumentBundle::query()
                .filter(db::raw!(
                    "created_at < (now() at time zone 'utc') - interval '1 day'"
                ))
                .get()
                .await?;
            let ids: Vec<Uuid> = old.iter().map(|b| b.id).collect();
            DocumentBundle::query()
                .filter(DocumentBundle::id.is_in(&ids))
                .delete()
                .await?;
            for path in old.into_iter().filter_map(|b| b.path) {
                crate::files::forget(path).await?;
            }
            Ok::<_, AppError>(ids.len())
        })
        .await;
        removed += crate::tenancy::logged(tenant, "stampe in blocco scadute", one);
    }
    Ok(removed)
}
