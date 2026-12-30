//! The only way request code reaches a vault.
//!
//! - [`Authed`]: a valid session cookie (and, for writes, the CSRF header).
//! - [`UserDb`]: an authenticated session whose vault is unlocked. Its constructor is
//!   private to this module, and it exposes typed operations only, never a raw
//!   connection. It always opens the session's own vault: no route takes a vault
//!   id, user id or path.
//! - [`AdminCtx`]: an admin session. It has no vault access at all.

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{Method, header};
use pennywise_core::calendar::Month;
use pennywise_crypto as crypto;
use pennywise_store::cmd::{self, Command};
use pennywise_store::command::CmdMeta;
use pennywise_store::settings;
use pennywise_store::system::{Role, Session, Unlocked};
use pennywise_store::vault::Vault;
use pennywise_store::views::{self, TxnFilter};
use pennywise_store::{bank, check, held, ledger};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

// ---------------------------------------------------------------- registry

pub(crate) struct Entry {
    vault: Mutex<Option<Vault>>,
    /// More connections, for the long lists only (`UserDb::read`): a photo, a payment or a
    /// save does not wait behind them. They open and close with the vault.
    readers: [Mutex<Option<Vault>>; READERS],
    /// Somebody waits for a reader / a reader is free.
    queue: Mutex<()>,
    free: std::sync::Condvar,
    /// Goes up with each change of the vault.
    changes: std::sync::atomic::AtomicU64,
    /// Long lists as they were worked out last. They go with a change and with the lock.
    kept: Mutex<Kept>,
    turns: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    last_used: Mutex<Instant>,
}

#[derive(Default)]
struct Kept {
    changes: u64,
    lists: HashMap<String, (SystemTime, Arc<dyn std::any::Any + Send + Sync>)>,
    /// The vault is locked: nothing is kept any more.
    closed: bool,
}

/// The vault for a save. When it goes, also by a panic, all kept lists go if anything changed.
struct Saving<'a> {
    entry: &'a Entry,
    vault: std::sync::MutexGuard<'a, Option<Vault>>,
    before: u64,
}

fn saves(v: &Option<Vault>) -> u64 {
    v.as_ref()
        .map_or(0, |v| v.main.total_changes() + v.blobs.total_changes())
}

impl Drop for Saving<'_> {
    fn drop(&mut self) {
        if saves(&self.vault) != self.before {
            self.entry.changed();
        }
    }
}

/// The app asks for about a dozen lists at once.
const READERS: usize = 4;
/// Some lists know the day, so none is kept for long.
const KEEP: Duration = Duration::from_secs(300);
const KEEP_LISTS: usize = 32;

/// Goes with the work on a list and keeps it when it is done, also when nobody waits any more.
struct Keep {
    entry: Arc<Entry>,
    /// What `changes` said before the list was read.
    at: u64,
    key: String,
    _turn: tokio::sync::OwnedMutexGuard<()>,
}

impl Keep {
    fn done<T: Send + Sync + 'static>(self, list: T) -> Arc<T> {
        let list = Arc::new(list);
        self.entry.keep(self.at, self.key, list.clone());
        list
    }
}

impl Entry {
    /// A scan by the server itself. Most find nothing new and only leave a line in the command log:
    /// then the lists that the first page just worked out stay good. `f` says whether it changed
    /// something that the history does not hold. True: there is news for the open pages.
    fn scan(&self, f: &mut dyn FnMut(&mut Vault) -> bool) -> bool {
        let mut g = self.saving();
        let Some(v) = g.vault.as_mut() else {
            return false;
        };
        let was = settings::last_seq(&v.main).ok();
        let more = f(v);
        let news = more || was.is_none() || settings::last_seq(&v.main).ok() != was;
        if !news {
            g.before = saves(&g.vault);
        }
        news
    }

