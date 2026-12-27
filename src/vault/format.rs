//! `vault.bin`: a header, a random nonce, then the sealed entries.
//!
//! Each entry is three strings, each preceded by its length as a little-endian
//! `u32`. The header is authenticated together with the entries.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use zeroize::Zeroizing;

/// The last byte is the format version.
const HEADER: &[u8; 8] = b"MXTERMP\x01";
const NONCE_LENGTH: usize = 24;

pub struct Entry {
    pub id: String,
    /// Destination the password was saved for; see `Session::password_binding`.
    pub binding: String,
    pub password: Zeroizing<String>,
}

pub fn seal(entries: &[Entry], key: &[u8; 32]) -> Vec<u8> {
    let fields = || entries.iter().flat_map(|e| [&e.id, &e.binding, &*e.password]);
    // Sized up front: growing would leave unwiped copies behind.
    let size = fields().map(|field| 4 + field.len()).sum();
    let mut plain = Zeroizing::new(Vec::with_capacity(size));
    for field in fields() {
        let length = u32::try_from(field.len()).expect("fields are short");
        plain.extend_from_slice(&length.to_le_bytes());
        plain.extend_from_slice(field.as_bytes());
    }
    let nonce: [u8; NONCE_LENGTH] = crate::random::bytes();
    let sealed = XChaCha20Poly1305::new(key.into())
        .encrypt(&XNonce::from(nonce), Payload { msg: &plain, aad: HEADER })
        .expect("the vault is far below the cipher's size limit");
    [HEADER, &nonce[..], &sealed].concat()
}

pub fn open(bytes: &[u8], key: &[u8; 32]) -> Result<Vec<Entry>, &'static str> {
    let (header, rest) = bytes.split_first_chunk::<8>().ok_or("it is incomplete")?;
    if header[..7] != HEADER[..7] {
        return Err("it is not a password file");
    }
    if header[7] != HEADER[7] {
        return Err("it was written by a different version of the app");
    }
    let (nonce, sealed) = rest.split_first_chunk::<NONCE_LENGTH>().ok_or("it is incomplete")?;
    let plain = XChaCha20Poly1305::new(key.into())
        .decrypt(&XNonce::from(*nonce), Payload { msg: sealed, aad: HEADER })
        .map_err(|_| "it is damaged, or was encrypted with a different key")?;
    parse(&Zeroizing::new(plain)).ok_or("its content is not valid")
}

fn parse(mut plain: &[u8]) -> Option<Vec<Entry>> {
    let mut entries = Vec::new();
    while !plain.is_empty() {
        let mut field = || {
            let (length, rest) = plain.split_first_chunk::<4>()?;
            let (text, rest) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
            plain = rest;
            std::str::from_utf8(text).ok()
        };
        entries.push(Entry {
            id: field()?.to_owned(),
            binding: field()?.to_owned(),
            password: Zeroizing::new(field()?.to_owned()),
        });
    }
    Some(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [7; 32];

    fn entry(id: &str, password: &str) -> Entry {
        let password = Zeroizing::new(password.to_owned());
        Entry { id: id.into(), binding: "me@host:".into(), password }
    }

    #[test]
    fn round_trip_without_visible_content() {
        let sealed = seal(&[entry("one", "pässwörd\n\"x"), entry("two", "")], &KEY);
        for visible in [&b"one"[..], b"me@host", b"\"x"] {
            assert!(!sealed.windows(visible.len()).any(|window| window == visible));
        }
        let entries = open(&sealed, &KEY).ok().unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(*entries[0].password, "pässwörd\n\"x");
        assert_eq!((entries[1].id.as_str(), entries[1].password.as_str()), ("two", ""));
        assert!(open(&seal(&[], &KEY), &KEY).ok().unwrap().is_empty());
    }

    #[test]
    fn every_seal_uses_a_new_nonce() {
        let entries = [entry("one", "same")];
        assert_ne!(seal(&entries, &KEY), seal(&entries, &KEY));
    }

    #[test]
    fn rejects_wrong_key_and_any_change() {
        let sealed = seal(&[entry("one", "secret")], &KEY);
        assert!(open(&sealed, &[8; 32]).is_err());
        for index in 0..sealed.len() {
            let mut changed = sealed.clone();
            changed[index] ^= 1;
            assert!(open(&changed, &KEY).is_err(), "byte {index}");
            assert!(open(&sealed[..index], &KEY).is_err(), "cut at {index}");
        }
    }
}
