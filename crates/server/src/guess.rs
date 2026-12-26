//! The AI category guess job (build step 16): one per vault at a time. It asks
//! the bill reader's local model (pwread, `t: guess`) about the payments rules
//! left without a category, and keeps each batch as it finishes. Only counts and
//! a short error go to the client and the log, never a row's text.

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::tenancy::UserDb;
use axum::Json;
use axum::extract::State;
use pennywise_store::{guess, model_time, settings};
use serde::Deserialize;
use serde_json::{Value, json};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

/// At most this many payments in one run (newest first).
const MAX_ROWS: usize = 120;
/// The longest one run may take: 15 batches of up to 5 minutes, CPU only.
const RUN_LIMIT: Duration = Duration::from_secs(75 * 60);

/// The run of each vault: done, total, and an error when it stopped on one.
pub type GuessMap = std::sync::Mutex<std::collections::HashMap<String, Run>>;

#[derive(Clone, Default)]
pub struct Run {
    running: bool,
    done: usize,
    total: usize,
    kept: usize,
    error: Option<String>,
    /// Payments the user asked about by hand, for the next round.
    asked: Vec<String>,
    /// Something changed while a round ran: look again when it ends.
    again: bool,
    /// What came of the payments asked about by hand: "waiting", "same" (the
    /// AI agrees with the category) or "none".
    answers: serde_json::Map<String, Value>,
}

/// A vault setting: the newest guess the user has seen on the card at the top.
const SEEN: &str = "ui.ai_seen";

fn set(st: &AppState, vault: &str, f: impl FnOnce(&mut Run)) {
    let mut m = st
        .inner
        .guess_live
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    f(m.entry(vault.to_string()).or_default());
}

/// `GET /api/v1/views/guesses`: the guesses waiting, how many of them are new
/// to the user, how many payments could still be asked about, and the run.
pub async fn view(State(st): State<AppState>, db: UserDb) -> ApiResult<Json<Value>> {
    let get = || {
        st.inner
            .guess_live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(db.vault_id())
            .cloned()
    };
    // Before the lists: a run that is done by now has its answers in them.
    let before = get();
    let lists = db
        .read_kept("guesses", |v| {
            Ok((
                guess::list(&v.main)?,
                guess::n_open(&v.main)?,
                settings::get(&v.main, SEEN)?,
                guess::reasons(&v.main)?,
            ))
        })
        .await?;
    let (list, open, seen_at, reasons) = &*lists;
    let mut run = before;
    if run.is_none() && *open > 0 && crate::tune::mine(&db).await?.on("ai_auto") {
        kick(st.clone(), db.clone(), Vec::new());
        run = get();
    }
    let run = run.unwrap_or_default();
    let seen_at = seen_at
        .as_ref()
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let fresh = list.iter().filter(|g| g.created_at > seen_at).count();
    let newest = list.iter().map(|g| g.created_at.as_str()).max();
    Ok(Json(json!({
        "fresh": fresh,
        "newest": newest,
        "guesses": list,
        "reasons": reasons,
        "open": open,
        "run": { "running": run.running, "done": run.done, "total": run.total, "kept": run.kept,
                 "error": run.error, "answers": run.answers },
        "ready": !st.cfg().reader.is_empty() && !db.demo,
    })))
}

/// `GET /api/v1/views/model_times`: how long the local model took for each answer.
pub async fn times(db: UserDb) -> ApiResult<Json<Value>> {
    Ok(Json(
        db.with(|v| Ok(model_time::view(&v.main, 300)?)).await?,
    ))
}

/// The most payments one call may name.
const MAX_IDS: usize = 500;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Txns {
    #[serde(default)]
    ids: Vec<String>,
}

impl Txns {
    fn checked(self) -> ApiResult<Vec<String>> {
        if self.ids.len() > MAX_IDS || self.ids.iter().any(|i| i.is_empty() || i.len() > 64) {
            return Err(ApiError::invalid("bad payment ids"));
        }
        Ok(self.ids)
    }
}

/// `POST /api/v1/guess/dismiss`: "No" to some guesses.
pub async fn dismiss(db: UserDb, Json(a): Json<Txns>) -> ApiResult<Json<Value>> {
    let ids = a.checked()?;
    db.with(move |v| Ok(guess::dismiss(&v.main, &ids)?)).await?;
    db.changed().await;
    Ok(Json(json!({})))
}

