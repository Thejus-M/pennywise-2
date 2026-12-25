//! `system.db`: users, vaults, key slots, sessions, invites and TOTP
//! (`docs/SECURITY.md` sections 3 to 5).
//!
//! This file never holds financial data. It holds only what is needed to log a
//! user in, find their vault and unwrap its data key.
//!
//! Argon2 is slow on purpose (64 MiB). A server keeps `System` behind a lock, so the
//! hashing never runs inside a `System` method that holds it. Login is three steps:
//! [`System::begin_unlock`] (read, under the lock) → [`Attempt::derive`] (hash, no
//! lock) → [`System::finish_unlock`] (verify and record, under the lock). Signup and
//! password changes work the same way with `prepare_*` functions.

use crate::db::Db;
use crate::migrate::{self, Kind};
use crate::vault::{self, Vault};
use crate::{Error, NOW_SQL, Result};
use pennywise_crypto::{
    self as crypto, Dek, Derived, KdfParams, RecoveryCode, SlotBinding, SlotKind, Wrapped,
};
use rusqlite::{OptionalExtension, params};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

pub const SYSTEM_FILE: &str = "system.db";
pub const SERVER_KEY_FILE: &str = "server.key";
pub const SESSION_DAYS: i64 = 30;
pub const INVITE_HOURS: i64 = 72;
const MIN_PASSWORD_CHARS: usize = 12;
/// Failed logins before the account is locked for a while.
pub const LOCKOUT_AFTER: i64 = 5;

/// The one error for every failed login, so the answer never tells which part was wrong.
pub const AUTH_FAILED: &str = "wrong username or password";

/// Argon2 cost to use. Tests use cheap parameters; everything else uses production.
#[derive(Clone, Copy)]
pub struct KdfPolicy {
    pub password: fn() -> crypto::Result<KdfParams>,
    pub recovery: fn() -> crypto::Result<KdfParams>,
}

impl KdfPolicy {
    pub const PRODUCTION: KdfPolicy = KdfPolicy {
        password: KdfParams::password,
        recovery: KdfParams::recovery,
    };
    pub const INSECURE_TESTS: KdfPolicy = KdfPolicy {
        password: KdfParams::insecure_for_tests,
        recovery: KdfParams::insecure_for_tests,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Admin,
    User,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::User => "user",
        }
    }
    pub fn parse(s: &str) -> Option<Role> {
        match s {
            "admin" => Some(Role::Admin),
            "user" => Some(Role::User),
            _ => None,
        }
    }
}

/// The demo login (R14). Shown on the login page; it opens made-up data only.
pub const DEMO_USER: &str = "demo.pennywise";
pub const DEMO_PASSWORD: &str = "try-pennywise-demo";

pub struct NewUser {
    pub user_id: String,
    pub vault_id: String,
    pub role: Role,
    /// Show once, then drop.
    pub recovery: RecoveryCode,
}

/// Wrong passcodes before a device's passcode is removed.
pub const PASSCODE_TRIES: i64 = 5;

/// A user whose vault key is unwrapped. Dropping it zeroizes the key.
#[derive(Debug)]
pub struct Unlocked {
    pub user_id: String,
    pub vault_id: String,
    pub role: Role,
    pub dek: Dek,
}

#[derive(Debug, Clone)]
pub struct UserRow {
    pub username: String,
    pub role: String,
    pub state: String,
    pub created_at: String,
    pub last_login_at: Option<String>,
    pub totp: bool,
}

/// A logged-in browser session.
#[derive(Debug, Clone)]
pub struct Session {
    pub user_id: String,
    pub username: String,
    pub vault_id: String,
    pub role: Role,
    pub csrf: String,
}

/// A user's TOTP seed (opened), whether it is confirmed, and the last used step.
pub struct TotpSeed {
    pub seed: Zeroizing<Vec<u8>>,
    pub confirmed: bool,
    pub last_step: i64,
}

pub struct System {
    pub root: PathBuf,
    db: Db,
    policy: KdfPolicy,
    server_key: Zeroizing<[u8; 32]>,
}

pub fn check_username(name: &str) -> Result<String> {
    let n = name.trim().to_ascii_lowercase();
    let ok = (3..=32).contains(&n.len())
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c));
    if !ok {
        return Err(Error::Invalid(
            "username: 3-32 characters, a-z 0-9 . _ - only".into(),
        ));
    }
    Ok(n)
}

pub fn check_password(pw: &str) -> Result<()> {
    if pw.chars().count() < MIN_PASSWORD_CHARS {
        return Err(Error::Invalid(format!(
            "password: at least {MIN_PASSWORD_CHARS} characters"
        )));
    }
    Ok(())
}

fn binding<'a>(
    vault_id: &'a str,
    slot_id: &'a str,
    kind: SlotKind,
    version: u32,
) -> SlotBinding<'a> {
    SlotBinding {
        vault_id,
        slot_id,
        kind,
        version,
    }
}

fn token_hash(token: &str) -> Vec<u8> {
    crypto::sha256(token.as_bytes()).to_vec()
}

fn new_token() -> Result<String> {
    Ok(crypto::hex_encode(&crypto::random_bytes::<32>()?))
}

// ---------------------------------------------------------------- prepared secrets

