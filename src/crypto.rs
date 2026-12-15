//! Cifratura dei segreti per ente (segreto TOTP, credenziali delle integrazioni). Ogni ente ha una
//! chiave dati (`platform.tenant_key`) cifrata con la chiave della piattaforma (`MASTER_KEY`), che
//! sta solo nell'ambiente dell'applicazione. Il testo cifrato è legato a ente e uso (dati associati):
//! copiato in un altro ente o in un'altra colonna non si decifra.

use std::sync::Arc;

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use laravel::db::{self, col, values};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::AppError;

const NONCE_LEN: usize = 12;

/// Chiave dei link firmati (email con link per gestire una prenotazione): impostata col caricamento
/// della chiave della piattaforma.
static LINK_KEY: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();

/// HMAC-SHA256 (RFC 2104), per i link firmati e i webhook in uscita.
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut mac =
        <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC accetta chiavi di ogni lunghezza");
    mac.update(message);
    mac.finalize().into_bytes().into()
}

/// Firma di un link: lega ente, uso e identificativo, così non vale per altro né per un altro ente.
pub fn sign_link(tenant: Uuid, purpose: &str, id: &str) -> String {
    let key = LINK_KEY.get().expect("chiave della piattaforma caricata");
    let mac = hmac_sha256(key, format!("{tenant}|{purpose}|{id}").as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(mac)
}

/// La firma è quella giusta, confrontata in tempo costante.
pub fn link_ok(tenant: Uuid, purpose: &str, id: &str, signature: &str) -> bool {
    let expected = sign_link(tenant, purpose, id);
    expected.len() == signature.len()
        && expected
            .bytes()
            .zip(signature.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

#[derive(Clone)]
pub struct MasterKey(Arc<Aes256Gcm>);

impl MasterKey {
    /// 32 byte in base64 (`openssl rand -base64 32`).
    pub fn from_base64(value: &str) -> Result<Self, String> {
        let bytes = STANDARD
            .decode(value.trim())
            .map_err(|e| format!("MASTER_KEY non è base64: {e}"))?;
        if bytes.len() != 32 {
            return Err(format!(
                "MASTER_KEY deve essere di 32 byte, non {}",
                bytes.len()
            ));
        }
        // la chiave dei link firmati deriva dalla stessa: una sola chiave da custodire
        let mut link = sha2::Sha256::new();
        link.update(b"gestionale/link-firmati/v1");
        link.update(&bytes);
        let _ = LINK_KEY.set(link.finalize().into());
        Ok(Self(Arc::new(Aes256Gcm::new(
            Key::<Aes256Gcm>::from_slice(&bytes),
        ))))
    }

    pub fn from_env() -> Result<Self, String> {
        Self::from_base64(
            &std::env::var("MASTER_KEY").map_err(|_| "MASTER_KEY mancante".to_owned())?,
        )
    }
}

fn seal(cipher: &Aes256Gcm, aad: &[u8], plaintext: &[u8]) -> Vec<u8> {
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let mut out = nonce.to_vec();
    out.extend(
        cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .expect("AES-GCM non fallisce in cifratura"),
    );
    out
}

fn open(cipher: &Aes256Gcm, aad: &[u8], data: &[u8]) -> Result<Vec<u8>, AppError> {
    if data.len() < NONCE_LEN {
        return Err(AppError::Internal("testo cifrato troppo corto".into()));
    }
    let (nonce, ciphertext) = data.split_at(NONCE_LEN);
    cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| AppError::Internal("decifratura non riuscita".into()))
}

fn wrap_aad(tenant_id: Uuid, version: i32) -> Vec<u8> {
    [
        b"tenant_key".as_slice(),
        tenant_id.as_bytes(),
        &version.to_be_bytes(),
    ]
    .concat()
}

fn data_aad(tenant_id: Uuid, context: &str) -> Vec<u8> {
    [tenant_id.as_bytes().as_slice(), context.as_bytes()].concat()
}

async fn tenant_cipher(
    master: &MasterKey,
    tenant_id: Uuid,
    version: Option<i32>,
) -> Result<(i32, Aes256Gcm), AppError> {
    let which = match version {
        Some(v) => col("version").eq(v),
        None => col("active").eq(true),
    };
    let row: Option<(i32, Vec<u8>)> = db::table("platform.tenant_key")
        .select(["version", "wrapped_key"])
        .filter(col("tenant_id").eq(tenant_id) & which)
        .first()
        .await?;
    let (version, wrapped) = match (row, version) {
        (Some(row), _) => row,
        (None, Some(v)) => {
            return Err(AppError::Internal(format!("chiave {v} dell'ente mancante")));
        }
        (None, None) => {
            // prima cifratura dell'ente: si crea la chiave (se due richieste corrono, vince la prima)
            let key = Aes256Gcm::generate_key(&mut OsRng);
            db::table("platform.tenant_key")
                .insert_or_ignore(values! {
                    tenant_id: tenant_id,
                    version: 1,
                    wrapped_key: seal(&master.0, &wrap_aad(tenant_id, 1), &key),
                })
                .await?;
            return Box::pin(tenant_cipher(master, tenant_id, Some(1))).await;
        }
    };
    let key = open(&master.0, &wrap_aad(tenant_id, version), &wrapped)?;
    Ok((version, Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key))))
}

/// Cifra con la chiave attiva dell'ente; `context` dice a che cosa serve (es. `account.totp`).
pub async fn encrypt(
    master: &MasterKey,
    tenant_id: Uuid,
    context: &str,
    plaintext: &[u8],
) -> Result<Vec<u8>, AppError> {
    let (version, cipher) = tenant_cipher(master, tenant_id, None).await?;
    let mut out = version.to_be_bytes().to_vec();
    out.extend(seal(&cipher, &data_aad(tenant_id, context), plaintext));
    Ok(out)
}

pub async fn decrypt(
    master: &MasterKey,
    tenant_id: Uuid,
    context: &str,
    data: &[u8],
) -> Result<Vec<u8>, AppError> {
    let (version, rest) = data
        .split_first_chunk::<4>()
        .ok_or_else(|| AppError::Internal("testo cifrato senza versione".into()))?;
    let (_, cipher) = tenant_cipher(master, tenant_id, Some(i32::from_be_bytes(*version))).await?;
    open(&cipher, &data_aad(tenant_id, context), rest)
}

/// Cifra un segreto della piattaforma, che non è di un ente (segreto TOTP di un operatore): con la
/// chiave della piattaforma, legato a uso e riga come quelli degli enti.
pub fn encrypt_platform(master: &MasterKey, context: &str, id: Uuid, plaintext: &[u8]) -> Vec<u8> {
    seal(&master.0, &data_aad(id, context), plaintext)
}

pub fn decrypt_platform(
    master: &MasterKey,
    context: &str,
    id: Uuid,
    data: &[u8],
) -> Result<Vec<u8>, AppError> {
    open(&master.0, &data_aad(id, context), data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_rfc_4231() {
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        let hex: String = mac.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn dati_associati_legano_il_testo_cifrato() {
        let master =
            MasterKey::from_base64("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=").unwrap();
        let sealed = seal(&master.0, b"a", b"segreto");
        assert_eq!(open(&master.0, b"a", &sealed).unwrap(), b"segreto");
        assert!(open(&master.0, b"b", &sealed).is_err());
        assert_ne!(
            seal(&master.0, b"a", b"segreto"),
            sealed,
            "nonce sempre nuovo"
        );
        assert!(MasterKey::from_base64("corta").is_err());
    }
}
