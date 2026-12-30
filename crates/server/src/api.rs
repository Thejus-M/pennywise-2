//! Vault routes: views, commands and the change feed. Every handler takes a
//! [`UserDb`], so it can only ever see the caller's own vault.

use crate::error::ApiResult;
use crate::state::AppState;
use crate::tenancy::{Authed, CommandReq, UserDb};
use axum::Json;
use axum::extract::{Path, Query, State};
use axum::response::sse::{Event, KeepAlive, Sse};
use pennywise_core::calendar::Month;
use pennywise_store::views::{self, TxnFilter};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::convert::Infallible;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

pub async fn settings(db: UserDb) -> ApiResult<Json<Value>> {
    let map: Map<String, Value> = db.settings().await?.into_iter().collect();
    Ok(Json(json!({ "settings": map })))
}

fn month_arg(s: Option<&str>) -> ApiResult<Month> {
    s.and_then(views::parse_month)
        .ok_or_else(|| crate::error::ApiError::invalid("month: use YYYY-MM"))
}

#[derive(Deserialize)]
pub struct MonthQ {
    month: Option<String>,
}

/// Home: this month's totals, accounts, recent payments and the review count. The
/// client names the month (dates are the user's local dates).
pub async fn overview(db: UserDb, Query(q): Query<MonthQ>) -> ApiResult<Json<views::Overview>> {
    Ok(Json(db.overview(month_arg(q.month.as_deref())?).await?))
}

#[derive(Deserialize)]
pub struct InsightsQ {
    month: Option<String>,
    /// The user's local date (YYYY-MM-DD).
    today: Option<String>,
}

/// Insights for a month: spend and its usual pace, month and FY totals,
/// categories against usual, top payees and sources, 90-day balance lines.
pub async fn insights(db: UserDb, Query(q): Query<InsightsQ>) -> ApiResult<Json<Value>> {
    let m = month_arg(q.month.as_deref())?;
    let today = q
        .today
        .as_deref()
        .and_then(pennywise_core::calendar::Date::parse)
        .ok_or_else(|| crate::error::ApiError::invalid("today: use YYYY-MM-DD"))?;
    let (i, lines) = db
        .read(move |v| {
            Ok((
                pennywise_store::insights::insights(&v.main, m, today)?,
                pennywise_store::insights::balance_lines(&v.main, today)?,
            ))
        })
        .await?;
    Ok(Json(json!({ "insights": i, "balances": lines })))
}

/// Accounts, with the health of each one a bank feeds (freshness dot, held
/// lines, the first day the bank's running balance breaks).
pub async fn accounts(db: UserDb) -> ApiResult<Json<Value>> {
    let accounts = db.accounts().await?;
    let health = db.health().await?;
    Ok(Json(json!({ "accounts": accounts, "health": *health })))
}

/// `GET /api/v1/views/accounts/{id}/audit`: the ledger against the bank, day by day.
pub async fn account_audit(db: UserDb, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let v = db
        .read(move |v| pennywise_store::audit::account_audit(&v.main, &id).map_err(Into::into))
        .await?;
    v.map(Json).ok_or_else(crate::error::ApiError::not_found)
}

/// `GET /api/v1/views/duplicates`: the old copies the next import would hide. Writes nothing.
pub async fn duplicates(db: UserDb) -> ApiResult<Json<Value>> {
    let v = db
        // `read` has a transaction open already.
        .with(|v| {
            let tx = v
                .main
                .unchecked_transaction()
                .map_err(pennywise_store::Error::from)?;
            let plan = pennywise_store::refund::twin_plan(&tx)
                .map_err(|e| pennywise_store::Error::Invalid(format!("{e:?}")))?;
            Ok(plan)
        })
        .await?;
    Ok(Json(v))
}

/// `GET /api/v1/views/split_picks`: split payments whose own part ignores the user's pick.
pub async fn split_picks(db: UserDb) -> ApiResult<Json<Value>> {
    let v = db
        .read(|v| pennywise_store::audit::split_picks(&v.main).map_err(Into::into))
        .await?;
    Ok(Json(json!({ "payments": v })))
}