    /// The first reader that is free.
    fn reader(&self) -> std::sync::MutexGuard<'_, Option<Vault>> {
        use std::sync::TryLockError::{Poisoned, WouldBlock};
        let mut q = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            for r in &self.readers {
                match r.try_lock() {
                    Ok(g) => return g,
                    Err(Poisoned(e)) => return e.into_inner(),
                    Err(WouldBlock) => {}
                }
            }
            // A reader can get free just before the wait begins: so not for long.
            q = self
                .free
                .wait_timeout(q, Duration::from_millis(10))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// The only way to the vault for work that can save.
    fn saving(&self) -> Saving<'_> {
        let vault = self.vault.lock().unwrap_or_else(PoisonError::into_inner);
        Saving {
            entry: self,
            before: saves(&vault),
            vault,
        }
    }

    /// A save beside the lists: only one that changes the main vault takes the kept lists away.
    /// The time is when the vault was free.
    fn aside<T>(&self, f: impl FnOnce(&mut Vault) -> ApiResult<T>) -> (Instant, ApiResult<T>) {
        let mut g = self.saving();
        let t1 = Instant::now();
        let main = |v: &Option<Vault>| v.as_ref().map(|v| v.main.total_changes());
        let had = main(&g.vault);
        let r = match g.vault.as_mut() {
            Some(v) => f(v),
            None => Err(ApiError::locked()),
        };
        if main(&g.vault) == had {
            g.before = saves(&g.vault);
        }
        (t1, r)
    }

    fn changes(&self) -> u64 {
        self.changes.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Something is saved: what was worked out before is old. Call it before the vault is free.
    fn changed(&self) {
        self.changes
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .lists
            .clear();
    }

    fn opened(&self, open: bool) {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .closed = !open;
        self.changed();
    }

    fn kept<T: Send + Sync + 'static>(&self, key: &str) -> Option<Arc<T>> {
        let k = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let (at, list) = k.lists.get(key)?;
        // The clock on the wall: a laptop that slept has older lists than it thinks.
        let young = at.elapsed().is_ok_and(|t| t < KEEP);
        (!k.closed && k.changes == self.changes() && young)
            .then(|| list.clone().downcast().ok())
            .flatten()
    }

    /// One works a list out and the others wait for it. The turn goes with the work: a page that
    /// gave up and asks again finds the list, or joins the work, and does not start it a second time.
    async fn once<T, R, W>(self: &Arc<Self>, key: String, run: R) -> ApiResult<Arc<T>>
    where
        T: Send + Sync + 'static,
        R: FnOnce(Keep) -> W,
        W: Future<Output = ApiResult<Arc<T>>>,
    {
        let turn = self.turn(&key).lock_owned().await;
        if let Some(list) = self.kept(&key) {
            return Ok(list);
        }
        run(Keep {
            at: self.changes(),
            entry: self.clone(),
            key,
            _turn: turn,
        })
        .await
    }

    /// Whose turn it is to work out this list.
    fn turn(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut t = self.turns.lock().unwrap_or_else(PoisonError::into_inner);
        t.retain(|_, m| Arc::strong_count(m) > 1);
        t.entry(key.to_string()).or_default().clone()
    }

    /// `at`: what `changes` said before the list was read.
    fn keep(&self, at: u64, key: String, list: Arc<dyn std::any::Any + Send + Sync>) {
        let mut k = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if k.closed || at != self.changes() {
            return;
        }
        if k.changes != at || k.lists.len() >= KEEP_LISTS {
            k.lists.clear();
            k.changes = at;
        }
        k.lists.insert(key, (SystemTime::now(), list));
    }

    fn touch(&self) {
        *self
            .last_used
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }

    fn idle_for(&self) -> Duration {
        self.last_used
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .elapsed()
    }

    /// Close the vault (checkpoint and close; the SQLCipher key is wiped on close).
    fn close(&self) {
        self.opened(false);
        // The readers first: then the last one that closes can fold the WAL.
        for r in &self.readers {
            drop(r.lock().unwrap_or_else(PoisonError::into_inner).take());
        }
        let v = self
            .vault
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(v) = v
            && let Err(e) = v.close()
        {
            tracing::error!(error = %e, "vault close failed");
        }
    }
}

/// Open vaults by vault id. A vault is open only while its user has unlocked it.
#[derive(Default)]
pub struct Registry {
    map: Mutex<HashMap<String, Arc<Entry>>>,
}

