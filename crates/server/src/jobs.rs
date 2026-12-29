//! Bank fetch jobs: the server runs the fetcher (`fetchers/`, docs/PROTOCOL.md)
//! for one user, relays its OTP and CAPTCHA questions and its login QR codes,
//! and commits what it read as one `import.commit` command.
//!
//! - One job per bank at a time; several banks run together, their logins
//!   too (the owner's order of 2026-12-26). A code goes to a bank by itself only
//!   when no other bank can be the one that sent it. At most `SEATS` browsers run
//!   on this PC, and one more starts only while there is memory for it. The web
//!   app polls the jobs' state.
//! - The bank login goes only in the `hello` line on the fetcher's stdin; the
//!   fetcher runs with a cleared environment and no secret in argv.
//! - The fetcher's stderr (its own log) is read and dropped: it can hold bank
//!   page text, which must not reach the system log.
//! - Nothing a fetch read is kept outside the vault: lines, and the pictures for
//!   the fetch log, are held in memory until they are saved in it.

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::tenancy::UserDb;
use pennywise_store::bank::{self, Read, ReadAccount, ReadBalance, ReadLine};
use pennywise_store::card::ReadCard;
use pennywise_store::command::CmdMeta;
use pennywise_store::settings;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

/// Browsers that run at the same time on this PC: one for each bank there is.
const SEATS: usize = 5;
/// What a browser takes, and how long it needs to take it.
const SEAT_MB: u64 = 900;
const SEAT_GROWS: Duration = Duration::from_secs(10);
/// How long a stopped fetcher may take to leave the bank by itself.
const STOP_WAIT: Duration = Duration::from_secs(10);
/// How long a finished fetch waits for a locked vault, so a logout during the
/// fetch does not cost the user a new sign-in at the bank.
const SAVE_WAIT: Duration = Duration::from_secs(2 * 3600);
/// The `session_state` line carries the browser profile (at most 8 MiB tar.gz,
/// base64), so one line may be large.
const MAX_LINE: usize = 12 * 1024 * 1024;
/// Decoded size limit of a saved browser profile.
const MAX_PROFILE: usize = 8 * 1024 * 1024;
const MAX_LINES: usize = 200_000;
const PROGRESS_KEPT: usize = 30;
/// Most answers are an OTP or a CAPTCHA. A sign-in that ends on a redirect
/// (`need_input` kind `oauth`, INDmoney) is answered with that whole address.
const MAX_ANSWER: usize = 40;
const MAX_OAUTH_ANSWER: usize = 4000;
/// A QR image is a small PNG; this caps one `qr` message.
const MAX_QR_B64: usize = 512 * 1024;
/// One live picture of the fetcher's browser (a JPEG, base64).
const MAX_SCREEN_B64: usize = 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
pub struct JobView {
    pub id: String,
    /// What the job is: "fetch".
    pub kind: &'static str,
    pub connector_id: String,
    /// waiting, running, need_otp, need_input, qr, saving, done, failed, cancelled.
    /// `waiting`: this PC has no memory for one more browser yet.
    /// `qr`: the fetcher shows a login QR code (`need.png_b64`, `need.expires_at`)
    /// and waits for the user to scan it with the bank's app. Nothing is sent
    /// back; the status returns to `running` with the fetcher's next message.
    pub status: &'static str,
    pub progress: Vec<String>,
    pub need: Option<Value>,
    /// How many questions (OTP, CAPTCHA, typed answer) were asked so far: a new
    /// number is a new question, also when it looks the same as the last one.
    pub asks: u64,
    pub result: Option<Value>,
    pub error: Option<String>,
    /// How many live pictures of the bank's page came so far (0: none). The
    /// latest one is at `GET /api/v1/jobs/{id}/screen`.
    pub screen_seq: u64,
    /// The login is behind it: the bank's data is read now.
    pub logged_in: bool,
    /// What the fetcher could not read (one account failing never stops the rest).
    pub warnings: Vec<String>,
}

impl JobView {
    fn finished(&self) -> bool {
        matches!(self.status, "done" | "failed" | "cancelled")
    }
}

pub struct Job {
    view: Mutex<JobView>,
    /// The latest picture of the bank's page, in memory only (never on disk
    /// or in a log), dropped at the end of the job.
    screen: Mutex<Option<Vec<u8>>>,
    input: mpsc::Sender<String>,
    /// The user was disabled: do not save what the fetch read.
    abandoned: AtomicBool,
    /// The command that reads this PC's clipboard, when this fetch may take the
    /// OTP from it, and what the clipboard held before the fetch began.
    clipboard: Option<Vec<String>>,
    clip_before: OnceLock<String>,
    /// The one-time codes sent to any bank of this vault (in memory only): a
    /// code for one bank never goes to another.
    sent: Arc<Mutex<HashSet<String>>>,
    /// Pictures the fetcher marked for the fetch log (after the login only).
    photos: Mutex<Vec<bank::FetchPhoto>>,
    /// Pages of the login and of a code, every field covered: saved only when the fetch fails.
    ways_in: Mutex<Vec<bank::FetchPhoto>>,
    /// The user stopped this fetch.
    stop: tokio::sync::Notify,
    stopping: AtomicBool,
    ended: OnceLock<std::time::Instant>,
    /// The login was sent, or the bank asks for a code: its SMS can be on the way.
    code_due: AtomicBool,
    /// It got its code.
    code_used: AtomicBool,
    /// A copied code that can be for this bank or for another one: the user says which.
    copied: Mutex<Option<String>>,
    /// `sbi`, `axis`, …
    bank: String,
    /// The steps of this fetch with their time, kept in the fetch log at the
    /// end (the fetcher's own words for the user: never a secret).
    log: Mutex<Vec<String>>,
    started: String,
    /// A full read (no window): "Fetch all" or the first fetch.
    full: bool,
}

/// Most steps and characters of one step kept in the fetch log.
const LOG_STEPS: usize = 500;
const LOG_STEP_CHARS: usize = 200;

