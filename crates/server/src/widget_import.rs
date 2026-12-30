//! Old Pennywise receipts arrive by themselves.
//!
//! After the owner's account unlocks, the server runs `scripts/import-receipts.py` in the
//! background with that very session (no password is typed or kept; the cookie lives in the
//! child's environment only). The script only reads the widget database, never adds a
//! payment, and does nothing twice, so it is safe to run on every unlock. It is skipped
//! when the widget database has not changed since the last good run.

use crate::state::AppState;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

static RUNNING: AtomicBool = AtomicBool::new(false);

fn widget_db() -> PathBuf {
    let dir = std::env::var("PW_WIDGET_DIR").unwrap_or_else(|_| {
        "/run/media/pc/MY Drive/Projects/omarchy-plugins/home.transactions".into()
    });
    PathBuf::from(dir).join("data/transactions.db")
}

fn mark_file() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    PathBuf::from(home).join(".local/state/pennywise-2/widget-import-last")
}

fn stamp() -> Option<String> {
    let m = std::fs::metadata(widget_db()).ok()?;
    let t = m
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    // The number goes up when the script brings more than before: then it runs once more.
    Some(format!("4:{}:{}", t.as_secs(), m.len()))
}

/// Start the import for `username` when it is the owner's account (`PW_IMPORT_USER`,
/// default `admin`). Returns at once.
pub(crate) fn after_unlock(st: &AppState, username: &str, token: &str, csrf: &str) {
    let owner = std::env::var("PW_IMPORT_USER").unwrap_or_else(|_| "admin".into());
    if !st.tune().on("widget_import")
        || std::env::var("PW_IMPORT_OFF").is_ok()
        || !username.eq_ignore_ascii_case(&owner)
    {
        return;
    }
    let Some(now) = stamp() else {
        tracing::warn!("old receipts import: the widget database is not there");
        return;
    };
    if std::fs::read_to_string(mark_file()).is_ok_and(|s| s.trim() == now) {
        return;
    }
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    tracing::info!("old receipts import started");
    let cookie = format!("{}={token}", st.cfg().cookie_name());
    let (csrf, user) = (csrf.to_string(), username.to_ascii_lowercase());
    let server =
        std::env::var("PW_IMPORT_SERVER").unwrap_or_else(|_| "http://127.0.0.1:8640".into());
    std::thread::spawn(move || {
        // Wait until the unlock work is done and the first screens are loaded.
        std::thread::sleep(std::time::Duration::from_secs(20));
        let home = std::env::var("HOME").unwrap_or_default();
        let local = PathBuf::from(home).join(".local/bin/uv");
        let uv = if local.is_file() {
            local
        } else {
            PathBuf::from("uv")
        };
        let out = Command::new(uv)
            .args([
                "run",
                "--no-project",
                "python",
                "scripts/import-receipts.py",
                "--apply",
                "--server",
                &server,
                "--user",
                &user,
            ])
            .env("PW_SESSION_COOKIE", cookie)
            .env("PW_CSRF", csrf)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output();
        match out {
            Ok(o) if o.status.success() => {
                if let Some(p) = mark_file().parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                let _ = std::fs::write(mark_file(), &now);
                let tail: String = String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .last()
                    .unwrap_or("")
                    .chars()
                    .take(200)
                    .collect();
                tracing::info!(summary = %tail, "old receipts imported");
            }
            Ok(o) => {
                let e: String = String::from_utf8_lossy(&o.stderr)
                    .lines()
                    .last()
                    .unwrap_or("")
                    .chars()
                    .take(200)
                    .collect();
                tracing::warn!(error = %e, "old receipts import failed");
            }
            Err(e) => tracing::warn!(error = %e, "old receipts import did not start"),
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
}