impl Registry {
    fn lock_map(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<Entry>>> {
        self.map.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keep a vault that was just opened. When this vault is open already (a
    /// login on another device, a script), the new copy takes the place of the
    /// old one in the same entry, so work that holds the entry (a bank fetch,
    /// the bill reader) goes on. The map stays locked for the swap, so no lock
    /// can come between and leave an entry without its vault.
    pub(crate) fn insert(&self, vault: Vault, readers: [Vault; READERS]) {
        let old = {
            let mut map = self.lock_map();
            let entry = map.entry(vault.id.clone()).or_insert_with(|| {
                Arc::new(Entry {
                    vault: Mutex::new(None),
                    readers: Default::default(),
                    queue: Default::default(),
                    free: Default::default(),
                    changes: Default::default(),
                    kept: Default::default(),
                    turns: Default::default(),
                    last_used: Mutex::new(Instant::now()),
                })
            });
            entry.touch();
            entry.opened(true);
            for (place, r) in entry.readers.iter().zip(readers) {
                drop(
                    place
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .replace(r),
                );
            }
            entry
                .vault
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .replace(vault)
        };
        if let Some(old) = old
            && let Err(e) = old.close()
        {
            tracing::error!(error = %e, "vault close failed");
        }
    }

    pub(crate) fn get(&self, vault_id: &str) -> Option<Arc<Entry>> {
        self.lock_map().get(vault_id).cloned()
    }

    /// Read an open vault without counting it as use: the idle lock still runs.
    /// For the calendar feed, which a calendar app polls with no person there.
    pub(crate) fn peek<T>(&self, vault_id: &str, f: impl FnOnce(&Vault) -> T) -> Option<T> {
        let e = self.get(vault_id)?;
        let g = e.saving();
        g.vault.as_ref().map(f)
    }

    /// Is it open already (on another device)? Then this counts as use.
    fn use_open(&self, vault_id: &str) -> bool {
        let map = self.lock_map();
        let e = map.get(vault_id);
        if let Some(e) = e {
            e.touch();
        }
        e.is_some()
    }

    /// The vaults that are open now.
    pub(crate) fn ids(&self) -> Vec<String> {
        self.lock_map().keys().cloned().collect()
    }

    pub fn is_open(&self, vault_id: &str) -> bool {
        self.lock_map().contains_key(vault_id)
    }

    pub(crate) fn lock_vault(&self, vault_id: &str) {
        let e = self.lock_map().remove(vault_id);
        if let Some(e) = e {
            e.close();
        }
    }

    /// Lock the vaults nobody used for `idle`, except the ones `busy` with a
    /// bank fetch or with photos to read (each has its own time limit).
    pub(crate) fn sweep(&self, idle: Duration, busy: impl Fn(&str) -> bool) -> usize {
        let stale: Vec<Arc<Entry>> = {
            let mut map = self.lock_map();
            let ids: Vec<String> = map
                .iter()
                .filter(|(id, e)| e.idle_for() >= idle && !busy(id))
                .map(|(k, _)| k.clone())
                .collect();
            ids.iter().filter_map(|k| map.remove(k)).collect()
        };
        for e in &stale {
            e.close();
        }
        stale.len()
    }

    pub(crate) fn lock_all(&self) {
        let all: Vec<Arc<Entry>> = self.lock_map().drain().map(|(_, e)| e).collect();
        for e in all {
            e.close();
        }
    }
}

/// Open a user's vault after an unlock: migrate (with a backup), add the built-in
/// categories, and run the cheap ledger checks (logged as a count only).
/// One open at a time for each vault: two unlocks at once (a double tap, two
/// tabs) would both migrate, and the second failed with "database schema has
/// changed". The second now waits, then opens the migrated vault quickly.
fn opening_lock(vault_id: &str) -> Arc<Mutex<()>> {
    static OPENING: std::sync::OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> =
        std::sync::OnceLock::new();
    let mut m = OPENING
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    m.retain(|_, l| Arc::strong_count(l) > 1);
    m.entry(vault_id.to_string()).or_default().clone()
}

/// The right password, code or finger: open the vault. One that is open on another device stays as
/// it is: its pages are in memory, and to open it again reads all of them from the disk.
pub(crate) fn unlock(st: &AppState, who: &Unlocked) -> ApiResult<()> {
    if st.inner.registry.use_open(&who.vault_id) {
        return Ok(());
    }
    read_ahead(st, &who.vault_id, false);
    let vault = open_vault(st, who)?;
    let reader = || Vault::open_reader(&st.cfg().data, &who.vault_id, &who.dek);
    let readers = [reader()?, reader()?, reader()?, reader()?];
    crate::feed::refresh(st, &vault);
    st.inner.registry.insert(vault, readers);
    after_unlock(st, who.vault_id.clone());
    Ok(())
}

/// Get a vault's main file (or its photos) into memory, see [`Vault::read_ahead`]; not again within two
/// minutes. Each file has a lock of its own: a login waits for its own file, never for the photos or
/// for the vault of somebody else.
fn read_ahead(st: &AppState, vault_id: &str, photos: bool) {
    type Last = Arc<Mutex<Option<Instant>>>;
    static FILES: Mutex<Option<HashMap<(String, bool), Last>>> = Mutex::new(None);
    let file = FILES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_default()
        .entry((vault_id.to_string(), photos))
        .or_default()
        .clone();
    let mut last = file.lock().unwrap_or_else(PoisonError::into_inner);
    if last.is_some_and(|t| t.elapsed() < Duration::from_secs(120)) {
        return;
    }
    let t = Instant::now();
    match Vault::read_ahead(&st.cfg().data, vault_id, photos) {
        Ok(bytes) => {
            let ms = t.elapsed().as_millis() as u64;
            tracing::info!(mb = bytes / 1_000_000, ms, photos, "vault read ahead");
        }
        Err(e) => tracing::warn!(error = %e, "a vault could not be read ahead"),
    }
    *last = Some(Instant::now());
}

/// Somebody is at the door (the server starts, a login page opens): read the vaults ahead that are not
/// open, while the password is typed. The photos come after all main files.
pub(crate) fn expect(st: &AppState, ids: Vec<String>) {
    let ids: Vec<String> = ids
        .into_iter()
        .filter(|id| !st.inner.registry.is_open(id))
        .collect();
    if ids.is_empty() {
        return;
    }
    let st = st.clone();
    std::thread::spawn(move || {
        for photos in [false, true] {
            for id in &ids {
                read_ahead(&st, id, photos);
            }
        }
    });
}

fn open_vault(st: &AppState, who: &Unlocked) -> ApiResult<Vault> {
    let gate = opening_lock(&who.vault_id);
    let _one = gate.lock().unwrap_or_else(PoisonError::into_inner);
    // R12: how long each step takes (durations only), to find a slow unlock.
    let t0 = Instant::now();
    let mut vault = Vault::open(&st.cfg().data, &who.vault_id, &who.dek)?;
    let t_open = t0.elapsed().as_millis() as u64;
    ledger::seed(&mut vault.main)?;
    let t_seed = t0.elapsed().as_millis() as u64 - t_open;
    tracing::info!(open_ms = t_open, seed_ms = t_seed, "vault opened");
    Ok(vault)
}

/// The slow work after an unlock, off the login path: the ledger check, transfers
/// found by newer rules, receipt totals, and categories from linked receipts. Each step
/// takes the vault by itself, so the first screens are not held back. Started after a
/// short wait, so the first snapshot is built before this begins.
fn after_unlock(st: &AppState, vault_id: String) {
    let st = st.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(6));
        read_ahead(&st, &vault_id, true);
        let news = std::cell::Cell::new(false);
        let run = |name: &str, f: &mut dyn FnMut(&mut Vault) -> bool| {
            let Some(e) = st.inner.registry.get(&vault_id) else {
                return;
            };
            let t = Instant::now();
            news.set(e.scan(f) || news.get());
            tracing::info!(
                step = name,
                ms = t.elapsed().as_millis() as u64,
                "after unlock"
            );
        };
        run("check", &mut |v| {
            match check::ledger(&v.main) {
                Ok(p) if !p.is_empty() => {
                    tracing::warn!(problems = p.len(), "vault check found problems")
                }
                Ok(_) => {}
                Err(e) => tracing::error!(error = %e, "vault check failed"),
            }
            false
        });
        run("transfer.scan", &mut |v| {
            if let Err(e) = UserDb::auto_cmd(v, "transfer.scan", &serde_json::json!({})) {
                tracing::warn!(error = ?e, "transfer scan after unlock failed");
            }
            false
        });
        // Once each, so an undo of one stays: totals that were read as items, and
        // links that a new kind of bill dropped.
        for name in [
            "bill.repair_items",
            "bill.drop_totals",
            "bill.relink",
            "bill.link_scan",
            "transfer.card_scan",
        ] {
            run(name, &mut |v| {
                let done = v.main.query_row(
                    "SELECT count(*) > 0 FROM command_log WHERE name = ?1 AND outcome = 'ok'",
                    [name],
                    |r| r.get::<_, bool>(0),
                );
                if matches!(done, Ok(false))
                    && let Err(e) = UserDb::auto_cmd(v, name, &serde_json::json!({}))
                {
                    tracing::warn!(error = ?e, step = name, "a repair after unlock failed");
                }
                false
            });
        }
        run("why_waiting", &mut |v| {
            if let Ok(why) = pennywise_store::bill::why_waiting(&v.main)
                && !why.is_empty()
            {
                tracing::info!(?why, "bills that wait for a payment");
            }
            false
        });
        run("guess_scan", &mut |v| match UserDb::auto_cmd(
            v,
            "bill.guess_scan",
            &serde_json::json!({}),
        ) {
            Ok(r) => r["changed"] != serde_json::json!(false),
            Err(e) => {
                tracing::warn!(error = ?e, "bill category scan failed");
                true
            }
        });
        // Tell the open screens when the scans changed something: they ask for every list again.
        if news.get()
            && let Some(seq) = st
                .inner
                .registry
                .peek(&vault_id, |v| settings::last_seq(&v.main).ok())
                .flatten()
        {
            st.notify(&vault_id, seq);
        }
    });
}

