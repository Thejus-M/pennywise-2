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
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

/// The longest a fetch may run, OTP wait included. A full read walks every
/// past card statement month by month, so it is long.
const JOB_LIMIT: Duration = Duration::from_secs(45 * 60);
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
}

impl Job {
    fn set(&self, f: impl FnOnce(&mut JobView)) {
        let mut g = self.view.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut g);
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
    job.set(|v| {
        v.status = "running";
        v.need = None;
    });
    let _ = job
        .input
        .send(json!({ "t": kind, "value": value }).to_string())
        .await;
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
pub async fn start(
    state: &AppState,
    db: UserDb,
    connector_id: String,
    full: bool,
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
    let (bank, secret, window, profile, history) = db
        .with(move |v| {
            let bank = bank::connector_bank(&v.main, &cid)?.ok_or_else(ApiError::not_found)?;
            // A QR bank (and INDmoney) has no login to send: the user scans
            // a code or signs in on the bank's own page during the fetch.
            let secret = if bank::needs_login(&bank) {
                bank::secret(&v.blobs, &cid)?
                    .filter(|s| s.get("username").is_some())
                    .ok_or_else(|| ApiError::invalid("save the bank login first"))?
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
    let argv = &state.cfg().fetcher;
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
    ] {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    let mut child = cmd.spawn().map_err(|_| {
        tracing::error!("could not start the bank fetcher");
        ApiError::internal()
    })?;
    let hello = json!({
        "t": "hello", "protocol": 1, "connector": bank, "credentials": secret,
        "window": { "from": window },
        "history_from": history,
        "session_state": profile.map(|p| data_encoding::BASE64.encode(&p)),
    });
    let (tx, mut rx) = mpsc::channel::<String>(8);
    let job = Arc::new(Job {
        view: Mutex::new(JobView {
            id: uuid::Uuid::now_v7().to_string(),
            connector_id: connector_id.clone(),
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
    });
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
        let outcome = tokio::time::timeout(JOB_LIMIT, read_lines(&job2, stdout)).await;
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
            Ok(Ok((read, profile))) => commit(&state2, &db, &job2, read, profile).await,
        }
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
                job.set(|v| {
                    v.progress.push(msg.chars().take(200).collect());
                    let n = v.progress.len();
                    if n > PROGRESS_KEPT {
                        v.progress.drain(..n - PROGRESS_KEPT);
                    }
                });
            }
            "need_otp" => {
                job.set(|v| {
                    v.status = "need_otp";
                    v.asks += 1;
                    v.need = Some(
                        json!({ "kind": "otp", "digits": m.get("digits"), "hint": m.get("hint") }),
                    );
                });
                if std::env::var("PW_OTP_CLIPBOARD").as_deref() == Ok("1") {
                    let digits = m.get("digits").and_then(Value::as_u64).unwrap_or(6) as usize;
                    tokio::spawn(otp_from_clipboard(job.clone(), digits));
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
    let (job_id, connector_id) = {
        let v = job.view();
        (v.id, v.connector_id)
    };
    let started = chrono_like_now();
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

/// The host's clipboard as text ("" when it cannot be read).
async fn clipboard() -> String {
    let out = Command::new("wl-paste")
        .args(["--no-newline", "--type", "text/plain"])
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

/// `PW_OTP_CLIPBOARD=1` (the owner's own server, on the owner's desktop): while
/// the bank waits for an OTP, a new code of exactly `digits` digits on the
/// Wayland clipboard (put there by an SMS-to-clipboard tool) is sent as the
/// answer. Only a value that changed after the OTP was asked counts. The code
/// is never logged.
async fn otp_from_clipboard(job: Arc<Job>, digits: usize) {
    let asked = job.view().need.clone();
    let baseline = clipboard().await;
    for _ in 0..600 {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let v = job.view();
        if v.status != "need_otp" || v.need != asked {
            return;
        }
        let clip = clipboard().await;
        if clip != baseline && clip.len() == digits && clip.bytes().all(|b| b.is_ascii_digit()) {
            job.set(|v| {
                v.status = "running";
                v.need = None;
                v.progress.push("OTP taken from the clipboard.".into());
            });
            let _ = job
                .input
                .send(json!({ "t": "otp", "value": clip }).to_string())
                .await;
            return;
        }
    }
}
