//! The `.plicobak` file format: the payload ZIP (database, resources, settings, manifest) and
//! the encrypted container around it (magic `ECOPASTEBAK1`, JSON header, Argon2id key,
//! XChaCha20-Poly1305). Published data contract: never change the layout in place.

use std::cell::Cell;
use std::io::SeekFrom;
use std::rc::Rc;

use super::*;
use crate::i18n::commands::Key;

pub(super) const MAGIC: &[u8; 12] = b"ECOPASTEBAK1";

pub(super) const ZIP_MAGIC: &[u8; 2] = b"PK";

pub(super) const HEADER_LEN_BYTES: usize = 4;

pub(super) const MAX_HEADER_BYTES: usize = 64 * 1024;

/// What an encrypted container adds to its payload, at most: magic, header length, header and
/// the Poly1305 tag.
pub(super) const CONTAINER_OVERHEAD_BYTES: u64 =
    (MAGIC.len() + HEADER_LEN_BYTES + MAX_HEADER_BYTES + 16) as u64;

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

const MIB: u64 = 1024 * 1024;

const GIB: u64 = 1024 * MIB;

/// Largest backup file opened for import. Images dominate a backup and are stored as PNG, which
/// deflate cannot shrink, so the file weighs about as much as the image store: 3,000 Retina
/// screenshots of ~3 MB under an unlimited history are ~9 GiB. Encrypted backups are also
/// bounded by memory, since the export holds the payload and its ciphertext in RAM at once.
/// The export refuses a payload over this limit ([`ensure_payload_importable`]), so every backup
/// Plico writes can be imported again.
pub(super) const MAX_BACKUP_FILE_BYTES: u64 = 16 * GIB;

/// Most entries extracted from a payload ZIP: the manifest, the database, the settings and one
/// file per stored resource (an image original and its thumbnail are two).
pub(super) const MAX_PAYLOAD_ENTRIES: usize = 500_000;

/// Longest entry name and deepest entry path accepted. Plico writes names such as
/// `resources/clipboard-images/origin/ab/<hash>.png`: about 100 bytes, five levels.
pub(super) const MAX_ENTRY_NAME_BYTES: usize = 1024;
pub(super) const MAX_ENTRY_DEPTH: usize = 32;

/// Largest sum of the uncompressed sizes the payload entries declare. PNG resources stay the same
/// size inside the ZIP and only the database compresses well, so twice the file limit leaves
/// room for any history the file limit lets in.
pub(super) const MAX_PAYLOAD_UNCOMPRESSED_BYTES: u64 = 2 * MAX_BACKUP_FILE_BYTES;

/// Largest central directory a ZIP64 end record may declare. Plico writes about 180 bytes per
/// entry (header, a ~100 byte name, extra fields), so [`MAX_PAYLOAD_ENTRIES`] take ~90 MiB.
pub(super) const MAX_CENTRAL_DIRECTORY_BYTES: u64 = 256 * MIB;

// The directory of the largest history, overestimated (header, the longest name Plico writes,
// extra fields), fits the limit.
const _: () = assert!(
    (MAX_PAYLOAD_ENTRIES * (46 + "resources/clipboard-images/thumbnail/ab/".len() + 64 + 8 + 64))
        as u64
        <= MAX_CENTRAL_DIRECTORY_BYTES
);

/// Most bytes zip may read while it opens a payload: the central directory plus the end records
/// search over the last 64 KiB and its probes. zip keeps what it reads; a CP437 name or comment
/// is also kept decoded (up to 3 bytes per byte), so opening holds at most about four times
/// this, ~1 GiB, besides the table of at most [`MAX_PAYLOAD_ENTRIES`] entries.
pub(super) const MAX_OPEN_READ_BYTES: u64 = MAX_CENTRAL_DIRECTORY_BYTES + 4 * MIB;

/// The checks run on a payload ZIP before and while it is opened, and before extraction.
#[derive(Debug, Clone, Copy)]
pub(super) struct PayloadLimits {
    pub(super) entries: usize,
    pub(super) uncompressed_bytes: u64,
    pub(super) central_directory_bytes: u64,
    pub(super) open_read_bytes: u64,
}