// ---------------------------------------------------------------- extractors

pub(crate) fn cookie(parts: &Parts, name: &str) -> Option<String> {
    parts
        .headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
}

fn is_safe(m: &Method) -> bool {
    matches!(*m, Method::GET | Method::HEAD | Method::OPTIONS)
}

pub const CSRF_HEADER: &str = "x-pw-csrf";

/// A valid, logged-in session.
/// R14: what the shared demo login may not do. Bank logins and the bill
/// reader run real programs; a login change would lock out the next visitor.
fn demo_blocked(path: &str) -> bool {
    path == "/api/v1/auth/password"
        || path == "/api/v1/auth/logout-others"
        || path.starts_with("/api/v1/auth/totp/")
        || path.starts_with("/api/v1/banks")
        || path.starts_with("/api/v1/bills")
        || path.starts_with("/api/v1/vehicles/")
        || path.starts_with("/api/v1/jobs/")
        || path == "/api/v1/guess/run"
}

pub struct Authed {
    pub session: Session,
    pub token: String,
}

impl FromRequestParts<AppState> for Authed {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let token =
            cookie(parts, state.cfg().cookie_name()).ok_or_else(ApiError::unauthenticated)?;
        if token.len() != 64 {
            return Err(ApiError::unauthenticated());
        }
        let t = token.clone();
        let session = state
            .blocking(move |st| Ok(st.system(|sys| sys.session(&t))?))
            .await?
            .ok_or_else(ApiError::unauthenticated)?;
        if !is_safe(&parts.method) {
            let sent = parts
                .headers
                .get(CSRF_HEADER)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if !crypto::ct_eq(sent.as_bytes(), session.csrf.as_bytes()) {
                return Err(ApiError::forbidden("csrf", "missing or wrong CSRF token"));
            }
        }
        if session.username == pennywise_store::system::DEMO_USER
            && parts.method != Method::GET
            && demo_blocked(parts.uri.path())
        {
            return Err(ApiError::forbidden(
                "demo",
                "Not in the demo: it never signs in to a bank, reads bills, takes photos or changes its login.",
            ));
        }
        Ok(Authed { session, token })
    }
}

/// An admin session. Gives user metadata only; it cannot reach any vault.
pub struct AdminCtx {
    pub session: Session,
}

impl FromRequestParts<AppState> for AdminCtx {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let a = Authed::from_request_parts(parts, state).await?;
        if a.session.role != Role::Admin {
            // Same answer as an unknown route.
            return Err(ApiError::not_found());
        }
        Ok(AdminCtx { session: a.session })
    }
}

/// The session's own, unlocked vault.
#[derive(Clone)]
pub struct UserDb {
    entry: Arc<Entry>,
    vault_id: String,
    state: AppState,
    /// The shared demo login: it never runs the local model.
    pub(crate) demo: bool,
    /// An admin of this server: starts with its home server for the models.
    pub(crate) admin: bool,
    /// Background work: it does not count as use (`quiet`).
    quiet: bool,
}

