//! Key hierarchy for per-user vaults (`docs/SECURITY.md` section 3).
//!
//! Each vault has one random data key (DEK). The DEK never leaves memory in
//! plain form. It is stored only *wrapped* (encrypted) in key slots, one slot per
//! unlock method:
//!
//! - **password**: KEK from Argon2id(password), strong cost;
//! - **recovery**: KEK from Argon2id(recovery code), lighter cost (the code itself
//!   has 160 bits of entropy);
//! - **passkey PRF** and **device**: KEK from a high-entropy secret through HKDF.
//!
//! Wrapping is XChaCha20-Poly1305 with a random 24-byte nonce. The associated data
//! binds the wrapped key to its vault, slot, kind and version, so a wrapped key
//! cannot be moved to another slot or vault.
//!
//! One Argon2id run gives 64 bytes. HKDF turns them into an `auth_key` (the server
//! stores only its SHA-256, the *verifier*) and the KEK. Nothing stored can rebuild
//! the KEK.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use secrecy::{ExposeSecret, SecretBox};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 24;
const SALT_LEN: usize = 16;
const RECOVERY_BYTES: usize = 20;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    /// The secret is wrong, or the wrapped key or its slot data was changed.
    #[error("wrong secret or tampered key slot")]
    WrongKey,
    #[error("invalid key derivation parameters: {0}")]
    Kdf(String),
    #[error("recovery code is not valid")]
    BadRecoveryCode,
    #[error("random number generator failed")]
    Rng,
}

pub type Result<T> = std::result::Result<T, Error>;

fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|_| Error::Rng)?;
    Ok(b)
}

fn secret_key(mut bytes: [u8; KEY_LEN]) -> SecretBox<[u8; KEY_LEN]> {
    let s = SecretBox::new(Box::new(bytes));
    bytes.zeroize();
    s
}

fn hkdf32(ikm: &[u8], info: &str) -> [u8; KEY_LEN] {
    let mut out = [0u8; KEY_LEN];
    Hkdf::<Sha256>::new(None, ikm)
        .expand(info.as_bytes(), &mut out)
        .expect("32 bytes is a valid HKDF-SHA256 output length");
    out
}

/// Constant-time equality for verifiers and tokens.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// SHA-256, for verifiers and token hashes.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

// ---------------------------------------------------------------- keys

/// The vault's data key. Zeroized on drop; `Debug` never prints it.
pub struct Dek(SecretBox<[u8; KEY_LEN]>);

impl Dek {
    pub fn generate() -> Result<Self> {
        Ok(Dek(secret_key(random::<KEY_LEN>()?)))
    }

    /// A derived key for one purpose, for example `"pw2/main"` for `main.db`.
    pub fn subkey(&self, label: &str) -> Zeroizing<[u8; KEY_LEN]> {
        Zeroizing::new(hkdf32(self.0.expose_secret(), label))
    }

    /// The `PRAGMA key` value for a SQLCipher file: `x'<64 hex>'` of a subkey.
    pub fn sqlcipher_key(&self, label: &str) -> Zeroizing<String> {
        let k = self.subkey(label);
        let mut s = Zeroizing::new(String::with_capacity(67));
        s.push_str("x'");
        for b in k.iter() {
            s.push(char::from_digit(u32::from(b >> 4), 16).expect("nibble"));
            s.push(char::from_digit(u32::from(b & 0xf), 16).expect("nibble"));
        }
        s.push('\'');
        s
    }

    #[cfg(test)]
    fn bytes(&self) -> [u8; KEY_LEN] {
        *self.0.expose_secret()
    }
}

impl std::fmt::Debug for Dek {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Dek(<redacted>)")
    }
}

/// A key-encryption key. It only wraps and unwraps a DEK.
pub struct Kek(SecretBox<[u8; KEY_LEN]>);

impl Kek {
    /// KEK from a high-entropy secret (passkey PRF output, device secret).
    /// Never use this for a password: passwords go through [`derive`].
    pub fn from_high_entropy(secret: &[u8], kind: SlotKind) -> Kek {
        Kek(secret_key(hkdf32(
            secret,
            &format!("pw2/kek/{}", kind.as_str()),
        )))
    }
}