/// Bank lines waiting for the user, each with the payments it could be.
pub async fn held(db: UserDb) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "held": db.held().await? })))
}

pub async fn payees(db: UserDb) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "payees": db.payees().await? })))
}

pub async fn categories(db: UserDb) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "categories": db.categories().await? })))
}

#[derive(Deserialize)]
pub struct TxnQ {
    month: Option<String>,
    account: Option<String>,
    category: Option<String>,
    q: Option<String>,
    review: Option<String>,
    /// `suggested`: only payments with a transfer suggestion.
    transfer: Option<String>,
    /// `open`: suggested refunds and purchases waiting for one.
    refund: Option<String>,
    /// `1`: only likely copies of another payment.
    dup: Option<String>,
    /// `<booked_on>,<id>` of the last row already shown.
    before: Option<String>,
    limit: Option<u32>,
    /// Days from and to, `YYYY-MM-DD`.
    from: Option<String>,
    to: Option<String>,
    /// Sizes as typed: `500`, `3,200`, `2k`, `1.5l`.
    min: Option<String>,
    max: Option<String>,
    /// `in` or `out`.
    dir: Option<String>,
}

pub async fn txns(db: UserDb, Query(q): Query<TxnQ>) -> ApiResult<Json<Value>> {
    let bad = |m: &str| crate::error::ApiError::invalid(m.to_string());
    if q.q.as_deref().is_some_and(|s| s.len() > 200) {
        return Err(bad("search: at most 200 characters"));
    }
    let f = TxnFilter {
        month: match q.month.as_deref().filter(|m| !m.is_empty()) {
            Some(m) => Some(views::parse_month(m).ok_or_else(|| bad("month: use YYYY-MM"))?),
            None => None,
        },
        account_id: q.account.filter(|s| !s.is_empty()),
        category_id: q.category.filter(|s| !s.is_empty()),
        q: q.q,
        to_review: matches!(q.review.as_deref(), Some("1" | "true")),
        transfer_suggested: q.transfer.as_deref() == Some("suggested"),
        refund_open: q.refund.as_deref() == Some("open"),
        duplicates: matches!(q.dup.as_deref(), Some("1" | "true")),
        before: match q.before.as_deref().filter(|s| !s.is_empty()) {
            Some(b) => {
                let (d, id) = b
                    .split_once(',')
                    .ok_or_else(|| bad("before: <date>,<id>"))?;
                Some((d.to_string(), id.to_string()))
            }
            None => None,
        },
        limit: q.limit,
        from: match q.from.as_deref().filter(|s| !s.is_empty()) {
            Some(d) => Some(
                pennywise_core::calendar::Date::parse(d)
                    .ok_or_else(|| bad("from: use YYYY-MM-DD"))?
                    .to_string(),
            ),
            None => None,
        },
        to: match q.to.as_deref().filter(|s| !s.is_empty()) {
            Some(d) => Some(
                pennywise_core::calendar::Date::parse(d)
                    .ok_or_else(|| bad("to: use YYYY-MM-DD"))?
                    .to_string(),
            ),
            None => None,
        },
        min_minor: match q.min.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(s) => Some(
                pennywise_core::money::parse_typed(s)
                    .map_err(|_| bad("smallest amount: write it like 500, 3,200 or 2k"))?
                    .abs(),
            ),
            None => None,
        },
        max_minor: match q.max.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(s) => Some(
                pennywise_core::money::parse_typed(s)
                    .map_err(|_| bad("largest amount: write it like 500, 3,200 or 2k"))?
                    .abs(),
            ),
            None => None,
        },
        dir: q.dir.filter(|d| d == "in" || d == "out"),
    };
    Ok(Json(json!({ "txns": *db.txns(f).await? })))
}

pub async fn txn(db: UserDb, Path(id): Path<String>) -> ApiResult<Json<views::TxnDetail>> {
    if id.len() > 64 {
        return Err(crate::error::ApiError::not_found());
    }
    db.txn(id)
        .await?
        .map(Json)
        .ok_or_else(crate::error::ApiError::not_found)
}