impl FromRequestParts<AppState> for UserDb {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        let a = Authed::from_request_parts(parts, state).await?;
        if state.is_away(&a.token) {
            return Err(ApiError::locked());
        }
        let entry = state
            .inner
            .registry
            .get(&a.session.vault_id)
            .ok_or_else(ApiError::locked)?;
        Ok(UserDb {
            entry,
            admin: a.session.role == Role::Admin,
            demo: a.session.username == pennywise_store::system::DEMO_USER,
            vault_id: a.session.vault_id,
            state: state.clone(),
            quiet: false,
        })
    }
}

/// A command as the client sends it.
#[derive(serde::Deserialize)]
pub struct CommandReq {
    pub cmd_id: String,
    pub name: String,
    #[serde(default)]
    pub args: Value,
}

pub(crate) fn check_cmd_id(id: &str) -> ApiResult<()> {
    let ok = (8..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(ApiError::invalid(
            "cmd_id: 8-64 characters, A-Z a-z 0-9 - _",
        ))
    }
}

/// Work on one connection goes one after the other: is a slow answer slow, or does it wait?
fn vault_time<F>(asked: Instant, began: Instant) {
    let wait = (began - asked).as_millis() as u64;
    let work = began.elapsed().as_millis() as u64;
    if wait + work >= 50 {
        let what = std::any::type_name::<F>().replace("::{{closure}}", "");
        tracing::info!(what = %what.trim_start_matches("pennywise_server::"), wait, work, "vault time");
    }
}

impl UserDb {
    /// The same user's vault as it is open now, also after a lock and a new
    /// unlock. None while it is locked. Only for work the user started.
    pub(crate) fn reopened(&self) -> Option<UserDb> {
        Some(UserDb {
            entry: self.state.inner.registry.get(&self.vault_id)?,
            vault_id: self.vault_id.clone(),
            state: self.state.clone(),
            demo: self.demo,
            admin: self.admin,
            quiet: self.quiet,
        })
    }

    /// For work that nobody waits for: it does not count as use, so the vault
    /// still locks when the user is away.
    pub(crate) fn quiet(mut self) -> UserDb {
        self.quiet = true;
        self
    }

    pub(crate) async fn with<T: Send + 'static, F>(&self, f: F) -> ApiResult<T>
    where
        F: FnOnce(&mut Vault) -> ApiResult<T> + Send + 'static,
    {
        let (entry, quiet) = (self.entry.clone(), self.quiet);
        tokio::task::spawn_blocking(move || {
            let t0 = Instant::now();
            let mut g = entry.saving();
            let t1 = Instant::now();
            let v = g.vault.as_mut().ok_or_else(ApiError::locked)?;
            let r = f(v);
            drop(g);
            vault_time::<F>(t0, t1);
            if !quiet {
                entry.touch();
            }
            r
        })
        .await?
    }

    /// Save something that no list shows (a small copy of a photo): the kept lists stay.
    pub(crate) async fn aside<T: Send + 'static, F>(&self, f: F) -> ApiResult<T>
    where
        F: FnOnce(&mut Vault) -> ApiResult<T> + Send + 'static,
    {
        let entry = self.entry.clone();
        tokio::task::spawn_blocking(move || {
            let t0 = Instant::now();
            let (t1, r) = entry.aside(f);
            vault_time::<F>(t0, t1);
            r
        })
        .await?
    }

    /// Read a long list. It sees all that is saved, and one state of it from start to end.
    pub(crate) async fn read<T: Send + 'static, F>(&self, f: F) -> ApiResult<T>
    where
        F: FnOnce(&Vault) -> ApiResult<T> + Send + 'static,
    {
        let (entry, quiet) = (self.entry.clone(), self.quiet);
        // Dropped with this future: when the page has gone, a question that still waits is not worked out.
        let asks = Arc::new(());
        let asked = Arc::downgrade(&asks);
        let work = tokio::task::spawn_blocking(move || {
            let t0 = Instant::now();
            let g = entry.reader();
            if asked.strong_count() == 0 {
                drop(g);
                entry.free.notify_one();
                return Err(ApiError::locked());
            }
            let t1 = Instant::now();
            let v = g.as_ref().ok_or_else(ApiError::locked)?;
            let one = v
                .main
                .unchecked_transaction()
                .map_err(pennywise_store::Error::from)?;
            let r = f(v);
            drop(one);
            drop(g);
            entry.free.notify_one();
            vault_time::<F>(t0, t1);
            if !quiet {
                entry.touch();
            }
            r
        });
        let r = work.await?;
        drop(asks);
        r
    }

    /// [`UserDb::read`], and the answer is kept until the vault changes. `key` names the list and
    /// all it depends on.
    pub(crate) async fn read_kept<T, F>(&self, key: impl Into<String>, f: F) -> ApiResult<Arc<T>>
    where
        T: Send + Sync + 'static,
        F: FnOnce(&Vault) -> ApiResult<T> + Send + 'static,
    {
        let key = key.into();
        if let Some(list) = self.entry.kept(&key) {
            if !self.quiet {
                self.entry.touch();
            }
            return Ok(list);
        }
        self.entry
            .once(key, |keep| self.read(move |v| Ok(keep.done(f(v)?))))
            .await
    }

    /// Rebuild this vault's calendar feed.
    pub(crate) async fn refresh_feed(&self) -> ApiResult<()> {
        let st = self.state.clone();
        self.with(move |v| {
            crate::feed::refresh(&st, v);
            Ok(())
        })
        .await
    }