impl std::fmt::Debug for Kek {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Kek(<redacted>)")
    }
}

// ---------------------------------------------------------------- KDF

/// Argon2id parameters, stored as JSON in the key slot so they can change later.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    pub alg: String,
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
    /// Hex-encoded random salt.
    pub salt: String,
}

impl KdfParams {
    fn with(m_kib: u32, t: u32, p: u32) -> Result<Self> {
        Ok(KdfParams {
            alg: "argon2id".into(),
            m_kib,
            t,
            p,
            salt: hex_encode(&random::<SALT_LEN>()?),
        })
    }

    /// Passwords: 64 MiB, 3 passes, 1 lane.
    pub fn password() -> Result<Self> {
        Self::with(64 * 1024, 3, 1)
    }

    /// Recovery codes carry 160 bits of entropy, so a lighter cost is enough.
    pub fn recovery() -> Result<Self> {
        Self::with(19 * 1024, 2, 1)
    }

    /// Cheap parameters for tests only.
    pub fn insecure_for_tests() -> Result<Self> {
        Self::with(64, 1, 1)
    }
}

/// The result of one Argon2id run.
pub struct Derived {
    /// SHA-256 of the auth key. Safe to store; it cannot rebuild the KEK.
    pub verifier: [u8; 32],
    pub kek: Kek,
}

/// Run Argon2id over a user secret (password or recovery code bytes).
pub fn derive(secret: &[u8], params: &KdfParams) -> Result<Derived> {
    if params.alg != "argon2id" {
        return Err(Error::Kdf(format!("unknown algorithm {}", params.alg)));
    }
    let salt = hex_decode(&params.salt).ok_or_else(|| Error::Kdf("bad salt".into()))?;
    let p = Params::new(params.m_kib, params.t, params.p, Some(64))
        .map_err(|e| Error::Kdf(e.to_string()))?;
    let mut out = Zeroizing::new([0u8; 64]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, p)
        .hash_password_into(secret, &salt, out.as_mut())
        .map_err(|e| Error::Kdf(e.to_string()))?;
    let auth = Zeroizing::new(hkdf32(out.as_ref(), "pw2/auth"));
    let verifier = sha256(auth.as_ref());
    let kek = Kek(secret_key(hkdf32(out.as_ref(), "pw2/kek")));
    Ok(Derived { verifier, kek })
}

// ---------------------------------------------------------------- slots

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    Password,
    Recovery,
    PasskeyPrf,
    Device,
}

impl SlotKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SlotKind::Password => "password",
            SlotKind::Recovery => "recovery",
            SlotKind::PasskeyPrf => "passkey_prf",
            SlotKind::Device => "device",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "password" => SlotKind::Password,
            "recovery" => SlotKind::Recovery,
            "passkey_prf" => SlotKind::PasskeyPrf,
            "device" => SlotKind::Device,
            _ => return None,
        })
    }
}

/// What a wrapped key is bound to.
#[derive(Clone, Copy, Debug)]
pub struct SlotBinding<'a> {
    pub vault_id: &'a str,
    pub slot_id: &'a str,
    pub kind: SlotKind,
    pub version: u32,
}

impl SlotBinding<'_> {
    fn aad(&self) -> Vec<u8> {
        let mut v = b"pw2-slot-v1\0".to_vec();
        for f in [self.vault_id, self.slot_id, self.kind.as_str()] {
            v.extend_from_slice(&(f.len() as u32).to_be_bytes());
            v.extend_from_slice(f.as_bytes());
        }
        v.extend_from_slice(&self.version.to_be_bytes());
        v
    }
}

/// A DEK encrypted under a KEK.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrapped {
    pub nonce: [u8; NONCE_LEN],
    pub ciphertext: Vec<u8>,
}

fn cipher(kek: &Kek) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new_from_slice(kek.0.expose_secret()).expect("32-byte key")
}

pub fn wrap(dek: &Dek, kek: &Kek, bind: &SlotBinding) -> Result<Wrapped> {
    let nonce = random::<NONCE_LEN>()?;
    let aad = bind.aad();
    let ciphertext = cipher(kek)
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: dek.0.expose_secret(),
                aad: &aad,
            },
        )
        .map_err(|_| Error::WrongKey)?;
    Ok(Wrapped { nonce, ciphertext })
}

