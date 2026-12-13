//! Windows storage for the LAN device key using user-scoped DPAPI.
//!
//! This protection trusts every process running as the same Windows user. Such a process can
//! decrypt or replace `device-key.bin` and impersonate this device to its paired peers. This is
//! an accepted risk of using user-scoped OS protection.

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::slice;

use anyhow::{ensure, Context, Result};
use tempfile::NamedTempFile;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};
use zeroize::{Zeroize, Zeroizing};

use super::KeyStore;
use crate::lan::lan_dir;

const KEY_FILE: &str = "device-key.bin";
const ENTROPY: &[u8] = b"plico-lan-device-key-v1";
const MAX_PROTECTED_KEY_BYTES: usize = 64 * 1024;

/// Persists a user-scoped DPAPI blob in the installation's fixed data directory.
///
/// Wiring this store into elevated Plico requires confining I/O to the bootstrap directory even
/// if a path component is swapped for a reparse point.
pub(in crate::lan) struct WindowsKeyStore {
    dir: PathBuf,
}

impl WindowsKeyStore {
    pub(in crate::lan) fn new(bootstrap_dir: &Path) -> Self {
        Self {
            dir: lan_dir(bootstrap_dir),
        }
    }

    fn path(&self) -> PathBuf {
        self.dir.join(KEY_FILE)
    }
}

impl KeyStore for WindowsKeyStore {
    fn load(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        let file = match fs::File::open(self.path()) {
            Ok(file) => file,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err).context("failed to open LAN device key file"),
        };

        let mut ciphertext = Vec::new();
        file.take(MAX_PROTECTED_KEY_BYTES as u64 + 1)
            .read_to_end(&mut ciphertext)
            .context("failed to read LAN device key file")?;
        ensure!(
            ciphertext.len() <= MAX_PROTECTED_KEY_BYTES,
            "LAN device key file is too large"
        );
        unprotect(&ciphertext).map(Some)
    }

    fn store(&self, pkcs8: &[u8]) -> Result<bool> {
        let ciphertext = protect(pkcs8)?;
        fs::create_dir_all(&self.dir).context("failed to create LAN key directory")?;

        let mut temp =
            NamedTempFile::new_in(&self.dir).context("failed to stage LAN device key")?;
        temp.write_all(ciphertext.bytes()?)
            .context("failed to write staged LAN device key")?;
        temp.as_file()
            .sync_all()
            .context("failed to sync staged LAN device key")?;
        match temp.persist_noclobber(self.path()) {
            Ok(_) => Ok(true),
            Err(err) if err.error.kind() == ErrorKind::AlreadyExists => Ok(false),
            Err(err) => Err(err.error).context("failed to publish LAN device key"),
        }
    }

    #[cfg(test)]
    fn delete(&self) -> Result<()> {
        match fs::remove_file(self.path()) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
            Err(err) => Err(err).context("failed to remove LAN device key file"),
        }
    }
}

/// Owns the buffer returned by DPAPI and wipes it before freeing it.
struct DpapiOutput(CRYPT_INTEGER_BLOB);

impl DpapiOutput {
    fn bytes(&self) -> Result<&[u8]> {
        ensure!(!self.0.pbData.is_null(), "DPAPI returned no LAN key data");
        // SAFETY: DPAPI returned an allocation of cbData bytes. The borrow cannot outlive it.
        Ok(unsafe { slice::from_raw_parts(self.0.pbData, self.0.cbData as usize) })
    }
}

impl Drop for DpapiOutput {
    fn drop(&mut self) {
        if self.0.pbData.is_null() {
            return;
        }

        // SAFETY: The buffer is uniquely owned here and DPAPI requires freeing it with LocalFree.
        unsafe {
            slice::from_raw_parts_mut(self.0.pbData, self.0.cbData as usize).zeroize();
            let _ = LocalFree(HLOCAL(self.0.pbData.cast()));
        }
    }
}

/// Creates the Win32 descriptor for a buffer borrowed for the duration of a DPAPI call.
fn input_blob(bytes: &[u8]) -> Result<CRYPT_INTEGER_BLOB> {
    Ok(CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len()).context("LAN device key data is too large for DPAPI")?,
        // CRYPT_INTEGER_BLOB uses a mutable pointer even when passed as read-only input.
        pbData: bytes.as_ptr().cast_mut(),
    })
}

/// Encrypts for the current Windows user without allowing a DPAPI prompt.
fn protect(pkcs8: &[u8]) -> Result<DpapiOutput> {
    let input = input_blob(pkcs8)?;
    let entropy = input_blob(ENTROPY)?;
    let mut output = CRYPT_INTEGER_BLOB::default();

    // SAFETY: Input descriptors reference live read-only slices. `output` is writable.
    unsafe {
        CryptProtectData(
            &input,
            PCWSTR::null(),
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    }
    .context("DPAPI failed to protect LAN device key")?;
    Ok(DpapiOutput(output))
}

/// Decrypts a DPAPI blob into a zeroizing buffer.
fn unprotect(ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let input = input_blob(ciphertext)?;
    let entropy = input_blob(ENTROPY)?;
    let mut output = CRYPT_INTEGER_BLOB::default();

    // SAFETY: Input descriptors reference live read-only slices. `output` is writable.
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    }
    .context("DPAPI failed to unprotect LAN device key")?;
    let output = DpapiOutput(output);
    Ok(Zeroizing::new(output.bytes()?.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lan::identity::DeviceIdentity;

    #[test]
    fn dpapi_round_trip() -> Result<()> {
        let input = b"synthetic DPAPI test data";
        let ciphertext = protect(input)?;
        assert!(ciphertext.bytes()? != input);
        let plaintext = unprotect(ciphertext.bytes()?)?;
        assert!(plaintext.as_slice() == input);
        assert!(unprotect(b"invalid test blob").is_err());
        Ok(())
    }

    #[test]
    fn installation_key_file_is_created_once() -> Result<()> {
        let bootstrap = tempfile::tempdir()?;
        let store = WindowsKeyStore::new(bootstrap.path());
        let created = DeviceIdentity::load_or_create(&store)?;
        assert!(bootstrap.path().join("lan/device-key.bin").is_file());
        assert!(!store.store(b"replacement test key")?);
        let loaded = DeviceIdentity::load_or_create(&store)?;
        assert_eq!(created.device_id(), loaded.device_id());
        store.delete()?;
        store.delete()?;
        assert!(store.load()?.is_none());
        Ok(())
    }

    #[test]
    fn oversized_key_file_is_refused_before_dpapi() -> Result<()> {
        let bootstrap = tempfile::tempdir()?;
        let store = WindowsKeyStore::new(bootstrap.path());
        fs::create_dir(&store.dir)?;
        fs::File::create(store.path())?.set_len(MAX_PROTECTED_KEY_BYTES as u64 + 1)?;

        let error = store
            .load()
            .err()
            .context("oversized key file was accepted")?;
        assert_eq!(error.to_string(), "LAN device key file is too large");
        Ok(())
    }
}
