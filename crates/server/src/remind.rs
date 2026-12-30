//! Card reminders: a bill to pay, and use above 30% of a limit (`pennywise_core::remind`).
//!
//! While a vault is open the plan is worked out again every few minutes and kept in a small file
//! of its own (`remind-<vault>.json` in the state folder): times, tags and plain texts, never a
//! bank, a card or an amount. So the reminders also come while the vault is locked. A paid bill
//! drops its reminders at the next plan. Each one goes out once: as a pop-up on this computer
//! (`notify-send`) and as a web push to each phone that asked for it (`scripts/push.py`).

use crate::state::AppState;
use pennywise_core::calendar::Date;
use pennywise_core::remind::{CardFact, plan};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

/// How late a reminder may still go out (the computer slept): after that it is dropped.
const LATE_SECS: i64 = 4 * 3600;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct File {
    /// The phones that asked for pushes (web push subscriptions, as the browser gave them).
    pub subs: Vec<serde_json::Value>,
    pub plan: Vec<Due>,
    /// Tags already sent (the newest few hundred).
    pub sent: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Due {
    /// Unix seconds.
    pub at: i64,
    pub tag: String,
    pub text: String,
}

/// Next to the vaults, in the server's data folder: outside every vault, so it is there when they are locked.
fn dir(st: &AppState) -> PathBuf {
    st.cfg().data.join("remind")
}

fn path(st: &AppState, vault: &str) -> PathBuf {
    dir(st).join(format!("remind-{vault}.json"))
}

pub fn key_file(st: &AppState) -> PathBuf {
    dir(st).join("push-key.pem")
}

pub fn load(st: &AppState, vault: &str) -> File {
    std::fs::read(path(st, vault))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save(st: &AppState, vault: &str, f: &File) {
    let _ = std::fs::create_dir_all(dir(st));
    let p = path(st, vault);
    let tmp = p.with_extension("tmp");
    if let Ok(b) = serde_json::to_vec(f)
        && std::fs::write(&tmp, b).is_ok()
    {
        let _ = std::fs::rename(&tmp, &p);
    }
}

/// The plan of an open vault: (today, the offset of local time in seconds, the reminders).
fn plan_of(v: &pennywise_store::vault::Vault) -> Option<Vec<Due>> {
    let (now, local): (i64, i64) = v
        .main
        .query_row(
            "SELECT CAST(strftime('%s', 'now') AS INTEGER), CAST(strftime('%s', 'now', 'localtime') AS INTEGER)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok()?;
    let offset = local - now;
    let today = Date::from_days(local.div_euclid(86_400))?;
    let cards = pennywise_store::card::cards(&v.main, today).ok()?;
    let facts: Vec<CardFact> = cards
        .iter()
        .map(|c| {
            let last = c.statements.first();
            let open = last
                .filter(|s| !matches!(s.state.as_str(), "paid" | "in_credit") && !s.paid_marked);
            CardFact {
                key: c.account_id.clone(),
                due_on: open.and_then(|s| Date::parse(&s.due_on)),
                left_minor: open.map_or(0, |s| s.left_minor),
                closes_on: c.next_closes_on.as_deref().and_then(Date::parse),
                owed_minor: c.parts.owed_minor,
                limit_minor: c.limit_minor,
            }
        })
        .collect();
    Some(
        plan(&facts, today)
            .into_iter()
            .map(|r| Due {
                at: r.day.to_days() * 86_400 + i64::from(r.hour) * 3600 - offset,
                tag: r.tag,
                text: r.text,
            })
            .collect(),
    )
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Every few minutes: plan again for each open vault, then send what is due for every vault.
pub fn spawn(st: AppState) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        let mut n: u64 = 0;
        loop {
            tick.tick().await;
            let st2 = st.clone();
            // Plan every 5 minutes; send every minute, so a reminder comes on time.
            let plan = n.is_multiple_of(5);
            n += 1;
            let _ = tokio::task::spawn_blocking(move || round(&st2, plan)).await;
        }
    });
}

fn round(st: &AppState, plan_too: bool) {
    if !st.tune().on("reminders") {
        return;
    }
    for id in st.open_vault_ids().into_iter().filter(|_| plan_too) {
        if let Some(Some(p)) = st.peek_vault(&id, plan_of) {
            let mut f = load(st, &id);
            f.plan = p;
            save(st, &id, &f);
        }
    }
    let Ok(rd) = std::fs::read_dir(dir(st)) else {
        return;
    };
    let now = unix_now();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(id) = name
            .strip_prefix("remind-")
            .and_then(|n| n.strip_suffix(".json"))
        else {
            continue;
        };
        let mut f = load(st, id);
        let due: Vec<Due> = f
            .plan
            .iter()
            .filter(|d| d.at <= now && !f.sent.contains(&d.tag))
            .cloned()
            .collect();
        if due.is_empty() {
            continue;
        }
        for d in &due {
            if now - d.at <= LATE_SECS {
                send(st, &mut f, d);
            }
            f.sent.push(d.tag.clone());
        }
        let n = f.sent.len();
        if n > 400 {
            f.sent.drain(..n - 400);
        }
        save(st, id, &f);
    }
}

pub fn send(st: &AppState, f: &mut File, d: &Due) {
    send_to(st, f, d, None);
}

/// `only`: the push endpoint of the one phone that asked (a test), "" this computer only; None: this
/// computer and every phone.
pub fn send_to(st: &AppState, f: &mut File, d: &Due, only: Option<&str>) {
    // A test server in a temp folder makes no pop-up on this desktop.
    let test = st.cfg().data.starts_with(std::env::temp_dir());
    let _ = (!test && only.is_none_or(str::is_empty)).then(|| {
        std::process::Command::new("notify-send")
            .args([
                "--app-name=Pennywise",
                "--icon=dialog-information",
                "Pennywise",
                &d.text,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
    });
    let mut gone = Vec::new();
    for (i, sub) in f.subs.iter().enumerate() {
        if only.is_some_and(|e| sub["endpoint"].as_str() != Some(e)) {
            continue;
        }
        let code = push(st, sub, d);
        let host = sub["endpoint"]
            .as_str()
            .and_then(|e| e.split('/').nth(2))
            .unwrap_or("")
            .to_string();
        tracing::info!(%host, code = ?code, test = only.is_some(), "push sent");
        if code == Some(2) {
            gone.push(i);
        }
    }
    for i in gone.into_iter().rev() {
        f.subs.remove(i);
    }
}

/// `push.py send`: Some(0) sent, Some(2) the browser is gone.
fn push(st: &AppState, sub: &serde_json::Value, d: &Due) -> Option<i32> {
    use std::io::Write;
    let mut c = uv()
        .args(["run", "--no-project", "--script", "scripts/push.py", "send"])
        .arg(key_file(st))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let msg = serde_json::json!({ "sub": sub, "text": d.text, "tag": d.tag });
    c.stdin.take()?.write_all(msg.to_string().as_bytes()).ok()?;
    c.wait().ok()?.code()
}

pub fn uv() -> std::process::Command {
    let home = std::env::var("HOME").unwrap_or_default();
    let local = PathBuf::from(home).join(".local/bin/uv");
    std::process::Command::new(if local.is_file() {
        local
    } else {
        PathBuf::from("uv")
    })
}

/// The public key for the browser's push subscription (made once).
pub fn public_key(st: &AppState) -> Option<String> {
    let out = uv()
        .args(["run", "--no-project", "--script", "scripts/push.py", "key"])
        .arg(key_file(st))
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let k = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !k.is_empty()).then_some(k)
}