    pub(crate) fn vault_id(&self) -> &str {
        &self.vault_id
    }

    pub async fn settings(&self) -> ApiResult<Vec<(String, Value)>> {
        self.read(|v| Ok(settings::all(&v.main)?)).await
    }

    pub async fn overview(&self, m: Month) -> ApiResult<views::Overview> {
        self.read(move |v| Ok(views::overview(&v.main, m)?)).await
    }

    pub async fn accounts(&self) -> ApiResult<Vec<views::AccountView>> {
        self.read(|v| Ok(views::accounts(&v.main)?)).await
    }

    pub async fn health(&self) -> ApiResult<Arc<Vec<held::AccountHealth>>> {
        self.read_kept("health", |v| Ok(held::health(&v.main)?))
            .await
    }

    pub async fn held(&self) -> ApiResult<Vec<held::HeldView>> {
        self.read(|v| Ok(held::held(&v.main)?)).await
    }

    pub async fn payees(&self) -> ApiResult<Vec<pennywise_store::payee::PayeeView>> {
        self.read(|v| Ok(pennywise_store::payee::list(&v.main)?))
            .await
    }

    pub async fn categories(&self) -> ApiResult<Vec<views::CategoryView>> {
        self.read(|v| Ok(views::categories(&v.main)?)).await
    }

    pub async fn txns(&self, f: TxnFilter) -> ApiResult<Arc<Vec<views::TxnRow>>> {
        self.read_kept(format!("txns {f:?}"), move |v| {
            Ok(views::txns(&v.main, &f)?)
        })
        .await
    }

    pub async fn txn(&self, id: String) -> ApiResult<Option<views::TxnDetail>> {
        self.read(move |v| Ok(views::txn(&v.main, &id)?)).await
    }

    pub async fn month(&self, m: Month) -> ApiResult<views::MonthView> {
        self.read(move |v| Ok(views::month(&v.main, m)?)).await
    }

    pub async fn last_seq(&self) -> ApiResult<i64> {
        self.read(|v| Ok(settings::last_seq(&v.main)?)).await
    }

    /// A command the server runs by itself (a scan): logged as `server`, so the
    /// activity log can tell it from the person's own changes.
    pub(crate) fn auto_cmd(v: &mut Vault, name: &str, args: &Value) -> ApiResult<Value> {
        let cmd = Command::parse(name, args).map_err(|_| ApiError::invalid("bad request"))?;
        let id = format!("srv-{}", uuid::Uuid::now_v7());
        let meta = CmdMeta {
            cmd_id: &id,
            name,
            args,
            client: "server",
        };
        Ok(cmd::run(&mut v.main, &meta, cmd)?.result)
    }

    pub(crate) fn server_cmd(v: &mut Vault, name: &str, args: &Value) -> ApiResult<Value> {
        let cmd = Command::parse(name, args).map_err(|_| ApiError::invalid("bad request"))?;
        let id = format!("srv-{}", uuid::Uuid::now_v7());
        let meta = CmdMeta {
            cmd_id: &id,
            name,
            args,
            client: "web",
        };
        Ok(cmd::run(&mut v.main, &meta, cmd)?.result)
    }

    pub async fn bank_add(&self, args: Value, secret: Value) -> ApiResult<String> {
        let id = self
            .with(move |v| {
                let r = Self::server_cmd(v, "bank.add", &args)?;
                let id = r["id"].as_str().unwrap_or_default().to_string();
                bank::set_secret(&v.blobs, &id, &secret)?;
                Ok(id)
            })
            .await?;
        self.changed().await;
        Ok(id)
    }

    /// The bank of one of this user's connectors; 404 for any other id.
    pub async fn bank_of(&self, id: String) -> ApiResult<String> {
        self.with(move |v| bank::connector_bank(&v.main, &id)?.ok_or_else(ApiError::not_found))
            .await
    }

    /// Save a bank's login. Security answers (SBI) merge into the saved
    /// ones: an id with "" forgets that answer, an id not sent keeps it.
    pub async fn bank_login(&self, id: String, mut secret: Value) -> ApiResult<()> {
        self.with(move |v| {
            bank::connector_bank(&v.main, &id)?.ok_or_else(ApiError::not_found)?;
            let mut answers = bank::secret(&v.blobs, &id)?
                .and_then(|old| old.get("answers").and_then(Value::as_object).cloned())
                .unwrap_or_default();
            if let Some(new) = secret.get("answers").and_then(Value::as_object) {
                for (k, a) in new {
                    if a.as_str().is_some_and(str::is_empty) {
                        answers.remove(k);
                    } else {
                        answers.insert(k.clone(), a.clone());
                    }
                }
            }
            secret["answers"] = Value::Object(answers);
            let old = bank::secret(&v.blobs, &id)?;
            for k in [bank::OTP_CLIPBOARD] {
                if let Some(kept) = old.as_ref().and_then(|o| o.get(k)) {
                    secret[k] = kept.clone();
                }
            }
            Ok(bank::set_secret(&v.blobs, &id, &secret)?)
        })
        .await
    }