pub(super) const PAYLOAD_LIMITS: PayloadLimits = PayloadLimits {
    entries: MAX_PAYLOAD_ENTRIES,
    uncompressed_bytes: MAX_PAYLOAD_UNCOMPRESSED_BYTES,
    central_directory_bytes: MAX_CENTRAL_DIRECTORY_BYTES,
    open_read_bytes: MAX_OPEN_READ_BYTES,
};

const EOCD_SIGNATURE: &[u8; 4] = b"PK\x05\x06";

const ZIP64_LOCATOR_SIGNATURE: &[u8; 4] = b"PK\x06\x07";

const ZIP64_EOCD_SIGNATURE: &[u8; 4] = b"PK\x06\x06";

const ZIP64_LOCATOR_LEN: usize = 20;

/// The signature and the size field that start a ZIP64 end record: the size counts the rest.
const ZIP64_EOCD_LEAD_LEN: u64 = 12;

/// Where zip searches the end of central directory record: the last 22 bytes of the record, the
/// longest comment (64 KiB) and a few bytes of its own. A little more is searched here.
const END_RECORD_SEARCH_BYTES: u64 = 66 * 1024;

/// Farthest a ZIP64 end record may start before its locator. Plico's sits right before it (56
/// bytes, no extensible data); only bytes prepended to a ZIP move it, and no backup has them.
const MAX_ZIP64_RECORD_DISTANCE: u64 = 64 * 1024;

const EXTRACT_BUFFER_BYTES: usize = 64 * 1024;

/// What an extracted file takes on disk at least: one 4 KiB block (APFS, NTFS).
const FILE_BLOCK_BYTES: u64 = 4 * 1024;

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

/// The payload ZIP of a backup being imported: a plain backup is the file itself, read from disk;
/// an encrypted one is the decrypted bytes.
pub(super) enum BackupPayload {
    Plain(BufReader<File>),
    Decrypted(Cursor<Zeroizing<Vec<u8>>>),
}

/// Names the variant only: the decrypted bytes are history content.
impl std::fmt::Debug for BackupPayload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Plain(_) => f.write_str("BackupPayload::Plain"),
            Self::Decrypted(_) => f.write_str("BackupPayload::Decrypted"),
        }
    }
}

impl Read for BackupPayload {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(file) => file.read(buf),
            Self::Decrypted(bytes) => bytes.read(buf),
        }
    }
}

impl Seek for BackupPayload {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        match self {
            Self::Plain(file) => file.seek(pos),
            Self::Decrypted(bytes) => bytes.seek(pos),
        }
    }
}

/// Refuses a backup file over [`MAX_BACKUP_FILE_BYTES`] before any of it is read; returns its
/// length.
pub(super) fn ensure_backup_file_size(file: &File) -> Result<u64> {
    let len = file
        .metadata()
        .context("failed to read backup file metadata")?
        .len();
    ensure_backup_len(len)?;

    Ok(len)
}

/// Refuses a backup length over [`MAX_BACKUP_FILE_BYTES`].
pub(super) fn ensure_backup_len(len: u64) -> Result<()> {
    if len > MAX_BACKUP_FILE_BYTES {
        log::warn!("refuse backup of {len} bytes, over the {MAX_BACKUP_FILE_BYTES} byte limit");
        return Err(AppError::user(Key::BackupTooLarge));
    }

    Ok(())
}