/// A password or recovery secret hashed outside any lock, ready to wrap a key.
pub struct PreparedSecret {
    params: KdfParams,
    derived: Derived,
}

/// Hash a new password (slow; call without holding the `System` lock).
pub fn prepare_password(policy: KdfPolicy, password: &str) -> Result<PreparedSecret> {
    check_password(password)?;
    let params = (policy.password)()?;
    let derived = crypto::derive(password.as_bytes(), &params)?;
    Ok(PreparedSecret { params, derived })
}

/// Make and hash a new recovery code (slow; call without holding the lock).
pub fn prepare_recovery(policy: KdfPolicy) -> Result<(RecoveryCode, PreparedSecret)> {
    let code = RecoveryCode::generate()?;
    let params = (policy.recovery)()?;
    let derived = crypto::derive(&code.secret(), &params)?;
    Ok((code, PreparedSecret { params, derived }))
}

/// Everything for a new user, computed outside the lock.
pub struct PreparedUser {
    password: PreparedSecret,
    recovery: (RecoveryCode, PreparedSecret),
}

pub fn prepare_user(policy: KdfPolicy, password: &str) -> Result<PreparedUser> {
    Ok(PreparedUser {
        password: prepare_password(policy, password)?,
        recovery: prepare_recovery(policy)?,
    })
}

// ---------------------------------------------------------------- login attempt

struct SlotRow {
    id: String,
    kdf: String,
    verifier: Option<Vec<u8>>,
    nonce: Vec<u8>,
    wrapped: Vec<u8>,
    version: u32,
}

struct Found {
    user_id: String,
    vault_id: String,
    role: String,
    active: bool,
    locked: bool,
    slot: SlotRow,
}

/// The read part of a login, taken under the lock. Hash with [`Attempt::derive`].
pub struct Attempt {
    kind: SlotKind,
    found: Option<Found>,
    params: KdfParams,
}

impl Attempt {
    /// Run Argon2 (slow). Unknown users run it on dummy parameters with the same
    /// cost, so timing does not reveal which usernames exist.
    pub fn derive(&self, secret: &[u8]) -> Result<Derived> {
        Ok(crypto::derive(secret, &self.params)?)
    }

    pub fn kind(&self) -> SlotKind {
        self.kind
    }
}

impl System {
    // ------------------------------------------------------------ open

    /// Create `<root>/system.db`, `<root>/server.key` and `<root>/vaults/`
    /// (all private to this OS user).
    pub fn init(root: &Path, policy: KdfPolicy) -> Result<System> {
        vault::private_dir(root)?;
        vault::private_dir(&root.join("vaults"))?;
        let path = root.join(SYSTEM_FILE);
        if path.exists() {
            return Err(Error::Invalid(format!("{} already exists", path.display())));
        }
        let key_path = root.join(SERVER_KEY_FILE);
        if !key_path.exists() {
            crate::db::create_private_file(&key_path)?;
            std::fs::write(&key_path, crypto::random_bytes::<32>()?)?;
        }
        Self::open_inner(root, policy)
    }

    pub fn open(root: &Path, policy: KdfPolicy) -> Result<System> {
        if !root.join(SYSTEM_FILE).is_file() {
            return Err(Error::Invalid(format!(
                "no {SYSTEM_FILE} in {}; run `pw init` first",
                root.display()
            )));
        }
        // Fail closed: system.db holds password verifiers and wrapped keys.
        use std::os::unix::fs::PermissionsExt;
        for path in [
            root.to_path_buf(),
            root.join("vaults"),
            root.join(SERVER_KEY_FILE),
        ] {
            let mode = std::fs::metadata(&path)?.permissions().mode();
            if mode & 0o077 != 0 {
                return Err(Error::Invalid(format!(
                    "{} is readable by other users (mode {:o}); run: chmod go-rwx {}",
                    path.display(),
                    mode & 0o777,
                    path.display()
                )));
            }
        }
        Self::open_inner(root, policy)
    }

    fn open_inner(root: &Path, policy: KdfPolicy) -> Result<System> {
        let key = std::fs::read(root.join(SERVER_KEY_FILE))?;
        let server_key: [u8; 32] = key
            .as_slice()
            .try_into()
            .map_err(|_| Error::Invalid(format!("{SERVER_KEY_FILE} must be 32 bytes")))?;
        let mut db = Db::open_plain(&root.join(SYSTEM_FILE))?;
        migrate::migrate(&mut db, Kind::System)?;
        Ok(System {
            root: root.to_path_buf(),
            db,
            policy,
            server_key: Zeroizing::new(server_key),
        })
    }

    pub fn policy(&self) -> KdfPolicy {
        self.policy
    }

    pub fn close(self) -> Result<()> {
        self.db.close()
    }

    fn event(&self, user_id: Option<&str>, kind: &str) -> Result<()> {
        self.db.execute(
            &format!("INSERT INTO auth_event (user_id, kind, at) VALUES (?1, ?2, {NOW_SQL})"),
            params![user_id, kind],
        )?;
        Ok(())
    }

    // ------------------------------------------------------------ users