/// `POST /api/v1/guess/restore`: undo of a "No".
pub async fn restore(db: UserDb, Json(a): Json<Txns>) -> ApiResult<Json<Value>> {
    let ids = a.checked()?;
    db.with(move |v| Ok(guess::restore(&v.main, &ids)?)).await?;
    db.changed().await;
    Ok(Json(json!({})))
}

/// `POST /api/v1/guess/run`: ask about the payments named, or about every one
/// that waits for a category when none is. While a run works, the payments
/// named join the next round.
pub async fn start(
    State(st): State<AppState>,
    db: UserDb,
    Json(a): Json<Txns>,
) -> ApiResult<Json<Value>> {
    let ids = a.checked()?;
    if st.cfg().reader.is_empty() {
        return Err(ApiError::invalid(
            "the local model is not set up on this server",
        ));
    }
    let named = !ids.is_empty();
    let ids: Vec<String> = db
        .with(move |v| Ok(guess::asked(&v.main, &ids)?))
        .await?
        .iter()
        .filter_map(|r| r["id"].as_str().map(str::to_string))
        .collect();
    if named && ids.is_empty() {
        return Err(ApiError::invalid(
            "the AI does not look at transfers, refunds and split payments",
        ));
    }
    let n = ids.len();
    kick(st, db, ids);
    Ok(Json(json!({ "running": true, "asked": n })))
}

/// Payments came: ask about them, unless an admin turned that off.
pub(crate) fn by_itself(st: &AppState, db: &UserDb) {
    let (st, db) = (st.clone(), db.clone());
    tokio::spawn(async move {
        if crate::tune::mine(&db).await.is_ok_and(|s| s.on("ai_auto")) {
            kick(st, db, Vec::new());
        }
    });
}

/// Start a run in the background; one that works already looks again when it
/// ends. Called after a bank fetch saves payments, after a note is written, and
/// when a vault is first looked at with payments waiting.
pub fn kick(st: AppState, db: UserDb, ids: Vec<String>) {
    if st.cfg().reader.is_empty() || db.demo {
        return;
    }
    let vault = db.vault_id().to_string();
    {
        let mut m = st
            .inner
            .guess_live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let r = m.entry(vault.clone()).or_default();
        for id in ids {
            r.answers.remove(&id);
            if !r.asked.contains(&id) {
                r.asked.push(id);
            }
        }
        if r.running {
            r.again = true;
            return;
        }
        *r = Run {
            running: true,
            asked: std::mem::take(&mut r.asked),
            ..Run::default()
        };
    }
    tokio::spawn(async move {
        loop {
            let err = run(&st, &db).await.err();
            if err.is_some() {
                tracing::warn!("a category guess run stopped early");
            }
            let mut more = false;
            set(&st, &vault, |r| {
                more = err.is_none() && (r.again || !r.asked.is_empty());
                r.again = false;
                r.running = more;
                if err.is_some() {
                    // Asked for by hand and not done: the error says so.
                    r.asked.clear();
                }
                r.error = err;
            });
            db.changed().await;
            if !more {
                return;
            }
        }
    });
}

/// After a note is written on a payment: ask about that payment, however old
/// it is. A transfer or a split is left alone.
pub async fn note_changed(st: AppState, db: UserDb, id: String) {
    let ids = [id];
    let rows = db.with(move |v| Ok(guess::asked(&v.main, &ids)?)).await;
    let ids: Vec<String> = rows
        .unwrap_or_default()
        .iter()
        .filter_map(|r| r["id"].as_str().map(str::to_string))
        .collect();
    if !ids.is_empty() {
        kick(st, db, ids);
    }
}

pub(crate) fn is_running(st: &AppState) -> bool {
    st.inner
        .guess_live
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .values()
        .any(|r| r.running)
}