/// Opens a backup file and returns its payload ZIP: a plain file as is (streamed from disk), an
/// encrypted container after checking the header and decrypting with `password`.
pub(super) fn read_backup_payload(path: &Path, password: Option<&str>) -> Result<BackupPayload> {
    let mut file = File::open(path).with_context(|| format!("failed to open backup {path:?}"))?;
    let file_len = ensure_backup_file_size(&file)?;

    let mut magic = Vec::with_capacity(MAGIC.len());
    (&mut file)
        .take(MAGIC.len() as u64)
        .read_to_end(&mut magic)
        .with_context(|| format!("failed to read backup {path:?}"))?;
    if magic.starts_with(ZIP_MAGIC) {
        file.rewind()
            .with_context(|| format!("failed to rewind backup {path:?}"))?;
        return Ok(BackupPayload::Plain(BufReader::new(file)));
    }
    if magic != MAGIC {
        return Err(AppError::user(Key::BackupNotValid));
    }

    let header = read_container_header_after_magic(&mut file)?;
    let Some(kdf) = header.kdf else {
        return Err(AppError::user(Key::BackupHeaderInvalid));
    };
    let Some(cipher) = header.cipher else {
        return Err(AppError::user(Key::BackupHeaderInvalid));
    };
    let Some(password) = password else {
        return Err(AppError::user(Key::BackupPasswordRequired));
    };

    let ciphertext_start = file
        .stream_position()
        .context("failed to read backup position")?;
    let ciphertext_len = file_len.saturating_sub(ciphertext_start);
    let mut ciphertext = Vec::new();
    // A failed allocation would abort the process; refuse the file instead.
    ciphertext
        .try_reserve_exact(usize::try_from(ciphertext_len).unwrap_or(usize::MAX))
        .map_err(|_| AppError::user(Key::BackupTooLarge))?;
    (&mut file)
        .take(ciphertext_len)
        .read_to_end(&mut ciphertext)
        .with_context(|| format!("failed to read backup {path:?}"))?;

    let payload = decrypt_payload(ciphertext, password, &kdf, &cipher)?;

    Ok(BackupPayload::Decrypted(Cursor::new(Zeroizing::new(
        payload,
    ))))
}

/// Decrypts the ciphertext in place, so the payload is never held twice.
pub(super) fn decrypt_payload(
    mut ciphertext: Vec<u8>,
    password: &str,
    kdf: &KdfHeader,
    cipher_header: &CipherHeader,
) -> Result<Vec<u8>> {
    if kdf.algorithm != "argon2id" || cipher_header.algorithm != "xchacha20poly1305" {
        return Err(AppError::user(Key::BackupEncryptionUnsupported));
    }
    if kdf.salt.len() != SALT_LEN || cipher_header.nonce.len() != NONCE_LEN {
        return Err(AppError::user(Key::BackupHeaderInvalid));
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
        .decrypt_in_place(&nonce, b"", &mut ciphertext)
        .map_err(|_| AppError::user(Key::BackupWrongPassword))?;

    Ok(ciphertext)
}

/// Extracts a backup payload into a temp dir. The ZIP is opened with bounded memory
/// ([`open_payload_zip`]), then the entries are checked before anything is written: at most
/// [`MAX_PAYLOAD_ENTRIES`], at most [`MAX_PAYLOAD_UNCOMPRESSED_BYTES`] declared in total and no
/// more than the temp volume's free space, and no symbolic link (zip creates links with any
/// target, and the import copies would follow a link out of the data folder, e.g. a link named
/// like an image pointing at a private file; Plico's own export never writes links). While writing, an entry that inflates past its
/// declared size stops the extraction, since a ZIP can lie about it.
///
/// SQLite sidecars of the backup database are deleted after extraction: the export checkpoints
/// the WAL and ships only the main file, so a `-wal` / `-shm` / `-journal` here was crafted, and
/// SQLite would replay it when the database is opened.
pub(super) fn extract_payload_zip<R: Read + Seek>(payload: R) -> Result<TempDir> {
    extract_payload_zip_within(payload, PAYLOAD_LIMITS)
}

/// [`extract_payload_zip`] with explicit limits.
pub(super) fn extract_payload_zip_within<R: Read + Seek>(
    payload: R,
    limits: PayloadLimits,
) -> Result<TempDir> {
    let mut archive = open_payload_zip(payload, limits)?;
    let declared_total = check_payload_entries(&archive, limits)?;
    // Each file takes at least a block on disk, however small it is.
    let needed = (archive.len() as u64)
        .saturating_mul(FILE_BLOCK_BYTES)
        .saturating_add(declared_total);
    let temp_root = std::env::temp_dir();
    ensure_free_space(&temp_root, needed)?;

    let temp =
        tempfile::tempdir_in(&temp_root).context("failed to create temporary import directory")?;
    let mut buffer = vec![0u8; EXTRACT_BUFFER_BYTES];
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .context("failed to read backup zip entry")?;
        let Some(relative) = entry.enclosed_name() else {
            log::warn!("refuse backup payload with an entry outside its folder");
            return Err(AppError::user(Key::BackupNotValid));
        };
        let target = temp.path().join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&target).with_context(|| format!("failed to create {target:?}"))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).with_context(|| format!("failed to create {parent:?}"))?;
        }

        let declared = entry.size();
        let mut file =
            File::create(&target).with_context(|| format!("failed to create {target:?}"))?;
        copy_entry_within(&mut entry, &mut file, declared, &mut buffer)?;
    }
    remove_database_sidecars(temp.path())?;

    Ok(temp)
}