    /// Create a user with an empty vault from a prepared password and recovery code.
    /// With an invite token, the invite must be valid and unused; it sets the role.
    pub fn commit_user(
        &mut self,
        username: &str,
        role: Role,
        prepared: PreparedUser,
        invite: Option<&str>,
    ) -> Result<NewUser> {
        let username = check_username(username)?;
        let taken: i64 = self.db.query_row(
            "SELECT count(*) FROM user WHERE username = ?1",
            [&username],
            |r| r.get(0),
        )?;
        if taken > 0 {
            return Err(Error::Invalid("that username is taken".into()));
        }
        let role = match invite {
            None => role,
            Some(token) => {
                let r: Option<String> = self
                    .db
                    .query_row(
                        &format!(
                            "SELECT role FROM invite WHERE token_hash = ?1 AND used_at IS NULL \
                             AND expires_at > {NOW_SQL}"
                        ),
                        [token_hash(token)],
                        |r| r.get(0),
                    )
                    .optional()?;
                r.and_then(|r| Role::parse(&r))
                    .ok_or_else(|| Error::Invalid("this invite is not valid".into()))?
            }
        };

        let dek = Dek::generate()?;
        let (user_id, vault_id) = (crate::new_id(), crate::new_id());
        let (pw_slot, rc_slot) = (crate::new_id(), crate::new_id());
        let PreparedUser {
            password: pw,
            recovery: (code, rc),
        } = prepared;
        let pw_w = crypto::wrap(
            &dek,
            &pw.derived.kek,
            &binding(&vault_id, &pw_slot, SlotKind::Password, 1),
        )?;
        let rc_w = crypto::wrap(
            &dek,
            &rc.derived.kek,
            &binding(&vault_id, &rc_slot, SlotKind::Recovery, 1),
        )?;

        Vault::create(&self.root, &vault_id, &dek)?.close()?;

        let r = (|| -> Result<()> {
            let tx = self.db.transaction()?;
            tx.execute(
                &format!(
                    "INSERT INTO vault (id, schema_version, created_at) VALUES (?1, ?2, {NOW_SQL})"
                ),
                params![vault_id, migrate::latest(Kind::Main)],
            )?;
            tx.execute(
                &format!("INSERT INTO user (id, username, role, vault_id, created_at) VALUES (?1, ?2, ?3, ?4, {NOW_SQL})"),
                params![user_id, username, role.as_str(), vault_id],
            )?;
            let slot_sql = format!(
                "INSERT INTO key_slot (id, user_id, kind, kdf, verifier, nonce, wrapped_dek, version, created_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, {NOW_SQL})"
            );
            for (slot, kind, p, w) in [
                (&pw_slot, "password", &pw, &pw_w),
                (&rc_slot, "recovery", &rc, &rc_w),
            ] {
                tx.execute(
                    &slot_sql,
                    params![
                        slot,
                        user_id,
                        kind,
                        serde_json::to_string(&p.params)?,
                        p.derived.verifier.to_vec(),
                        w.nonce.to_vec(),
                        w.ciphertext
                    ],
                )?;
            }
            if let Some(token) = invite {
                let n = tx.execute(
                    &format!(
                        "UPDATE invite SET used_by = ?1, used_at = {NOW_SQL} \
                         WHERE token_hash = ?2 AND used_at IS NULL"
                    ),
                    params![user_id, token_hash(token)],
                )?;
                if n != 1 {
                    return Err(Error::Invalid("this invite is not valid".into()));
                }
            }
            tx.execute(
                &format!("INSERT INTO auth_event (user_id, kind, at) VALUES (?1, 'user_created', {NOW_SQL})"),
                [&user_id],
            )?;
            tx.commit()?;
            Ok(())
        })();
        if let Err(e) = r {
            // Remove only the folder this call just created.
            let _ = std::fs::remove_dir_all(vault::dir_for(&self.root, &vault_id)?);
            return Err(e);
        }
        Ok(NewUser {
            user_id,
            vault_id,
            role,
            recovery: code,
        })
    }

    /// Convenience for the CLI and tests: prepare and commit in one call.
    pub fn add_user(&mut self, username: &str, role: Role, password: &str) -> Result<NewUser> {
        check_username(username)?;
        let prepared = prepare_user(self.policy, password)?;
        self.commit_user(username, role, prepared, None)
    }

    /// R14: make the demo user new, with a vault of made-up data. Only a user
    /// this function made (its vault folder holds the `.demo` mark) is ever
    /// removed; a real user with the same name stops it instead.
    pub fn reset_demo(&mut self, today: pennywise_core::calendar::Date) -> Result<()> {
        let mut v = self.reset_demo_start()?;
        Self::reset_demo_fill(&mut v, today)
    }

