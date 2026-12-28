//! Master key: 256 random bits created on first run and protected with DPAPI
//! for the current Windows user. The key file is never overwritten.

use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use sha2::Sha256;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::w;
use zeroize::Zeroizing;

pub const KEY_FILE: &str = "key.bin";
const KEY_LEN: usize = 32;
/// Ties the DPAPI blob to this app, so another program running as the same user
/// cannot unprotect it by accident. The app was called Cajones before 0.5.0: never
/// change this text nor the one of the image files, or the history cannot be opened.
const ENTROPY: &[u8] = b"Cajones master key v1";

pub struct Key(Zeroizing<[u8; KEY_LEN]>);

impl Key {
    pub fn bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// Cipher for image files, with its own key derived from the master key.
    pub fn file_cipher(&self) -> FileCipher {
        let mut sub = Zeroizing::new([0u8; KEY_LEN]);
        Hkdf::<Sha256>::new(None, self.0.as_ref())
            .expand(b"Cajones image files v1", sub.as_mut())
            .expect("32 bytes is a valid HKDF-SHA256 output length");
        FileCipher(XChaCha20Poly1305::new(&(*sub).into()))
    }

    /// Lowercase hex, as SQLCipher expects for a raw key.
    pub fn hex(&self) -> Zeroizing<String> {
        let mut out = Zeroizing::new(String::with_capacity(KEY_LEN * 2));
        for b in self.0.iter() {
            out.push(char::from_digit((b >> 4) as u32, 16).unwrap());
            out.push(char::from_digit((b & 0xf) as u32, 16).unwrap());
        }
        out
    }
}

/// Encrypts files stored outside the database (images and thumbnails).
/// Layout: `MAGIC | 24-byte random nonce | ciphertext + tag`. The file name is
/// authenticated, so swapping two files on disk makes both fail to open.
pub struct FileCipher(XChaCha20Poly1305);

const FILE_MAGIC: &[u8; 4] = b"CJI1";
const NONCE_LEN: usize = 24;

#[derive(Debug)]
pub struct OpenFileError;

impl fmt::Display for OpenFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "El archivo cifrado está dañado o no es de este historial.")
    }
}

impl std::error::Error for OpenFileError {}

impl FileCipher {
    pub fn seal(&self, name: &str, plain: &[u8]) -> Result<Vec<u8>, KeyError> {
        let mut nonce = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|_| KeyError::Random)?;
        let aad = file_aad(name);
        let sealed = self
            .0
            .encrypt(&XNonce::from(nonce), Payload { msg: plain, aad: &aad })
            .map_err(|_| KeyError::Protect)?;
        let mut out = Vec::with_capacity(FILE_MAGIC.len() + NONCE_LEN + sealed.len());
        out.extend_from_slice(FILE_MAGIC);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    pub fn open(&self, name: &str, data: &[u8]) -> Result<Zeroizing<Vec<u8>>, OpenFileError> {
        let rest = data.strip_prefix(FILE_MAGIC.as_slice()).ok_or(OpenFileError)?;
        if rest.len() < NONCE_LEN {
            return Err(OpenFileError);
        }
        let (nonce, sealed) = rest.split_at(NONCE_LEN);
        let nonce: [u8; NONCE_LEN] = nonce.try_into().map_err(|_| OpenFileError)?;
        let aad = file_aad(name);
        self.0
            .decrypt(&XNonce::from(nonce), Payload { msg: sealed, aad: &aad })
            .map(Zeroizing::new)
            .map_err(|_| OpenFileError)
    }
}

fn file_aad(name: &str) -> Vec<u8> {
    [FILE_MAGIC.as_slice(), name.as_bytes()].concat()
}

#[derive(Debug)]
pub enum KeyError {
    /// The key file exists but DPAPI refused to open it (other user, or another Windows install).
    Unreadable,
    /// The key file is missing but data from a previous key exists.
    Missing,
    /// The key file has an unexpected size after unprotecting.
    Corrupt,
    Io(std::io::Error),
    Random,
    Protect,
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyError::Unreadable => write!(
                f,
                "No se pudo abrir la clave del historial. Solo puede abrirla el usuario de Windows que la creó, en este mismo equipo."
            ),
            KeyError::Missing => write!(
                f,
                "Falta el archivo de la clave, pero el historial existe. No se creará una clave nueva para no perderlo."
            ),
            KeyError::Corrupt => write!(f, "El archivo de la clave está dañado."),
            KeyError::Io(e) => write!(f, "No se pudo leer o guardar la clave: {e}"),
            KeyError::Random => write!(f, "Windows no pudo generar números aleatorios."),
            KeyError::Protect => write!(f, "Windows no pudo proteger la clave."),
        }
    }
}

impl std::error::Error for KeyError {}

