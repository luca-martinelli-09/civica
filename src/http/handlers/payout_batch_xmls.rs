//! Il file pain.001 di una distinta SEPA, da caricare nell'home banking.

use axum::response::{IntoResponse, Response};
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::staff::IBAN_CONTEXT;
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::models::{LegalEntity, PayoutBatch as Batch, StaffPolicy};
use crate::support::time::{to_naive, to_utc};

/// Il file pain.001.001.09 della distinta, da caricare nell'home banking dell'entità.
/// Permesso `payout.manage`.
#[utoipa::path(get, path = "/payout-batches/{payout_batch}/xml", tag = "staff", params(("payout_batch" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "pain.001", content_type = "application/xml"), (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> Result<Response, AppError> {
    use crate::bank_files::{euros, xml_escape};
    current.authorize(StaffPolicy::pay, ()).await?;
    let batch = Batch::find(id).await?.ok_or(AppError::NotFound)?;
    let entity = LegalEntity::find_or_fail(batch.legal_entity_id).await?;
    let (name, debtor_iban) = (entity.name, entity.sepa_iban);
    let (execution, created) = (to_naive(batch.execution_date), to_utc(batch.created_at));
    let rows = crate::actions::data::payout_batches::transfers(id).await?;
    let mut transfers = String::new();
    let mut total = 0;
    for (line, holder, enc, text, amount) in &rows {
        let iban = String::from_utf8(
            crypto::decrypt(&state.master_key, current.tenant.id, IBAN_CONTEXT, enc).await?,
        )
        .map_err(|e| AppError::Internal(e.to_string()))?;
        total += amount;
        transfers.push_str(&format!(
            "<CdtTrfTxInf><PmtId><EndToEndId>{}</EndToEndId></PmtId><Amt><InstdAmt Ccy=\"EUR\">{}</InstdAmt></Amt>\
<Cdtr><Nm>{}</Nm></Cdtr><CdtrAcct><Id><IBAN>{iban}</IBAN></Id></CdtrAcct>\
<RmtInf><Ustrd>{}</Ustrd></RmtInf></CdtTrfTxInf>",
            line.simple().to_string().to_uppercase(),
            euros(*amount),
            xml_escape(holder),
            xml_escape(&text.chars().take(140).collect::<String>()),
        ));
    }
    let msg = id.simple().to_string().to_uppercase();
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pain.001.001.09\"><CstmrCdtTrfInitn>\
<GrpHdr><MsgId>{msg}</MsgId><CreDtTm>{}</CreDtTm><NbOfTxs>{}</NbOfTxs><CtrlSum>{}</CtrlSum><InitgPty><Nm>{}</Nm></InitgPty></GrpHdr>\
<PmtInf><PmtInfId>{msg}</PmtInfId><PmtMtd>TRF</PmtMtd><NbOfTxs>{}</NbOfTxs><CtrlSum>{}</CtrlSum>\
<PmtTpInf><SvcLvl><Cd>SEPA</Cd></SvcLvl></PmtTpInf><ReqdExctnDt><Dt>{execution}</Dt></ReqdExctnDt>\
<Dbtr><Nm>{}</Nm></Dbtr><DbtrAcct><Id><IBAN>{}</IBAN></Id></DbtrAcct><DbtrAgt><FinInstnId/></DbtrAgt><ChrgBr>SLEV</ChrgBr>\
{transfers}</PmtInf></CstmrCdtTrfInitn></Document>",
        created.format("%Y-%m-%dT%H:%M:%S"),
        rows.len(),
        euros(total),
        xml_escape(&name),
        rows.len(),
        euros(total),
        xml_escape(&name),
        debtor_iban.unwrap_or_default(),
    );
    Ok((
        [
            (
                axum::http::header::CONTENT_TYPE,
                "application/xml".to_owned(),
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"bonifici-{execution}.xml\""),
            ),
        ],
        body,
    )
        .into_response())
}