pub async fn month(db: UserDb, Path(m): Path<String>) -> ApiResult<Json<views::MonthView>> {
    Ok(Json(db.month(month_arg(Some(&m))?).await?))
}

pub async fn command(
    State(state): State<AppState>,
    db: UserDb,
    Json(req): Json<CommandReq>,
) -> ApiResult<Json<Value>> {
    // A note says what the money was for: the local model reads it.
    let noted = (req.name == "txn.note")
        .then(|| {
            let note = req.args["note"].as_str()?.trim();
            let id = req.args["id"].as_str()?;
            (!note.is_empty()).then(|| id.to_string())
        })
        .flatten();
    let out = db.command(req).await?;
    if let Some(id) = noted {
        crate::guess::note_changed(state, db, id).await;
    } else {
        crate::guess::look_again(&state, &db);
    }
    Ok(Json(out))
}

/// Server-sent events: only sequence numbers, never row content. The client
/// refetches the views it shows.
pub async fn changes(
    State(state): State<AppState>,
    db: UserDb,
) -> ApiResult<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    let rx = state.subscribe(db.vault_id());
    let first = db.last_seq().await?;
    let stream = tokio_stream::once(first)
        .chain(BroadcastStream::new(rx).filter_map(|r| r.ok()))
        .map(|seq| Ok(Event::default().event("seq").data(seq.to_string())));
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

// ------------------------------------------------------------------ banks

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BankLogin {
    bank: Option<String>,
    label: Option<String>,
    username: Option<String>,
    password: Option<String>,
    /// SBI's security answers by question id; "" forgets one.
    answers: Option<serde_json::Map<String, Value>>,
    /// Take the OTP from this PC's clipboard (a new bank; default on).
    otp_clipboard: Option<bool>,
}

/// SBI's ten security questions (fetchers/src/pwfetch/banks/sbi/secq.py).
pub const SBI_QUESTIONS: [&str; 10] = [
    "pet",
    "car",
    "teacher",
    "friend",
    "hospital",
    "book",
    "school",
    "vacation",
    "restaurant",
    "maiden",
];

fn check_answers(b: &BankLogin, bank: &str) -> ApiResult<Option<Value>> {
    let Some(a) = &b.answers else { return Ok(None) };
    if bank != "sbi" && !a.is_empty() {
        return Err(crate::error::ApiError::invalid(
            "only SBI has security answers",
        ));
    }
    for (k, v) in a {
        let ok = SBI_QUESTIONS.contains(&k.as_str())
            && v.as_str().is_some_and(|t| t.trim().len() <= 100);
        if !ok {
            return Err(crate::error::ApiError::invalid(
                "security answers: a known question, at most 100 characters",
            ));
        }
    }
    let trimmed: serde_json::Map<String, Value> = a
        .iter()
        .map(|(k, v)| (k.clone(), json!(v.as_str().unwrap_or("").trim())))
        .collect();
    Ok(Some(Value::Object(trimmed)))
}

fn check_login(b: &BankLogin) -> ApiResult<Value> {
    let (u, p) = (
        b.username.as_deref().unwrap_or("").trim(),
        b.password.as_deref().unwrap_or(""),
    );
    if u.is_empty() || u.len() > 100 || p.is_empty() || p.len() > 100 {
        return Err(crate::error::ApiError::invalid(
            "user id and password: 1-100 characters each",
        ));
    }
    Ok(json!({ "username": u, "password": p }))
}

/// A bank that logs in by QR code (or, for INDmoney, by its own sign-in
/// page) keeps no user id or password.
fn no_login(b: &BankLogin, bank: &str) -> ApiResult<Value> {
    if b.username.is_some() || b.password.is_some() {
        return Err(crate::error::ApiError::invalid(format!(
            "{} keeps no user id or password",
            pennywise_store::bank::bank_name(bank)
        )));
    }
    Ok(json!({}))
}