/// Opens the key in `dir`, or creates it if this is a fresh install.
/// `existing_data` tells whether something encrypted with a previous key is present;
/// in that case a missing key is an error, never a reason to make a new one.
pub fn load_or_create(dir: &Path, existing_data: bool) -> Result<Key, KeyError> {
    let path = dir.join(KEY_FILE);
    match fs::read(&path) {
        Ok(blob) => unprotect(&blob),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if existing_data {
                return Err(KeyError::Missing);
            }
            create(dir)
        }
        Err(e) => Err(KeyError::Io(e)),
    }
}

fn create(dir: &Path) -> Result<Key, KeyError> {
    fs::create_dir_all(dir).map_err(KeyError::Io)?;
    let mut raw = Zeroizing::new([0u8; KEY_LEN]);
    getrandom::fill(raw.as_mut()).map_err(|_| KeyError::Random)?;
    let blob = protect(raw.as_ref())?;

    // create_new: if another process won the race, fail instead of replacing its key.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(KEY_FILE))
        .map_err(KeyError::Io)?;
    file.write_all(&blob).map_err(KeyError::Io)?;
    file.sync_all().map_err(KeyError::Io)?;
    Ok(Key(raw))
}

fn protect(data: &[u8]) -> Result<Vec<u8>, KeyError> {
    let input = blob_of(data);
    let entropy = blob_of(ENTROPY);
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &input,
            w!("Cliparium"),
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
        .map_err(|_| KeyError::Protect)?;
        Ok(take_blob(out).to_vec())
    }
}

fn unprotect(blob: &[u8]) -> Result<Key, KeyError> {
    let input = blob_of(blob);
    let entropy = blob_of(ENTROPY);
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
        .map_err(|_| KeyError::Unreadable)?;
    }
    let plain = unsafe { take_blob(out) };
    let raw: [u8; KEY_LEN] = plain.as_slice().try_into().map_err(|_| KeyError::Corrupt)?;
    Ok(Key(Zeroizing::new(raw)))
}

fn blob_of(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        // DPAPI does not write through pbData for input blobs.
        pbData: data.as_ptr() as *mut u8,
    }
}

/// Copies a DPAPI output blob into zeroizing memory and releases the original.
unsafe fn take_blob(blob: CRYPT_INTEGER_BLOB) -> Zeroizing<Vec<u8>> {
    unsafe {
        let slice = std::slice::from_raw_parts(blob.pbData, blob.cbData as usize);
        let copy = Zeroizing::new(slice.to_vec());
        std::ptr::write_bytes(blob.pbData, 0, blob.cbData as usize);
        LocalFree(Some(HLOCAL(blob.pbData as *mut _)));
        copy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_then_reopens_same_key() {
        let dir = tempfile::tempdir().unwrap();
        let first = load_or_create(dir.path(), false).unwrap();
        let second = load_or_create(dir.path(), true).unwrap();
        assert_eq!(first.bytes(), second.bytes());
    }

    #[test]
    fn key_file_is_not_the_raw_key() {
        let dir = tempfile::tempdir().unwrap();
        let key = load_or_create(dir.path(), false).unwrap();
        let on_disk = fs::read(dir.path().join(KEY_FILE)).unwrap();
        assert!(!on_disk.windows(KEY_LEN).any(|w| w == key.bytes()));
    }

    #[test]
    fn missing_key_with_existing_data_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(load_or_create(dir.path(), true), Err(KeyError::Missing)));
        assert!(!dir.path().join(KEY_FILE).exists());
    }

    #[test]
    fn damaged_key_is_reported_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(KEY_FILE), b"not a dpapi blob").unwrap();
        assert!(matches!(load_or_create(dir.path(), true), Err(KeyError::Unreadable)));
        assert_eq!(fs::read(dir.path().join(KEY_FILE)).unwrap(), b"not a dpapi blob");
    }

    #[test]
    fn file_cipher_round_trip_and_tamper_checks() {
        let key = Key(Zeroizing::new([7; KEY_LEN]));
        let cipher = key.file_cipher();
        let plain = b"\x89PNG fake image bytes";
        let sealed = cipher.seal("a.png", plain).unwrap();
        assert!(!sealed.windows(4).any(|w| w == b"\x89PNG"));
        assert_eq!(cipher.open("a.png", &sealed).unwrap().as_slice(), plain);

        assert!(cipher.open("b.png", &sealed).is_err(), "file name is authenticated");
        let mut flipped = sealed.clone();
        *flipped.last_mut().unwrap() ^= 1;
        assert!(cipher.open("a.png", &flipped).is_err());
        assert!(cipher.open("a.png", b"CJI1short").is_err());

        let other = Key(Zeroizing::new([8; KEY_LEN])).file_cipher();
        assert!(other.open("a.png", &sealed).is_err());
    }

    #[test]
    fn sealing_twice_never_repeats() {
        let cipher = Key(Zeroizing::new([7; KEY_LEN])).file_cipher();
        assert_ne!(cipher.seal("x", b"same").unwrap(), cipher.seal("x", b"same").unwrap());
    }

    #[test]
    fn hex_is_64_lowercase_chars() {
        let key = Key(Zeroizing::new([0xab; KEY_LEN]));
        assert_eq!(key.hex().as_str(), "ab".repeat(KEY_LEN));
    }
}
