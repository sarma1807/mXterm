//! Keeps the vault's key in the desktop keyring (GNOME Keyring).

use std::collections::HashMap;

use gtk::glib;
use libsecret::{Schema, SchemaAttributeType, SchemaFlags};
use zeroize::Zeroizing;

use super::{Error, Key};
use crate::app_info;

const PURPOSE: (&str, &str) = ("purpose", "vault-key");

/// Named after the permanent application ID, so a renamed build finds the same key.
fn schema() -> Schema {
    let attributes = HashMap::from([(PURPOSE.0, SchemaAttributeType::String)]);
    Schema::new(app_info::APP_ID, SchemaFlags::NONE, attributes)
}

fn attributes() -> HashMap<&'static str, &'static str> {
    HashMap::from([PURPOSE])
}

pub async fn load() -> Result<Option<Key>, Error> {
    let value = libsecret::password_lookup_binary_future(Some(&schema()), attributes())
        .await
        .map_err(failed)?;
    let Some(value) = value else { return Ok(None) };
    let text = Zeroizing::new(value.get());
    decode(&text).map(Some).ok_or_else(|| Error::Keyring("the stored key is not valid".into()))
}

pub async fn store(key: &Key) -> Result<(), Error> {
    let label = "Key for saved SSH passwords (mXterm)";
    libsecret::password_store_future(
        Some(&schema()),
        attributes(),
        Some(libsecret::COLLECTION_DEFAULT),
        label,
        &encode(key),
    )
    .await
    .map_err(failed)
}

pub async fn remove() -> Result<(), Error> {
    libsecret::password_clear_future(Some(&schema()), attributes()).await.map_err(failed)
}

fn failed(error: glib::Error) -> Error {
    Error::Keyring(error.message().to_owned())
}

/// Hexadecimal, because keyring tools expect secrets to be text.
fn encode(key: &Key) -> Zeroizing<String> {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = Zeroizing::new(String::with_capacity(64));
    for byte in key.iter() {
        text.push(DIGITS[usize::from(byte >> 4)].into());
        text.push(DIGITS[usize::from(byte & 15)].into());
    }
    text
}

fn decode(text: &[u8]) -> Option<Key> {
    let digit = |byte: u8| char::from(byte).to_digit(16).map(|value| value as u8);
    if text.len() != 64 {
        return None;
    }
    let mut key = Zeroizing::new([0; 32]);
    for (byte, pair) in key.iter_mut().zip(text.chunks_exact(2)) {
        *byte = digit(pair[0])? << 4 | digit(pair[1])?;
    }
    Some(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_text_round_trips() {
        let key: Key = Zeroizing::new(crate::random::bytes());
        assert_eq!(decode(encode(&key).as_bytes()), Some(key));
        assert!(decode(&[b'0'; 63]).is_none());
        assert!(decode(&[b'x'; 64]).is_none());
    }
}