/// Opens a payload ZIP with zip's own parser, with its memory bounded. `ZipArchive::new` sizes
/// its entry table from the count in the end record before it reads any header, then reads that
/// many headers, past the directory size the record declares, keeping every name and extra field
/// in memory. So the ZIP64 end records are checked first ([`check_end_records`]), and zip may
/// read at most `limits.open_read_bytes` until the archive is open.
///
/// The archive must start at offset 0, as every Plico and EcoPaste payload does: zip then probes
/// the offsets the end records give instead of searching the file for header signatures, a search
/// whose cost a crafted file can make quadratic without reading more.
pub(super) fn open_payload_zip<R: Read + Seek>(
    mut payload: R,
    limits: PayloadLimits,
) -> Result<ZipArchive<BudgetedReader<R>>> {
    check_end_records(&mut payload, limits)?;

    let budget = Rc::new(ReadBudget {
        remaining: Cell::new(Some(limits.open_read_bytes)),
        exceeded: Cell::new(false),
    });
    let reader = BudgetedReader {
        inner: payload,
        budget: Rc::clone(&budget),
    };
    let config = zip::read::Config {
        archive_offset: zip::read::ArchiveOffset::Known(0),
    };
    match ZipArchive::with_config(config, reader) {
        Ok(archive) => {
            budget.remaining.set(None);
            Ok(archive)
        }
        Err(err) if budget.exceeded.get() => {
            log::warn!(
                "refuse backup payload whose central directory reads over {} bytes: {err}",
                limits.open_read_bytes
            );
            Err(AppError::user(Key::BackupTooLarge))
        }
        Err(err) => Err(anyhow::Error::new(err)
            .context("failed to read backup zip payload")
            .into()),
    }
}

/// What zip may still read from a payload; `None` once the archive is open.
#[derive(Debug)]
pub(super) struct ReadBudget {
    remaining: Cell<Option<u64>>,
    exceeded: Cell<bool>,
}

/// The payload reader handed to zip: while the budget is armed, a read past it fails.
#[derive(Debug)]
pub(super) struct BudgetedReader<R> {
    inner: R,
    budget: Rc<ReadBudget>,
}

impl<R: Read> Read for BudgetedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let Some(remaining) = self.budget.remaining.get() else {
            return self.inner.read(buf);
        };
        if remaining == 0 && !buf.is_empty() {
            self.budget.exceeded.set(true);
            return Err(std::io::Error::other(
                "backup payload read budget exhausted",
            ));
        }

        let len = buf
            .len()
            .min(usize::try_from(remaining).unwrap_or(usize::MAX));
        let read = self.inner.read(&mut buf[..len])?;
        self.budget
            .remaining
            .set(Some(remaining.saturating_sub(read as u64)));

        Ok(read)
    }
}

impl<R: Seek> Seek for BudgetedReader<R> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

/// Refuses a ZIP64 end record zip could use that declares more than `limits.entries` entries or
/// a central directory over `limits.central_directory_bytes`. Every end of central directory
/// signature in the window zip searches is checked, not only the last one, since zip falls back
/// to earlier ones; for each, every ZIP64 record zip would look at (one that ends at the locator,
/// between the offset the locator declares and the locator). A 32-bit end record declares at
/// most 65,535 entries, under the limit; its directory is bounded by the read budget alone.
pub(super) fn check_end_records<R: Read + Seek>(
    reader: &mut R,
    limits: PayloadLimits,
) -> Result<()> {
    let file_len = reader
        .seek(SeekFrom::End(0))
        .context("failed to read backup payload length")?;
    let start = file_len.saturating_sub(
        END_RECORD_SEARCH_BYTES + MAX_ZIP64_RECORD_DISTANCE + ZIP64_LOCATOR_LEN as u64,
    );
    reader
        .seek(SeekFrom::Start(start))
        .context("failed to seek in backup payload")?;
    let mut tail = Vec::new();
    reader
        .by_ref()
        .take(file_len - start)
        .read_to_end(&mut tail)
        .context("failed to read backup payload end")?;
    reader.rewind().context("failed to rewind backup payload")?;

    let search_from = file_len.saturating_sub(END_RECORD_SEARCH_BYTES) - start;
    let search_from = usize::try_from(search_from).unwrap_or(usize::MAX);
    for eocd in signature_positions(&tail, EOCD_SIGNATURE, search_from, tail.len()) {
        check_zip64_end_record(&tail, start, eocd, limits)?;
    }

    Ok(())
}

