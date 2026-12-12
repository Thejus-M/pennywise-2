//! The AI category guess job (build step 16): one per vault at a time. It asks
//! the bill reader's local model (pwread, `t: guess`) about the payments rules
//! left without a category, and keeps each batch as it finishes. Only counts and
//! a short error go to the client and the log, never a row's text.

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::tenancy::UserDb;
use axum::Json;
use axum::extract::State;
use pennywise_store::guess;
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
}

fn set(st: &AppState, vault: &str, f: impl FnOnce(&mut Run)) {
    let mut m = st
        .inner
        .guess_live
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    f(m.entry(vault.to_string()).or_default());
}

/// `GET /api/v1/views/guesses`: the guesses waiting, how many payments could
/// still be asked about, and the run.
pub async fn view(State(st): State<AppState>, db: UserDb) -> ApiResult<Json<Value>> {
    let (list, open) = db
        .with(|v| Ok((guess::list(&v.main)?, guess::n_open(&v.main)?)))
        .await?;
    let seen = st
        .inner
        .guess_live
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(db.vault_id())
        .cloned();
    if seen.is_none() && open > 0 {
        kick(st.clone(), db.clone());
    }
    let run = st
        .inner
        .guess_live
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(db.vault_id())
        .cloned()
        .unwrap_or_default();
    Ok(Json(json!({
        "guesses": list,
        "open": open,
        "run": { "running": run.running, "done": run.done, "total": run.total, "kept": run.kept, "error": run.error },
        "ready": !st.cfg().reader.is_empty(),
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TxnRef {
    txn_id: String,
}

/// `POST /api/v1/guess/dismiss`: "No" to one guess.
pub async fn dismiss(db: UserDb, Json(a): Json<TxnRef>) -> ApiResult<Json<Value>> {
    if a.txn_id.len() > 64 {
        return Err(ApiError::invalid("bad id"));
    }
    db.with(move |v| Ok(guess::dismiss(&v.main, &a.txn_id)?))
        .await?;
    db.changed().await;
    Ok(Json(json!({})))
}

/// `POST /api/v1/guess/run`: start a run (a second one while it runs is a no-op).
pub async fn start(State(st): State<AppState>, db: UserDb) -> ApiResult<Json<Value>> {
    if st.cfg().reader.is_empty() {
        return Err(ApiError::invalid(
            "the local model is not set up on this server",
        ));
    }
    kick(st, db);
    Ok(Json(json!({ "running": true })))
}

/// Start a run in the background unless one runs for this vault. Called after
/// a bank fetch saves payments, and when a vault is first looked at with
/// payments waiting, so nobody has to press a button.
pub fn kick(st: AppState, db: UserDb) {
    if st.cfg().reader.is_empty() {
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
        if r.running {
            return;
        }
        *r = Run {
            running: true,
            ..Run::default()
        };
    }
    tokio::spawn(async move {
        let err = run(&st, &db).await.err();
        if err.is_some() {
            tracing::warn!("a category guess run stopped early");
        }
        set(&st, &vault, |r| {
            r.running = false;
            r.error = err;
        });
        db.changed().await;
    });
}

async fn run(st: &AppState, db: &UserDb) -> Result<(), String> {
    let _turn = st
        .inner
        .readers
        .acquire()
        .await
        .map_err(|_| "the server is stopping".to_string())?;
    let req = db
        .with(|v| {
            Ok(json!({
                "t": "guess",
                "rows": guess::candidates(&v.main, MAX_ROWS)?,
                "categories": guess::categories(&v.main)?,
                "taught": guess::taught(&v.main)?,
            }))
        })
        .await
        .map_err(|e| format!("could not read the payments: {}", e.message))?;
    let total = req["rows"].as_array().map_or(0, Vec::len);
    set(st, db.vault_id(), |r| r.total = total);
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
    let mut child = cmd
        .spawn()
        .map_err(|_| "the local model could not start".to_string())?;
    let mut line = req.to_string();
    line.push('\n');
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
                    let kept = db
                        .with(move |v| Ok(guess::save(&v.main, &model, &results)?))
                        .await
                        .map_err(|_| "the vault locked during the run".to_string())?;
                    set(st, db.vault_id(), |r| {
                        r.done = done.min(r.total);
                        r.kept += kept;
                    });
                    db.changed().await;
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
    let out = tokio::time::timeout(RUN_LIMIT, lines).await;
    let _ = child.start_kill();
    let _ = child.wait().await;
    out.unwrap_or_else(|_| Err("the guess took too long".into()))
}
