//! Allegati e immagini dei modelli, nella tabella `media`: una riga per file, i byte cifrati sul
//! disco di Laravel (`files`). Ogni modello ha le sue collezioni (`Collection`), con i tipi
//! ammessi, i limiti e il disco; nelle collezioni «da uno» (il file di un documento, il
//! giustificativo di una spesa, l'immagine) un nuovo caricamento sostituisce il precedente.
//! I file di una riga tolta (o di un proprietario tolto, lo fanno i trigger) restano sul disco fino
//! al lavoro notturno `sweep`.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime};

use axum::http::header;
use axum::response::{IntoResponse, Response};
use laravel::db::col;
use laravel::stream::TryStreamExt as _;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::actions::document_files::{MAX_BYTES, invalid, sniff};
use crate::crypto;
use crate::error::AppError;
use crate::models::Media;
use crate::sql::Fetch as _;

/// Dimensione massima di un'immagine (avatar, foto).
pub const IMAGE_MAX_BYTES: usize = 512 * 1024;
/// File al massimo in una collezione da molti.
pub const MAX_FILES: u64 = 30;
/// Contesto di cifratura dei byte dei documenti «particolari» (art. 9).
const CONTEXT: &str = "person_document.file";
/// I file senza riga più giovani di così non sono orfani: possono essere di una richiesta in corso.
const ORPHAN_AGE: Duration = Duration::from_secs(24 * 3600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Collection {
    DocumentFile,
    AssetFiles,
    ExpenseAttachment,
    TaskFiles,
    ProjectAvatar,
    PersonPhoto,
    OrganizationPhoto,
}

impl Collection {
    const ALL: [Self; 7] = [
        Self::DocumentFile,
        Self::AssetFiles,
        Self::ExpenseAttachment,
        Self::TaskFiles,
        Self::ProjectAvatar,
        Self::PersonPhoto,
        Self::OrganizationPhoto,
    ];

    /// Il `model_type` del proprietario.
    pub fn model_type(self) -> &'static str {
        match self {
            Self::DocumentFile => "person_document",
            Self::AssetFiles => "asset",
            Self::ExpenseAttachment => "expense",
            Self::TaskFiles => "task",
            Self::ProjectAvatar => "project",
            Self::PersonPhoto => "person",
            Self::OrganizationPhoto => "organization",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::DocumentFile => "file",
            Self::AssetFiles | Self::TaskFiles => "files",
            Self::ExpenseAttachment => "attachment",
            Self::ProjectAvatar => "avatar",
            Self::PersonPhoto | Self::OrganizationPhoto => "photo",
        }
    }

    /// Un file solo per proprietario.
    pub fn single(self) -> bool {
        !matches!(self, Self::AssetFiles | Self::TaskFiles)
    }

    /// La cartella dell'ente sul disco.
    pub fn disk(self) -> &'static str {
        match self {
            Self::DocumentFile => "documenti",
            Self::AssetFiles => "beni",
            Self::ExpenseAttachment => "spese",
            Self::TaskFiles => "cose-da-fare",
            Self::ProjectAvatar | Self::PersonPhoto | Self::OrganizationPhoto => "foto",
        }
    }

    fn image(self) -> bool {
        matches!(
            self,
            Self::ProjectAvatar | Self::PersonPhoto | Self::OrganizationPhoto
        )
    }

    fn of(m: &Media) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|c| c.model_type() == m.model_type.name() && c.name() == m.collection)
    }

    /// Il tipo del file, o l'errore della collezione: dai primi byte, non dal nome; il tipo
    /// dichiarato conta solo per i giustificativi delle spese.
    pub fn check(self, bytes: &[u8], declared: Option<&str>) -> Result<String, AppError> {
        match self {
            c if c.image() => match sniff(bytes) {
                Some(t @ ("image/png" | "image/jpeg" | "image/webp"))
                    if !bytes.is_empty() && bytes.len() <= IMAGE_MAX_BYTES =>
                {
                    Ok(t.into())
                }
                _ => Err(AppError::ImageInvalid),
            },
            Self::ExpenseAttachment => {
                if bytes.is_empty() {
                    return Err(crate::actions::ledger::invalid("file vuoto"));
                }
                Ok(declared.unwrap_or("application/octet-stream").to_owned())
            }
            _ => {
                if bytes.is_empty() || bytes.len() > MAX_BYTES {
                    return Err(invalid("file vuoto o oltre 10 MB"));
                }
                sniff(bytes)
                    .map(str::to_owned)
                    .ok_or_else(|| invalid("solo PDF, JPEG, PNG, WebP o HEIC"))
            }
        }
    }

    fn too_many(self) -> AppError {
        invalid(match self {
            Self::TaskFiles => "al massimo 30 file per cosa da fare",
            _ => "al massimo 30 file per bene",
        })
    }
}

