//! Shared server state: config, `system.db`, the open-vault registry, limits.

use crate::error::{ApiError, ApiResult};
use crate::security::Limiter;
use crate::tenancy::Registry;
use pennywise_store::system::{KdfPolicy, System};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::{Semaphore, broadcast};

pub struct Config {
    /// Holds `system.db`, `server.key` and `vaults/`.
    pub data: PathBuf,
    /// The exact origin browsers use, e.g. `https://pw.example.in`. Writes from any
    /// other origin are refused.
    pub origin: String,
    /// `true` behind TLS: the cookie is `__Host-pw; Secure`.
    pub secure_cookies: bool,
    /// Trust `X-Forwarded-For` only from this peer (the reverse proxy).
    pub trusted_proxy: Option<IpAddr>,
    pub idle_lock: Duration,
    pub kdf: KdfPolicy,
    /// Login, signup and recovery attempts per IP per minute.
    pub auth_per_minute: u32,
    /// Other requests per IP per minute.
    pub api_per_minute: u32,
    /// The bank fetcher's command line (`docs/PROTOCOL.md`); empty turns bank
    /// fetch off. Secrets never go here: they go in the hello line on stdin.
    pub fetcher: Vec<String>,
    /// The bill reader's argv (readers/, pwread); empty: no bill reading.
    pub reader: Vec<String>,
    /// The product-photo cropper's argv (readers/, pwread.crop); empty: no re-crop.
    pub cropper: Vec<String>,
    /// The cropper has Mirage's object boxes too (PW_MIRAGE).
    pub mirage: bool,
    /// The argv that prints this PC's clipboard (an admin's fetch may take a
    /// bank's OTP from it); empty: never read.
    pub clipboard: Vec<String>,
    /// R14: a shared demo login with made-up data, rebuilt at each start.
    pub demo: bool,
}

impl Config {
    pub fn cookie_name(&self) -> &'static str {
        if self.secure_cookies {
            "__Host-pw"
        } else {
            "pw"
        }
    }
}

#[derive(Clone)]
pub struct AppState {
    pub(crate) inner: Arc<Inner>,
}

pub(crate) struct Inner {
    pub cfg: Config,
    sys: Mutex<System>,
    pub registry: Registry,
    /// At most two Argon2 runs at once (64 MiB each).
    pub kdf: Semaphore,
    /// R14: the demo vault is filled (set once, after the server is listening).
    pub demo_ready: std::sync::atomic::AtomicBool,
    pub limiter: Limiter,
    changes: Mutex<HashMap<String, broadcast::Sender<i64>>>,
    /// Sessions whose browser was left, by token: they are locked from this time on.
    away: Mutex<HashMap<String, std::time::Instant>>,
    pub jobs: crate::jobs::Jobs,
    /// The model's turns: one, or as many as the server at home can read at the same time (`bills::places`).
    pub readers: Semaphore,
    /// Photos that are prepared or read now: one more than the turns, so that the next one is ready at once.
    pub prepared: Semaphore,
    /// How many turns there are now.
    pub places: Mutex<usize>,
    /// Bills being read: what the model wrote so far (memory only).
    pub bill_live: crate::bills::LiveMap,
    /// Vaults whose older bills were looked at since the start (`bills::crop_old`).
    pub looked: Mutex<Vec<String>>,
    pub guess_live: crate::guess::GuessMap,
    /// Built calendar feeds (memory only).
    pub feeds: crate::feed::Feeds,
    pub tune: crate::tune::Tune,
}

impl AppState {
    pub fn open(cfg: Config) -> pennywise_store::Result<AppState> {
        let sys = System::open(&cfg.data, cfg.kdf)?;
        let tune = crate::tune::Tune::open(&cfg.data);
        Ok(AppState {
            inner: Arc::new(Inner {
                cfg,
                sys: Mutex::new(sys),
                registry: Registry::default(),
                kdf: Semaphore::new(2),
                demo_ready: std::sync::atomic::AtomicBool::new(false),
                limiter: Limiter::default(),
                changes: Mutex::new(HashMap::new()),
                away: Mutex::new(HashMap::new()),
                jobs: Default::default(),
                readers: Semaphore::new(1),
                prepared: Semaphore::new(2),
                places: Mutex::new(1),
                bill_live: Default::default(),
                looked: Default::default(),
                guess_live: Default::default(),
                feeds: Default::default(),
                tune,
            }),
        })
    }

    /// R14: rebuild the demo user and its vault (at start, before serving).
    pub fn reset_demo(&self) -> pennywise_store::Result<()> {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        // India time: the demo's "today" matches the user's.
        let days = (secs + 19_800) / 86_400;
        let today = pennywise_core::calendar::Date::from_days(days)
            .ok_or_else(|| pennywise_store::Error::Invalid("clock".into()))?;
        // The system database is locked only while the demo user and its empty vault
        // are made; the made-up data (the slow part) is filled in without the lock,
        // so a real login is never held up behind it.
        let mut v = self.system(|s| s.reset_demo_start())?;
        pennywise_store::system::System::reset_demo_fill(&mut v, today)?;
        self.set_demo_ready();
        Ok(())
    }