    /// One of a bank's own choices (`bank::OTP_CLIPBOARD`):
    /// on unless it was turned off.
    pub async fn bank_flag(
        &self,
        id: String,
        key: &'static str,
        set: Option<bool>,
    ) -> ApiResult<bool> {
        self.with(move |v| {
            bank::connector_bank(&v.main, &id)?.ok_or_else(ApiError::not_found)?;
            let mut s = bank::secret(&v.blobs, &id)?.unwrap_or_else(|| serde_json::json!({}));
            if let Some(on) = set {
                s[key] = Value::Bool(on);
                bank::set_secret(&v.blobs, &id, &s)?;
            }
            Ok(s.get(key).and_then(Value::as_bool).unwrap_or(true))
        })
        .await
    }

    /// The ids of the security answers saved for a bank (never the answers).
    pub async fn bank_answer_ids(&self, id: String) -> ApiResult<Vec<String>> {
        self.with(move |v| {
            Ok(bank::secret(&v.blobs, &id)?
                .and_then(|s| {
                    s.get("answers")
                        .and_then(Value::as_object)
                        .map(|m| m.keys().cloned().collect())
                })
                .unwrap_or_default())
        })
        .await
    }

    pub async fn bank_remove(&self, id: String) -> ApiResult<()> {
        self.with(move |v| {
            bank::connector_bank(&v.main, &id)?.ok_or_else(ApiError::not_found)?;
            Self::server_cmd(v, "bank.remove", &json!({ "id": id }))?;
            bank::empty_photos(&v.blobs, &id, None)?;
            Ok(bank::clear_secret(&v.blobs, &id)?)
        })
        .await?;
        self.changed().await;
        Ok(())
    }

    /// The last fetches of one of this user's banks, newest first; 404 for
    /// any other id.
    pub async fn bank_log(&self, id: String) -> ApiResult<Vec<Value>> {
        self.read(move |v| {
            bank::connector_bank(&v.main, &id)?.ok_or_else(ApiError::not_found)?;
            Ok(bank::fetch_logs(&v.blobs, &id)?)
        })
        .await
    }

    /// Every payment that a kept fetch of this user's bank brought; 404 for any other id.
    pub async fn bank_lines(&self, id: String, seq: i64) -> ApiResult<Vec<Value>> {
        self.read(move |v| {
            bank::connector_bank(&v.main, &id)?.ok_or_else(ApiError::not_found)?;
            bank::fetch_lines(&v.main, &v.blobs, &id, seq)?.ok_or_else(ApiError::not_found)
        })
        .await
    }

    /// One picture of a kept fetch of this user's bank; 404 for any other id.
    pub async fn bank_photo(&self, id: String, seq: i64, n: i64) -> ApiResult<Vec<u8>> {
        self.read(move |v| {
            bank::connector_bank(&v.main, &id)?.ok_or_else(ApiError::not_found)?;
            bank::fetch_photo(&v.blobs, &id, seq, n)?.ok_or_else(ApiError::not_found)
        })
        .await
    }

    pub async fn banks(&self) -> ApiResult<Vec<bank::ConnectorView>> {
        self.read(|v| Ok(bank::connectors(&v.main, &v.blobs)?))
            .await
    }

    pub(crate) async fn changed(&self) {
        if let Ok(seq) = self.last_seq().await {
            self.state.notify(&self.vault_id, seq);
        }
    }

    /// Run one typed command from the client.
    pub async fn command(&self, req: CommandReq) -> ApiResult<Value> {
        self.command_as(req, Command::parse_client).await
    }