impl Job {
    /// One step for the fetch log, with its time (UTC).
    fn note(&self, msg: &str) {
        let at = chrono_like_now();
        let mut g = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        if g.len() < LOG_STEPS {
            g.push(format!(
                "{} {}",
                at.get(11..19).unwrap_or_default(),
                msg.chars().take(LOG_STEP_CHARS).collect::<String>()
            ));
        }
    }
    /// One click of the fetcher. The same one again and again (Next, Next) is one line, and the last
    /// lines of the log stay free for the steps.
    fn note_detail(&self, msg: &str) {
        let full = {
            let g = self.log.lock().unwrap_or_else(PoisonError::into_inner);
            let last = g.last().and_then(|l| l.get(9..));
            g.len() >= LOG_STEPS - 100 || last.is_some_and(|l| msg.starts_with(l))
        };
        if !full {
            self.note(msg);
        }
    }
    /// A picture for the fetch log. Only after the login, and not while the bank asks something:
    /// the fetcher marks no such page, and this side does not trust it alone. `failed`: the page a
    /// failed fetch stopped on, a login page too; the fetcher covers what was typed and every code.
    /// `login`: a page of the way in, covered the same way; it waits here, and only a fetch that
    /// fails saves it (`save_log`).
    fn keep_photo(&self, step: &str, jpeg: &[u8], failed: bool, login: bool) {
        let v = self.view();
        let open = v.logged_in && v.status == "running";
        if !(open || failed || login)
            || self.stopping.load(Ordering::SeqCst)
            || jpeg.len() > bank::MAX_PHOTO
        {
            return;
        }
        let kept = if login { &self.ways_in } else { &self.photos };
        let most = if login { WAYS_IN } else { bank::PHOTOS_KEPT };
        let mut g = kept.lock().unwrap_or_else(PoisonError::into_inner);
        g.push(bank::FetchPhoto {
            taken_at: chrono_like_now(),
            step: step.chars().take(80).collect(),
            jpeg: jpeg.to_vec(),
        });
        // A long read: the first ones and the last ones say the most.
        if g.len() > most {
            g.remove(most / 2);
        }
    }
    fn set(&self, f: impl FnOnce(&mut JobView)) {
        let mut g = self.view.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut g);
        if g.finished() {
            let _ = self.ended.set(std::time::Instant::now());
        }
    }
    /// Claim the open question, so that it gets one answer only (typed in two
    /// places, or typed and copied). `asks`: only that question.
    fn take_question(&self, asks: Option<u64>, note: &str) -> bool {
        let mut taken = false;
        self.set(|v| {
            if matches!(v.status, "need_otp" | "need_input") && asks.is_none_or(|n| n == v.asks) {
                taken = true;
                v.status = "running";
                v.need = None;
                if !note.is_empty() {
                    v.progress.push(note.into());
                }
            }
        });
        if taken && !note.is_empty() {
            self.note(note);
        }
        taken
    }
    fn was_sent(&self, code: &str) -> bool {
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(code)
    }
    /// It ended before its login was done, and its SMS can still come.
    fn code_can_come(&self) -> bool {
        !self.view().logged_in
            && self.code_due.load(Ordering::SeqCst)
            && self.ended.get().is_some_and(|t| t.elapsed() < LATE_CODE)
    }
    async fn send_code(&self, code: String) {
        // "resend": another SMS is on its way.
        if code != "resend" {
            self.code_due.store(false, Ordering::SeqCst);
            self.code_used.store(true, Ordering::SeqCst);
        }
        *self.copied.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(code.clone());
        let _ = self
            .input
            .send(json!({ "t": "otp", "value": code }).to_string())
            .await;
    }
    pub fn view(&self) -> JobView {
        self.view
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// A bank's SMS can still come this long after its fetch ended.
const LATE_CODE: Duration = Duration::from_secs(300);

/// The browsers of this PC: how many run, and when the newest ones started.
#[derive(Default)]
struct Seats(Mutex<(usize, Vec<std::time::Instant>)>);

struct Seat(Arc<Seats>);

impl Drop for Seat {
    fn drop(&mut self) {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner).0 -= 1;
    }
}

/// May one more browser start? `growing`: those that started just now and do not have all their
/// memory yet. The first one always may.
fn may_start(running: usize, growing: usize, free_mb: Option<u64>) -> bool {
    running == 0
        || (running < SEATS && free_mb.is_none_or(|mb| mb >= SEAT_MB * (growing as u64 + 1)))
}

/// Memory that programs can still get, in MB.
fn free_mb() -> Option<u64> {
    let all = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = all.lines().find_map(|l| l.strip_prefix("MemAvailable:"))?;
    Some(
        line.trim()
            .trim_end_matches("kB")
            .trim()
            .parse::<u64>()
            .ok()?
            / 1024,
    )
}