pub fn unwrap(w: &Wrapped, kek: &Kek, bind: &SlotBinding) -> Result<Dek> {
    let aad = bind.aad();
    let plain = Zeroizing::new(
        cipher(kek)
            .decrypt(
                &XNonce::from(w.nonce),
                Payload {
                    msg: &w.ciphertext,
                    aad: &aad,
                },
            )
            .map_err(|_| Error::WrongKey)?,
    );
    let bytes: [u8; KEY_LEN] = plain.as_slice().try_into().map_err(|_| Error::WrongKey)?;
    Ok(Dek(secret_key(bytes)))
}

// ---------------------------------------------------------------- sealing

/// Encrypt a small secret (for example a TOTP seed) under a 32-byte server key.
/// The associated data binds it to its owner, for example `"totp|<user_id>"`.
/// Output: 24-byte nonce followed by the ciphertext.
pub fn seal(key: &[u8; KEY_LEN], aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>> {
    let nonce = random::<NONCE_LEN>()?;
    let c = XChaCha20Poly1305::new_from_slice(key).expect("32-byte key");
    let ct = c
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| Error::WrongKey)?;
    let mut out = nonce.to_vec();
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Reverse of [`seal`].
pub fn open_sealed(key: &[u8; KEY_LEN], aad: &[u8], sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if sealed.len() < NONCE_LEN {
        return Err(Error::WrongKey);
    }
    let (n, ct) = sealed.split_at(NONCE_LEN);
    let nonce: [u8; NONCE_LEN] = n.try_into().map_err(|_| Error::WrongKey)?;
    let c = XChaCha20Poly1305::new_from_slice(key).expect("32-byte key");
    c.decrypt(&XNonce::from(nonce), Payload { msg: ct, aad })
        .map(Zeroizing::new)
        .map_err(|_| Error::WrongKey)
}

// ---------------------------------------------------------------- recovery code

/// A recovery code: 160 random bits shown once as 8 groups of 4 base32 characters,
/// for example `K7QF-2MXA-…`.
pub struct RecoveryCode(Zeroizing<String>);

impl RecoveryCode {
    pub fn generate() -> Result<Self> {
        let raw = Zeroizing::new(random::<RECOVERY_BYTES>()?);
        let enc = Zeroizing::new(data_encoding::BASE32_NOPAD.encode(raw.as_ref()));
        let mut grouped = Zeroizing::new(String::with_capacity(39));
        for (i, c) in enc.chars().enumerate() {
            if i > 0 && i % 4 == 0 {
                grouped.push('-');
            }
            grouped.push(c);
        }
        Ok(RecoveryCode(grouped))
    }

    /// Text to show the user once.
    pub fn display(&self) -> &str {
        &self.0
    }

    /// The 8 groups, so the UI can ask the user to type some of them back.
    pub fn groups(&self) -> Vec<&str> {
        self.0.split('-').collect()
    }

    /// The bytes that go into [`derive`]. Accepts lower case, spaces, missing
    /// dashes, and the look-alikes 0→O, 1→I, 8→B.
    pub fn parse_to_secret(input: &str) -> Result<Zeroizing<Vec<u8>>> {
        let norm: Zeroizing<String> = Zeroizing::new(
            input
                .chars()
                .filter(|c| !c.is_whitespace() && *c != '-')
                .map(|c| match c.to_ascii_uppercase() {
                    '0' => 'O',
                    '1' => 'I',
                    '8' => 'B',
                    u => u,
                })
                .collect(),
        );
        let raw = Zeroizing::new(
            data_encoding::BASE32_NOPAD
                .decode(norm.as_bytes())
                .map_err(|_| Error::BadRecoveryCode)?,
        );
        if raw.len() != RECOVERY_BYTES {
            return Err(Error::BadRecoveryCode);
        }
        Ok(raw)
    }

    /// The secret bytes of this code.
    pub fn secret(&self) -> Zeroizing<Vec<u8>> {
        Self::parse_to_secret(&self.0).expect("generated codes always parse")
    }
}

impl std::fmt::Debug for RecoveryCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RecoveryCode(<redacted>)")
    }
}

