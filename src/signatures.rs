//! Firme dei tutori (analisi §13.3.1) su iscrizioni e documenti emessi a un minore: per ogni tipo
//! di offerta, offerta o modello di documento l'ente sceglie se basta un tutore, uno con la
//! dichiarazione che l'altro è d'accordo, o servono entrambi. Firmano i tutori con tutela in corso
//! e `can_sign`; ogni firma si registra per tutore, solo in aggiunta.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::enrollments::SignatureInput;
use crate::error::{AppError, ErrorBody};
use crate::permissions::PERSON_WRITE;

pub const RULES: [&str; 3] = ["one", "one_with_declaration", "both"];

/// Tutori che oggi possono firmare per il minore.
pub(crate) async fn signing_guardians(ward: Uuid) -> Result<Vec<Uuid>, AppError> {
    Ok(crate::sql::query(
        "select guardian_id from guardianship where ward_id = $1 and can_sign
           and valid_from <= current_date and (valid_to is null or valid_to >= current_date)",
    )
    .bind(ward)
    .scalar_all()
    .await?)
}

/// Le firme raccolte (tutore, dichiarazione) bastano per la regola?
pub(crate) fn complete(rule: &str, guardians: &[Uuid], signed: &[(Uuid, bool)]) -> bool {
    let signed_by = |g: &Uuid| signed.iter().any(|(s, _)| s == g);
    let all = !guardians.is_empty() && guardians.iter().all(signed_by);
    match rule {
        "one" => guardians.iter().any(signed_by),
        "one_with_declaration" => all || signed.iter().any(|(g, d)| *d && guardians.contains(g)),
        _ => all,
    }
}

/// Registra la firma di un tutore su un'iscrizione o un documento; una seconda firma dello stesso
/// tutore non cambia nulla.
pub(crate) async fn record(
    subject_table: &str,
    subject: Uuid,
    ward: Uuid,
    sig: &SignatureInput,
    channel: &str,
) -> Result<(), AppError> {
    if !signing_guardians(ward).await?.contains(&sig.guardian_id) {
        return Err(AppError::SignatureNotAllowed);
    }
    crate::sql::query(
        "insert into guardian_signature (person_id, guardian_id, subject_table, subject_id, declaration, channel)
         values ($1, $2, $3, $4, $5, $6)
         on conflict (tenant_id, subject_table, subject_id, guardian_id) do nothing",
    )
    .bind(ward)
    .bind(sig.guardian_id)
    .bind(subject_table)
    .bind(subject)
    .bind(sig.declaration)
    .bind(channel).exec()
    .await?;
    Ok(())
}

#[derive(Serialize, Default, sqlx::FromRow, utoipa::ToSchema)]
pub struct Signature {
    pub guardian_id: Uuid,
    pub name: String,
    pub declaration: bool,
    pub signed_at: DateTime<Utc>,
}

/// Firme dei tutori su un documento emesso, con i tutori che possono ancora firmare.
#[derive(Serialize, Default, utoipa::ToSchema)]
pub struct DocumentSignatures {
    /// Regola del modello; assente se il documento non chiede firme o la persona non è minorenne.
    pub rule: Option<String>,
    pub signed: Vec<Signature>,
    /// Tutori che possono firmare e non l'hanno ancora fatto.
    pub missing: Vec<GuardianRef>,
    pub complete: bool,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct GuardianRef {
    pub id: Uuid,
    pub name: String,
}

pub(crate) async fn of_document(
    document: Uuid,
    ward: Uuid,
    rule: Option<String>,
) -> Result<DocumentSignatures, AppError> {
    let Some(rule) = rule else {
        return Ok(DocumentSignatures {
            complete: true,
            ..Default::default()
        });
    };
    let signed: Vec<Signature> = crate::sql::query(
        "select s.guardian_id, g.first_name || ' ' || g.last_name as name, s.declaration, s.signed_at
         from guardian_signature s join person g on g.tenant_id = s.tenant_id and g.id = s.guardian_id
         where s.subject_table = 'issued_document' and s.subject_id = $1 order by s.signed_at",
    )
    .bind(document).all()
    .await?;
    let guardians: Vec<GuardianRef> = crate::sql::query(
        "select g.id, g.first_name || ' ' || g.last_name as name
         from guardianship t join person g on g.tenant_id = t.tenant_id and g.id = t.guardian_id
         where t.ward_id = $1 and t.can_sign
           and t.valid_from <= current_date and (t.valid_to is null or t.valid_to >= current_date)
         order by g.last_name, g.first_name",
    )
    .bind(ward)
    .all()
    .await?;
    let ids: Vec<Uuid> = guardians.iter().map(|g| g.id).collect();
    let pairs: Vec<(Uuid, bool)> = signed
        .iter()
        .map(|s| (s.guardian_id, s.declaration))
        .collect();
    let complete = complete(&rule, &ids, &pairs);
    Ok(DocumentSignatures {
        rule: Some(rule),
        missing: guardians
            .into_iter()
            .filter(|g| !signed.iter().any(|s| s.guardian_id == g.id))
            .collect(),
        signed,
        complete,
    })
}

/// Firma di un tutore su un documento emesso a un minore. Permesso `person.write`.
#[utoipa::path(post, path = "/issued-documents/{id}/signatures", tag = "documents",
    params(("id" = Uuid, Path)), request_body = SignatureInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`enrollment.signature_not_allowed`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn sign_document(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(sig): Json<SignatureInput>,
) -> Result<StatusCode, AppError> {
    current.require(PERSON_WRITE).await?;
    let ward: Option<Uuid> = crate::sql::query(
        "select person_id from issued_document where id = $1 and person_id is not null",
    )
    .bind(id)
    .scalar_optional()
    .await?;
    let ward = ward.ok_or(AppError::NotFound)?;
    record("issued_document", id, ward, &sig, "desk").await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regole_delle_firme() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert!(complete("one", &[a, b], &[(a, false)]));
        assert!(!complete("both", &[a, b], &[(a, false)]));
        assert!(complete("both", &[a, b], &[(a, false), (b, false)]));
        assert!(!complete("one_with_declaration", &[a, b], &[(a, false)]));
        assert!(complete("one_with_declaration", &[a, b], &[(b, true)]));
        // nessun tutore che possa firmare: resta da firmare
        assert!(!complete("both", &[], &[]));
        assert!(!complete("one", &[], &[]));
    }
}
