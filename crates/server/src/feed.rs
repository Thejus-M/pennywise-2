//! The calendar feed of card due dates: `GET /api/v1/calendar.ics?token=…`.
//!
//! A calendar app cannot log in, so a secret token in the link guards the feed.
//! The token and the on/off setting live in the encrypted vault. The server keeps
//! only the built feed, in memory, keyed by the token's hash: it builds it when
//! the vault is unlocked and again on each fetch while the vault is open. A fetch
//! does not count as use, so the idle lock still locks the vault. While it is
//! locked the last feed is served; after a restart, until the next unlock, the
//! answer is 503, so calendar apps keep the events they have.

use crate::error::ApiResult;
use crate::state::AppState;
use crate::tenancy::{CommandReq, UserDb};
use axum::Json;
use axum::extract::{Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use pennywise_core::calendar::Date;
use pennywise_crypto as crypto;
use pennywise_store::feed::{self, FeedSetting};
use pennywise_store::vault::Vault;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Built feeds by the token's SHA-256 (memory only).
#[derive(Default)]
pub struct Feeds {
    map: Mutex<HashMap<[u8; 32], Built>>,
}

struct Built {
    vault_id: String,
    ics: Arc<String>,
}

impl Feeds {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<[u8; 32], Built>> {
        self.map.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Forget every feed of this vault (turned off, new link, user cleared).
    pub(crate) fn drop_vault(&self, vault_id: &str) {
        self.lock().retain(|_, b| b.vault_id != vault_id);
    }

    fn put(&self, vault_id: &str, hash: [u8; 32], ics: String) {
        let mut m = self.lock();
        m.retain(|_, b| b.vault_id != vault_id);
        m.insert(
            hash,
            Built {
                vault_id: vault_id.to_string(),
                ics: Arc::new(ics),
            },
        );
    }

    fn find(&self, hash: &[u8; 32]) -> Option<(String, Arc<String>)> {
        self.lock()
            .get(hash)
            .map(|b| (b.vault_id.clone(), b.ics.clone()))
    }
}

/// Today in India, and the DTSTAMP (UTC) for now.
fn now() -> Option<(Date, String)> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as i64;
    let today = Date::from_days((secs + 19_800) / 86_400)?;
    let utc = Date::from_days(secs / 86_400)?;
    let t = secs.rem_euclid(86_400);
    let stamp = format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        utc.year(),
        utc.month(),
        utc.day(),
        t / 3600,
        t % 3600 / 60,
        t % 60
    );
    Some((today, stamp))
}

/// The feed of an open vault: its token's hash and the text, or none when off.
fn build(v: &Vault) -> pennywise_store::Result<Option<([u8; 32], String)>> {
    let s = feed::get(&v.main)?;
    let (true, Some(token), Some((today, stamp))) = (s.enabled, s.token, now()) else {
        return Ok(None);
    };
    let cards = pennywise_store::card::cards(&v.main, today)?;
    Ok(Some((
        crypto::sha256(token.as_bytes()),
        feed::ics(&cards, s.amounts, &stamp),
    )))
}

/// Rebuild this vault's feed (at unlock and after a settings change).
pub(crate) fn refresh(st: &AppState, v: &Vault) {
    match build(v) {
        Ok(Some((hash, ics))) => st.inner.feeds.put(&v.id, hash, ics),
        Ok(None) => st.inner.feeds.drop_vault(&v.id),
        Err(e) => tracing::warn!(error = %e, "calendar feed not built"),
    }
}

fn view(s: &FeedSetting) -> Value {
    json!({ "enabled": s.enabled, "token": s.token, "amounts": s.amounts })
}

/// The feed setting, for the settings screen.
pub async fn get(db: UserDb) -> ApiResult<Json<Value>> {
    let s = db.with(|v| Ok(feed::get(&v.main)?)).await?;
    Ok(Json(view(&s)))
}

#[derive(serde::Deserialize)]
pub struct SetReq {
    enabled: Option<bool>,
    amounts: Option<bool>,
    #[serde(default)]
    rotate: bool,
}

/// Turn the feed on or off, show amounts or not, or make a new link.
pub async fn set(db: UserDb, Json(req): Json<SetReq>) -> ApiResult<Json<Value>> {
    let mut s = db.with(|v| Ok(feed::get(&v.main)?)).await?;
    if let Some(e) = req.enabled {
        s.enabled = e;
    }
    if let Some(a) = req.amounts {
        s.amounts = a;
    }
    if req.rotate || (s.enabled && s.token.is_none()) {
        let bytes = crypto::random_bytes::<32>().map_err(|_| crate::error::ApiError::internal())?;
        s.token = Some(crypto::hex_encode(&bytes));
    }
    db.command(CommandReq {
        cmd_id: uuid::Uuid::now_v7().simple().to_string(),
        name: "setting.set".into(),
        args: json!({ "key": feed::KEY, "value": s }),
    })
    .await?;
    db.refresh_feed().await?;
    Ok(Json(view(&s)))
}

#[derive(serde::Deserialize)]
pub struct FeedQ {
    token: Option<String>,
}

/// The `.ics` file. Any token it does not know gets the same 503.
pub async fn ics(State(state): State<AppState>, Query(q): Query<FeedQ>) -> ApiResult<Response> {
    let unavailable = || {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            [(header::RETRY_AFTER, "3600")],
            "The feed is not available now.",
        )
            .into_response()
    };
    let Some(token) = q.token.filter(|t| feed::token_ok(t)) else {
        return Ok(unavailable());
    };
    let hash = crypto::sha256(token.as_bytes());
    let Some((vault_id, cached)) = state.inner.feeds.find(&hash) else {
        return Ok(unavailable());
    };
    // While the vault is open, build it afresh (a new bill, a payment, a new day).
    let fresh = state
        .blocking(move |st| {
            let r = st.inner.registry.peek(&vault_id, build);
            Ok(match r {
                None => Some(cached),
                Some(Ok(Some((h, ics)))) if h == hash => {
                    st.inner.feeds.put(&vault_id, h, ics);
                    st.inner.feeds.find(&hash).map(|(_, t)| t)
                }
                Some(Ok(_)) => {
                    // Turned off or a new link since (an undo, another device).
                    st.inner.feeds.drop_vault(&vault_id);
                    None
                }
                Some(Err(e)) => {
                    tracing::warn!(error = %e, "calendar feed not rebuilt");
                    Some(cached)
                }
            })
        })
        .await?;
    Ok(match fresh {
        Some(text) => (
            [
                (header::CONTENT_TYPE, "text/calendar; charset=utf-8"),
                (
                    header::CONTENT_DISPOSITION,
                    "inline; filename=\"pennywise.ics\"",
                ),
            ],
            text.as_str().to_owned(),
        )
            .into_response(),
        None => unavailable(),
    })
}