/// Add a bank. A bank that needs a login gets it saved in the vault's blobs.db.
pub async fn bank_add(db: UserDb, Json(b): Json<BankLogin>) -> ApiResult<Json<Value>> {
    let bank = b.bank.clone().unwrap_or_else(|| "sbi".into());
    if !pennywise_store::bank::BANKS.contains(&bank.as_str()) {
        return Err(crate::error::ApiError::invalid(
            "bank: one of sbi, hdfc, icici, axis or indmoney",
        ));
    }
    let secret = if pennywise_store::bank::needs_login(&bank) {
        let mut s = check_login(&b)?;
        if let Some(a) = check_answers(&b, &bank)? {
            let kept: serde_json::Map<String, Value> = a
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(_, v)| v.as_str() != Some(""))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            s["answers"] = Value::Object(kept);
        }
        if let Some(on) = b.otp_clipboard {
            s[pennywise_store::bank::OTP_CLIPBOARD] = json!(on);
        }
        s
    } else {
        no_login(&b, &bank)?
    };
    let args = json!({ "bank": bank, "label": b.label });
    let id = db.bank_add(args, secret).await?;
    Ok(Json(json!({ "id": id })))
}

/// Replace a bank's saved login.
pub async fn bank_login(
    db: UserDb,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult<Json<Value>> {
    // Another user's bank id is 404 whatever the body holds.
    let bank = db.bank_of(id.clone()).await?;
    if !pennywise_store::bank::takes_login(&bank) {
        return Err(crate::error::ApiError::invalid(format!(
            "{} keeps no user id or password",
            pennywise_store::bank::bank_name(&bank)
        )));
    }
    let b: BankLogin = serde_json::from_value(body)
        .map_err(|_| crate::error::ApiError::invalid("send the user id and password"))?;
    let mut secret = check_login(&b)?;
    if let Some(a) = check_answers(&b, &bank)? {
        secret["answers"] = a;
    }
    db.bank_login(id, secret).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BankOptions {
    otp_clipboard: Option<bool>,
}

/// What Pennywise does for this bank, apart from its login.
pub async fn bank_options(
    db: UserDb,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult<Json<Value>> {
    let bank = db.bank_of(id.clone()).await?;
    if !pennywise_store::bank::needs_login(&bank) {
        return Err(crate::error::ApiError::invalid("this bank sends no OTP"));
    }
    let o: BankOptions = serde_json::from_value(body)
        .map_err(|_| crate::error::ApiError::invalid("otp_clipboard: true or false"))?;
    use pennywise_store::bank::OTP_CLIPBOARD;
    let mut out = json!({});
    for (key, set) in [(OTP_CLIPBOARD, o.otp_clipboard)] {
        if set.is_some() {
            out[key] = json!(db.bank_flag(id.clone(), key, set).await?);
        }
    }
    Ok(Json(out))
}

/// Payments copied once from Pennywise 1 (the owner's account only).
pub async fn bank_legacy_lines(
    State(st): State<AppState>,
    auth: Authed,
    db: UserDb,
    Path(id): Path<String>,
    body: axum::body::Body,
) -> ApiResult<Json<Value>> {
    let owner = std::env::var("PW_IMPORT_USER").unwrap_or_else(|_| "admin".into());
    if !auth.session.username.eq_ignore_ascii_case(&owner) {
        return Err(crate::error::ApiError::not_found());
    }
    let bytes = axum::body::to_bytes(body, 8 * 1024 * 1024)
        .await
        .map_err(|_| crate::error::ApiError::invalid("the list is larger than 8 MB"))?;
    db.bank_of(id.clone()).await?;
    let lines = serde_json::from_slice(&bytes)
        .map_err(|_| crate::error::ApiError::invalid("send cmd_id, accounts and lines"))?;
    Ok(Json(
        crate::jobs::save_legacy_lines(&st, db, id, lines).await?,
    ))
}

/// Remove a bank and forget its login. Its accounts and payments stay.
pub async fn bank_remove(
    State(st): State<AppState>,
    db: UserDb,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    db.bank_remove(id.clone()).await?;
    crate::jobs::drop_bank(&st, &db, &id);
    Ok(Json(json!({ "ok": true })))
}

/// `GET /api/v1/banks/{id}/log/{seq}/lines`: every payment that this fetch brought, new or saved before.
pub async fn bank_lines(
    db: UserDb,
    Path((id, seq)): Path<(String, i64)>,
) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "lines": db.bank_lines(id, seq).await? })))
}

