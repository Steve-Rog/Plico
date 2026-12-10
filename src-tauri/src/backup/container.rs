//! The `.plicobak` file format: the payload ZIP (database, resources, settings, manifest) and
//! the encrypted container around it (magic `ECOPASTEBAK1`, JSON header, Argon2id key,
//! XChaCha20-Poly1305). Published data contract: never change the layout in place.

use super::*;
use crate::i18n::commands::Key;

pub(super) const MAGIC: &[u8; 12] = b"ECOPASTEBAK1";

pub(super) const ZIP_MAGIC: &[u8; 2] = b"PK";

pub(super) const HEADER_LEN_BYTES: usize = 4;

pub(super) const FORMAT_VERSION: u16 = 1;

pub(super) const ARGON2_MEMORY_KIB: u32 = 64 * 1024;

pub(super) const ARGON2_TIME_COST: u32 = 3;

pub(super) const ARGON2_PARALLELISM: u32 = 1;

// Every v1 Plico and EcoPaste export used 64 MiB, 3 passes and 1 lane. Leave room for
// stronger parameters while bounding the work requested by an untrusted header.
pub(super) const MAX_ARGON2_MEMORY_KIB: u32 = 128 * 1024;
pub(super) const MAX_ARGON2_TIME_COST: u32 = 6;
pub(super) const MAX_ARGON2_PARALLELISM: u32 = 4;

pub(super) const SALT_LEN: usize = 16;

pub(super) const NONCE_LEN: usize = 24;