/// Le righe di una collezione di un proprietario.
fn of(c: Collection, owner: Uuid) -> laravel::db::Condition {
    col("model_type").eq(c.model_type())
        & col("model_id").eq(owner)
        & col("collection").eq(c.name())
}

async fn master() -> Result<crypto::MasterKey, AppError> {
    Ok(laravel::resolve::<crate::AppState>()
        .await?
        .master_key
        .clone())
}

/// Aggiunge un file alla collezione del proprietario (che il chiamante ha già verificato): lo
/// controlla, lo conta, lo scrive sul disco (cifrato di nuovo con la chiave del documento se
/// `encrypt`) e inserisce la riga. Nelle collezioni da uno toglie prima la riga vecchia e il suo file.
pub async fn add(
    c: Collection,
    owner: Uuid,
    file_name: &str,
    bytes: &[u8],
    declared_type: Option<&str>,
    encrypt: bool,
    by: Option<Uuid>,
) -> Result<Media, AppError> {
    let kind = c.check(bytes, declared_type)?;
    let name: String = file_name.trim().chars().take(200).collect();
    let name = match (name.is_empty(), c.image()) {
        (false, _) => name,
        (true, true) => "immagine".into(),
        (true, false) => return Err(invalid("nome del file")),
    };
    if c.single() {
        clear(c, owner).await?;
    } else if Media::query().filter(of(c, owner)).count().await? >= MAX_FILES {
        return Err(c.too_many());
    }
    let tenant = crate::tenancy::current().await?;
    let sha: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let path = if encrypt {
        let sealed = crypto::encrypt(&master().await?, tenant, CONTEXT, bytes).await?;
        crate::files::put(tenant, c.disk(), &sealed).await?
    } else {
        crate::files::put(tenant, c.disk(), bytes).await?
    };
    // SQL: la riga con il proprietario polimorfico per nome, senza passare dal modello
    let id: Uuid = crate::sql::query(
        "insert into media (model_type, model_id, collection, file_name, content_type, size_bytes, sha256, encrypted, path, uploaded_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) returning id",
    )
    .bind(c.model_type())
    .bind(owner)
    .bind(c.name())
    .bind(&name)
    .bind(&kind)
    .bind(bytes.len() as i32)
    .bind(&sha)
    .bind(encrypt)
    .bind(&path)
    .bind(by)
    .scalar_one()
    .await?;
    Media::find(id).await?.ok_or(AppError::NotFound)
}

/// Il file della collezione (il più recente, se ce n'è più d'uno).
pub async fn first(c: Collection, owner: Uuid) -> laravel::Result<Option<Media>> {
    Media::query()
        .filter(of(c, owner))
        .order_by(Media::created_at.desc())
        .first()
        .await
}