/// Checks the ZIP64 records behind the end of central directory signature at `tail[eocd]`;
/// `tail` starts at file offset `start`.
fn check_zip64_end_record(
    tail: &[u8],
    start: u64,
    eocd: usize,
    limits: PayloadLimits,
) -> Result<()> {
    // zip looks for a locator only behind a record with a field set to all ones; without a
    // locator right before it, zip reads the record as a 32-bit one.
    let defers_to_zip64 = tail.get(eocd + 10..eocd + 20).is_some_and(|fields| {
        fields[..2] == [0xff; 2] || fields[2..6] == [0xff; 4] || fields[6..] == [0xff; 4]
    });
    if !defers_to_zip64 {
        return Ok(());
    }
    let Some(locator) = eocd.checked_sub(ZIP64_LOCATOR_LEN) else {
        return Ok(());
    };
    if tail.get(locator..locator + 4) != Some(&ZIP64_LOCATOR_SIGNATURE[..]) {
        return Ok(());
    }
    let Some(record_offset) = le_u64(tail, locator + 8) else {
        return Ok(());
    };
    let locator_offset = start + locator as u64;
    if record_offset >= locator_offset {
        return Ok(());
    }
    let from = record_offset
        .checked_sub(start)
        .filter(|_| locator_offset - record_offset <= MAX_ZIP64_RECORD_DISTANCE)
        .and_then(|from| usize::try_from(from).ok());
    let Some(from) = from else {
        log::warn!(
            "refuse backup payload with a ZIP64 end record {} bytes before its locator",
            locator_offset - record_offset
        );
        return Err(AppError::user(Key::BackupNotValid));
    };

    for record in signature_positions(tail, ZIP64_EOCD_SIGNATURE, from, locator) {
        let ends_at_locator = le_u64(tail, record + 4)
            .and_then(|size| (record as u64 + ZIP64_EOCD_LEAD_LEN).checked_add(size))
            == Some(locator as u64);
        if !ends_at_locator {
            continue;
        }
        let entries = le_u64(tail, record + 24).max(le_u64(tail, record + 32));
        let directory_bytes = le_u64(tail, record + 40);
        if entries.is_some_and(|entries| entries > limits.entries as u64) {
            log::warn!(
                "refuse backup payload declaring over {} entries",
                limits.entries
            );
            return Err(AppError::user(Key::BackupTooLarge));
        }
        if directory_bytes.is_some_and(|bytes| bytes > limits.central_directory_bytes) {
            log::warn!(
                "refuse backup payload declaring a central directory over {} bytes",
                limits.central_directory_bytes
            );
            return Err(AppError::user(Key::BackupTooLarge));
        }
    }

    Ok(())
}

/// Positions in `bytes[from..to]` where `signature` starts.
fn signature_positions<'a>(
    bytes: &'a [u8],
    signature: &'a [u8; 4],
    from: usize,
    to: usize,
) -> impl Iterator<Item = usize> + 'a {
    (from..to.min(bytes.len().saturating_sub(signature.len() - 1)))
        .filter(move |&at| &bytes[at..at + signature.len()] == signature)
}

/// The little-endian `u64` at `bytes[at..at + 8]`, if the slice is that long.
fn le_u64(bytes: &[u8], at: usize) -> Option<u64> {
    let field = bytes.get(at..at.checked_add(8)?)?;

    Some(u64::from_le_bytes(field.try_into().ok()?))
}

