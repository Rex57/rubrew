//! The signature on Homebrew's package list: a JWS in its JSON form, PS512,
//! with the signed text not encoded (`b64: false`).

use std::borrow::Cow;

use aws_lc_rs::signature::{RSA_PSS_2048_8192_SHA512, UnparsedPublicKey};
use base64::Engine;
use base64::prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD};
use serde::Deserialize;
use zb_core::Error;

/// The keys that a list may be signed with, by key id.
const TRUSTED_KEYS: &[(&str, &str)] = &[
    ("homebrew-1", include_str!("homebrew-1.pem")),
    #[cfg(feature = "test-key")]
    ("rubrew-test", include_str!("test-key.pem")),
];

#[derive(Deserialize)]
struct Jws<'a> {
    payload: String,
    #[serde(borrow)]
    signatures: Vec<Signature<'a>>,
}

#[derive(Deserialize)]
struct Signature<'a> {
    #[serde(borrow)]
    protected: Cow<'a, str>,
    #[serde(borrow)]
    signature: Cow<'a, str>,
    /// Missing for a signature that is not for us, as is its key id.
    header: Option<KeyId>,
}

#[derive(Deserialize)]
struct KeyId {
    kid: Option<String>,
}

#[derive(Deserialize)]
struct Protected {
    alg: String,
    b64: bool,
}

/// Whether a list stored under the key id `kid` can be used by this program.
pub(crate) fn is_trusted(kid: &str) -> bool {
    TRUSTED_KEYS.iter().any(|(trusted, _)| *trusted == kid)
}

/// The text of a signed file, and the id of the key that signed it. Anything
/// that is not a good signature of a trusted key is [`Error::BadSignature`].
pub(crate) fn open(file: &str) -> Result<(String, &'static str), Error> {
    let jws: Jws = serde_json::from_str(file).map_err(|_| Error::BadSignature)?;
    let kid = jws
        .signatures
        .iter()
        .find_map(|signature| signed_by(signature, &jws.payload))
        .ok_or(Error::BadSignature)?;
    Ok((jws.payload, kid))
}

fn signed_by(signature: &Signature, payload: &str) -> Option<&'static str> {
    let signer = signature.header.as_ref()?.kid.as_ref()?;
    let (kid, pem) = TRUSTED_KEYS.iter().find(|(kid, _)| kid == signer)?;
    let header = decode(&signature.protected)?;
    let header: Protected = serde_json::from_slice(&header).ok()?;
    if header.alg != "PS512" || header.b64 {
        return None;
    }
    let signed = [signature.protected.as_bytes(), b".", payload.as_bytes()].concat();
    // This algorithm accepts only a salt as long as the digest.
    UnparsedPublicKey::new(&RSA_PSS_2048_8192_SHA512, public_key(pem))
        .verify(&signed, &decode(&signature.signature)?)
        .ok()?;
    Some(kid)
}

fn decode(text: &str) -> Option<Vec<u8>> {
    BASE64_URL_SAFE_NO_PAD
        .decode(text.trim_end_matches('='))
        .ok()
}

fn public_key(pem: &str) -> Vec<u8> {
    let body: String = pem.lines().filter(|l| !l.starts_with("-----")).collect();
    BASE64_STANDARD.decode(body).expect("the key files are PEM")
}

#[cfg(test)]
mod tests {
    #[test]
    fn homebrews_key_is_the_one_from_its_repository() {
        crate::checksum::verify_sha256_bytes(
            include_bytes!("homebrew-1.pem"),
            Some("ef2d2c9e0219d485df9f07fff7b037feadc36c93085be9ffefb1390f31a3de1d"),
        )
        .unwrap();
    }
}