/// L'id dell'ultimo file della collezione di ciascun proprietario, in una sola query (per gli elenchi).
pub async fn latest_ids(c: Collection, owners: &[Uuid]) -> laravel::Result<HashMap<Uuid, Uuid>> {
    if owners.is_empty() {
        return Ok(HashMap::new());
    }
    // SQL: `distinct on` prende il più recente per proprietario
    let rows: Vec<(Uuid, Uuid)> = crate::sql::query(
        "select distinct on (model_id) model_id, id from media
         where model_type = $1 and collection = $2 and model_id = any($3)
         order by model_id, created_at desc",
    )
    .bind(c.model_type())
    .bind(c.name())
    .bind(owners.to_vec())
    .all()
    .await?;
    Ok(rows.into_iter().collect())
}

/// I file della collezione, dal più recente.
pub async fn list(c: Collection, owner: Uuid) -> laravel::Result<Vec<Media>> {
    Media::query()
        .filter(of(c, owner))
        .order_by(Media::created_at.desc())
        .get()
        .await
}

/// Un file della collezione: non esiste se è di un altro proprietario o di un'altra collezione.
pub async fn find(c: Collection, owner: Uuid, id: Uuid) -> Result<Media, AppError> {
    Media::query()
        .filter(of(c, owner) & col("id").eq(id))
        .first()
        .await?
        .ok_or(AppError::NotFound)
}

/// Un file della collezione dal solo id, di qualunque proprietario del modello: per gli
/// indirizzi `/asset-files/{id}`; di un'altra collezione o modello non esiste.
pub async fn find_by_id(c: Collection, id: Uuid) -> Result<Media, AppError> {
    Media::query()
        .filter(
            col("model_type").eq(c.model_type())
                & col("collection").eq(c.name())
                & col("id").eq(id),
        )
        .first()
        .await?
        .ok_or(AppError::NotFound)
}

/// I byte del file, decifrati (anche con la chiave del documento, se serve).
pub async fn read(m: &Media) -> Result<Vec<u8>, AppError> {
    let c = Collection::of(m).ok_or(AppError::NotFound)?;
    let tenant = crate::tenancy::current().await?;
    let data = crate::files::get(tenant, c.disk(), &m.path).await?;
    if m.encrypted {
        crypto::decrypt(&master().await?, tenant, CONTEXT, &data).await
    } else {
        Ok(data)
    }
}

/// Toglie il file: la riga subito, il disco a conferma della transazione.
pub async fn delete(m: Media) -> laravel::Result<()> {
    crate::sql::query("delete from media where id = $1")
        .bind(m.id)
        .exec()
        .await?;
    crate::files::forget(m.path).await
}

/// Toglie tutti i file della collezione.
pub async fn clear(c: Collection, owner: Uuid) -> laravel::Result<()> {
    for m in list(c, owner).await? {
        delete(m).await?;
    }
    Ok(())
}

/// Una copia del file, con il suo file sul disco, per un altro proprietario della stessa collezione.
pub async fn copy(m: &Media, owner: Uuid) -> Result<Media, AppError> {
    let c = Collection::of(m).ok_or(AppError::NotFound)?;
    let tenant = crate::tenancy::current().await?;
    // i byte restano come sono sul disco: `files::get` toglie solo lo strato dell'ente
    let data = crate::files::get(tenant, c.disk(), &m.path).await?;
    let path = crate::files::put(tenant, c.disk(), &data).await?;
    if c.single() {
        clear(c, owner).await?;
    }
    let id: Uuid = crate::sql::query(
        "insert into media (model_type, model_id, collection, file_name, content_type, size_bytes, sha256, encrypted, path, uploaded_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) returning id",
    )
    .bind(c.model_type())
    .bind(owner)
    .bind(c.name())
    .bind(&m.file_name)
    .bind(&m.content_type)
    .bind(m.size_bytes)
    .bind(&m.sha256)
    .bind(m.encrypted)
    .bind(&path)
    .bind(m.uploaded_by_account_id)
    .scalar_one()
    .await?;
    Media::find(id).await?.ok_or(AppError::NotFound)
}

