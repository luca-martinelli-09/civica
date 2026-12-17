//! Il server di posta e il mittente dell'ente (`mail_server`), con la password cifrata con la chiave
//! dell'ente. Senza, le email partono dal server dell'installazione (`SMTP_URL`, `MAIL_FROM_ADDRESS`).

use laravel::db::{self, col, values};
use laravel::mail::Address;
use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::models::MailServer;
use crate::smtp::{Encryption, Server};
use crate::sql::Fetch as _;

const CONTEXT: &str = "mail_server.password";

/// Da dove e a nome di chi partono le email dell'ente; la password è in chiaro solo in memoria.
#[derive(Clone)]
pub struct Sender {
    pub server: Server,
    pub from: Address,
}

/// Il mittente dell'ente della transazione, se l'ha impostato.
pub async fn sender(state: &AppState) -> Result<Option<Sender>, AppError> {
    let Some(s) = MailServer::query().first().await? else {
        return Ok(None);
    };
    let password = match &s.secret_enc {
        Some(enc) => {
            let plain =
                crate::crypto::decrypt(&state.master_key, s.tenant_id, CONTEXT, enc).await?;
            Some(String::from_utf8(plain).map_err(|e| AppError::Internal(e.to_string()))?)
        }
        None => None,
    };
    let port = u16::try_from(s.port).map_err(|e| AppError::Internal(e.to_string()))?;
    let encryption = Encryption::parse(&s.encryption)
        .ok_or_else(|| AppError::Internal(format!("cifratura {}", s.encryption)))?;
    Ok(Some(Sender {
        server: Server {
            host: s.host,
            port,
            encryption,
            username: s.username,
            password,
        },
        from: Address::new(s.from_address).with_name(s.from_name),
    }))
}

/// Lo slug dell'ente, per gli header di tracciamento, e l'indirizzo delle risposte se l'ha impostato.
pub async fn slug_and_reply_to(tenant: Uuid) -> laravel::Result<(String, Option<String>)> {
    db::table("platform.tenant")
        .select(["slug", "reply_to"])
        .filter(col("id").eq(tenant))
        .first()
        .await?
        .ok_or_else(|| laravel::Error::msg("ente sconosciuto"))
}

pub async fn set_reply_to(tenant: Uuid, address: Option<&str>) -> laravel::Result<()> {
    db::table("platform.tenant")
        .filter(col("id").eq(tenant))
        .update(values! { reply_to: address })
        .await?;
    Ok(())
}

/// Salva server e mittente, già provati.
pub async fn save(state: &AppState, tenant: Uuid, sender: &Sender) -> Result<(), AppError> {
    let server = &sender.server;
    let secret = match &server.password {
        Some(p) => {
            Some(crate::crypto::encrypt(&state.master_key, tenant, CONTEXT, p.as_bytes()).await?)
        }
        None => None,
    };
    // SQL: upsert sul vincolo di un server per ente
    crate::sql::query(
        "insert into mail_server (host, port, encryption, username, secret_enc, from_address, from_name)
         values ($1, $2, $3, $4, $5, $6, $7)
         on conflict (tenant_id) do update
            set host = excluded.host, port = excluded.port, encryption = excluded.encryption,
                username = excluded.username, secret_enc = excluded.secret_enc,
                from_address = excluded.from_address, from_name = excluded.from_name",
    )
    .bind(&server.host)
    .bind(i32::from(server.port))
    .bind(server.encryption.as_str())
    .bind(&server.username)
    .bind(secret)
    .bind(sender.from.email())
    .bind(sender.from.name().unwrap_or_default())
    .exec()
    .await?;
    Ok(())
}