// ---------------------------------------------------------------- helpers

/// Random bytes for tokens, device secrets and ids.
pub fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    random::<N>()
}

pub fn hex_encode(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        s.push(char::from_digit(u32::from(x >> 4), 16).expect("nibble"));
        s.push(char::from_digit(u32::from(x & 0xf), 16).expect("nibble"));
    }
    s
}

pub fn hex_decode(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bind(slot: &str, kind: SlotKind) -> SlotBinding<'_> {
        SlotBinding {
            vault_id: "vault-a",
            slot_id: slot,
            kind,
            version: 1,
        }
    }

    fn cheap() -> KdfParams {
        KdfParams::insecure_for_tests().unwrap()
    }

    #[test]
    fn password_slot_round_trip_and_wrong_password_fails() {
        let dek = Dek::generate().unwrap();
        let params = cheap();
        let d = derive(b"correct horse", &params).unwrap();
        let w = wrap(&dek, &d.kek, &bind("s1", SlotKind::Password)).unwrap();

        let again = derive(b"correct horse", &params).unwrap();
        assert!(ct_eq(&again.verifier, &d.verifier));
        let got = unwrap(&w, &again.kek, &bind("s1", SlotKind::Password)).unwrap();
        assert_eq!(got.bytes(), dek.bytes());

        let wrong = derive(b"correct horsf", &params).unwrap();
        assert!(!ct_eq(&wrong.verifier, &d.verifier));
        assert_eq!(
            unwrap(&w, &wrong.kek, &bind("s1", SlotKind::Password)).unwrap_err(),
            Error::WrongKey
        );
    }

    #[test]
    fn password_change_rewraps_the_same_dek() {
        let dek = Dek::generate().unwrap();
        let p1 = cheap();
        let old = derive(b"old password", &p1).unwrap();
        let slot = bind("s1", SlotKind::Password);
        let w1 = wrap(&dek, &old.kek, &slot).unwrap();

        // Change: unwrap with the old password, wrap with the new one (new salt).
        let opened = unwrap(&w1, &old.kek, &slot).unwrap();
        let p2 = cheap();
        assert_ne!(p1.salt, p2.salt);
        let new = derive(b"new password", &p2).unwrap();
        let w2 = wrap(&opened, &new.kek, &slot).unwrap();

        let again = derive(b"new password", &p2).unwrap();
        let reopened = unwrap(&w2, &again.kek, &slot).unwrap();
        assert_eq!(reopened.bytes(), dek.bytes(), "data key unchanged");
        assert!(unwrap(&w2, &old.kek, &slot).is_err());
    }

    #[test]
    fn recovery_code_unlocks_and_tolerates_typing() {
        let dek = Dek::generate().unwrap();
        let code = RecoveryCode::generate().unwrap();
        assert_eq!(code.groups().len(), 8);
        assert!(code.groups().iter().all(|g| g.len() == 4));
        let params = cheap();
        let slot = bind("r1", SlotKind::Recovery);
        let d = derive(&code.secret(), &params).unwrap();
        let w = wrap(&dek, &d.kek, &slot).unwrap();

        // The user types it in lower case with spaces instead of dashes.
        let typed = code.display().to_lowercase().replace('-', " ");
        let secret = RecoveryCode::parse_to_secret(&typed).unwrap();
        let got = unwrap(&w, &derive(&secret, &params).unwrap().kek, &slot).unwrap();
        assert_eq!(got.bytes(), dek.bytes());

        assert_eq!(
            RecoveryCode::parse_to_secret("AAAA-BBBB").unwrap_err(),
            Error::BadRecoveryCode
        );
    }

    #[test]
    fn wrapped_key_cannot_move_between_slots_vaults_or_kinds() {
        let dek = Dek::generate().unwrap();
        let d = derive(b"pw", &cheap()).unwrap();
        let slot = bind("s1", SlotKind::Password);
        let w = wrap(&dek, &d.kek, &slot).unwrap();
        assert!(unwrap(&w, &d.kek, &bind("s2", SlotKind::Password)).is_err());
        assert!(unwrap(&w, &d.kek, &bind("s1", SlotKind::Recovery)).is_err());
        let other_vault = SlotBinding {
            vault_id: "vault-b",
            ..slot
        };
        assert!(unwrap(&w, &d.kek, &other_vault).is_err());
        let other_version = SlotBinding { version: 2, ..slot };
        assert!(unwrap(&w, &d.kek, &other_version).is_err());
        let mut tampered = w.clone();
        tampered.ciphertext[0] ^= 1;
        assert!(unwrap(&tampered, &d.kek, &slot).is_err());
        assert!(unwrap(&w, &d.kek, &slot).is_ok());
    }

    #[test]
    fn high_entropy_kek_depends_on_kind() {
        let dek = Dek::generate().unwrap();
        let secret = random_bytes::<32>().unwrap();
        let slot = bind("d1", SlotKind::Device);
        let w = wrap(
            &dek,
            &Kek::from_high_entropy(&secret, SlotKind::Device),
            &slot,
        )
        .unwrap();
        let k_prf = Kek::from_high_entropy(&secret, SlotKind::PasskeyPrf);
        assert!(unwrap(&w, &k_prf, &slot).is_err());
        let k_dev = Kek::from_high_entropy(&secret, SlotKind::Device);
        assert_eq!(unwrap(&w, &k_dev, &slot).unwrap().bytes(), dek.bytes());
    }

    #[test]
    fn subkeys_differ_per_label_and_format_as_sqlcipher_raw_key() {
        let dek = Dek::generate().unwrap();
        assert_ne!(*dek.subkey("pw2/main"), *dek.subkey("pw2/blobs"));
        let k = dek.sqlcipher_key("pw2/main");
        assert!(k.starts_with("x'") && k.ends_with('\'') && k.len() == 67);
        assert_eq!(&k[2..66], hex_encode(dek.subkey("pw2/main").as_ref()));
        assert_eq!(format!("{dek:?}"), "Dek(<redacted>)");
    }

    #[test]
    fn production_parameters() {
        let p = KdfParams::password().unwrap();
        assert_eq!(
            (p.alg.as_str(), p.m_kib, p.t, p.p),
            ("argon2id", 65536, 3, 1)
        );
        assert_eq!(hex_decode(&p.salt).unwrap().len(), SALT_LEN);
        let r = KdfParams::recovery().unwrap();
        assert_eq!((r.m_kib, r.t, r.p), (19456, 2, 1));
        // The real cost must actually run, and it is deterministic for one salt.
        let d1 = derive(b"pw", &p).unwrap();
        let d2 = derive(b"pw", &p).unwrap();
        assert_eq!(d1.verifier, d2.verifier);
    }

    #[test]
    fn sealed_secrets_need_the_key_and_the_same_owner() {
        let key = random_bytes::<32>().unwrap();
        let s = seal(&key, b"totp|u1", b"JBSWY3DPEHPK3PXP").unwrap();
        assert_eq!(
            open_sealed(&key, b"totp|u1", &s).unwrap().as_slice(),
            b"JBSWY3DPEHPK3PXP"
        );
        assert!(open_sealed(&key, b"totp|u2", &s).is_err());
        assert!(open_sealed(&random_bytes::<32>().unwrap(), b"totp|u1", &s).is_err());
        assert!(open_sealed(&key, b"totp|u1", &s[..10]).is_err());
    }

    /// RFC 9106 section 5.3 (Argon2id) known-answer test: proves the library
    /// computes standard Argon2id.
    #[test]
    fn argon2id_rfc9106_vector() {
        let params = argon2::ParamsBuilder::new()
            .m_cost(32)
            .t_cost(3)
            .p_cost(4)
            .output_len(32)
            .data(argon2::AssociatedData::new(&[4u8; 12]).unwrap())
            .build()
            .unwrap();
        let a = Argon2::new_with_secret(&[3u8; 8], Algorithm::Argon2id, Version::V0x13, params)
            .unwrap();
        let mut out = [0u8; 32];
        a.hash_password_into(&[1u8; 32], &[2u8; 16], &mut out)
            .unwrap();
        assert_eq!(
            hex_encode(&out),
            "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659"
        );
    }
}
