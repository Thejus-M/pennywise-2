//! Bank fetch jobs: the server runs the fetcher (`fetchers/`, docs/PROTOCOL.md)
//! for one user, relays its OTP and CAPTCHA questions and its login QR codes,
//! and commits what it read as one `import.commit` command.
//!
//! - One job per vault at a time. The web app polls the job's state.
//! - The bank login goes only in the `hello` line on the fetcher's stdin; the
//!   fetcher runs with a cleared environment and no secret in argv.
//! - The fetcher's stderr (its own log) is read and dropped: it can hold bank
//!   page text, which must not reach the system log.
//! - Nothing a fetch read is kept outside the vault: lines are held in memory
//!   until the commit.

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::tenancy::UserDb;
use pennywise_store::bank::{self, Read, ReadAccount, ReadBalance, ReadLine};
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

/// The longest a fetch may run, OTP wait included. A full read walks every
/// past card statement month by month, so it is long.
const JOB_LIMIT: Duration = Duration::from_secs(45 * 60);
/// The card step waits for the owner; it stops by itself after 10 minutes
/// without the card page in front.
const CARD_LIMIT: Duration = Duration::from_secs(30 * 60);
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
    /// "fetch", or "card": the Axis card, read while the owner scrolls it.
    pub kind: &'static str,
    pub connector_id: String,
    /// running, need_otp, need_input, qr, saving, done, failed, cancelled.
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
    /// latest one is at `GET /api/v1/jobs/current/screen`.
    pub screen_seq: u64,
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
    /// or in a log), dropped with the job.
    screen: Mutex<Option<Vec<u8>>>,
    input: mpsc::Sender<String>,
    /// The user was disabled: do not save what the fetch read.
    abandoned: AtomicBool,
    /// The command that reads this PC's clipboard, when this fetch may take the
    /// OTP from it, and what the clipboard held before the fetch began.
    clipboard: Option<Vec<String>>,
    clip_before: OnceLock<String>,
    /// The one-time codes sent in this fetch (in memory only).
    sent: Mutex<HashSet<String>>,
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
    fn set(&self, f: impl FnOnce(&mut JobView)) {
        let mut g = self.view.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut g);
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
    async fn send_code(&self, code: String) {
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

#[derive(Default)]
pub struct Jobs {
    by_vault: Mutex<HashMap<String, Arc<Job>>>,
}

impl Jobs {
    pub fn get(&self, vault_id: &str) -> Option<Arc<Job>> {
        self.by_vault
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(vault_id)
            .cloned()
    }
}

/// A fetch is still running (not done, failed or cancelled) for this vault.
pub fn running(state: &AppState, vault_id: &str) -> bool {
    state
        .inner
        .jobs
        .get(vault_id)
        .is_some_and(|j| !matches!(j.view().status, "done" | "failed" | "cancelled"))
}

/// Never save this vault's fetch (its user was disabled).
pub(crate) fn abandon(state: &AppState, vault_id: &str) {
    if let Some(j) = state.inner.jobs.get(vault_id) {
        j.abandoned.store(true, Ordering::Relaxed);
    }
}

/// The latest live picture of the bank's page for this user's fetch.
pub fn screen(state: &AppState, db: &UserDb) -> Option<Vec<u8>> {
    state.inner.jobs.get(db.vault_id()).and_then(|j| {
        j.screen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    })
}

fn job_of(state: &AppState, db: &UserDb) -> ApiResult<Arc<Job>> {
    state
        .inner
        .jobs
        .get(db.vault_id())
        .ok_or_else(ApiError::not_found)
}

pub fn current(state: &AppState, db: &UserDb) -> Option<JobView> {
    state.inner.jobs.get(db.vault_id()).map(|j| j.view())
}

/// Send the user's answer (an OTP or a CAPTCHA) to the waiting fetcher.
pub async fn answer(state: &AppState, db: &UserDb, value: String) -> ApiResult<JobView> {
    let job = job_of(state, db)?;
    let view = job.view();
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

pub async fn cancel(state: &AppState, db: &UserDb) -> ApiResult<JobView> {
    let job = job_of(state, db)?;
    if !job.view().finished() {
        let _ = job.input.send(json!({ "t": "cancel" }).to_string()).await;
    }
    Ok(job.view())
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
    if let Some(j) = state.inner.jobs.get(db.vault_id())
        && !j.view().finished()
    {
        return Err(ApiError::new(
            axum::http::StatusCode::CONFLICT,
            "busy",
            "a fetch is already running",
        ));
    }
    let cid = connector_id.clone();
    let (bank, mut secret, window, profile, history) = db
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
            ))
        })
        .await?;
    // Pennywise's own choice, not a part of the login.
    let wanted = secret
        .as_object_mut()
        .and_then(|s| s.remove(bank::OTP_CLIPBOARD))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    if let Some(s) = secret.as_object_mut() {
        s.remove(bank::CARD_FETCH);
    }
    let clipboard_cmd = Some(state.cfg().clipboard.clone())
        .filter(|c| admin && wanted && !c.is_empty() && bank::needs_login(&bank));
    let hello = json!({
        "t": "hello", "protocol": 1, "connector": bank, "credentials": secret,
        "window": { "from": window },
        "history_from": history,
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

/// The card step of "Fetch Axis": the helper takes pictures of the card page
/// on this PC's screen while its owner scrolls (tools/import/card_job.py). It
/// gets no bank login. One at a time: there is one screen.
pub async fn start_card(state: &AppState, db: UserDb, connector_id: String) -> ApiResult<JobView> {
    if db.bank_of(connector_id.clone()).await? != "axis" {
        return Err(ApiError::invalid("only an Axis bank has this card step"));
    }
    let busy = state
        .inner
        .jobs
        .by_vault
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .values()
        .any(|j| {
            let v = j.view();
            v.kind == "card" && !v.finished()
        });
    if busy || running(state, db.vault_id()) {
        return Err(ApiError::new(
            axum::http::StatusCode::CONFLICT,
            "busy",
            "a fetch is already running",
        ));
    }
    // The cards Axis listed, and whether each has payments saved.
    let cards: serde_json::Map<String, Value> = db
        .banks()
        .await?
        .iter()
        .filter(|b| b.id == connector_id)
        .flat_map(|b| &b.accounts)
        .filter_map(|a| {
            let last4 = a["ext_ref"].as_str()?.strip_prefix("axis:card:")?;
            Some((last4.to_string(), json!(!a["last_on"].is_null())))
        })
        .collect();
    let hello = json!({ "t": "hello", "protocol": 1, "connector": "axis-card", "cards": cards });
    let argv = state.cfg().card_helper.clone();
    launch(state, db, connector_id, "card", &argv, hello, None)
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
    let limit = if kind == "card" {
        CARD_LIMIT
    } else {
        JOB_LIMIT
    };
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
    let desktop: &[&str] = if kind == "card" {
        &["XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"]
    } else {
        &[]
    };
    for k in [
        "PATH",
        "HOME",
        "LANG",
        "TMPDIR",
        "XDG_CACHE_HOME",
        "PW_PROBE_DIR",
    ]
    .iter()
    .chain(desktop)
    {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    let mut child = cmd.spawn().map_err(|_| {
        tracing::error!("could not start the bank fetcher");
        ApiError::internal()
    })?;
    let (tx, mut rx) = mpsc::channel::<String>(8);
    // No window: the first fetch, or "Fetch all".
    let full = kind != "card" && hello["window"]["from"].is_null();
    let job = Arc::new(Job {
        view: Mutex::new(JobView {
            id: uuid::Uuid::now_v7().to_string(),
            kind,
            connector_id,
            status: "running",
            progress: vec!["Starting…".into()],
            need: None,
            asks: 0,
            result: None,
            error: None,
            screen_seq: 0,
            warnings: Vec::new(),
        }),
        screen: Mutex::new(None),
        input: tx,
        abandoned: AtomicBool::new(false),
        clipboard: clipboard_cmd,
        clip_before: OnceLock::new(),
        sent: Mutex::new(HashSet::new()),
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
    });
    if let Some(argv) = job.clipboard.clone() {
        let job = job.clone();
        tokio::spawn(async move {
            let before = clipboard(&argv).await;
            let _ = job.clip_before.set(before);
        });
    }
    state
        .inner
        .jobs
        .by_vault
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(db.vault_id().to_string(), job.clone());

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
    let state2 = state.clone();
    let job2 = job.clone();
    tokio::spawn(async move {
        let outcome = tokio::time::timeout(limit, read_lines(&job2, stdout)).await;
        let _ = child.start_kill();
        let _ = child.wait().await;
        match outcome {
            Err(_) => job2.set(|v| {
                v.status = "failed";
                v.error = Some("The fetch took too long and was stopped.".into());
            }),
            Ok(Err(msg)) => job2.set(|v| {
                if !v.finished() {
                    v.status = "failed";
                    v.error = Some(msg);
                }
            }),
            Ok(Ok((read, _))) if kind == "card" && check_card_read(&read).is_err() => {
                job2.set(|v| {
                    v.status = "failed";
                    v.error = Some("The card was read wrongly; nothing was saved.".into());
                })
            }
            Ok(Ok((read, profile))) => commit(&state2, &db, &job2, read, profile).await,
        }
        save_log(&db, &job2).await;
    });
    Ok(job.view())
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

/// Read the fetcher's stdout until `end` (Ok) or `error` / a broken stream (Err).
async fn read_lines(
    job: &Arc<Job>,
    stdout: tokio::process::ChildStdout,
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
        let login_wait = t == "progress"
            && m.get("stage").and_then(Value::as_str) == Some("login")
            && m.get("msg")
                .and_then(Value::as_str)
                .is_some_and(|s| s.to_lowercase().contains("scan"));
        if !matches!(t, "qr" | "hello" | "screen") && !login_wait {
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
        match t {
            "hello" | "card_state" | "card_cycle" | "window" => {}
            "screen" => {
                let b64 = get_str(&m, "jpeg_b64")?;
                if b64.len() > MAX_SCREEN_B64 {
                    continue;
                }
                if let Ok(jpeg) = data_encoding::BASE64.decode(b64.as_bytes())
                    && jpeg.starts_with(&[0xFF, 0xD8])
                {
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
                job.note(&msg);
                job.set(|v| {
                    v.progress.push(msg.chars().take(200).collect());
                    let n = v.progress.len();
                    if n > PROGRESS_KEPT {
                        v.progress.drain(..n - PROGRESS_KEPT);
                    }
                });
            }
            "need_otp" => {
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
                    tokio::spawn(otp_from_clipboard(job.clone(), argv, asks, digits));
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
                job.set(|v| {
                    v.status = if code == "cancelled" {
                        "cancelled"
                    } else {
                        "failed"
                    };
                    v.need = None;
                    v.error = Some(msg.chars().take(300).collect());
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
            crate::guess::kick(state.clone(), db.clone());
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
    let open = db.reopened().unwrap_or_else(|| db.clone());
    let r = open
        .with(move |x| {
            Ok(bank::log_fetch(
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
            )?)
        })
        .await;
    if r.is_err() {
        tracing::warn!("the fetch log was not saved");
    }
}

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
            .collect(),
        _ => String::new(),
    }
}

/// While the bank waits for an OTP, a code of exactly `digits` digits copied
/// on this PC after the fetch began (by hand or by an SMS-to-clipboard tool) is
/// sent as the answer. A code that was sent before is not sent again. The code
/// is never logged.
async fn otp_from_clipboard(job: Arc<Job>, argv: Vec<String>, asks: u64, digits: usize) {
    for _ in 0..600 {
        let v = job.view();
        if v.status != "need_otp" || v.asks != asks {
            return;
        }
        let clip = clipboard(&argv).await;
        let copied_after = job.clip_before.get().is_some_and(|before| *before != clip);
        if copied_after
            && clip.len() == digits
            && clip.bytes().all(|b| b.is_ascii_digit())
            && !job.was_sent(&clip)
        {
            if job.take_question(Some(asks), "OTP taken from the clipboard.") {
                job.send_code(clip).await;
            }
            return;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// One payment of an Axis card, as the owner's script read it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardLine {
    posted_on: String,
    text: String,
    amount_minor: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardLines {
    cmd_id: String,
    last4: String,
    lines: Vec<CardLine>,
    /// What is owed on the card and the day it is true, when known.
    #[serde(default)]
    owed: Option<CardOwed>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardOwed {
    minor: i64,
    on: String,
}

const MAX_CARD_LINES: usize = 5000;
const MAX_CARD_MINOR: i64 = 1_000_000_000_000;

/// What a card read may hold: one Axis card, possible days and amounts.
fn check_card_read(read: &Read) -> ApiResult<()> {
    let bad = |m: &str| Err(ApiError::invalid(m));
    let [card] = read.accounts.as_slice() else {
        return bad("one card at a time");
    };
    let last4 = card.ext_ref.strip_prefix("axis:card:").unwrap_or("");
    if last4.len() != 4
        || !last4.bytes().all(|c| c.is_ascii_digit())
        || card.last4.as_deref() != Some(last4)
        || card.kind != "credit_card"
    {
        return bad("last4: the card's last 4 digits");
    }
    if read.lines.len() > MAX_CARD_LINES {
        return bad("lines: 1-5000 payments");
    }
    let today = pennywise_core::calendar::Date::parse(&chrono_like_now()[..10]);
    // The owner's day can be one ahead of UTC.
    let latest = today.and_then(|d| d.add_days(1));
    let day_ok = |s: &str| {
        pennywise_core::calendar::Date::parse(s)
            .is_some_and(|d| s >= "2000-01-01" && latest.is_none_or(|l| d <= l))
    };
    for l in &read.lines {
        if l.ext_ref != card.ext_ref {
            return bad("one card at a time");
        }
        if !day_ok(&l.posted_on) {
            return bad("posted_on: a day as YYYY-MM-DD, not in the future");
        }
        if l.text.trim().is_empty()
            || l.text.chars().count() > 200
            || l.text.chars().any(char::is_control)
        {
            return bad("text: 1-200 characters");
        }
        if l.amount_minor == 0 || l.amount_minor.unsigned_abs() > MAX_CARD_MINOR as u64 {
            return bad("amount_minor: not zero, and a possible amount");
        }
    }
    for b in &read.balances {
        if b.ext_ref != card.ext_ref
            || !day_ok(&b.as_of)
            || b.amount_minor.unsigned_abs() > MAX_CARD_MINOR as u64
        {
            return bad("owed: a possible amount and its day");
        }
    }
    Ok(())
}

fn card_read(b: CardLines) -> ApiResult<Read> {
    if b.lines.is_empty() {
        return Err(ApiError::invalid("lines: 1-5000 payments"));
    }
    let ext_ref = format!("axis:card:{}", b.last4);
    let read = Read {
        notes: Vec::new(),
        lines: b
            .lines
            .into_iter()
            .enumerate()
            .map(|(i, l)| ReadLine {
                ext_ref: ext_ref.clone(),
                posted_on: l.posted_on,
                text: l.text.trim().to_string(),
                amount_minor: l.amount_minor,
                balance_minor: None,
                ordinal: i as i64,
            })
            .collect(),
        balances: b
            .owed
            .map(|o| ReadBalance {
                ext_ref: ext_ref.clone(),
                as_of: o.on,
                amount_minor: o.minor.saturating_neg(),
            })
            .into_iter()
            .collect(),
        accounts: vec![ReadAccount {
            ext_ref,
            kind: "credit_card".into(),
            name: format!("Axis card \u{2022}\u{2022}{}", b.last4),
            last4: Some(b.last4),
            network: None,
            quiet: false,
        }],
    };
    check_card_read(&read)?;
    Ok(read)
}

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
    crate::guess::kick(state.clone(), db);
    Ok(o.result)
}

/// Save Axis card payments the owner read from their own screen
/// (scripts/axis-card.py). The card's site refuses automated browsers, so no
/// fetch reads it. Payments saved before are matched, never added twice.
pub async fn save_card_lines(
    state: &AppState,
    db: UserDb,
    connector_id: String,
    body: CardLines,
) -> ApiResult<Value> {
    // Another user's bank id is 404 whatever the body holds.
    if db.bank_of(connector_id.clone()).await? != "axis" {
        return Err(ApiError::invalid("only an Axis bank takes card payments"));
    }
    if running(state, db.vault_id()) {
        return Err(ApiError::new(
            axum::http::StatusCode::CONFLICT,
            "busy",
            "a fetch is running: wait for its end",
        ));
    }
    crate::tenancy::check_cmd_id(&body.cmd_id)?;
    let cmd_id = format!("card-{}", body.cmd_id);
    let read = card_read(body)?;
    let started = chrono_like_now();
    let (o, seq) = db
        .with(move |v| {
            let args = json!({ "connector_id": connector_id });
            let meta = CmdMeta {
                cmd_id: &cmd_id,
                name: "import.commit",
                args: &args,
                client: "card",
            };
            let o = bank::commit(&mut v.main, &meta, &connector_id, &started, &read)?;
            Ok((o, settings::last_seq(&v.main)?))
        })
        .await?;
    if o.seq.is_some() {
        state.notify(db.vault_id(), seq);
    }
    crate::guess::kick(state.clone(), db);
    Ok(o.result)
}