/// Refuses an extraction of `needed` bytes that does not fit in the free space of `dir`'s
/// volume. A failed query lets the import go on: extraction still stops at the first failed
/// write.
pub(super) fn ensure_free_space(dir: &Path, needed: u64) -> Result<()> {
    let available = match crate::core::fs::available_space(dir) {
        Ok(available) => available,
        Err(err) => {
            log::warn!("failed to read the free space for a backup import: {err}");
            return Ok(());
        }
    };
    if needed > available {
        log::warn!("refuse backup import of {needed} bytes with {available} bytes free");
        return Err(AppError::user(Key::BackupNoSpace));
    }

    Ok(())
}

/// Checks the entry count, the declared uncompressed total, the name length and depth, and
/// refuses symbolic links, from the central directory already in memory; returns the declared
/// uncompressed total.
fn check_payload_entries<R: Read + Seek>(
    archive: &ZipArchive<R>,
    limits: PayloadLimits,
) -> Result<u64> {
    let entries = archive.len();
    if entries > limits.entries {
        log::warn!(
            "refuse backup payload with {entries} entries, over {}",
            limits.entries
        );
        return Err(AppError::user(Key::BackupTooLarge));
    }

    let mut declared_total = 0u64;
    for index in 0..entries {
        let entry = archive
            .by_index_data(index)
            .context("failed to read backup zip entry")?;
        if entry.is_symlink() {
            log::warn!("refuse backup payload with a symbolic link entry");
            return Err(AppError::user(Key::BackupNotValid));
        }
        let name = entry.name_raw();
        let depth = name
            .iter()
            .filter(|&&byte| matches!(byte, b'/' | b'\\'))
            .count();
        if name.len() > MAX_ENTRY_NAME_BYTES || depth > MAX_ENTRY_DEPTH {
            log::warn!(
                "refuse backup payload entry with a {} byte name",
                name.len()
            );
            return Err(AppError::user(Key::BackupNotValid));
        }
        declared_total = declared_total.saturating_add(entry.size());
        if declared_total > limits.uncompressed_bytes {
            log::warn!(
                "refuse backup payload declaring over {} bytes",
                limits.uncompressed_bytes
            );
            return Err(AppError::user(Key::BackupTooLarge));
        }
    }

    Ok(declared_total)
}

/// Refuses at export a payload that import would refuse (file size, end records, central
/// directory, entry count, declared size), before the backup file is written: every backup Plico
/// writes must import again.
pub(super) fn ensure_payload_importable(payload_path: &Path) -> Result<()> {
    let file = File::open(payload_path)
        .with_context(|| format!("failed to open payload {payload_path:?}"))?;
    let len = file
        .metadata()
        .context("failed to read payload metadata")?
        .len();
    let importable = ensure_backup_len(len.saturating_add(CONTAINER_OVERHEAD_BYTES)).is_ok()
        && match open_payload_zip(BufReader::new(file), PAYLOAD_LIMITS) {
            Ok(archive) => check_payload_entries(&archive, PAYLOAD_LIMITS).is_ok(),
            // A read failure keeps its cause; a refused limit is a user error.
            Err(AppError::Other(err)) => return Err(AppError::Other(err)),
            Err(_) => false,
        };
    if !importable {
        log::warn!("refuse to export a {len} byte payload over the import limits");
        return Err(AppError::user(Key::BackupExportTooLarge));
    }

    Ok(())
}

/// Copies one entry, refusing it as soon as it yields more than its `declared` size. A read
/// error (bad checksum, corrupt deflate stream) means a damaged backup; a write error keeps its
/// cause (e.g. a full disk).
pub(super) fn copy_entry_within<R: Read, W: Write>(
    entry: &mut R,
    writer: &mut W,
    declared: u64,
    buffer: &mut [u8],
) -> Result<()> {
    let mut limited = entry.take(declared.saturating_add(1));
    let mut copied = 0u64;
    loop {
        let read = match limited.read(buffer) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => {
                log::warn!("refuse unreadable backup payload entry: {err}");
                return Err(AppError::user(Key::BackupNotValid));
            }
        };
        copied += read as u64;
        if copied > declared {
            log::warn!("refuse backup payload entry larger than its declared {declared} bytes");
            return Err(AppError::user(Key::BackupNotValid));
        }
        writer
            .write_all(&buffer[..read])
            .context("failed to write extracted backup entry")?;
    }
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
    if header_len == 0 || header_len > MAX_HEADER_BYTES {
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