/// A photo of a bill came: somebody waits for that one, and nobody for this run.
async fn bill_waits(st: &AppState) {
    while !crate::bills::one_waits(st) {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// How long to wait before a round, so notes written one after another are
/// asked about together.
const SETTLE: Duration = Duration::from_secs(3);

async fn run(st: &AppState, db: &UserDb) -> Result<(), String> {
    tokio::time::sleep(SETTLE).await;
    let _turn = st
        .inner
        .readers
        .acquire()
        .await
        .map_err(|_| "the server is stopping".to_string())?;
    // By hand first: somebody waits for those.
    let mut by_hand: Vec<String> = Vec::new();
    set(st, db.vault_id(), |r| {
        by_hand = r.asked.drain(..r.asked.len().min(MAX_ROWS)).collect();
    });
    let ids = by_hand.clone();
    let req = db
        .with(move |v| {
            let rows = if ids.is_empty() {
                guess::candidates(&v.main, MAX_ROWS)?
            } else {
                guess::asked(&v.main, &ids)?
            };
            Ok(json!({
                "t": "guess",
                "rows": rows,
                "categories": guess::categories(&v.main)?,
                "taught": guess::taught(&v.main)?,
            }))
        })
        .await
        .map_err(|e| format!("could not read the payments: {}", e.message))?;
    let rows = std::sync::Arc::new(req["rows"].as_array().cloned().unwrap_or_default());
    let total = rows.len();
    set(st, db.vault_id(), |r| (r.done, r.total) = (0, total));
    if total == 0 {
        return Ok(());
    }
    let argv = &st.cfg().reader;
    let Some((prog, args)) = argv.split_first() else {
        return Err("the local model is not set up on this server".into());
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
        "XDG_RUNTIME_DIR",
    ] {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    let set_up = crate::tune::mine(db)
        .await
        .map_err(|_| "the vault is locked".to_string())?;
    let mut child = cmd
        .spawn()
        .map_err(|_| "the local model could not start".to_string())?;
    let mut line = req.to_string();
    line.push('\n');
    let line = set_up.with_models(&line, db.admin);
    drop(req);
    let mut stdin = child.stdin.take().expect("piped");
    let stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    tokio::spawn(async move {
        let _ = stdin.write_all(line.as_bytes()).await;
        let _ = stdin.shutdown().await;
    });
    tokio::spawn(async move {
        let mut sink = [0u8; 8192];
        while matches!(stderr.read(&mut sink).await, Ok(n) if n > 0) {}
    });
    let lines = async {
        let mut r = BufReader::new(stdout).lines();
        while let Ok(Some(l)) = r.next_line().await {
            if l.len() > 1_000_000 {
                return Err("the local model sent too much".to_string());
            }
            let Ok(m) = serde_json::from_str::<Value>(&l) else {
                continue;
            };
            match m.get("t").and_then(Value::as_str) {
                Some("guess") => {
                    let results = m
                        .get("results")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    let model = m
                        .get("model")
                        .and_then(Value::as_str)
                        .unwrap_or("local")
                        .to_string();
                    let done = m.get("done").and_then(Value::as_u64).unwrap_or(0) as usize;
                    let rows = rows.clone();
                    let hand = by_hand.clone();
                    let (kept, answers) = db
                        .with(move |v| {
                            let kept = guess::save(&v.main, &model, &rows, &results)?;
                            let mut answers = Vec::new();
                            for r in &results {
                                let id = r["id"].as_str().unwrap_or("");
                                if hand.iter().any(|h| h == id) {
                                    answers.push((id.to_string(), guess::answer(&v.main, id)?));
                                }
                            }
                            Ok((kept, answers))
                        })
                        .await
                        .map_err(|_| "the vault locked during the run".to_string())?;
                    set(st, db.vault_id(), |r| {
                        r.done = done.min(r.total);
                        r.kept += kept;
                        for (id, a) in answers {
                            r.answers.insert(id, json!(a));
                        }
                    });
                    db.changed().await;
                }
                Some("timing") => {
                    let _ = db
                        .with(move |v| Ok(model_time::add(&v.main, &m, None)?))
                        .await;
                }
                Some("done") => return Ok(()),
                Some("error") => {
                    let msg = m
                        .get("msg")
                        .and_then(Value::as_str)
                        .unwrap_or("the guess failed");
                    return Err(msg.chars().take(200).collect());
                }
                _ => {}
            }
        }
        Err("the local model stopped without an answer".to_string())
    };
    let out = tokio::select! {
        out = tokio::time::timeout(RUN_LIMIT + set_up.minutes("ai_wait"), lines) => Some(out),
        () = bill_waits(st) => None,
    };
    let _ = child.start_kill();
    let _ = child.wait().await;
    let Some(out) = out else {
        // The bill is next in the line. The rest of these payments come after it.
        set(st, db.vault_id(), |r| {
            for id in by_hand {
                if !r.answers.contains_key(&id) && !r.asked.contains(&id) {
                    r.asked.push(id);
                }
            }
            r.again = true;
        });
        return Ok(());
    };
    out.unwrap_or_else(|_| Err("the guess took too long".into()))
}