pub(super) const KEY_LEN: usize = 32;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ContainerHeader {
    format_version: u16,
    mode: BackupContainerMode,
    kdf: Option<KdfHeader>,
    cipher: Option<CipherHeader>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct KdfHeader {
    algorithm: String,
    memory_kib: u32,
    time_cost: u32,
    parallelism: u32,
    salt: Vec<u8>,
}

impl KdfHeader {
    /// Validates imported parameters before Argon2 can allocate memory or derive the key.
    pub(super) fn import_params(&self) -> Result<Params> {
        if self.memory_kib > MAX_ARGON2_MEMORY_KIB
            || self.time_cost > MAX_ARGON2_TIME_COST
            || self.parallelism > MAX_ARGON2_PARALLELISM
        {
            return Err(AppError::user(Key::BackupHeaderInvalid));
        }

        // Below Argon2's minimums (a zero cost, too little memory for the lanes): a damaged header.
        Params::new(
            self.memory_kib,
            self.time_cost,
            self.parallelism,
            Some(KEY_LEN),
        )
        .map_err(|err| {
            log::warn!("backup header has unusable argon2 params: {err}");
            AppError::user(Key::BackupHeaderInvalid)
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CipherHeader {
    algorithm: String,
    nonce: Vec<u8>,
}

pub(super) fn write_payload_zip(
    source_paths: &BackupSourcePaths,
    path: &Path,
    manifest: &BackupManifest,
    target_path: &Path,
) -> Result<()> {
    let file = File::create(path).with_context(|| format!("failed to create payload {path:?}"))?;
    let mut zip = ZipWriter::new(BufWriter::new(file));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("manifest.json", options)
        .context("failed to write backup manifest entry")?;
    let manifest_bytes =
        serde_json::to_vec_pretty(manifest).context("failed to serialize backup manifest")?;
    zip.write_all(&manifest_bytes)
        .context("failed to write backup manifest")?;

    add_optional_file(
        &mut zip,
        &source_paths.db_path,
        &archive_path(DB_ARCHIVE_DIR, Path::new("clipboard.db"))?,
        options,
        target_path,
    )?;
    add_dir_contents(
        &mut zip,
        &source_paths.resources_dir,
        RESOURCES_ARCHIVE_DIR,
        options,
        target_path,
    )?;
    add_optional_file(
        &mut zip,
        &source_paths.settings_path,
        &archive_path(CONFIG_ARCHIVE_DIR, Path::new(SETTINGS_FILENAME))?,
        options,
        target_path,
    )?;

    zip.finish()
        .context("failed to finish backup payload archive")?;

    Ok(())
}

pub(super) fn add_file<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    path: &Path,
    archive_name: &str,
    options: SimpleFileOptions,
) -> Result<()> {
    zip.start_file(archive_name, options)
        .with_context(|| format!("failed to start archive file {archive_name}"))?;
    let mut file = File::open(path).with_context(|| format!("failed to open {path:?}"))?;
    std::io::copy(&mut file, zip).with_context(|| format!("failed to archive {path:?}"))?;

    Ok(())
}

pub(super) fn add_optional_file<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    path: &Path,
    archive_name: &str,
    options: SimpleFileOptions,
    target_path: &Path,
) -> Result<()> {
    if !path.exists() || same_path(path, target_path) {
        return Ok(());
    }

    add_file(zip, path, archive_name, options)
}

pub(super) fn add_dir_contents<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    root: &Path,
    archive_root: &str,
    options: SimpleFileOptions,
    target_path: &Path,
) -> Result<()> {
    if !root.exists() {
        return Ok(());
    }

    for entry in WalkDir::new(root)
        .into_iter()
        .filter_map(std::result::Result::ok)
    {
        let path = entry.path();
        let metadata = entry
            .metadata()
            .with_context(|| format!("failed to read metadata at {path:?}"))?;
        if !metadata.is_file() {
            continue;
        }
        let Some(file_name) = path.file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if should_skip_backup_path(path, file_name, target_path) {
            continue;
        }

        let relative = path
            .strip_prefix(root)
            .with_context(|| format!("failed to strip root {root:?} from {path:?}"))?;
        if is_file_thumbnail(relative) {
            continue;
        }
        let archive_name = archive_path(archive_root, relative)?;
        add_file(zip, path, &archive_name, options)?;
    }

    Ok(())
}

/// Thumbnails of copied image files (`clipboard-images/file-thumbnails/…` under the resources
/// root) stay out of backups: a cache made from files outside the history, rebuilt on demand.
fn is_file_thumbnail(relative: &Path) -> bool {
    relative.starts_with(Path::new("clipboard-images").join(crate::clipboard::FILE_THUMBNAILS_DIR))
}

pub(super) fn archive_path(prefix: &str, relative: &Path) -> Result<String> {
    let mut parts = Vec::new();
    if !prefix.is_empty() {
        parts.push(prefix.to_owned());
    }
    for part in relative.components() {
        let std::path::Component::Normal(value) = part else {
            return app_error("backup path contains unsupported component");
        };
        let value = value
            .to_str()
            .ok_or_else(|| anyhow!("backup path is not valid utf-8"))?;
        parts.push(value.to_owned());
    }

    Ok(parts.join("/"))
}

/// Files left out of the payload: the backup being written itself and temporary / Finder files.
pub(super) fn should_skip_backup_path(path: &Path, file_name: &str, target_path: &Path) -> bool {
    if same_path(path, target_path) {
        return true;
    }

    file_name.ends_with(".tmp")
        || file_name.ends_with(".temp")
        || file_name.starts_with(".tmp")
        || file_name == ".DS_Store"
}

/// Writes the final backup file next to the target through a temporary file (atomic rename):
/// plain mode copies the payload ZIP as is, encrypted mode writes magic + header + ciphertext.
/// Returns the file size.
pub(super) fn write_container(
    target: &Path,
    payload_path: &Path,
    mode: BackupExportMode,
    password: Option<Zeroizing<String>>,
) -> Result<u64> {
    let parent = target
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).with_context(|| format!("failed to create {parent:?}"))?;

    let mut temp = NamedTempFile::new_in(parent)
        .with_context(|| format!("failed to create temporary file under {parent:?}"))?;
    match mode {
        BackupExportMode::Plain => {
            copy_file_into_writer(payload_path, &mut temp)?;
        }
        BackupExportMode::Encrypted => {
            let password = password.ok_or_else(|| anyhow!("missing backup password"))?;
            let mut payload = Vec::new();
            File::open(payload_path)
                .with_context(|| format!("failed to open payload {payload_path:?}"))?
                .read_to_end(&mut payload)
                .context("failed to read backup payload")?;

            let encrypted = encrypt_payload(&payload, &password)?;
            write_header(&mut temp, &encrypted.header)?;
            temp.write_all(&encrypted.ciphertext)
                .context("failed to write encrypted backup payload")?;
        }
    }

    temp.flush().context("failed to flush backup file")?;
    temp.as_file()
        .sync_all()
        .context("failed to sync backup file")?;
    temp.persist(target)
        .map_err(|err| anyhow!(err))
        .with_context(|| format!("failed to persist backup to {target:?}"))?;

    let total_bytes = fs::metadata(target)
        .with_context(|| format!("failed to read backup metadata {target:?}"))?
        .len();

    Ok(total_bytes)
}

pub(super) struct EncryptedPayload {
    pub(super) header: ContainerHeader,
    pub(super) ciphertext: Vec<u8>,
}

pub(super) fn encrypt_payload(payload: &[u8], password: &str) -> Result<EncryptedPayload> {
    let mut salt = [0u8; SALT_LEN];
    let mut nonce = [0u8; NONCE_LEN];
    rand::rngs::OsRng.fill_bytes(&mut salt);
    rand::rngs::OsRng.fill_bytes(&mut nonce);

    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    let params = Params::new(
        ARGON2_MEMORY_KIB,
        ARGON2_TIME_COST,
        ARGON2_PARALLELISM,
        Some(KEY_LEN),
    )
    .context("failed to build argon2 params")?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    argon2
        .hash_password_into(password.as_bytes(), &salt, key.as_mut())
        .context("failed to derive backup key")?;

    let cipher = XChaCha20Poly1305::new_from_slice(key.as_ref())
        .context("failed to initialize backup cipher")?;
    let nonce = XNonce::from(nonce);
    let ciphertext = cipher
        .encrypt(&nonce, payload)
        .map_err(|_| anyhow!("failed to encrypt backup payload"))?;

    Ok(EncryptedPayload {
        header: ContainerHeader {
            format_version: FORMAT_VERSION,
            mode: BackupContainerMode::Encrypted,
            kdf: Some(KdfHeader {
                algorithm: "argon2id".to_owned(),
                memory_kib: ARGON2_MEMORY_KIB,
                time_cost: ARGON2_TIME_COST,
                parallelism: ARGON2_PARALLELISM,
                salt: salt.to_vec(),
            }),
            cipher: Some(CipherHeader {
                algorithm: "xchacha20poly1305".to_owned(),
                nonce: nonce.to_vec(),
            }),
        },
        ciphertext,
    })
}

pub(super) fn write_header<W: Write>(writer: &mut W, header: &ContainerHeader) -> Result<()> {
    let header_bytes = serde_json::to_vec(header).context("failed to serialize backup header")?;
    let header_len: u32 = header_bytes
        .len()
        .try_into()
        .context("backup header is too large")?;

    writer
        .write_all(MAGIC)
        .context("failed to write backup magic")?;
    writer
        .write_all(&header_len.to_le_bytes())
        .context("failed to write backup header length")?;
    writer
        .write_all(&header_bytes)
        .context("failed to write backup header")?;

    Ok(())
}

/// Reads a backup file and returns the payload ZIP bytes: a plain file as is, an encrypted
/// container after checking the header and decrypting with `password`.
pub(super) fn read_backup_payload(path: &Path, password: Option<&str>) -> Result<Vec<u8>> {
    let mut file = File::open(path).with_context(|| format!("failed to open backup {path:?}"))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .with_context(|| format!("failed to read backup {path:?}"))?;

    if bytes.starts_with(ZIP_MAGIC) {
        return Ok(bytes);
    }
    if !bytes.starts_with(MAGIC) {
        return Err(AppError::user(crate::i18n::commands::Key::BackupNotValid));
    }

    let mut cursor = Cursor::new(bytes.as_slice());
    cursor.set_position(MAGIC.len() as u64);
    let header = read_container_header_after_magic(&mut cursor)?;
    let ciphertext_start = cursor.position() as usize;
    let Some(kdf) = header.kdf else {
        return Err(AppError::user(
            crate::i18n::commands::Key::BackupHeaderInvalid,
        ));
    };
    let Some(cipher) = header.cipher else {
        return Err(AppError::user(
            crate::i18n::commands::Key::BackupHeaderInvalid,
        ));
    };
    let Some(password) = password else {
        return Err(AppError::user(
            crate::i18n::commands::Key::BackupPasswordRequired,
        ));
    };

    decrypt_payload(&bytes[ciphertext_start..], password, &kdf, &cipher)
}

pub(super) fn decrypt_payload(
    ciphertext: &[u8],
    password: &str,
    kdf: &KdfHeader,
    cipher_header: &CipherHeader,
) -> Result<Vec<u8>> {
    if kdf.algorithm != "argon2id" || cipher_header.algorithm != "xchacha20poly1305" {
        return Err(AppError::user(
            crate::i18n::commands::Key::BackupEncryptionUnsupported,
        ));
    }
    if kdf.salt.len() != SALT_LEN || cipher_header.nonce.len() != NONCE_LEN {
        return Err(AppError::user(
            crate::i18n::commands::Key::BackupHeaderInvalid,
        ));
    }

    let params = kdf.import_params()?;
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    argon2
        .hash_password_into(password.as_bytes(), &kdf.salt, key.as_mut())
        .context("failed to derive backup key")?;

    let cipher =
        XChaCha20Poly1305::new_from_slice(key.as_ref()).context("failed to initialize cipher")?;
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&cipher_header.nonce);
    let nonce = XNonce::from(nonce);
    cipher
        .decrypt(&nonce, ciphertext)
        .map_err(|_| AppError::user(Key::BackupWrongPassword))
}

