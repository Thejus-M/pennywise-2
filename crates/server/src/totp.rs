//! TOTP (RFC 6238: SHA-1, 6 digits, 30 s, ±1 step) and one-time backup codes.

use crate::error::ApiError;
use data_encoding::BASE32_NOPAD;
use pennywise_crypto as crypto;
use std::time::{SystemTime, UNIX_EPOCH};
use totp_rs::{Builder, Totp};

pub const BACKUP_CODES: usize = 10;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn build(seed: &[u8]) -> Result<Totp, ApiError> {
    Builder::new()
        .with_secret(seed.to_vec())
        .build()
        .map_err(|_| ApiError::internal())
}

pub fn new_seed() -> Result<[u8; 20], ApiError> {
    crypto::random_bytes::<20>().map_err(|_| ApiError::internal())
}

/// The matched time step, if `code` is valid at `time` (±1 step).
pub fn check(seed: &[u8], code: &str, time: u64) -> Option<u64> {
    let code: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    if code.len() != 6 {
        return None;
    }
    build(seed).ok()?.check(&code, time)
}

pub fn base32(seed: &[u8]) -> String {
    BASE32_NOPAD.encode(seed)
}

pub fn uri(seed: &[u8], username: &str) -> String {
    format!(
        "otpauth://totp/Pennywise:{username}?secret={}&issuer=Pennywise&algorithm=SHA1&digits=6&period=30",
        base32(seed)
    )
}

fn normalise_backup(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Ten codes like `ABCD-EFGH` (40 bits each), shown once.
pub fn backup_codes() -> Result<Vec<String>, ApiError> {
    (0..BACKUP_CODES)
        .map(|_| {
            let b = crypto::random_bytes::<5>().map_err(|_| ApiError::internal())?;
            let s = BASE32_NOPAD.encode(&b);
            Ok(format!("{}-{}", &s[..4], &s[4..]))
        })
        .collect()
}

pub fn backup_hash(code: &str) -> [u8; 32] {
    crypto::sha256(format!("pw-backup|{}", normalise_backup(code)).as_bytes())
}
