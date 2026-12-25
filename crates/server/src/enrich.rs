//! Enrich: carry hand-made details (categories, names, notes, splits, bills)
//! from older apps onto payments that are already in the vault.
//!
//! - Update only: no route here can add a payment. `match` only reads, and
//!   `command` accepts a fixed list of update commands (never `txn.create`).
//! - Each user changes only their own vault (the session's vault).

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::tenancy::{CommandReq, UserDb};
use axum::Json;
use axum::extract::State;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatchReq {
    /// Lower-case bank as in the account's institution: sbi, hdfc, axis, icici.
    bank: String,
    /// savings or credit_card.
    kind: String,
    last4: Option<String>,
    /// YYYY-MM-DD.
    date: String,
    /// Signed paise: negative is money out.
    amount_minor: i64,
    /// Days either side of `date` (default 3, at most 7).
    days: Option<i64>,
}

/// `POST /api/v1/enrich/match`: the payments that may be this old row (same
/// account, same amount, date within a few days), nearest date first, with
/// what they hold now. Reads only.
pub async fn find(db: UserDb, Json(q): Json<MatchReq>) -> ApiResult<Json<Value>> {
    let days = q.days.unwrap_or(3).clamp(0, 7);
    if !matches!(q.kind.as_str(), "savings" | "credit_card") {
        return Err(ApiError::invalid("kind: savings or credit_card"));
    }
    let rows = db
        .with(move |v| {
            Ok(pennywise_store::enrich::find(
                &v.main,
                &q.bank,
                &q.kind,
                q.last4.as_deref(),
                &q.date,
                q.amount_minor,
                days,
            )?)
        })
        .await?;
    Ok(Json(json!({ "matches": rows })))
}

/// The largest import command: a bill's content with its item photos.
const MAX_CMD: usize = 8 * 1024 * 1024;

/// `POST /api/v1/enrich/command`: one update command from the allowed list.
/// The body is read here (not by `Json`), so it may pass the app's 64 KB
/// limit: a bill's items can carry small photos.
pub async fn command(
    State(st): State<AppState>,
    db: UserDb,
    body: axum::body::Body,
) -> ApiResult<Json<Value>> {
    let bytes = axum::body::to_bytes(body, MAX_CMD)
        .await
        .map_err(|_| ApiError::invalid("the command is larger than 8 MB"))?;
    let req: CommandReq = serde_json::from_slice(&bytes)
        .map_err(|_| ApiError::invalid("the command is not valid JSON"))?;
    if !pennywise_store::cmd::ENRICH_COMMANDS.contains(&req.name.as_str()) {
        return Err(ApiError::forbidden(
            "not_allowed",
            "an import may only change details of payments that exist",
        ));
    }
    let brought = (req.name == "bill.read")
        .then(|| req.args["id"].as_str().map(str::to_string))
        .flatten();
    let out = db
        .command_as(req, pennywise_store::cmd::Command::parse_enrich)
        .await?;
    if let Some(id) = brought {
        crate::bills::brought(st, db, id);
    }
    Ok(Json(out))
}