/// Extracts a backup payload into a temp dir. A payload with a symbolic link is refused before
/// anything is written: zip creates links with any target, and the import copies would follow a
/// link out of the data folder (e.g. a link named like an image pointing at a private file).
/// Plico's own export never writes links.
///
/// SQLite sidecars of the backup database are deleted after extraction: the export checkpoints
/// the WAL and ships only the main file, so a `-wal` / `-shm` / `-journal` here was crafted, and
/// SQLite would replay it when the database is opened.
pub(super) fn extract_payload_zip(payload: &[u8]) -> Result<TempDir> {
    let cursor = Cursor::new(payload);
    let mut archive = ZipArchive::new(cursor).context("failed to read backup zip payload")?;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .context("failed to read backup zip entry")?;
        if entry.is_symlink() {
            log::warn!("refuse backup payload with a symbolic link entry");
            return Err(AppError::Other(anyhow!(crate::i18n::text(
                crate::i18n::commands::Key::BackupNotValid
            ))));
        }
    }

    let temp = tempfile::tempdir().context("failed to create temporary import directory")?;
    archive
        .extract(temp.path())
        .context("failed to extract backup payload")?;
    remove_database_sidecars(temp.path())?;

    Ok(temp)
}

/// Deletes the extracted backup database's `-wal` / `-shm` / `-journal` (file or folder).
fn remove_database_sidecars(root: &Path) -> Result<()> {
    let db_path = root.join(DB_ARCHIVE_DIR).join(DB_FILENAME);
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut sidecar = db_path.clone().into_os_string();
        sidecar.push(suffix);
        let sidecar = PathBuf::from(sidecar);
        let Ok(metadata) = fs::symlink_metadata(&sidecar) else {
            continue;
        };
        log::warn!("drop SQLite {suffix} entry found in a backup payload");
        let removed = if metadata.is_dir() {
            fs::remove_dir_all(&sidecar)
        } else {
            fs::remove_file(&sidecar)
        };
        removed.with_context(|| format!("failed to remove {sidecar:?}"))?;
    }

    Ok(())
}