/// L'indirizzo dell'immagine, con l'id del file perché il browser la riprenda quando cambia.
pub fn url(base: &str, m: Option<&Media>) -> Option<String> {
    versioned(base, m.map(|m| m.id))
}

/// Come `url`, dal solo id (per gli elenchi, dove il file è già nella query).
pub fn versioned(base: &str, id: Option<Uuid>) -> Option<String> {
    id.map(|id| format!("{base}?v={id}"))
}

/// L'immagine come risposta: il tipo viene dai byte, e per un anno non si richiede (l'indirizzo
/// cambia con la nuova immagine).
pub async fn serve_image(m: &Media) -> Result<Response, AppError> {
    let data = read(m).await?;
    let kind = sniff(&data).ok_or(AppError::NotFound)?;
    Ok((
        [
            (header::CONTENT_TYPE, kind),
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            ),
        ],
        data,
    )
        .into_response())
}

/// Toglie dal disco dell'ente i file senza riga in `media` più vecchi di un giorno: quelli di una
/// richiesta annullata, di un proprietario tolto o di una riga sostituita. Restituisce quanti.
pub async fn sweep() -> laravel::Result<usize> {
    sweep_older_than(ORPHAN_AGE).await
}

/// Il lavoro notturno: `sweep` per ogni ente attivo, ciascuno nella sua transazione.
pub async fn sweep_all() -> Result<usize, AppError> {
    let tenants: Vec<Uuid> = laravel::db::table("platform.tenant")
        .filter(col("status").eq("active"))
        .pluck("id")
        .await?;
    let mut removed = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || Ok::<_, AppError>(sweep().await?)).await;
        removed += crate::tenancy::logged(tenant, "file orfani tolti", one);
    }
    Ok(removed)
}

pub async fn sweep_older_than(age: Duration) -> laravel::Result<usize> {
    let tenant = crate::tenancy::current().await?;
    let known: HashSet<String> = crate::sql::query("select path from media")
        .scalar_all::<String>()
        .await?
        .into_iter()
        .collect();
    let limit = SystemTime::now() - age;
    let mut removed = 0;
    let mut disks: Vec<&str> = Collection::ALL.iter().map(|c| c.disk()).collect();
    disks.sort_unstable();
    disks.dedup();
    for disk in disks {
        let dir = format!("enti/{tenant}/{disk}");
        let files: Vec<String> = laravel::storage::all_files(&dir)?.try_collect().await?;
        for path in files {
            if known.contains(&path) {
                continue;
            }
            // senza data di modifica si lascia dov'è
            if let Some(modified) = laravel::storage::last_modified(&path).await?
                && modified < limit
            {
                laravel::storage::delete(&path).await?;
                removed += 1;
            }
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

    #[test]
    fn le_immagini() {
        let c = Collection::ProjectAvatar;
        assert_eq!(c.check(PNG, None).unwrap(), "image/png");
        for bad in [&[][..], b"<svg xmlns=", b"%PDF-1.7"] {
            assert!(matches!(c.check(bad, None), Err(AppError::ImageInvalid)));
        }
        let mut big = PNG.to_vec();
        big.resize(600 * 1024, 0);
        assert!(matches!(c.check(&big, None), Err(AppError::ImageInvalid)));
    }

    #[test]
    fn i_file() {
        let c = Collection::AssetFiles;
        assert_eq!(c.check(b"%PDF-1.7", None).unwrap(), "application/pdf");
        assert!(matches!(
            c.check(b"<html>", None),
            Err(AppError::FileInvalid(_))
        ));
    }

    #[test]
    fn l_indirizzo() {
        let id = Uuid::new_v4();
        assert_eq!(
            versioned("/api/projects/x/image", Some(id)).unwrap(),
            format!("/api/projects/x/image?v={id}")
        );
        assert_eq!(versioned("/api/projects/x/image", None), None);
    }
}