/// `GET /api/v1/banks/{id}/log`: the last fetches of the bank (steps, and per
/// account what was read, saved, matched or held), newest first.
pub async fn bank_log(db: UserDb, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    Ok(Json(json!({ "logs": db.bank_log(id).await? })))
}

pub async fn banks(State(st): State<AppState>, who: Authed, db: UserDb) -> ApiResult<Json<Value>> {
    let clipboard = is_admin(&who)
        && !st.cfg().clipboard.is_empty()
        && crate::tune::mine(&db).await?.on("otp_clipboard");
    let job = crate::jobs::current(&st, &db);
    let mut banks =
        serde_json::to_value(db.banks().await?).map_err(|_| crate::error::ApiError::internal())?;
    for b in banks.as_array_mut().into_iter().flatten() {
        if b["bank"] == "sbi"
            && let Some(id) = b["id"].as_str()
        {
            b["answers_saved"] = json!(db.bank_answer_ids(id.to_string()).await?);
        }
        // Only the owner of this PC is offered its clipboard.
        if clipboard
            && pennywise_store::bank::needs_login(b["bank"].as_str().unwrap_or_default())
            && let Some(id) = b["id"].as_str()
        {
            let key = pennywise_store::bank::OTP_CLIPBOARD;
            b[key] = json!(db.bank_flag(id.to_string(), key, None).await?);
        }
    }
    Ok(Json(
        json!({ "banks": banks, "job": job, "jobs": crate::jobs::all(&st, &db), "clipboard": clipboard }),
    ))
}

fn is_admin(who: &Authed) -> bool {
    who.session.role == pennywise_store::system::Role::Admin
}

#[derive(Deserialize)]
pub struct FetchQuery {
    full: Option<bool>,
}

