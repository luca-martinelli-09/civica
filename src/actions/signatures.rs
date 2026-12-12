//! Firme dei tutori (analisi §13.3.1) su iscrizioni, documenti emessi e domande di ammissione di un
//! minore: per ogni tipo di offerta, offerta, modello di documento o tipo di tessera l'ente sceglie se basta un tutore, uno con la
//! dichiarazione che l'altro è d'accordo, o servono entrambi. Firmano i tutori con tutela in corso
//! e `can_sign`; ogni firma si registra per tutore, solo in aggiunta.

use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::enrollments::SignatureInput;
use crate::error::AppError;
use crate::models::{GuardianSignature, Guardianship};
use crate::support::time::to_utc;

pub const RULES: [&str; 3] = ["one", "one_with_declaration", "both"];

/// Tutori che oggi possono firmare per il minore.
pub(crate) async fn signing_guardians(ward: Uuid) -> Result<Vec<Uuid>, AppError> {
    Ok(Guardianship::query()
        .filter(Guardianship::ward_id.eq(ward) & Guardianship::can_sign.eq(true))
        .filter(db::raw!(
            "valid_from <= (now() at time zone 'Europe/Rome')::date and (valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date)"
        ))
        .pluck(Guardianship::guardian_id)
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

/// Registra la firma di un tutore su un'iscrizione, un documento o una domanda di ammissione; una seconda firma dello stesso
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
    // una firma già data resta com'è: l'unico vincolo unico oltre alla chiave è tutore e soggetto
    db::table("guardian_signature")
        .insert_or_ignore(values! {
            person_id: ward,
            guardian_id: sig.guardian_id,
            subject_table: subject_table,
            subject_id: subject,
            declaration: sig.declaration,
            channel: channel,
        })
        .await?;
    Ok(())
}

#[derive(Serialize, Default, utoipa::ToSchema)]
pub struct Signature {
    pub guardian_id: Uuid,
    pub name: String,
    pub declaration: bool,
    pub signed_at: DateTime<Utc>,
}

/// Firme dei tutori su un documento emesso o una domanda di ammissione, con i tutori che possono
/// ancora firmare.
#[derive(Serialize, Default, utoipa::ToSchema)]
pub struct DocumentSignatures {
    /// Regola del modello; assente se il documento non chiede firme o la persona non è minorenne.
    pub rule: Option<String>,
    pub signed: Vec<Signature>,
    /// Tutori che possono firmare e non l'hanno ancora fatto.
    pub missing: Vec<GuardianRef>,
    pub complete: bool,
}

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct GuardianRef {
    pub id: Uuid,
    pub name: String,
}

pub(crate) async fn of_subject(
    subject_table: &str,
    subject: Uuid,
    ward: Uuid,
    rule: Option<String>,
) -> Result<DocumentSignatures, AppError> {
    let Some(rule) = rule else {
        return Ok(DocumentSignatures {
            complete: true,
            ..Default::default()
        });
    };
    let signed: Vec<Signature> = GuardianSignature::query()
        .filter(GuardianSignature::subject_table.eq(subject_table))
        .filter(GuardianSignature::subject_id.eq(subject))
        .with(GuardianSignature::guardian)
        .order_by(GuardianSignature::signed_at)
        .get()
        .await?
        .into_iter()
        .map(|s| Signature {
            guardian_id: s.guardian_id,
            name: format!("{} {}", s.guardian.first_name, s.guardian.last_name),
            declaration: s.declaration,
            signed_at: to_utc(s.signed_at),
        })
        .collect();
    let guardians: Vec<GuardianRef> = db::table("guardianship as t")
        .join(
            "person as g",
            col("g.tenant_id").eq(col("t.tenant_id")) & col("g.id").eq(col("t.guardian_id")),
        )
        .select(["g.id"])
        .add_select([db::raw!("g.first_name || ' ' || g.last_name").alias("name")])
        .filter(col("t.ward_id").eq(ward) & col("t.can_sign").eq(true))
        .filter(db::raw!(
            "t.valid_from <= (now() at time zone 'Europe/Rome')::date and (t.valid_to is null or t.valid_to >= (now() at time zone 'Europe/Rome')::date)"
        ))
        .order_by("g.last_name")
        .order_by("g.first_name")
        .get()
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