    /// The demo login is offered only once its vault is filled (after a start).
    pub fn demo_ready(&self) -> bool {
        self.inner
            .demo_ready
            .load(std::sync::atomic::Ordering::Acquire)
    }

    pub fn set_demo_ready(&self) {
        self.inner
            .demo_ready
            .store(true, std::sync::atomic::Ordering::Release);
    }

    pub fn cfg(&self) -> &Config {
        &self.inner.cfg
    }

    /// Run `f` with `system.db`. Blocking: call it inside [`AppState::blocking`].
    /// Never run Argon2 inside `f`.
    pub(crate) fn system<T>(&self, f: impl FnOnce(&mut System) -> T) -> T {
        let mut g = self
            .inner
            .sys
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        f(&mut g)
    }

    /// Run blocking work (SQLite, Argon2) off the async runtime.
    pub(crate) async fn blocking<T: Send + 'static>(
        &self,
        f: impl FnOnce(&AppState) -> ApiResult<T> + Send + 'static,
    ) -> ApiResult<T> {
        let s = self.clone();
        tokio::task::spawn_blocking(move || f(&s)).await?
    }

    /// This session's browser was left: it is locked in `after`. The vault stays
    /// open for the user's other devices and for the work that runs.
    /// `None`: it is back. That never opens a session that is locked already.
    pub(crate) fn away(&self, token: &str, after: Option<Duration>) {
        let mut m = self
            .inner
            .away
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let now = std::time::Instant::now();
        if m.get(token).is_some_and(|t| *t <= now) {
            return;
        }
        match after {
            Some(d) => m.insert(token.to_string(), now + d),
            None => m.remove(token),
        };
    }

    pub(crate) fn is_away(&self, token: &str) -> bool {
        self.inner
            .away
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(token)
            .is_some_and(|t| *t <= std::time::Instant::now())
    }

    /// The sessions that are locked now.
    pub(crate) fn all_away(&self) -> Vec<String> {
        let now = std::time::Instant::now();
        self.inner
            .away
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(_, t)| **t <= now)
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// The password, the code or the finger opened it again, or the session ended.
    pub(crate) fn not_away(&self, token: &str) {
        self.inner
            .away
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(token);
    }

    pub(crate) fn tune(&self) -> crate::tune::Set {
        self.inner.tune.now()
    }

    /// Lock vaults idle longer than the configured time. Returns how many.
    pub fn sweep_idle(&self) -> usize {
        self.sweep_idle_after(self.tune().minutes("lock_minutes"))
    }

    /// Lock vaults idle for at least `idle` (the sweeper uses the configured time).
    pub fn sweep_idle_after(&self, idle: Duration) -> usize {
        self.inner.registry.sweep(idle, |vault| {
            crate::jobs::running(self, vault) || crate::bills::pending(self, vault)
        })
    }

    /// The vaults that are open now (for the reminders).
    pub fn open_vault_ids(&self) -> Vec<String> {
        self.inner.registry.ids()
    }

    /// Read an open vault without counting it as use.
    pub fn peek_vault<T>(
        &self,
        vault_id: &str,
        f: impl FnOnce(&pennywise_store::vault::Vault) -> T,
    ) -> Option<T> {
        self.inner.registry.peek(vault_id, f)
    }

    /// Lock every open vault (shutdown, tests that simulate a restart).
    pub fn lock_all(&self) {
        self.inner.registry.lock_all();
    }

    pub fn spawn_idle_sweeper(&self) -> tokio::task::JoinHandle<()> {
        let s = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(30));
            loop {
                tick.tick().await;
                let s2 = s.clone();
                let _ = tokio::task::spawn_blocking(move || s2.sweep_idle()).await;
            }
        })
    }

    /// Read the vaults ahead that are not open: at the start, and when a login page opens.
    pub fn expect_a_login(&self) {
        let ids = pennywise_store::vault::Vault::ids(&self.cfg().data);
        crate::tenancy::expect(self, ids);
    }

    pub(crate) fn notify(&self, vault_id: &str, seq: i64) {
        let map = self
            .inner
            .changes
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(tx) = map.get(vault_id) {
            let _ = tx.send(seq);
        }
    }

    pub(crate) fn subscribe(&self, vault_id: &str) -> broadcast::Receiver<i64> {
        let mut map = self
            .inner
            .changes
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        map.retain(|_, tx| tx.receiver_count() > 0);
        map.entry(vault_id.to_string())
            .or_insert_with(|| broadcast::channel(64).0)
            .subscribe()
    }

    pub(crate) async fn kdf_permit(&self) -> ApiResult<tokio::sync::SemaphorePermit<'_>> {
        self.inner
            .kdf
            .acquire()
            .await
            .map_err(|_| ApiError::internal())
    }
}