pub async fn bank_fetch(
    State(st): State<AppState>,
    who: Authed,
    db: UserDb,
    Path(id): Path<String>,
    Query(q): Query<FetchQuery>,
) -> ApiResult<Json<Value>> {
    let job = crate::jobs::start(&st, db, id, q.full.unwrap_or(false), is_admin(&who)).await?;
    Ok(Json(json!({ "job": job })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FetchMany {
    ids: Vec<String>,
    #[serde(default)]
    full: bool,
}

/// Several banks at once, their logins too (crate::jobs). A bank that cannot start never stops the others.
pub async fn banks_fetch(
    State(st): State<AppState>,
    who: Authed,
    db: UserDb,
    Json(b): Json<FetchMany>,
) -> ApiResult<Json<Value>> {
    if b.ids.is_empty() || b.ids.len() > 20 {
        return Err(crate::error::ApiError::invalid("ids: 1-20 banks"));
    }
    let admin = is_admin(&who);
    let mut not_started = Vec::new();
    for id in b.ids {
        if let Err(e) = crate::jobs::start(&st, db.clone(), id.clone(), b.full, admin).await {
            not_started.push(json!({ "id": id, "code": e.code, "message": e.message }));
        }
    }
    Ok(Json(
        json!({ "jobs": crate::jobs::all(&st, &db), "not_started": not_started }),
    ))
}

fn picture(jpeg: Vec<u8>) -> axum::response::Response {
    use axum::response::IntoResponse;
    (
        [
            (axum::http::header::CONTENT_TYPE, "image/jpeg"),
            (axum::http::header::CACHE_CONTROL, "no-store"),
        ],
        jpeg,
    )
        .into_response()
}

/// A picture of the bank's page from a kept fetch (JPEG, never cached).
pub async fn bank_photo(
    db: UserDb,
    Path((id, seq, n)): Path<(String, i64, i64)>,
) -> ApiResult<axum::response::Response> {
    Ok(picture(db.bank_photo(id, seq, n).await?))
}

/// The latest picture of the bank's page during a fetch (JPEG, never cached).
/// `id`: a job, or `current` when there is only one.
pub async fn job_screen(
    State(st): State<AppState>,
    db: UserDb,
    Path(id): Path<String>,
) -> ApiResult<axum::response::Response> {
    let jpeg = crate::jobs::screen(&st, &db, &id).ok_or_else(crate::error::ApiError::not_found)?;
    Ok(picture(jpeg))
}

/// `jobs`: the last fetch of each bank, in the order they started. `job`: the
/// one that runs now, else the last one.
pub async fn job(State(st): State<AppState>, db: UserDb) -> ApiResult<Json<Value>> {
    Ok(Json(json!({
        "job": crate::jobs::current(&st, &db), "jobs": crate::jobs::all(&st, &db)
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    /// Empty is refused, after the job is known to be the user's own.
    #[serde(default)]
    value: String,
    /// The number of the question it answers (`asks` of the job).
    asks: Option<u64>,
}

pub async fn job_answer(
    State(st): State<AppState>,
    db: UserDb,
    Path(id): Path<String>,
    Json(a): Json<Answer>,
) -> ApiResult<Json<Value>> {
    Ok(Json(
        json!({ "job": crate::jobs::answer(&st, &db, &id, a.value, a.asks).await? }),
    ))
}

/// `id`: a job, `current` when there is only one, or `all`.
pub async fn job_cancel(
    State(st): State<AppState>,
    db: UserDb,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    crate::jobs::cancel(&st, &db, &id).await?;
    Ok(Json(json!({
        "job": crate::jobs::current(&st, &db), "jobs": crate::jobs::all(&st, &db)
    })))
}

/// People I split with, what each owes, and their parts.
pub async fn people(db: UserDb) -> ApiResult<Json<Value>> {
    let lists = db
        .read_kept("people", |v| {
            Ok((
                pennywise_store::split::people(&v.main)?,
                pennywise_store::views::contacts(&v.main)?,
            ))
        })
        .await?;
    let (p, contacts) = &*lists;
    Ok(Json(json!({ "people": p, "contacts": contacts })))
}

#[derive(Deserialize)]
pub struct TodayQ {
    today: Option<String>,
}

/// Recurring payments with their state, and series found in the bank lines.
pub async fn recurring(db: UserDb, Query(q): Query<TodayQ>) -> ApiResult<Json<Value>> {
    let today = q
        .today
        .as_deref()
        .and_then(pennywise_core::calendar::Date::parse)
        .ok_or_else(|| crate::error::ApiError::invalid("today: use YYYY-MM-DD"))?;
    let (s, g) = db
        .read(move |v| {
            Ok((
                pennywise_store::recurring::series(&v.main, today)?,
                pennywise_store::recurring::suggestions(&v.main, today)?,
            ))
        })
        .await?;
    Ok(Json(json!({ "series": s, "suggestions": g })))
}

/// Credit cards with their bills, payments found and state.
pub async fn cards(db: UserDb, Query(q): Query<TodayQ>) -> ApiResult<Json<Value>> {
    let today = q
        .today
        .as_deref()
        .and_then(pennywise_core::calendar::Date::parse)
        .ok_or_else(|| crate::error::ApiError::invalid("today: use YYYY-MM-DD"))?;
    let c = db
        .read(move |v| Ok(pennywise_store::card::cards(&v.main, today)?))
        .await?;
    Ok(Json(json!({ "cards": c })))
}

/// Step 18: safe to spend, forecast, savings rate, emergency fund, leaks, FY.
pub async fn plan(db: UserDb, Query(q): Query<TodayQ>) -> ApiResult<Json<Value>> {
    let today = q
        .today
        .as_deref()
        .and_then(pennywise_core::calendar::Date::parse)
        .ok_or_else(|| crate::error::ApiError::invalid("today: use YYYY-MM-DD"))?;
    let p = db
        .read(move |v| Ok(pennywise_store::plan::plan(&v.main, today)?))
        .await?;
    Ok(Json(json!({ "plan": p })))
}

/// Step 19: net worth, the FY tax estimate (old and new regime) and tips.
pub async fn wealth(db: UserDb, Query(q): Query<TodayQ>) -> ApiResult<Json<Value>> {
    let today = q
        .today
        .as_deref()
        .and_then(pennywise_core::calendar::Date::parse)
        .ok_or_else(|| crate::error::ApiError::invalid("today: use YYYY-MM-DD"))?;
    let w = db
        .read(move |v| Ok(pennywise_store::wealth::wealth(&v.main, today)?))
        .await?;
    Ok(Json(json!({ "wealth": w })))
}

/// `GET /api/v1/views/goods`: items from the bills with their price history.
pub async fn goods(db: UserDb) -> ApiResult<Json<Value>> {
    let g = db
        .read(|v| Ok(pennywise_store::goods::list(&v.main)?))
        .await?;
    Ok(Json(json!({ "goods": g })))
}

/// `GET /api/v1/views/rules`: the user's custom rules in order, with how many payments each decides.
pub async fn rules(db: UserDb) -> ApiResult<Json<Value>> {
    let r = db
        .read(|v| Ok(pennywise_store::rule::list(&v.main)?))
        .await?;
    Ok(Json(json!({ "rules": r })))
}

/// `GET /api/v1/views/rules/why/{id}`: the rules that nearly fit a payment with no category.
pub async fn rules_why(db: UserDb, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let near = db
        .read(move |v| Ok(pennywise_store::rule::why_not(&v.main, &id)?))
        .await?
        .ok_or_else(crate::error::ApiError::not_found)?;
    Ok(Json(json!({ "near": near })))
}

/// `POST /api/v1/views/rules/preview`: what a draft rule would match. Reads only.
pub async fn rules_preview(
    db: UserDb,
    Json(rule): Json<pennywise_core::rule::Rule>,
) -> ApiResult<Json<Value>> {
    let p = db
        .with(move |v| {
            pennywise_store::rule::preview(&v.main, &rule)
                .map_err(|e| crate::error::ApiError::invalid(e.to_string()))
        })
        .await?;
    Ok(Json(json!(p)))
}

#[derive(Deserialize)]
pub struct ActivityQ {
    before: Option<i64>,
    limit: Option<usize>,
    txn: Option<String>,
    kind: Option<String>,
    find: Option<String>,
    /// Only this change, with all its payments and elements.
    cmd: Option<String>,
}

/// `GET /api/v1/views/activity[?before=<seq>&limit=50&txn=<id>|cmd=<id>]`: every saved change to
/// payments, newest first, in words. Read from the command log and history, which are
/// never deleted.
pub async fn activity(db: UserDb, Query(q): Query<ActivityQ>) -> ApiResult<Json<Value>> {
    let entries: std::sync::Arc<Vec<_>> = if let Some(id) = q.cmd {
        db.read(move |v| Ok(pennywise_store::activity::one(&v.main, &id)?))
            .await?
            .into_iter()
            .collect::<Vec<_>>()
            .into()
    } else {
        // Kept until something changes: the page asks again at each visit and each filter.
        let key = format!(
            "activity {:?}",
            (q.before, q.limit, &q.txn, &q.kind, &q.find)
        );
        let plain = q.txn.is_none() && q.find.is_none() && q.before.is_none();
        let list = move |v: &pennywise_store::vault::Vault| {
            Ok(pennywise_store::activity::list(
                &v.main,
                q.before,
                q.limit.unwrap_or(50),
                q.txn.as_deref(),
                q.kind.as_deref().unwrap_or("all"),
                q.find.as_deref(),
            )?)
        };
        // Not a search or an older page: they would push the kept lists of the other pages out.
        if plain {
            db.read_kept(key, list).await?
        } else {
            db.read(list).await?.into()
        }
    };
    Ok(Json(json!({ "entries": *entries })))
}

/// `GET /api/v1/views/trips[?today=YYYY-MM-DD]`: trips with their payments, and
/// with `today` where each one stands (days left, budget left per day).
pub async fn trips(db: UserDb, Query(q): Query<TodayQ>) -> ApiResult<Json<Value>> {
    let today = match q.today.as_deref() {
        None => None,
        Some(s) => Some(
            pennywise_core::calendar::Date::parse(s)
                .ok_or_else(|| crate::error::ApiError::invalid("today: use YYYY-MM-DD"))?,
        ),
    };
    let (t, never) = db
        .read(move |v| Ok(pennywise_store::trip::list_on(&v.main, today)?))
        .await?;
    Ok(Json(json!({ "trips": t, "never": never })))
}

#[derive(Deserialize)]
pub struct EnvMonthQ {
    pub month: Option<String>,
}

/// `GET /api/v1/views/envelopes?month=YYYY-MM`: the money plan of a month.
pub async fn envelopes(db: UserDb, Query(q): Query<EnvMonthQ>) -> ApiResult<Json<Value>> {
    let month = q
        .month
        .filter(|m| {
            m.len() == 7 && pennywise_core::calendar::Date::parse(&format!("{m}-01")).is_some()
        })
        .ok_or_else(|| crate::error::ApiError::invalid("month: use YYYY-MM"))?;
    let p = db
        .read(move |v| Ok(pennywise_store::envelope::view(&v.main, &month)?))
        .await?;
    Ok(Json(json!(p)))
}

/// `GET /api/v1/push/key`: the public key a phone needs to ask for reminders.
pub async fn push_key(
    State(st): State<AppState>,
    _a: crate::tenancy::Authed,
) -> ApiResult<Json<Value>> {
    let k = tokio::task::spawn_blocking(move || crate::remind::public_key(&st))
        .await
        .ok()
        .flatten()
        .ok_or_else(|| crate::error::ApiError::invalid("push is not ready on this server"))?;
    Ok(Json(json!({ "key": k })))
}

#[derive(serde::Deserialize)]
pub struct PushSub {
    sub: Value,
    /// false: this phone wants no more reminders.
    #[serde(default = "yes")]
    on: bool,
}
fn yes() -> bool {
    true
}

/// `POST /api/v1/push/subscribe`: this phone gets the reminders (or no more).
pub async fn push_subscribe(
    State(st): State<AppState>,
    db: UserDb,
    Json(p): Json<PushSub>,
) -> ApiResult<Json<Value>> {
    let endpoint = p.sub["endpoint"].as_str().unwrap_or("").to_string();
    if !endpoint.starts_with("https://") || endpoint.len() > 1000 || p.sub.to_string().len() > 4000
    {
        return Err(crate::error::ApiError::invalid("not a push subscription"));
    }
    let id = db.vault_id().to_string();
    let mut f = crate::remind::load(&st, &id);
    f.subs
        .retain(|s| s["endpoint"].as_str() != Some(endpoint.as_str()));
    if p.on {
        f.subs.push(p.sub);
    }
    crate::remind::save(&st, &id, &f);
    Ok(Json(json!({ "phones": f.subs.len() })))
}

/// `POST /api/v1/push/test`: one reminder now, to see that it comes.
#[derive(serde::Deserialize, Default)]
pub struct PushTest {
    /// The push endpoint of the device that asked: the test goes there only. None: this computer.
    #[serde(default)]
    endpoint: Option<String>,
}

pub async fn push_test(
    State(st): State<AppState>,
    db: UserDb,
    Json(p): Json<PushTest>,
) -> ApiResult<Json<Value>> {
    let id = db.vault_id().to_string();
    let mut f = crate::remind::load(&st, &id);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let d = crate::remind::Due {
        at: now,
        tag: format!("test:{now}"),
        text: "Pennywise reminders work on this device.".into(),
    };
    // At once, not at the next round of the sender.
    tokio::task::spawn_blocking(move || {
        crate::remind::send_to(&st, &mut f, &d, Some(p.endpoint.as_deref().unwrap_or("")));
        f.sent.push(d.tag);
        crate::remind::save(&st, &id, &f);
    });
    Ok(Json(json!({ "ok": true })))
}