    /// Run one command parsed by `parse` (the web app's or an import's list).
    pub async fn command_as(
        &self,
        req: CommandReq,
        parse: fn(&str, &Value) -> Result<Command, String>,
    ) -> ApiResult<Value> {
        check_cmd_id(&req.cmd_id)?;
        let cmd =
            parse(&req.name, &req.args).map_err(|e| ApiError::invalid(format!("command: {e}")))?;
        let (o, seq) = self
            .with(move |v| {
                let meta = CmdMeta {
                    cmd_id: &req.cmd_id,
                    name: &req.name,
                    args: &req.args,
                    client: "web",
                };
                let o = cmd::run(&mut v.main, &meta, cmd)?;
                let seq = settings::last_seq(&v.main)?;
                Ok((o, seq))
            })
            .await?;
        if o.seq.is_some() {
            self.state.notify(&self.vault_id, seq);
        }
        Ok(json!({ "result": o.result, "replayed": o.replayed, "seq": seq }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> Entry {
        Entry {
            vault: Mutex::new(None),
            readers: Default::default(),
            queue: Default::default(),
            free: Default::default(),
            changes: Default::default(),
            kept: Default::default(),
            turns: Default::default(),
            last_used: Mutex::new(Instant::now()),
        }
    }

    /// The page gave up while the list was worked out, and asks again: the work ran one time.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_list_that_was_given_up_is_kept_and_not_worked_out_again() {
        let e = Arc::new(empty());
        let ran = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let ask = |e: Arc<Entry>, ran: Arc<std::sync::atomic::AtomicUsize>| async move {
            e.once("n".into(), |keep| async move {
                tokio::task::spawn_blocking(move || {
                    ran.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(300));
                    Ok(keep.done(7))
                })
                .await?
            })
            .await
        };
        let first = tokio::spawn(ask(e.clone(), ran.clone()));
        tokio::time::sleep(Duration::from_millis(80)).await;
        first.abort();
        let (a, b) = tokio::join!(ask(e.clone(), ran.clone()), ask(e.clone(), ran.clone()));
        assert_eq!((*a.unwrap(), *b.unwrap()), (7, 7));
        assert_eq!(ran.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    /// A page that asked and went away: its question must not be worked out before the others.
    #[test]
    fn a_read_that_nobody_waits_for_is_dropped() {
        let src = include_str!("tenancy.rs");
        let read = src.split("async fn read<T").nth(1).unwrap();
        let read = read.split("async fn read_kept").next().unwrap();
        let (gone, work) = (
            read.find("asked.strong_count() == 0").unwrap(),
            read.find("let r = f(v)").unwrap(),
        );
        assert!(gone < work && read.find("drop(asks)").unwrap() > work);
    }

    /// A kept list goes with a change and with the lock, and one that was read before a change is
    /// not kept after it.
    #[test]
    fn a_kept_list_is_never_older_than_the_vault() {
        let e = empty();
        let put = |at: u64, n: i32| e.keep(at, "n".into(), Arc::new(n));
        put(e.changes(), 1);
        assert_eq!(e.kept::<i32>("n").as_deref(), Some(&1));
        assert!(e.kept::<i32>("m").is_none());
        let before = e.changes();
        e.changed();
        assert!(e.kept::<i32>("n").is_none());
        put(before, 1);
        assert!(e.kept::<i32>("n").is_none());
        put(e.changes(), 2);
        e.close();
        assert!(e.kept::<i32>("n").is_none());
        // A list that was still being read when the lock came.
        put(e.changes(), 3);
        assert!(e.kept::<i32>("n").is_none());
        assert!(e.kept.lock().unwrap().lists.is_empty());
    }

    /// The small copy of a photo is no news for a list; a change of the main vault always is.
    #[test]
    fn a_small_photo_leaves_the_kept_lists() {
        let dir = tempfile::tempdir().unwrap();
        let id = uuid::Uuid::now_v7().to_string();
        let key = pennywise_crypto::Dek::generate().unwrap();
        let e = Entry {
            vault: Mutex::new(Some(Vault::create(dir.path(), &id, &key).unwrap())),
            readers: Default::default(),
            queue: Default::default(),
            free: Default::default(),
            changes: Default::default(),
            kept: Default::default(),
            turns: Default::default(),
            last_used: Mutex::new(Instant::now()),
        };
        e.keep(e.changes(), "n".into(), Arc::new(1));
        let small = |v: &mut Vault| Ok(pennywise_store::bill::put_small(&v.blobs, "b1", b"x")?);
        e.aside(small).1.unwrap();
        assert_eq!(e.kept::<i32>("n").as_deref(), Some(&1));
        let main = |v: &mut Vault| {
            v.main
                .execute_batch("CREATE TABLE made_up (a); INSERT INTO made_up VALUES (1)")
                .unwrap();
            Ok(())
        };
        e.aside(main).1.unwrap();
        assert!(e.kept::<i32>("n").is_none());
    }

    /// A scan that finds nothing leaves the lists of the first page; one that changes a payment, or
    /// says that it changed something else, takes them away.
    #[test]
    fn a_scan_with_no_news_leaves_the_kept_lists() {
        let dir = tempfile::tempdir().unwrap();
        let id = uuid::Uuid::now_v7().to_string();
        let key = pennywise_crypto::Dek::generate().unwrap();
        let mut e = empty();
        let mut v = Vault::create(dir.path(), &id, &key).unwrap();
        ledger::seed(&mut v.main).unwrap();
        e.vault = Mutex::new(Some(v));
        let none = serde_json::json!({});
        let keep = || e.keep(e.changes(), "n".into(), Arc::new(1));
        let kept = || e.kept::<i32>("n").is_some();
        keep();
        assert!(!e.scan(&mut |v| {
            UserDb::auto_cmd(v, "transfer.scan", &none).unwrap();
            UserDb::auto_cmd(v, "bill.guess_scan", &none).unwrap()["changed"] != false
        }));
        assert!(kept());
        assert!(e.scan(&mut |_| true));
        // Saved by the closure, so the lists go as well.
        assert!(e.scan(&mut |v| {
            let args = serde_json::json!({ "key": "theme", "value": "dark" });
            UserDb::auto_cmd(v, "setting.set", &args).unwrap();
            false
        }));
        assert!(!kept());
        assert_eq!(Vault::ids(dir.path()), [id.as_str()]);
        for photos in [false, true] {
            assert!(Vault::read_ahead(dir.path(), &id, photos).unwrap() > 4_000);
        }
        assert!(Vault::read_ahead(dir.path(), "../x", false).is_err());
        e.close();
        assert!(!e.scan(&mut |_| true));
    }

    /// More lists at once than readers: each waits for the first free one.
    #[test]
    fn many_lists_at_once_all_get_a_reader() {
        let e = Arc::new(empty());
        let all: Vec<_> = (0..20)
            .map(|_| {
                let e = e.clone();
                std::thread::spawn(move || {
                    let g = e.reader();
                    std::thread::sleep(Duration::from_millis(5));
                    drop(g);
                    e.free.notify_one();
                })
            })
            .collect();
        for t in all {
            t.join().unwrap();
        }
    }

    /// A save that is not by the user (the scans after an unlock), and one that ends in a panic.
    #[test]
    fn every_save_takes_the_kept_lists_away() {
        let src = include_str!("tenancy.rs");
        let locks = src.split("mod tests").next().unwrap();
        // `saving`, `close` and `insert`: no other place takes the vault by itself.
        let flat: String = locks.split_whitespace().collect();
        assert_eq!(flat.matches(".vault.lock()").count(), 3);
    }
}