impl Seats {
    async fn take(self: &Arc<Self>) -> Seat {
        loop {
            {
                let mut g = self.0.lock().unwrap_or_else(PoisonError::into_inner);
                g.1.retain(|t| t.elapsed() < SEAT_GROWS);
                if may_start(g.0, g.1.len(), free_mb()) {
                    g.0 += 1;
                    g.1.push(std::time::Instant::now());
                    return Seat(self.clone());
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
}

/// The jobs of one vault: the last one of each bank, in the order they started.
#[derive(Default)]
struct VaultJobs {
    jobs: Vec<Arc<Job>>,
    /// Ended in a round before this one, and their code can still come.
    late: Vec<Arc<Job>>,
    sent: Arc<Mutex<HashSet<String>>>,
}

#[derive(Default)]
pub struct Jobs {
    by_vault: Mutex<HashMap<String, VaultJobs>>,
    seats: Arc<Seats>,
}

impl Jobs {
    /// Can a code that comes now be for another bank than this one? One that asks for a code, or that
    /// logs in: its code can be on the phone before its page asks. A QR login sends none.
    fn code_of_another(&self, vault_id: &str, job: &Arc<Job>) -> bool {
        let mine = job.view().connector_id;
        let before = {
            let g = self.by_vault.lock().unwrap_or_else(PoisonError::into_inner);
            g.get(vault_id).map(|v| v.late.clone()).unwrap_or_default()
        };
        // The oldest first. A later login of the same bank that has its code: the old SMS is read.
        let all: Vec<_> = before.into_iter().chain(self.of(vault_id)).collect();
        all.iter().enumerate().any(|(i, j)| {
            let v = j.view();
            let over = || {
                all[i + 1..].iter().any(|n| {
                    let w = n.view();
                    w.connector_id == v.connector_id
                        && (w.logged_in || n.code_used.load(Ordering::SeqCst))
                })
            };
            let late = v.connector_id != mine && j.code_can_come() && !over();
            let soon = v.status == "running" && !v.logged_in && j.code_due.load(Ordering::SeqCst);
            !Arc::ptr_eq(j, job) && (late || v.status == "need_otp" || soon)
        })
    }
    fn of(&self, vault_id: &str) -> Vec<Arc<Job>> {
        self.by_vault
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(vault_id)
            .map(|v| v.jobs.clone())
            .unwrap_or_default()
    }
    /// The job with this id. `current`: the only one that runs, else the last one;
    /// None when several run, for then nobody can say which is meant.
    fn find(&self, vault_id: &str, id: &str) -> Option<Arc<Job>> {
        let all = self.of(vault_id);
        if id != "current" {
            return all.into_iter().find(|j| j.view().id == id);
        }
        let open: Vec<_> = all.iter().filter(|j| !j.view().finished()).collect();
        match open.len() {
            0 => all.last().cloned(),
            1 => Some(open[0].clone()),
            _ => None,
        }
    }
}

/// A fetch is still running (not done, failed or cancelled) for this vault.
pub fn running(state: &AppState, vault_id: &str) -> bool {
    state
        .inner
        .jobs
        .of(vault_id)
        .iter()
        .any(|j| !j.view().finished())
}

/// Never save this vault's fetch (its user was disabled).
pub(crate) fn abandon(state: &AppState, vault_id: &str) {
    for j in state.inner.jobs.of(vault_id) {
        j.abandoned.store(true, Ordering::Relaxed);
    }
}

/// The bank was removed: its fetch stops, and nothing of it is saved.
pub fn drop_bank(state: &AppState, db: &UserDb, connector_id: &str) {
    for j in state.inner.jobs.of(db.vault_id()) {
        let v = j.view();
        if v.connector_id == connector_id && !v.finished() {
            j.abandoned.store(true, Ordering::Relaxed);
            j.stopping.store(true, Ordering::Relaxed);
            j.stop.notify_one();
            let _ = j.input.try_send(json!({ "t": "cancel" }).to_string());
        }
    }
}

/// The latest live picture of the bank's page for this user's fetch.
pub fn screen(state: &AppState, db: &UserDb, id: &str) -> Option<Vec<u8>> {
    state.inner.jobs.find(db.vault_id(), id).and_then(|j| {
        j.screen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    })
}

fn job_of(state: &AppState, db: &UserDb, id: &str) -> ApiResult<Arc<Job>> {
    state
        .inner
        .jobs
        .find(db.vault_id(), id)
        .ok_or_else(ApiError::not_found)
}

pub fn current(state: &AppState, db: &UserDb) -> Option<JobView> {
    let all = all(state, db);
    all.iter()
        .find(|v| !v.finished())
        .or_else(|| all.last())
        .cloned()
}

/// The last fetch of each bank, in the order they started.
pub fn all(state: &AppState, db: &UserDb) -> Vec<JobView> {
    let jobs = state.inner.jobs.of(db.vault_id());
    jobs.iter().map(|j| j.view()).collect()
}

/// Send the user's answer (an OTP or a CAPTCHA) to the waiting fetcher.
/// `asks`: the question it is for; an answer to an older one is refused.
pub async fn answer(
    state: &AppState,
    db: &UserDb,
    id: &str,
    value: String,
    asks: Option<u64>,
) -> ApiResult<JobView> {
    let job = job_of(state, db, id)?;
    let view = job.view();
    if asks.is_some_and(|n| n != view.asks) {
        return Err(ApiError::invalid("the bank asks something else now"));
    }
    let kind = match view.status {
        "need_otp" => "otp",
        "need_input" => "input",
        _ => return Err(ApiError::invalid("the fetch is not waiting for an answer")),
    };
    let oauth = view
        .need
        .as_ref()
        .and_then(|n| n.get("kind"))
        .and_then(Value::as_str)
        == Some("oauth");
    let max = if oauth { MAX_OAUTH_ANSWER } else { MAX_ANSWER };
    let value = value.trim().to_string();
    // The user said that the copied code is for this bank.
    let value = if value == "copied" && kind == "otp" {
        let g = job.copied.lock().unwrap_or_else(PoisonError::into_inner);
        g.clone()
            .ok_or_else(|| ApiError::invalid("the copied code is gone; type it"))?
    } else {
        value
    };
    if value.is_empty() || value.len() > max {
        return Err(ApiError::invalid(format!("answer: 1-{max} characters")));
    }
    if !job.take_question(Some(view.asks), "") {
        return Err(ApiError::invalid("the fetch is not waiting for an answer"));
    }
    if kind == "otp" {
        job.send_code(value).await;
    } else {
        let _ = job
            .input
            .send(json!({ "t": kind, "value": value }).to_string())
            .await;
    }
    Ok(job.view())
}

/// Stop one fetch, or `all` of them.
pub async fn cancel(state: &AppState, db: &UserDb, id: &str) -> ApiResult<()> {
    let jobs = if id == "all" {
        state.inner.jobs.of(db.vault_id())
    } else {
        vec![job_of(state, db, id)?]
    };
    for job in jobs {
        if !matches!(
            job.view().status,
            "saving" | "done" | "failed" | "cancelled"
        ) {
            job.stopping.store(true, Ordering::Relaxed);
            job.set(|v| {
                if matches!(v.status, "need_otp" | "need_input" | "qr") {
                    v.status = "running";
                    v.need = None;
                }
                v.progress.push("Stopping…".into());
            });
            job.stop.notify_one();
            // Never wait for a fetcher that does not read: it must not hold the others.
            let _ = job.input.try_send(json!({ "t": "cancel" }).to_string());
        }
    }
    Ok(())
}

/// Start a fetch for one of the user's banks.
/// `full`: read all the history the bank shows again (no window), not only
/// what is new. Saved payments are matched, never added twice.
/// `admin`: the owner of this PC; only their fetch may read its clipboard.
pub async fn start(
    state: &AppState,
    db: UserDb,
    connector_id: String,
    full: bool,
    admin: bool,
) -> ApiResult<JobView> {
    let busy = |j: &Arc<Job>| {
        let v = j.view();
        v.connector_id == connector_id && !v.finished()
    };
    if state.inner.jobs.of(db.vault_id()).iter().any(busy) {
        return Err(ApiError::new(
            axum::http::StatusCode::CONFLICT,
            "busy",
            "this bank is being fetched already",
        ));
    }
    let cid = connector_id.clone();
    let (bank, mut secret, window, profile, history, cards) = db
        .with(move |v| {
            let bank = bank::connector_bank(&v.main, &cid)?.ok_or_else(ApiError::not_found)?;
            // A QR bank (and INDmoney) has no login to send: the user scans
            // a code or signs in on the bank's own page during the fetch.
            let secret = if bank::needs_login(&bank) {
                bank::secret(&v.blobs, &cid)?
                    .filter(|s| s.get("username").is_some())
                    .ok_or_else(|| ApiError::invalid("save the bank login first"))?
            } else if bank::takes_login(&bank) {
                // Optional login (HDFC): the saved one when there is one, else the QR code.
                bank::secret(&v.blobs, &cid)?
                    .filter(|s| s.get("username").is_some())
                    .unwrap_or_else(|| json!({}))
            } else {
                json!({})
            };
            let profile = bank::profile(&v.blobs, &cid)?;
            let history = bank::history_from(&v.main, &cid)?;
            let cards = bank::open_cards(&v.main, &cid)?;
            Ok((
                bank,
                secret,
                if full {
                    None
                } else {
                    bank::window_from(&v.main, &cid)?
                },
                profile,
                history,
                cards,
            ))
        })
        .await?;
    // Pennywise's own choices, not a part of the login ("card_fetch" is an old one that vaults may still hold).
    if let Some(s) = secret.as_object_mut() {
        s.remove("card_fetch");
    }
    let wanted = secret
        .as_object_mut()
        .and_then(|s| s.remove(bank::OTP_CLIPBOARD))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let from_clipboard = crate::tune::mine(&db).await?.on("otp_clipboard");
    let clipboard_cmd = Some(state.cfg().clipboard.clone())
        .filter(|c| from_clipboard && admin && wanted && !c.is_empty() && bank::needs_login(&bank));
    let hello = json!({
        "t": "hello", "protocol": 1, "connector": bank, "credentials": secret,
        "window": { "from": window },
        "history_from": history,
        "open_cards": cards,
        "session_state": profile.map(|p| data_encoding::BASE64.encode(&p)),
    });
    launch(
        state,
        db,
        connector_id,
        "fetch",
        &state.cfg().fetcher,
        hello,
        clipboard_cmd,
    )
}

/// Start `argv` as this vault's job and follow it to its end.
fn launch(
    state: &AppState,
    db: UserDb,
    connector_id: String,
    kind: &'static str,
    argv: &[String],
    hello: Value,
    clipboard_cmd: Option<Vec<String>>,
) -> ApiResult<JobView> {
    let limit = state.tune().minutes("fetch_minutes");
    let Some((prog, args)) = argv.split_first() else {
        return Err(ApiError::invalid("bank fetch is not set up on this server"));
    };
    let mut cmd = Command::new(prog);
    cmd.args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for k in [
        "PATH",
        "HOME",
        "LANG",
        "TMPDIR",
        "XDG_CACHE_HOME",
        "PW_PROBE_DIR",
    ]
    .iter()
    {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    let (tx, rx) = mpsc::channel::<String>(8);
    // No window: the first fetch, or "Fetch all".
    let full = hello["window"]["from"].is_null();
    let mut job = Job {
        view: Mutex::new(JobView {
            id: uuid::Uuid::now_v7().to_string(),
            kind,
            connector_id,
            status: "waiting",
            progress: vec!["Waits for its turn…".into()],
            need: None,
            asks: 0,
            result: None,
            error: None,
            screen_seq: 0,
            logged_in: false,
            warnings: Vec::new(),
        }),
        screen: Mutex::new(None),
        input: tx,
        abandoned: AtomicBool::new(false),
        clipboard: clipboard_cmd,
        clip_before: OnceLock::new(),
        sent: Default::default(),
        photos: Mutex::new(Vec::new()),
        ways_in: Mutex::new(Vec::new()),
        stop: tokio::sync::Notify::new(),
        stopping: AtomicBool::new(false),
        ended: OnceLock::new(),
        code_due: AtomicBool::new(false),
        code_used: AtomicBool::new(false),
        copied: Mutex::new(None),
        bank: hello["connector"].as_str().unwrap_or_default().into(),
        log: Mutex::new(vec![format!(
            "{} Starting the {}…",
            chrono_like_now().get(11..19).unwrap_or_default(),
            if full {
                "full read (all history)"
            } else {
                "fetch"
            }
        )]),
        started: chrono_like_now(),
        full,
    };
    let vault = db.vault_id().to_string();
    let job = {
        let mut g = state
            .inner
            .jobs
            .by_vault
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let v = g.entry(vault).or_default();
        let cid = &job.view().connector_id;
        let open = |j: &Arc<Job>| !j.view().finished();
        // Two presses at the same moment: one fetch.
        if v.jobs
            .iter()
            .any(|j| open(j) && j.view().connector_id == *cid)
        {
            return Err(ApiError::new(
                axum::http::StatusCode::CONFLICT,
                "busy",
                "this bank is being fetched already",
            ));
        }
        if !v.jobs.iter().any(open) {
            // A new round: what ended before is not a part of it.
            let ended = std::mem::take(&mut v.jobs);
            v.late.extend(ended);
            v.late.retain(|j| j.code_can_come());
            if v.late.is_empty() {
                v.sent = Default::default();
            }
        }
        // Its old login can still get an SMS, and that one is for no other bank.
        let old: Vec<_> = v
            .jobs
            .iter()
            .filter(|j| j.view().connector_id == *cid)
            .cloned()
            .collect();
        v.late.extend(old.into_iter().filter(|j| j.code_can_come()));
        v.jobs.retain(|j| j.view().connector_id != *cid);
        job.sent = v.sent.clone();
        let job = Arc::new(job);
        v.jobs.push(job.clone());
        job
    };
    Ok(follow(state, db, job, cmd, hello, rx, limit))
}

/// Run the fetcher of `job` when it is its turn, and save what it read.
fn follow(
    state: &AppState,
    db: UserDb,
    job: Arc<Job>,
    mut cmd: Command,
    hello: Value,
    mut rx: mpsc::Receiver<String>,
    limit: Duration,
) -> JobView {
    let view = job.view();
    let state = state.clone();
    tokio::spawn(async move {
        let turn = tokio::select! {
            biased;
            _ = job.stop.notified() => None,
            s = state.inner.jobs.seats.take() => Some(s),
        };
        let Some(_seat) = turn.filter(|_| !job.abandoned.load(Ordering::Relaxed)) else {
            job.set(|v| {
                v.status = "cancelled";
                v.error = Some("Fetch cancelled.".into());
            });
            return; // it never started: the log keeps only real fetches
        };
        // The clipboard as it is now: a code copied for the bank before this one is old.
        if let Some(argv) = &job.clipboard {
            let _ = job.clip_before.set(clipboard(argv).await);
        }
        let Ok(mut child) = cmd.spawn() else {
            tracing::error!("could not start the bank fetcher");
            job.set(|v| {
                v.status = "failed";
                v.error = Some("The bank fetcher did not start on this server.".into());
            });
            return save_log(&db, &job).await;
        };
        job.set(|v| {
            v.status = "running";
            v.progress = vec!["Starting…".into()];
        });
        let mut stdin = child.stdin.take().expect("piped");
        let stdout = child.stdout.take().expect("piped");
        let mut stderr = child.stderr.take().expect("piped");
        tokio::spawn(async move {
            let mut line = hello.to_string();
            line.push('\n');
            if stdin.write_all(line.as_bytes()).await.is_err() {
                return;
            }
            drop(hello);
            while let Some(mut m) = rx.recv().await {
                m.push('\n');
                if stdin.write_all(m.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                    return;
                }
            }
        });
        tokio::spawn(async move {
            let mut sink = [0u8; 8192];
            while matches!(stderr.read(&mut sink).await, Ok(n) if n > 0) {}
        });
        let others = (state.clone(), db.vault_id().to_string());
        let stopped = async {
            job.stop.notified().await;
            tokio::time::sleep(STOP_WAIT).await;
        };
        let outcome = tokio::select! {
            o = tokio::time::timeout(limit, read_lines(&job, stdout, &others)) => o,
            () = stopped => {
                job.set(|v| {
                    v.status = "cancelled";
                    v.need = None;
                    v.error = Some("Fetch cancelled.".into());
                });
                Ok(Err(String::new())) // it has its end already
            }
        };
        let _ = child.start_kill();
        let _ = child.wait().await;
        // Another bank may start while this one is saved.
        drop(_seat);
        match outcome {
            Err(_) => job.set(|v| {
                v.status = "failed";
                v.error = Some("The fetch took too long and was stopped.".into());
            }),
            Ok(Err(msg)) => job.set(|v| {
                if !v.finished() && job.stopping.load(Ordering::Relaxed) {
                    v.status = "cancelled";
                    v.error = Some("Fetch cancelled.".into());
                } else if !v.finished() {
                    v.status = "failed";
                    v.error = Some(msg);
                }
            }),
            Ok(Ok((read, profile))) => commit(&state, &db, &job, read, profile).await,
        }
        *job.screen.lock().unwrap_or_else(PoisonError::into_inner) = None;
        save_log(&db, &job).await;
    });
    view
}

fn get_str(m: &Value, k: &str) -> Result<String, String> {
    m.get(k)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "the fetcher sent a message Pennywise could not read".to_string())
}

fn get_i64(m: &Value, k: &str) -> Result<i64, String> {
    m.get(k)
        .and_then(Value::as_i64)
        .ok_or_else(|| "the fetcher sent a message Pennywise could not read".to_string())
}

/// The card a `card_state` or `card_cycle` message is about.
fn read_card<'a>(read: &'a mut Read, m: &Value) -> Result<&'a mut ReadCard, String> {
    let ext_ref = get_str(m, "ext_ref")?;
    let at = match read.cards.iter().position(|c| c.ext_ref == ext_ref) {
        Some(i) => i,
        None => {
            read.cards.push(ReadCard {
                ext_ref,
                ..Default::default()
            });
            read.cards.len() - 1
        }
    };
    Ok(&mut read.cards[at])
}

/// Read the fetcher's stdout until `end` (Ok) or `error` / a broken stream (Err).
async fn read_lines(
    job: &Arc<Job>,
    stdout: tokio::process::ChildStdout,
    others: &(AppState, String),
) -> Result<(Read, Option<Vec<u8>>), String> {
    let mut reader = BufReader::new(stdout);
    let mut read = Read::default();
    let mut profile: Option<Vec<u8>> = None;
    let mut buf = String::new();
    for _ in 0..MAX_LINES {
        buf.clear();
        let n = reader
            .read_line(&mut buf)
            .await
            .map_err(|_| "the fetcher's output could not be read".to_string())?;
        if n == 0 {
            return Err("The fetcher stopped before it finished.".into());
        }
        if buf.len() > MAX_LINE {
            return Err("the fetcher sent a line that is too long".into());
        }
        let m: Value = serde_json::from_str(&buf)
            .map_err(|_| "the fetcher sent a line that is not JSON".to_string())?;
        let t = m.get("t").and_then(Value::as_str).unwrap_or("");
        // One click of the fetcher, for the log: no news about the login.
        let detail = m.get("detail").and_then(Value::as_bool) == Some(true);
        let login_wait = t == "progress"
            && m.get("stage").and_then(Value::as_str) == Some("login")
            && m.get("msg")
                .and_then(Value::as_str)
                .is_some_and(|s| s.to_lowercase().contains("scan"));
        if !matches!(t, "qr" | "hello" | "screen") && !login_wait && !detail {
            // A QR is on screen only until the fetcher says anything else
            // (the scan worked, or it gave up). "Scan the QR code…" is the
            // fetcher still waiting for the scan: the QR stays.
            job.set(|v| {
                if v.status == "qr" {
                    v.status = "running";
                    v.need = None;
                }
            });
        }
        if matches!(t, "progress" | "need_otp" | "need_input" | "qr")
            && job.stopping.load(Ordering::Relaxed)
        {
            continue; // the user asked it to stop: no new step, no new question
        }
        match t {
            "hello" | "window" => {}
            "card_state" => {
                let c = read_card(&mut read, &m)?;
                let n = |k: &str| m.get(k).and_then(Value::as_i64);
                let text = |k: &str| m.get(k).and_then(Value::as_str).map(str::to_string);
                c.figures.outstanding = n("outstanding");
                c.figures.unsettled = n("unsettled");
                c.figures.purchases = n("purchases");
                c.figures.unbilled = n("unbilled");
                c.figures.credits = n("credits").map(i64::abs);
                c.figures.limit = n("limit");
                c.figures.available = n("available");
                c.estimated = m.get("estimated").and_then(Value::as_bool).unwrap_or(false);
                c.status = text("status_text")
                    .unwrap_or_default()
                    .chars()
                    .take(60)
                    .collect();
                c.last_payment = n("last_payment");
                c.last_payment_on = text("last_payment_on");
                c.statement_day = n("statement_day");
            }
            "card_cycle" => {
                let c = read_card(&mut read, &m)?;
                let text = |k: &str| m.get(k).and_then(Value::as_str).map(str::to_string);
                c.closes_on = text("period_to");
                c.due_on = text("due_on");
                c.figures.statement = m.get("statement_minor").and_then(Value::as_i64);
                c.min_due = m.get("min_due_minor").and_then(Value::as_i64);
            }
            "screen" => {
                let b64 = get_str(&m, "jpeg_b64")?;
                if b64.len() > MAX_SCREEN_B64 {
                    continue;
                }
                if let Ok(jpeg) = data_encoding::BASE64.decode(b64.as_bytes())
                    && jpeg.starts_with(&[0xFF, 0xD8])
                {
                    if let Some(step) = m.get("keep").and_then(Value::as_str) {
                        let failed = m.get("failed").and_then(Value::as_bool) == Some(true);
                        let login = m.get("login").and_then(Value::as_bool) == Some(true);
                        job.keep_photo(step, &jpeg, failed, login && !failed);
                    }
                    *job.screen.lock().unwrap_or_else(PoisonError::into_inner) = Some(jpeg);
                    job.set(|v| v.screen_seq += 1);
                }
            }
            "qr" => {
                let png = get_str(&m, "png_b64")?;
                let expires_at = get_str(&m, "expires_at")?;
                if png.is_empty()
                    || png.len() > MAX_QR_B64
                    || data_encoding::BASE64.decode(png.as_bytes()).is_err()
                {
                    return Err("the fetcher sent a QR code Pennywise could not read".into());
                }
                job.set(|v| {
                    v.status = "qr";
                    v.need = Some(json!({
                        "kind": "qr",
                        "png_b64": png,
                        "expires_at": expires_at.chars().take(40).collect::<String>(),
                    }));
                });
            }
            "session_state" => {
                let b64 = get_str(&m, "b64")?;
                let bytes = data_encoding::BASE64.decode(b64.as_bytes()).map_err(|_| {
                    "the fetcher sent a browser profile that is not base64".to_string()
                })?;
                if bytes.len() > MAX_PROFILE {
                    return Err("the fetcher sent a browser profile that is too big".into());
                }
                profile = Some(bytes);
            }
            "progress" => {
                let msg = get_str(&m, "msg")?;
                if detail {
                    // A click or a field: for the log, and for the panel once the login is over (during
                    // the login the panel waits for a step that is new).
                    job.note_detail(&msg);
                    if !job.view().logged_in {
                        continue;
                    }
                } else {
                    job.note(&msg);
                }
                if m.get("logged_in").and_then(Value::as_bool) == Some(true) {
                    job.set(|v| v.logged_in = true);
                }
                job.set(|v| {
                    v.progress.push(msg.chars().take(200).collect());
                    let n = v.progress.len();
                    if n > PROGRESS_KEPT {
                        v.progress.drain(..n - PROGRESS_KEPT);
                    }
                });
            }
            "login_sent" => job.code_due.store(true, Ordering::SeqCst),
            "need_otp" => {
                job.code_due.store(true, Ordering::SeqCst);
                let mut asks = 0;
                job.set(|v| {
                    v.status = "need_otp";
                    v.asks += 1;
                    asks = v.asks;
                    v.need = Some(json!({
                        "kind": "otp", "digits": m.get("digits"), "hint": m.get("hint"),
                        "clipboard": job.clipboard.is_some(),
                    }));
                });
                if let Some(argv) = job.clipboard.clone() {
                    let digits = m.get("digits").and_then(Value::as_u64).unwrap_or(6) as usize;
                    tokio::spawn(otp_from_clipboard(
                        others.clone(),
                        job.clone(),
                        argv,
                        asks,
                        digits,
                    ));
                }
            }
            "need_input" => {
                // `prompt` is a question to show (an Axis security question);
                // `url` is a sign-in page to open (INDmoney). Neither is secret.
                let short = |k: &str, n: usize| {
                    m.get(k)
                        .and_then(Value::as_str)
                        .map(|s| s.chars().take(n).collect::<String>())
                };
                let url = short("url", 4000).filter(|u| u.starts_with("https://"));
                let need = json!({
                    "kind": m.get("kind"),
                    "png_b64": m.get("png_b64"),
                    "prompt": short("prompt", 300),
                    "url": url,
                });
                job.set(|v| {
                    v.status = "need_input";
                    v.asks += 1;
                    v.need = Some(need);
                });
            }
            "account" => read.accounts.push(ReadAccount {
                ext_ref: get_str(&m, "ext_ref")?,
                kind: get_str(&m, "kind")?,
                last4: m.get("last4").and_then(Value::as_str).map(str::to_string),
                name: get_str(&m, "name")?,
                network: m.get("network").and_then(Value::as_str).map(str::to_string),
                quiet: m.get("quiet").and_then(Value::as_bool).unwrap_or(false),
            }),
            "line" => read.lines.push(ReadLine {
                ext_ref: get_str(&m, "ext_ref")?,
                posted_on: get_str(&m, "posted_on")?,
                text: get_str(&m, "text")?,
                amount_minor: get_i64(&m, "amount_minor")?,
                balance_minor: m.get("balance_minor").and_then(Value::as_i64),
                ordinal: m.get("ordinal").and_then(Value::as_i64).unwrap_or(0),
            }),
            "balance" => read.balances.push(ReadBalance {
                ext_ref: get_str(&m, "ext_ref")?,
                as_of: get_str(&m, "as_of")?,
                amount_minor: get_i64(&m, "amount_minor")?,
            }),
            "end" => {
                if let Some(w) = m.get("warnings").and_then(Value::as_array) {
                    let notes: Vec<String> = w
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect();
                    job.set(|v| {
                        v.progress.extend(notes.iter().cloned());
                        v.warnings = notes;
                    });
                }
                return Ok((read, profile));
            }
            "error" => {
                let code = m.get("code").and_then(Value::as_str).unwrap_or("");
                let msg = m
                    .get("msg")
                    .and_then(Value::as_str)
                    .unwrap_or("The fetch failed.")
                    .to_string();
                // The user stopped it: whatever broke in the fetcher after that is no failure.
                let stopped = code == "cancelled" || job.stopping.load(Ordering::Relaxed);
                job.set(|v| {
                    v.status = if stopped { "cancelled" } else { "failed" };
                    v.need = None;
                    v.error = Some(if stopped {
                        "Fetch cancelled.".into()
                    } else {
                        msg.chars().take(300).collect()
                    });
                });
                return Err(msg);
            }
            _ => return Err("the fetcher sent a message Pennywise does not know".into()),
        }
    }
    Err("the fetcher sent too many lines".into())
}

async fn commit(state: &AppState, db: &UserDb, job: &Job, read: Read, profile: Option<Vec<u8>>) {
    job.set(|v| {
        v.status = "saving";
        v.progress.push("Saving…".into());
    });
    job.note(&format!(
        "Saving {} lines of {} accounts…",
        read.lines.len(),
        read.accounts.len()
    ));
    let (job_id, connector_id) = {
        let v = job.view();
        (v.id, v.connector_id)
    };
    let started = chrono_like_now();
    let mut read = read;
    read.notes = job.view().warnings; // kept: a message on the screen goes away
    let got = Arc::new((read, profile));
    let until = tokio::time::Instant::now() + SAVE_WAIT;
    let mut told = false;
    let r = loop {
        if job.abandoned.load(Ordering::Relaxed) {
            break Err(ApiError::invalid("the fetch was dropped"));
        }
        // The vault as it is open now: a logout or a lock during the fetch
        // closed the one the fetch started with.
        if let Some(open) = db.reopened() {
            let (got, started) = (got.clone(), started.clone());
            let (job_id, connector_id) = (job_id.clone(), connector_id.clone());
            let r = open
                .with(move |v| {
                    let (read, profile) = &*got;
                    let cmd_id = format!("fetch-{job_id}");
                    let args = json!({ "connector_id": connector_id });
                    let meta = CmdMeta {
                        cmd_id: &cmd_id,
                        name: "import.commit",
                        args: &args,
                        client: "fetcher",
                    };
                    let o = bank::commit(&mut v.main, &meta, &connector_id, &started, read)?;
                    // Saved only after a whole fetch, so a failed run keeps the old profile.
                    if let Some(p) = profile {
                        bank::set_profile(&v.blobs, &connector_id, p)?;
                    }
                    Ok((o, settings::last_seq(&v.main)?))
                })
                .await;
            // Locked at the last moment: wait like below.
            if !matches!(&r, Err(e) if e.status == axum::http::StatusCode::LOCKED) {
                break r.map(|x| (x, open));
            }
        }
        if tokio::time::Instant::now() >= until {
            break Err(ApiError::invalid(
                "Pennywise stayed locked, so this fetch was not saved. Fetch again.",
            ));
        }
        if !told {
            told = true;
            tracing::info!("a finished fetch waits for its vault to be unlocked");
            job.set(|v| {
                v.progress
                    .push("Unlock Pennywise to save this fetch…".into())
            });
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    };
    match r {
        Ok(((o, seq), db)) => {
            if o.seq.is_some() {
                state.notify(db.vault_id(), seq);
            }
            job.set(|v| {
                v.status = "done";
                for n in o.result["skipped"].as_array().into_iter().flatten() {
                    let n = n.as_str().unwrap_or_default();
                    v.warnings.push(format!(
                        "{n} showed no lines, so it was not updated this time. Fetch again."
                    ));
                }
                v.result = Some(o.result);
            });
            // New payments: let the local model categorise what rules left open.
            crate::guess::by_itself(state, &db);
        }
        Err(e) => job.set(|v| {
            v.status = "failed";
            v.error = Some(e.message);
        }),
    }
}

/// Keep this fetch in the bank's log (last 10), whatever its outcome. Best
/// effort: a locked vault never fails a fetch that already ended.
async fn save_log(db: &UserDb, job: &Arc<Job>) {
    let v = job.view();
    let mut steps = job
        .log
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    steps.push(format!(
        "{} {}{}",
        chrono_like_now().get(11..19).unwrap_or_default(),
        v.status,
        v.error
            .as_deref()
            .map(|e| format!(": {e}"))
            .unwrap_or_default()
    ));
    let (started, finished) = (job.started.clone(), chrono_like_now());
    let (full, cid) = (job.full, v.connector_id.clone());
    let (outcome, error) = (v.status, v.error.clone());
    let (warnings, result) = (v.warnings.clone(), v.result.clone());
    let mut photos =
        std::mem::take(&mut *job.photos.lock().unwrap_or_else(PoisonError::into_inner));
    let ways_in = std::mem::take(&mut *job.ways_in.lock().unwrap_or_else(PoisonError::into_inner));
    if outcome == "failed" {
        photos.extend(ways_in);
        photos.sort_by(|a, b| a.taken_at.cmp(&b.taken_at));
        // The last ones say where it went wrong.
        let over = photos.len().saturating_sub(bank::PHOTOS_KEPT);
        photos.drain(..over);
    }
    let photos = if job.abandoned.load(Ordering::Relaxed) {
        Vec::new()
    } else {
        photos
    };
    let open = db.reopened().unwrap_or_else(|| db.clone());
    let id = cid.clone();
    let r = open
        .with(move |x| {
            // The bank was removed while it was fetched: nobody could see or empty this.
            if bank::connector_bank(&x.main, &cid)?.is_none() {
                return Ok(None);
            }
            let seq = bank::log_fetch(
                &x.blobs,
                &cid,
                &bank::FetchLog {
                    started_at: &started,
                    finished_at: &finished,
                    full,
                    outcome,
                    error: error.as_deref(),
                    steps: &steps,
                    warnings: &warnings,
                    result: result.as_ref(),
                },
            )?;
            Ok(Some(seq))
        })
        .await;
    let seq = match r {
        Ok(Some(seq)) => seq,
        Ok(None) => return,
        Err(_) => return tracing::warn!("the fetch log was not saved"),
    };
    // A few at a time: the app does not wait behind all of them.
    for (at, some) in photos.chunks(PHOTOS_AT_ONCE).enumerate() {
        let (cid, some) = (id.clone(), some.to_vec());
        let open = db.reopened().unwrap_or_else(|| db.clone());
        let r = open
            .aside(move |x| {
                if bank::connector_bank(&x.main, &cid)?.is_some() {
                    bank::add_photos(&x.blobs, &cid, seq, at * PHOTOS_AT_ONCE, &some)?;
                }
                Ok(())
            })
            .await;
        if r.is_err() {
            return tracing::warn!("the pictures of a fetch were not saved");
        }
    }
}
const WAYS_IN: usize = 20;
const PHOTOS_AT_ONCE: usize = 5;

/// UTC now as RFC 3339, without a date crate.
fn chrono_like_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let date = pennywise_core::calendar::Date::from_days(days)
        .map(|d| d.to_string())
        .unwrap_or_default();
    format!(
        "{date}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// The host's clipboard as text without its spaces ("" when it cannot be read).
async fn clipboard(argv: &[String]) -> String {
    let Some((prog, args)) = argv.split_first() else {
        return String::new();
    };
    let out = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(Duration::from_secs(2), out).await {
        Ok(Ok(o)) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

/// The code in a copied text: the digits alone, or the one number of this length in a short text (the
/// whole SMS).
fn code_in(text: &str, digits: usize) -> Option<String> {
    let text = text.trim();
    if text.len() > 600 {
        return None;
    }
    if text.bytes().all(|b| b.is_ascii_digit() || b == b' ') {
        let all: String = text.split(' ').collect();
        return Some(all).filter(|c| c.len() == digits);
    }
    let said = text.to_ascii_lowercase();
    if !["otp", "code", "one time", "one-time"]
        .iter()
        .any(|w| said.contains(w))
    {
        return None;
    }
    let mut found = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() == digits && w.bytes().all(|b| b.is_ascii_digit()));
    let one = found.next()?.to_string();
    found.all(|w| w == one).then_some(one)
}

/// The bank that a copied SMS names, when it names one only.
fn bank_in(text: &str) -> Option<&'static str> {
    let said = text.to_ascii_lowercase();
    let has = |n: &str| {
        said.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| w == n)
    };
    let mut hit = ["sbi", "axis", "hdfc", "icici"]
        .into_iter()
        .filter(|b| has(b) || (*b == "sbi" && said.contains("state bank")));
    let one = hit.next();
    one.filter(|_| hit.next().is_none())
}

/// While the bank waits for an OTP, a code of exactly `digits` digits copied
/// on this PC after the fetch began (by hand or by an SMS-to-clipboard tool) is
/// sent as the answer. A code that was sent before is not sent again. An SMS that names its
/// bank goes to that bank only. When it names none and another bank can be meant, the page shows
/// its last two digits and the user says which bank it is for. The code is never logged.
async fn otp_from_clipboard(
    (state, vault): (AppState, String),
    job: Arc<Job>,
    argv: Vec<String>,
    asks: u64,
    digits: usize,
) {
    // Shown to the user once: it is never taken by itself later, for nobody knows whose it is.
    let mut offered = HashSet::new();
    for _ in 0..600 {
        let v = job.view();
        if v.status != "need_otp" || v.asks != asks {
            return;
        }
        let clip = clipboard(&argv).await;
        let new = job.clip_before.get().is_some_and(|before| *before != clip);
        if let Some(code) = code_in(&clip, digits).filter(|c| new && !job.was_sent(c)) {
            let named = bank_in(&clip);
            let mine = named == Some(job.bank.as_str());
            if mine
                || (named.is_none()
                    && !offered.contains(&code)
                    && !state.inner.jobs.code_of_another(&vault, &job))
            {
                if job.take_question(Some(asks), "OTP taken from the clipboard.") {
                    job.send_code(code).await;
                }
                return;
            }
            if named.is_none() && offered.insert(code.clone()) {
                let end = code[code.len() - 2..].to_string();
                *job.copied.lock().unwrap_or_else(PoisonError::into_inner) = Some(code);
                job.set(|v| {
                    if let Some(n) = v.need.as_mut().filter(|_| v.asks == asks) {
                        n["copied"] = json!(end);
                    }
                });
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// Largest copy and amount a legacy import accepts.
const MAX_CARD_LINES: usize = 5000;
const MAX_CARD_MINOR: i64 = 1_000_000_000_000;

/// One payment copied from Pennywise 1.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyLine {
    ext_ref: String,
    posted_on: String,
    text: String,
    amount_minor: i64,
    ordinal: i64,
}

/// One account of the copy: `ext_ref` is `<bank>:savings:<last4>` or `<bank>:card:<last4>`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyAccount {
    ext_ref: String,
    name: String,
    #[serde(default)]
    network: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyLines {
    cmd_id: String,
    accounts: Vec<LegacyAccount>,
    lines: Vec<LegacyLine>,
}

fn legacy_read(bank: &str, b: LegacyLines) -> ApiResult<Read> {
    let bad = |m: &str| Err(ApiError::invalid(m));
    if b.lines.is_empty()
        || b.lines.len() > MAX_CARD_LINES
        || b.accounts.is_empty()
        || b.accounts.len() > 20
    {
        return bad("lines: 1-5000 payments, accounts: 1-20");
    }
    let today = pennywise_core::calendar::Date::parse(&chrono_like_now()[..10]);
    let latest = today.and_then(|d| d.add_days(1));
    let mut accounts = Vec::new();
    for a in &b.accounts {
        let mut p = a.ext_ref.split(':');
        let (bk, kind, last4) = (
            p.next().unwrap_or(""),
            p.next().unwrap_or(""),
            p.next().unwrap_or(""),
        );
        let kind = match kind {
            "savings" => "savings",
            "card" => "credit_card",
            _ => return bad("accounts: ext_ref as bank:savings:1234 or bank:card:1234"),
        };
        if bk != bank
            || p.next().is_some()
            || last4.len() != 4
            || !last4.bytes().all(|c| c.is_ascii_digit())
        {
            return bad("accounts: ext_ref of this bank, with the last 4 digits");
        }
        accounts.push(ReadAccount {
            ext_ref: a.ext_ref.clone(),
            kind: kind.into(),
            last4: Some(last4.into()),
            name: a.name.chars().take(60).collect(),
            network: a.network.clone(),
            quiet: false,
        });
    }
    let mut lines = Vec::new();
    for l in b.lines {
        if !accounts.iter().any(|a| a.ext_ref == l.ext_ref) {
            return bad("lines: a line for an account that is not named");
        }
        let ok_day = pennywise_core::calendar::Date::parse(&l.posted_on)
            .is_some_and(|d| l.posted_on.as_str() >= "2000-01-01" && latest.is_none_or(|x| d <= x));
        if !ok_day {
            return bad("posted_on: a day as YYYY-MM-DD, not in the future");
        }
        if l.text.trim().is_empty()
            || l.text.chars().count() > 500
            || l.text.chars().any(char::is_control)
        {
            return bad("text: 1-500 characters");
        }
        if l.amount_minor == 0 || l.amount_minor.unsigned_abs() > MAX_CARD_MINOR as u64 {
            return bad("amount_minor: not zero, and a possible amount");
        }
        lines.push(ReadLine {
            ext_ref: l.ext_ref,
            posted_on: l.posted_on,
            text: l.text.trim().to_string(),
            amount_minor: l.amount_minor,
            balance_minor: None,
            ordinal: l.ordinal,
        });
    }
    Ok(Read {
        accounts,
        lines,
        balances: Vec::new(),
        cards: Vec::new(),
        notes: vec!["copied from Pennywise 1".into()],
    })
}

/// Copy payments from Pennywise 1 once (tools/import/legacy_lines.py). Only the
/// owner's account may do it (`PW_IMPORT_USER`, default `admin`). Payments the
/// ledger has are matched, never added twice; the copy has history and undo.
pub async fn save_legacy_lines(
    state: &AppState,
    db: UserDb,
    connector_id: String,
    body: LegacyLines,
) -> ApiResult<Value> {
    let bank = db.bank_of(connector_id.clone()).await?;
    if running(state, db.vault_id()) {
        return Err(ApiError::new(
            axum::http::StatusCode::CONFLICT,
            "busy",
            "a fetch is running: wait for its end",
        ));
    }
    crate::tenancy::check_cmd_id(&body.cmd_id)?;
    let cmd_id = format!("legacy-{}", body.cmd_id);
    let read = legacy_read(&bank, body)?;
    let started = chrono_like_now();
    let (o, seq) = db
        .with(move |v| {
            let args = json!({ "connector_id": connector_id, "legacy": true });
            let meta = CmdMeta {
                cmd_id: &cmd_id,
                name: "import.commit",
                args: &args,
                client: "legacy",
            };
            let o = bank::legacy_commit(&mut v.main, &meta, &connector_id, &started, &read)?;
            Ok((o, settings::last_seq(&v.main)?))
        })
        .await?;
    if o.seq.is_some() {
        state.notify(db.vault_id(), seq);
    }
    crate::guess::by_itself(state, &db);
    Ok(o.result)
}

#[cfg(test)]
mod seat_tests {
    use super::may_start;

    #[test]
    fn all_banks_start_together_while_there_is_memory() {
        assert!((0..5).all(|n| may_start(n, n, Some(8000))));
        assert!(!may_start(5, 0, Some(8000)), "one browser for each bank");
        assert!(may_start(0, 0, Some(100)), "one always starts");
        assert!(!may_start(1, 0, Some(800)));
        // The one that started just now still takes its part.
        assert!(!may_start(1, 1, Some(1200)));
        assert!(may_start(1, 0, Some(1200)));
        assert!(may_start(2, 2, None), "not Linux: nobody knows");
    }
}
