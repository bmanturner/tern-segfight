//! Random ids, game tokens and what the database keeps of them.

use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

const TOKEN_PREFIX: &str = "sgf_";

/// 256 random bits in hexadecimal.
pub fn random_id() -> String {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).expect("the system has random numbers");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn new_token() -> String {
    format!("{TOKEN_PREFIX}{}", random_id())
}

/// What the database keeps instead of the token. The token is random, so a plain hash is enough.
pub fn token_hash(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

/// Recognises a blocked GitHub account after its id has been deleted.
pub fn blocked_key(secret: &str, github_id: i64) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(secret.as_bytes())
        .expect("HMAC takes a key of any length");
    mac.update(format!("blocked github account {github_id}").as_bytes());
    mac.finalize().into_bytes().into()
}