/// Tells a plain backup (ZIP) from an encrypted container by its first bytes, reading the
/// header of a container to get its mode.
pub(super) fn inspect_backup_reader<R: Read>(reader: &mut R) -> Result<BackupContainerMode> {
    let mut magic = [0u8; MAGIC.len()];
    let read = reader
        .read(&mut magic)
        .context("failed to read backup magic")?;
    if read >= MAGIC.len() && &magic == MAGIC {
        let header = read_container_header_after_magic(reader)?;
        return Ok(header.mode);
    }
    if read >= ZIP_MAGIC.len() && &magic[..ZIP_MAGIC.len()] == ZIP_MAGIC {
        return Ok(BackupContainerMode::Plain);
    }

    Err(AppError::user(crate::i18n::commands::Key::BackupNotValid))
}

/// Reads the length-prefixed JSON header that follows the magic; refuses empty or oversized
/// headers and other format versions.
pub(super) fn read_container_header_after_magic<R: Read>(
    reader: &mut R,
) -> Result<ContainerHeader> {
    let mut len = [0u8; HEADER_LEN_BYTES];
    reader
        .read_exact(&mut len)
        .context("failed to read backup header length")?;
    let header_len = u32::from_le_bytes(len) as usize;
    if header_len == 0 || header_len > 64 * 1024 {
        return Err(AppError::user(
            crate::i18n::commands::Key::BackupHeaderInvalid,
        ));
    }

    let mut header = vec![0u8; header_len];
    reader
        .read_exact(&mut header)
        .context("failed to read backup header")?;
    let header: ContainerHeader =
        serde_json::from_slice(&header).context("failed to parse backup header")?;
    if header.format_version != FORMAT_VERSION {
        return Err(AppError::user(
            crate::i18n::commands::Key::BackupVersionUnsupported,
        ));
    }

    Ok(header)
}

pub(super) fn copy_file_into_writer<W: Write>(path: &Path, writer: &mut W) -> Result<()> {
    let file = File::open(path).with_context(|| format!("failed to open {path:?}"))?;
    let mut reader = BufReader::new(file);
    std::io::copy(&mut reader, writer).with_context(|| format!("failed to copy {path:?}"))?;

    Ok(())
}