    /// The first, short part of [`reset_demo`]: the new demo user and an empty
    /// vault. It needs the system database, so a caller holds its lock only for
    /// this. The slow part (the made-up data) is [`reset_demo_fill`], which does not.
    pub fn reset_demo_start(&mut self) -> Result<crate::vault::Vault> {
        let old: Option<(String, String)> = self
            .db
            .query_row(
                "SELECT id, vault_id FROM user WHERE username = ?1",
                [DEMO_USER],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((user_id, vault_id)) = old {
            let dir = self.root.join("vaults").join(&vault_id);
            if !dir.join(".demo").exists() {
                return Err(Error::Invalid(format!(
                    "a user named {DEMO_USER} exists and is not the demo: demo login stays off"
                )));
            }
            let tx = self.db.transaction()?;
            for t in ["session", "totp_backup", "totp", "key_slot", "auth_event"] {
                tx.execute(&format!("DELETE FROM {t} WHERE user_id = ?1"), [&user_id])?;
            }
            tx.execute(
                "DELETE FROM invite WHERE created_by = ?1 OR used_by = ?1",
                [&user_id],
            )?;
            tx.execute("DELETE FROM user WHERE id = ?1", [&user_id])?;
            tx.execute("DELETE FROM vault WHERE id = ?1", [&vault_id])?;
            tx.commit()?;
            std::fs::remove_dir_all(&dir)?;
        }
        let made = self.add_user(DEMO_USER, Role::User, DEMO_PASSWORD)?;
        let dir = self.root.join("vaults").join(&made.vault_id);
        std::fs::write(dir.join(".demo"), b"made-up data, rebuilt at each start\n")?;
        let who = self.unlock_with_password(DEMO_USER, DEMO_PASSWORD)?;
        self.open_vault(&who)
    }

    /// The slow part of [`reset_demo`]: seed and fill the demo vault. Does not
    /// touch the system database.
    pub fn reset_demo_fill(
        v: &mut crate::vault::Vault,
        today: pennywise_core::calendar::Date,
    ) -> Result<()> {
        // Made-up data, built anew at each start: a power cut may take it, so it does not wait for the disk.
        for db in [&v.main, &v.blobs] {
            db.pragma_update(None, "synchronous", "OFF")?;
        }
        crate::ledger::seed(&mut v.main).map_err(|e| Error::Invalid(e.to_string()))?;
        crate::demo::fill(v, today)?;
        Ok(())
    }

    pub fn users(&self) -> Result<Vec<UserRow>> {
        let mut st = self.db.prepare(
            "SELECT u.username, u.role, u.state, u.created_at, u.last_login_at, \
             EXISTS (SELECT 1 FROM totp t WHERE t.user_id = u.id AND t.confirmed_at IS NOT NULL) \
             FROM user u ORDER BY u.username",
        )?;
        let rows = st
            .query_map([], |r| {
                Ok(UserRow {
                    username: r.get(0)?,
                    role: r.get(1)?,
                    state: r.get(2)?,
                    created_at: r.get(3)?,
                    last_login_at: r.get(4)?,
                    totp: r.get(5)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Disable or enable a user. Disabling also ends all their sessions.
    /// The id of a user by name.
    pub fn user_id_by_name(&self, username: &str) -> Result<String> {
        let username = check_username(username)?;
        self.db
            .query_row(
                "SELECT id FROM user WHERE username = ?1",
                [&username],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| Error::Invalid("no such user".into()))
    }

    pub fn set_user_state(&mut self, username: &str, active: bool) -> Result<String> {
        let username = check_username(username)?;
        let id: String = self
            .db
            .query_row(
                "SELECT id FROM user WHERE username = ?1",
                [&username],
                |r| r.get(0),
            )
            .optional()?
            .ok_or_else(|| Error::Invalid("no such user".into()))?;
        self.db.execute(
            "UPDATE user SET state = ?1 WHERE id = ?2",
            params![if active { "active" } else { "disabled" }, id],
        )?;
        if !active {
            self.revoke_user_sessions(&id)?;
        }
        self.event(Some(&id), if active { "enabled" } else { "disabled" })?;
        Ok(id)
    }

    /// The vault of a user (for the server to lock it; never sent to a client).
    pub fn vault_id_of(&self, user_id: &str) -> Result<String> {
        Ok(self
            .db
            .query_row("SELECT vault_id FROM user WHERE id = ?1", [user_id], |r| {
                r.get(0)
            })?)
    }

    // ------------------------------------------------------------ login

    /// Step 1 of a login: read the user, the slot and the lockout state.
    pub fn begin_unlock(&self, username: &str, kind: SlotKind) -> Result<Attempt> {
        let username = username.trim().to_ascii_lowercase();
        let found = self
            .db
            .query_row(
                &format!(
                    "SELECT u.id, u.vault_id, u.role, u.state = 'active', \
                     coalesce(u.locked_until > {NOW_SQL}, 0), \
                     s.id, s.kdf, s.verifier, s.nonce, s.wrapped_dek, s.version \
                     FROM user u JOIN key_slot s ON s.user_id = u.id AND s.kind = ?2 \
                     WHERE u.username = ?1"
                ),
                params![username, kind.as_str()],
                |r| {
                    Ok(Found {
                        user_id: r.get(0)?,
                        vault_id: r.get(1)?,
                        role: r.get(2)?,
                        active: r.get(3)?,
                        locked: r.get(4)?,
                        slot: SlotRow {
                            id: r.get(5)?,
                            kdf: r.get(6)?,
                            verifier: r.get(7)?,
                            nonce: r.get(8)?,
                            wrapped: r.get(9)?,
                            version: r.get(10)?,
                        },
                    })
                },
            )
            .optional()?;
        let params = match &found {
            Some(f) => serde_json::from_str(&f.slot.kdf)?,
            None => match kind {
                SlotKind::Recovery => (self.policy.recovery)()?,
                _ => (self.policy.password)()?,
            },
        };
        Ok(Attempt {
            kind,
            found,
            params,
        })
    }

    /// Step 3 of a login: check the hash, enforce the lockout, unwrap the key.
    /// It records failures; call [`System::login_succeeded`] once every factor passed.
    pub fn finish_unlock(&mut self, attempt: Attempt, derived: Derived) -> Result<Unlocked> {
        let fail = || Error::Invalid(AUTH_FAILED.into());
        let Some(f) = attempt.found else {
            self.event(None, "login_failed_unknown")?;
            return Err(fail());
        };
        let verified = f
            .slot
            .verifier
            .as_deref()
            .is_some_and(|v| crypto::ct_eq(v, &derived.verifier));
        if f.locked || !f.active || !verified {
            // Only wrong guesses count. A correct password on a locked or disabled
            // account is refused without extending the lock.
            if !verified {
                self.record_failure(&f.user_id)?;
            } else {
                self.event(Some(&f.user_id), "login_refused_locked_or_disabled")?;
            }
            return Err(fail());
        }
        let wrapped = Wrapped {
            nonce: f.slot.nonce.as_slice().try_into().map_err(|_| fail())?,
            ciphertext: f.slot.wrapped.clone(),
        };
        let dek = crypto::unwrap(
            &wrapped,
            &derived.kek,
            &binding(&f.vault_id, &f.slot.id, attempt.kind, f.slot.version),
        )
        .map_err(|_| fail())?;
        self.db.execute(
            &format!("UPDATE key_slot SET last_used_at = {NOW_SQL} WHERE id = ?1"),
            [&f.slot.id],
        )?;
        Ok(Unlocked {
            user_id: f.user_id,
            vault_id: f.vault_id,
            role: Role::parse(&f.role).unwrap_or(Role::User),
            dek,
        })
    }

    /// Count a failed login. From the 5th failure the account locks for 1 minute,
    /// doubling each time, up to 24 hours.
    pub fn record_failure(&mut self, user_id: &str) -> Result<()> {
        self.db.execute(
            &format!(
                "UPDATE user SET failed_count = failed_count + 1, \
                 locked_until = CASE WHEN failed_count + 1 >= {LOCKOUT_AFTER} \
                   THEN strftime('%Y-%m-%dT%H:%M:%fZ', 'now', \
                        '+' || min(1440, 1 << min(failed_count + 1 - {LOCKOUT_AFTER}, 11)) || ' minutes') \
                   ELSE locked_until END \
                 WHERE id = ?1"
            ),
            [user_id],
        )?;
        self.event(Some(user_id), "login_failed")
    }

    pub fn login_succeeded(&mut self, who: &Unlocked) -> Result<()> {
        self.db.execute(
            &format!(
                "UPDATE user SET failed_count = 0, locked_until = NULL, last_login_at = {NOW_SQL} \
                 WHERE id = ?1"
            ),
            [&who.user_id],
        )?;
        self.event(Some(&who.user_id), "login")
    }

    /// Convenience for the CLI and tests (runs Argon2 inline).
    pub fn unlock_with_password(&mut self, username: &str, password: &str) -> Result<Unlocked> {
        let a = self.begin_unlock(username, SlotKind::Password)?;
        let d = a.derive(password.as_bytes())?;
        let who = self.finish_unlock(a, d)?;
        self.login_succeeded(&who)?;
        Ok(who)
    }

    /// Convenience for the CLI and tests (runs Argon2 inline).
    pub fn unlock_with_recovery(&mut self, username: &str, code: &str) -> Result<Unlocked> {
        let a = self.begin_unlock(username, SlotKind::Recovery)?;
        let secret =
            RecoveryCode::parse_to_secret(code).map_err(|_| Error::Invalid(AUTH_FAILED.into()))?;
        let d = a.derive(&secret)?;
        let who = self.finish_unlock(a, d)?;
        self.login_succeeded(&who)?;
        Ok(who)
    }

    // ------------------------------------------------------------ password and recovery

    fn rewrap(&self, who: &Unlocked, kind: SlotKind, p: &PreparedSecret) -> Result<()> {
        let (slot_id, version): (String, u32) = self.db.query_row(
            "SELECT id, version FROM key_slot WHERE user_id = ?1 AND kind = ?2",
            params![who.user_id, kind.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let next = version + 1;
        let w = crypto::wrap(
            &who.dek,
            &p.derived.kek,
            &binding(&who.vault_id, &slot_id, kind, next),
        )?;
        self.db.execute(
            "UPDATE key_slot SET kdf = ?1, verifier = ?2, nonce = ?3, wrapped_dek = ?4, version = ?5 \
             WHERE id = ?6",
            params![
                serde_json::to_string(&p.params)?,
                p.derived.verifier.to_vec(),
                w.nonce.to_vec(),
                w.ciphertext,
                next,
                slot_id
            ],
        )?;
        Ok(())
    }

    /// New password for an unlocked user: rewrap the same data key, revoke device
    /// slots and every session (the caller makes a fresh one).
    pub fn set_password(&mut self, who: &Unlocked, new: &PreparedSecret) -> Result<()> {
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        let r = (|| -> Result<()> {
            self.rewrap(who, SlotKind::Password, new)?;
            self.db.execute(
                "DELETE FROM key_slot WHERE user_id = ?1 AND kind IN ('device', 'passkey_prf')",
                [&who.user_id],
            )?;
            self.revoke_user_sessions(&who.user_id)?;
            self.event(Some(&who.user_id), "password_changed")
        })();
        match r {
            Ok(()) => {
                self.db.execute_batch("COMMIT")?;
                Ok(())
            }
            Err(e) => {
                let _ = self.db.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    /// After a recovery-code login: a new password **and** a new recovery code
    /// (the old code may have been seen).
    pub fn reset_after_recovery(
        &mut self,
        who: &Unlocked,
        password: &PreparedSecret,
        recovery: &PreparedSecret,
    ) -> Result<()> {
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        let r = (|| -> Result<()> {
            self.rewrap(who, SlotKind::Password, password)?;
            self.rewrap(who, SlotKind::Recovery, recovery)?;
            self.db.execute(
                "DELETE FROM key_slot WHERE user_id = ?1 AND kind IN ('device', 'passkey_prf')",
                [&who.user_id],
            )?;
            self.revoke_user_sessions(&who.user_id)?;
            self.event(Some(&who.user_id), "recovery_reset")
        })();
        match r {
            Ok(()) => {
                self.db.execute_batch("COMMIT")?;
                Ok(())
            }
            Err(e) => {
                let _ = self.db.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    // ------------------------------------------------------------ passcode, fingerprint (device slots)

    /// Turn on a passcode or a fingerprint for one device of an unlocked user.
    /// `material` is, for a passcode, the device secret (kept only on the device)
    /// and the code; for a fingerprint, the secret that the device's own
    /// authenticator gives out after a finger or face check (WebAuthn PRF). The
    /// data key is wrapped with a key made from it. Replaces that device's slot.
    pub fn device_slot_set(
        &mut self,
        who: &Unlocked,
        kind: SlotKind,
        device_id: &str,
        material: &[u8],
    ) -> Result<()> {
        let slot_id = crate::new_id();
        let kek = crypto::Kek::from_high_entropy(material, kind);
        let w = crypto::wrap(&who.dek, &kek, &binding(&who.vault_id, &slot_id, kind, 1))?;
        self.db.execute(
            "DELETE FROM key_slot WHERE user_id = ?1 AND kind = ?3 AND device_id = ?2",
            params![who.user_id, device_id, kind.as_str()],
        )?;
        self.db.execute(
            &format!(
                "INSERT INTO key_slot (id, user_id, kind, nonce, wrapped_dek, version, device_id, tries, created_at) \
                 VALUES (?1, ?2, ?6, ?3, ?4, 1, ?5, 0, {NOW_SQL})"
            ),
            params![slot_id, who.user_id, w.nonce.to_vec(), w.ciphertext, device_id, kind.as_str()],
        )?;
        self.event(Some(&who.user_id), &format!("{}_set", kind.as_str()))
    }

    /// Whether this device has a slot of this kind for the user.
    pub fn device_slot_exists(
        &self,
        user_id: &str,
        kind: SlotKind,
        device_id: &str,
    ) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM key_slot WHERE user_id = ?1 AND kind = ?3 AND device_id = ?2)",
            params![user_id, device_id, kind.as_str()],
            |r| r.get(0),
        )?)
    }

    pub fn device_slot_remove(
        &mut self,
        user_id: &str,
        kind: SlotKind,
        device_id: &str,
    ) -> Result<()> {
        self.db.execute(
            "DELETE FROM key_slot WHERE user_id = ?1 AND kind = ?3 AND device_id = ?2",
            params![user_id, device_id, kind.as_str()],
        )?;
        Ok(())
    }

    /// Unlock with a device's passcode or fingerprint. A wrong one counts; after
    /// [`PASSCODE_TRIES`] wrong ones the device slot is removed (the password
    /// is needed again). A locked or disabled account is refused.
    pub fn device_slot_unlock(
        &mut self,
        user_id: &str,
        kind: SlotKind,
        device_id: &str,
        material: &[u8],
    ) -> Result<Unlocked> {
        let fail = || Error::Invalid(AUTH_FAILED.into());
        let row = self
            .db
            .query_row(
                &format!(
                    "SELECT s.id, s.nonce, s.wrapped_dek, s.version, s.tries, u.vault_id, u.role, \
                     u.state = 'active', coalesce(u.locked_until > {NOW_SQL}, 0) \
                     FROM key_slot s JOIN user u ON u.id = s.user_id \
                     WHERE s.user_id = ?1 AND s.kind = ?3 AND s.device_id = ?2"
                ),
                params![user_id, device_id, kind.as_str()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Vec<u8>>(1)?,
                        r.get::<_, Vec<u8>>(2)?,
                        r.get::<_, u32>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, bool>(7)?,
                        r.get::<_, bool>(8)?,
                    ))
                },
            )
            .optional()?;
        let Some((slot_id, nonce, ct, version, tries, vault_id, role, active, locked)) = row else {
            return Err(fail());
        };
        if !active || locked {
            return Err(fail());
        }
        let wrapped = Wrapped {
            nonce: nonce.as_slice().try_into().map_err(|_| fail())?,
            ciphertext: ct,
        };
        let kek = crypto::Kek::from_high_entropy(material, kind);
        match crypto::unwrap(&wrapped, &kek, &binding(&vault_id, &slot_id, kind, version)) {
            Ok(dek) => {
                self.db.execute(
                    &format!(
                        "UPDATE key_slot SET tries = 0, last_used_at = {NOW_SQL} WHERE id = ?1"
                    ),
                    [&slot_id],
                )?;
                Ok(Unlocked {
                    user_id: user_id.to_string(),
                    vault_id,
                    role: Role::parse(&role).unwrap_or(Role::User),
                    dek,
                })
            }
            Err(_) => {
                if tries + 1 >= PASSCODE_TRIES {
                    self.db
                        .execute("DELETE FROM key_slot WHERE id = ?1", [&slot_id])?;
                    self.event(
                        Some(user_id),
                        &format!("{}_removed_after_tries", kind.as_str()),
                    )?;
                } else {
                    self.db.execute(
                        "UPDATE key_slot SET tries = tries + 1 WHERE id = ?1",
                        [&slot_id],
                    )?;
                    self.event(Some(user_id), &format!("{}_failed", kind.as_str()))?;
                }
                Err(fail())
            }
        }
    }

    /// Open the vault of an unlocked user.
    pub fn open_vault(&self, who: &Unlocked) -> Result<Vault> {
        Vault::open(&self.root, &who.vault_id, &who.dek)
    }

    /// Open the vault without applying migrations (for checks only).
    pub fn open_vault_unmigrated(&self, who: &Unlocked) -> Result<Vault> {
        Vault::open_unmigrated(&self.root, &who.vault_id, &who.dek)
    }

    // ------------------------------------------------------------ sessions

    /// Start a session. Returns the cookie token (stored only as a hash) and the
    /// CSRF token the page sends back in a header.
    pub fn create_session(&mut self, user_id: &str) -> Result<(String, String)> {
        let token = new_token()?;
        let csrf = new_token()?;
        self.db.execute(
            &format!(
                "INSERT INTO session (token_hash, user_id, csrf, created_at, last_seen_at, expires_at) \
                 VALUES (?1, ?2, ?3, {NOW_SQL}, {NOW_SQL}, \
                 strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+{SESSION_DAYS} days'))"
            ),
            params![token_hash(&token), user_id, csrf],
        )?;
        Ok((token, csrf))
    }

    /// The live session for a cookie token, or `None`.
    pub fn session(&mut self, token: &str) -> Result<Option<Session>> {
        let h = token_hash(token);
        let s = self
            .db
            .query_row(
                &format!(
                    "SELECT u.id, u.username, u.vault_id, u.role, s.csrf FROM session s \
                     JOIN user u ON u.id = s.user_id \
                     WHERE s.token_hash = ?1 AND s.revoked_at IS NULL AND s.expires_at > {NOW_SQL} \
                     AND u.state = 'active'"
                ),
                [&h],
                |r| {
                    Ok(Session {
                        user_id: r.get(0)?,
                        username: r.get(1)?,
                        vault_id: r.get(2)?,
                        role: Role::parse(&r.get::<_, String>(3)?).unwrap_or(Role::User),
                        csrf: r.get(4)?,
                    })
                },
            )
            .optional()?;
        if s.is_some() {
            self.db.execute(
                // At most every 5 minutes: a write on each request waited for
                // the disk (a spinning drive took 100-600 ms per request).
                &format!(
                    "UPDATE session SET last_seen_at = {NOW_SQL} WHERE token_hash = ?1 \
                     AND (last_seen_at IS NULL OR last_seen_at < strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-5 minutes'))"
                ),
                [&h],
            )?;
        }
        Ok(s)
    }

    pub fn revoke_session(&mut self, token: &str) -> Result<()> {
        self.db.execute(
            &format!("UPDATE session SET revoked_at = {NOW_SQL} WHERE token_hash = ?1 AND revoked_at IS NULL"),
            [token_hash(token)],
        )?;
        Ok(())
    }

    /// Did another live session of this user ask for something just now? (The time is written every 5 minutes.)
    /// `locked`: tokens of the sessions that are locked; nobody uses those.
    pub fn used_elsewhere(&self, user_id: &str, token: &str, locked: &[String]) -> Result<bool> {
        let locked: Vec<Vec<u8>> = locked.iter().map(|t| token_hash(t)).collect();
        let mut st = self.db.prepare(
            &format!(
                "SELECT token_hash FROM session WHERE user_id = ?1 AND token_hash <> ?2 AND revoked_at IS NULL \
                 AND expires_at > {NOW_SQL} AND julianday(last_seen_at) > julianday('now', '-6 minutes')"
            ),
        )?;
        let live = st
            .query_map(params![user_id, token_hash(token)], |r| {
                r.get::<_, Vec<u8>>(0)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(live.iter().any(|h| !locked.contains(h)))
    }

    /// End every live session of a user but this one. How many ended.
    pub fn revoke_other_sessions(&mut self, user_id: &str, token: &str) -> Result<usize> {
        Ok(self.db.execute(
            &format!(
                "UPDATE session SET revoked_at = {NOW_SQL} WHERE user_id = ?1 AND token_hash <> ?2 \
                 AND revoked_at IS NULL AND expires_at > {NOW_SQL}"
            ),
            params![user_id, token_hash(token)],
        )?)
    }

    pub fn revoke_user_sessions(&self, user_id: &str) -> Result<()> {
        self.db.execute(
            &format!("UPDATE session SET revoked_at = {NOW_SQL} WHERE user_id = ?1 AND revoked_at IS NULL"),
            [user_id],
        )?;
        Ok(())
    }

    // ------------------------------------------------------------ invites

    /// A single-use signup link token, valid for `INVITE_HOURS`.
    pub fn create_invite(&mut self, by_user: Option<&str>, role: Role) -> Result<String> {
        let token = new_token()?;
        self.db.execute(
            &format!(
                "INSERT INTO invite (token_hash, role, created_by, created_at, expires_at) \
                 VALUES (?1, ?2, ?3, {NOW_SQL}, strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+{INVITE_HOURS} hours'))"
            ),
            params![token_hash(&token), role.as_str(), by_user],
        )?;
        Ok(token)
    }

    /// Is this invite token usable? (Checked again atomically at signup.)
    pub fn invite_valid(&self, token: &str) -> Result<bool> {
        Ok(self.db.query_row(
            &format!(
                "SELECT count(*) FROM invite WHERE token_hash = ?1 AND used_at IS NULL AND expires_at > {NOW_SQL}"
            ),
            [token_hash(token)],
            |r| r.get::<_, i64>(0),
        )? == 1)
    }

    // ------------------------------------------------------------ TOTP storage
    // The TOTP maths lives in the server; this stores the sealed seed and replay state.

    fn totp_aad(user_id: &str) -> Vec<u8> {
        format!("totp|{user_id}").into_bytes()
    }

    /// Store a new, unconfirmed TOTP seed (replaces an unconfirmed one).
    pub fn totp_begin(&mut self, user_id: &str, seed: &[u8]) -> Result<()> {
        let sealed = crypto::seal(&self.server_key, &Self::totp_aad(user_id), seed)?;
        let confirmed: Option<Option<String>> = self
            .db
            .query_row(
                "SELECT confirmed_at FROM totp WHERE user_id = ?1",
                [user_id],
                |r| r.get(0),
            )
            .optional()?;
        if matches!(confirmed, Some(Some(_))) {
            return Err(Error::Invalid("two-step login is already on".into()));
        }
        self.db.execute(
            "INSERT INTO totp (user_id, secret_sealed) VALUES (?1, ?2) \
             ON CONFLICT (user_id) DO UPDATE SET secret_sealed = excluded.secret_sealed, last_step = 0",
            params![user_id, sealed],
        )?;
        Ok(())
    }

    /// The seed, whether it is confirmed, and the last used time step.
    pub fn totp_seed(&self, user_id: &str) -> Result<Option<TotpSeed>> {
        let row: Option<(Vec<u8>, Option<String>, i64)> = self
            .db
            .query_row(
                "SELECT secret_sealed, confirmed_at, last_step FROM totp WHERE user_id = ?1",
                [user_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        match row {
            None => Ok(None),
            Some((sealed, confirmed, step)) => Ok(Some(TotpSeed {
                seed: crypto::open_sealed(&self.server_key, &Self::totp_aad(user_id), &sealed)?,
                confirmed: confirmed.is_some(),
                last_step: step,
            })),
        }
    }

    pub fn totp_enabled(&self, user_id: &str) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT count(*) FROM totp WHERE user_id = ?1 AND confirmed_at IS NOT NULL",
            [user_id],
            |r| r.get::<_, i64>(0),
        )? == 1)
    }

    /// Use a time step once. False if it (or a later one) was already used.
    pub fn totp_use_step(&mut self, user_id: &str, step: i64) -> Result<bool> {
        Ok(self.db.execute(
            "UPDATE totp SET last_step = ?2 WHERE user_id = ?1 AND last_step < ?2",
            params![user_id, step],
        )? == 1)
    }

    /// Turn TOTP on and store hashes of the one-time backup codes.
    pub fn totp_confirm(&mut self, user_id: &str, backup_hashes: &[[u8; 32]]) -> Result<()> {
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        let r = (|| -> Result<()> {
            self.db.execute(
                &format!("UPDATE totp SET confirmed_at = {NOW_SQL} WHERE user_id = ?1"),
                [user_id],
            )?;
            self.db
                .execute("DELETE FROM totp_backup WHERE user_id = ?1", [user_id])?;
            for h in backup_hashes {
                self.db.execute(
                    "INSERT INTO totp_backup (user_id, code_hash) VALUES (?1, ?2)",
                    params![user_id, h.to_vec()],
                )?;
            }
            self.event(Some(user_id), "totp_on")
        })();
        match r {
            Ok(()) => Ok(self.db.execute_batch("COMMIT")?),
            Err(e) => {
                let _ = self.db.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    /// Use a backup code once.
    pub fn totp_use_backup(&mut self, user_id: &str, code_hash: &[u8; 32]) -> Result<bool> {
        Ok(self.db.execute(
            &format!(
                "UPDATE totp_backup SET used_at = {NOW_SQL} \
                 WHERE user_id = ?1 AND code_hash = ?2 AND used_at IS NULL"
            ),
            params![user_id, code_hash.to_vec()],
        )? == 1)
    }

    pub fn totp_disable(&mut self, user_id: &str) -> Result<()> {
        self.db
            .execute("DELETE FROM totp_backup WHERE user_id = ?1", [user_id])?;
        self.db
            .execute("DELETE FROM totp WHERE user_id = ?1", [user_id])?;
        self.event(Some(user_id), "totp_off")
    }
}
