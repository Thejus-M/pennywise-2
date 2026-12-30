//! Login, unlock, logout, signup, recovery, password change and TOTP.
//!
//! Argon2 runs only inside [`verify`] and the `prepare_*` calls: off the runtime,
//! behind the two-permit semaphore, and never while `system.db` is locked.

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::tenancy::{Authed, cookie};
use crate::totp;
use axum::extract::{FromRequestParts, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use axum::{Json, http::request::Parts};
use pennywise_crypto::{RecoveryCode, SlotKind};
use pennywise_store::system::{
    self, Role, SESSION_DAYS, System, Unlocked, check_password, prepare_password, prepare_recovery,
    prepare_user,
};
use serde::Deserialize;
use serde_json::json;
use zeroize::Zeroizing;

// ---------------------------------------------------------------- helpers

/// Check a secret against a slot. Unknown users, wrong secrets, locked and
/// disabled accounts all give the same error after the same work.
async fn verify(
    state: &AppState,
    username: String,
    kind: SlotKind,
    secret: Zeroizing<Vec<u8>>,
) -> ApiResult<Unlocked> {
    let _permit = state.kdf_permit().await?;
    state
        .blocking(move |st| {
            let attempt = st.system(|s| s.begin_unlock(&username, kind))?;
            let derived = attempt.derive(&secret)?;
            Ok(st.system(|s| s.finish_unlock(attempt, derived))?)
        })
        .await
}

/// The second factor, if the user turned TOTP on. A TOTP code is used once; a
/// backup code is used once. A wrong code counts as a failed login.
fn second_factor(sys: &mut System, user_id: &str, code: Option<&str>) -> ApiResult<()> {
    if !sys.totp_enabled(user_id)? {
        return Ok(());
    }
    let code = code
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .ok_or_else(ApiError::totp_required)?;
    if let Some(seed) = sys.totp_seed(user_id)? {
        if let Some(step) = totp::check(&seed.seed, code, totp::now()) {
            if sys.totp_use_step(user_id, step as i64)? {
                return Ok(());
            }
        } else if sys.totp_use_backup(user_id, &totp::backup_hash(code))? {
            return Ok(());
        }
    }
    sys.record_failure(user_id)?;
    Err(ApiError::auth_failed())
}

fn session_cookie(state: &AppState, token: &str) -> HeaderValue {
    let secure = if state.cfg().secure_cookies {
        "; Secure"
    } else {
        ""
    };
    let v = format!(
        "{}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{secure}",
        state.cfg().cookie_name(),
        SESSION_DAYS * 86_400
    );
    HeaderValue::from_str(&v).unwrap_or_else(|_| HeaderValue::from_static(""))
}

fn clear_cookie(state: &AppState) -> HeaderValue {
    let secure = if state.cfg().secure_cookies {
        "; Secure"
    } else {
        ""
    };
    let v = format!(
        "{}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0{secure}",
        state.cfg().cookie_name()
    );
    HeaderValue::from_str(&v).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// The cookie token the request carried, if any (to revoke it on a new login).
pub struct OldToken(Option<String>);

impl FromRequestParts<AppState> for OldToken {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> ApiResult<Self> {
        Ok(OldToken(cookie(parts, state.cfg().cookie_name())))
    }
}

/// Open the vault, start a fresh session, revoke the old one, set the cookie.
async fn start_session(
    state: &AppState,
    who: Unlocked,
    old: Option<String>,
    mut body: serde_json::Value,
) -> ApiResult<Response> {
    let (token, csrf) = state
        .blocking(move |st| {
            crate::tenancy::unlock(st, &who)?;
            st.system(|s| -> ApiResult<(String, String)> {
                s.login_succeeded(&who)?;
                if let Some(old) = old {
                    s.revoke_session(&old)?;
                }
                Ok(s.create_session(&who.user_id)?)
            })
        })
        .await?;
    body["csrf"] = json!(csrf);
    if let Some(u) = body["username"].as_str() {
        crate::widget_import::after_unlock(state, u, &token, &csrf);
    }
    let mut headers = HeaderMap::new();
    headers.insert(header::SET_COOKIE, session_cookie(state, &token));
    Ok((headers, Json(body)).into_response())
}

// ---------------------------------------------------------------- routes

#[derive(Deserialize)]
pub struct LoginReq {
    username: String,
    password: Zeroizing<String>,
    #[serde(default)]
    totp: Option<String>,
}

pub async fn login(
    State(state): State<AppState>,
    old: OldToken,
    Json(req): Json<LoginReq>,
) -> ApiResult<Response> {
    let who = verify(
        &state,
        req.username.clone(),
        SlotKind::Password,
        Zeroizing::new(req.password.as_bytes().to_vec()),
    )
    .await?;
    let uid = who.user_id.clone();
    let code = req.totp.clone();
    state
        .blocking(move |st| st.system(|s| second_factor(s, &uid, code.as_deref())))
        .await?;
    let body =
        json!({ "username": req.username.trim().to_ascii_lowercase(), "role": who.role.as_str() });
    start_session(&state, who, old.0, body).await
}

#[derive(Deserialize)]
pub struct UnlockReq {
    password: Zeroizing<String>,
}

/// Unlock the vault for an existing session (after a restart or idle lock).
/// `GET /api/v1/auth/demo`: the demo login, when the server offers one (R14).
/// The password is public on purpose: the vault holds made-up data only.
pub async fn demo(State(state): State<AppState>) -> Json<serde_json::Value> {
    // The login page asks this first.
    state.expect_a_login();
    // Offered only once the demo vault is filled (it is built after the server starts listening).
    if state.cfg().demo && state.demo_ready() {
        Json(json!({
            "enabled": true,
            "username": pennywise_store::system::DEMO_USER,
            "password": pennywise_store::system::DEMO_PASSWORD,
        }))
    } else {
        Json(json!({ "enabled": false }))
    }
}

pub async fn unlock(
    State(state): State<AppState>,
    a: Authed,
    Json(req): Json<UnlockReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let who = verify(
        &state,
        a.session.username.clone(),
        SlotKind::Password,
        Zeroizing::new(req.password.as_bytes().to_vec()),
    )
    .await?;
    if who.user_id != a.session.user_id {
        return Err(ApiError::auth_failed());
    }
    state
        .blocking(move |st| {
            crate::tenancy::unlock(st, &who)?;
            st.system(|s| Ok(s.login_succeeded(&who)?))
        })
        .await?;
    state.not_away(&a.token);
    crate::widget_import::after_unlock(&state, &a.session.username, &a.token, &a.session.csrf);
    Ok(Json(json!({ "unlocked": true })))
}

pub async fn logout(State(state): State<AppState>, a: Authed) -> ApiResult<Response> {
    let vault_id = a.session.vault_id.clone();
    state
        .blocking(move |st| {
            st.system(|s| s.revoke_session(&a.token))?;
            st.not_away(&a.token);
            // The PC in use stays open when the phone logs out.
            let elsewhere = st.system(|s| -> ApiResult<bool> {
                Ok(s.used_elsewhere(&a.session.user_id, &a.token, &st.all_away())?)
            })?;
            if !elsewhere {
                st.inner.registry.lock_vault(&vault_id);
            }
            Ok(())
        })
        .await?;
    let mut headers = HeaderMap::new();
    headers.insert(header::SET_COOKIE, clear_cookie(&state));
    Ok((headers, Json(json!({ "ok": true }))).into_response())
}

#[derive(Deserialize)]
pub struct AwayReq {
    /// Seconds until this session is locked; none: the user is back in time.
    #[serde(default)]
    after: Option<u64>,
}

/// The user left the page (or came back). Only this browser's session locks.
pub async fn away(
    State(state): State<AppState>,
    a: Authed,
    Json(req): Json<AwayReq>,
) -> Json<serde_json::Value> {
    let after = req
        .after
        .map(|s| std::time::Duration::from_secs(s.min(86_400)));
    state.away(&a.token, after);
    Json(json!({ "locked": state.is_away(&a.token) }))
}

#[derive(Deserialize)]
pub struct TroubleReq {
    step: String,
    name: String,
}

/// The name of a browser error (`NotAllowedError`), for the log: a phone has no console.
/// Letters only, so nothing of the user can be in it.
pub async fn trouble(
    _a: Authed,
    Json(req): Json<TroubleReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let ok = |s: &str| {
        (1..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic() || b == b' ')
    };
    // A fault of the page itself: its message, with no digit, so no amount, date or number.
    let fault = |s: &str| {
        (1..=160).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphabetic() || b" #'\"().,:;_-/[]{}<>=?!".contains(&b))
    };
    let steps = ["finger check", "finger set up", "upright"];
    if req.step == "page fault" {
        if !fault(&req.name) {
            return Err(ApiError::invalid("not a page fault"));
        }
    } else if !steps.contains(&req.step.as_str()) || !ok(&req.name) {
        return Err(ApiError::invalid("not a known step"));
    }
    tracing::info!(step = %req.step, error = %req.name, "browser trouble");
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiPart {
    page: String,
    doing: String,
    what: String,
    ms: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiTimeReq {
    parts: Vec<UiPart>,
}

/// Names of the app's own parts only: no digit, so no amount, date or number of an account.
fn plain_name(s: &str) -> bool {
    (1..=80).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b" /[]().:_-".contains(&b))
}

/// How long the app took on the user's device, for the flame graph (the server's own log).
pub async fn uitime(_a: Authed, Json(req): Json<UiTimeReq>) -> ApiResult<Json<serde_json::Value>> {
    let ok = |p: &UiPart| {
        p.ms <= 600_000 && plain_name(&p.page) && plain_name(&p.doing) && plain_name(&p.what)
    };
    if req.parts.len() > 40 || !req.parts.iter().all(ok) {
        return Err(ApiError::invalid("not a list of times"));
    }
    for p in &req.parts {
        tracing::info!(page = %p.page, doing = %p.doing, what = %p.what, ms = p.ms, "ui time");
    }
    Ok(Json(json!({ "ok": true })))
}

/// Log out every other device of this user: a lost phone, a borrowed PC. This one stays.
pub async fn logout_others(
    State(state): State<AppState>,
    a: Authed,
) -> ApiResult<Json<serde_json::Value>> {
    let ended = state
        .blocking(move |st| {
            Ok(st.system(|s| s.revoke_other_sessions(&a.session.user_id, &a.token))?)
        })
        .await?;
    Ok(Json(json!({ "ended": ended })))
}

pub async fn session(
    State(state): State<AppState>,
    a: Authed,
) -> ApiResult<Json<serde_json::Value>> {
    let uid = a.session.user_id.clone();
    // A locked vault: the password comes next. An open one is left alone.
    crate::tenancy::expect(&state, vec![a.session.vault_id.clone()]);
    let totp = state
        .blocking(move |st| Ok(st.system(|s| s.totp_enabled(&uid))?))
        .await?;
    let unlocked = !state.is_away(&a.token) && state.inner.registry.is_open(&a.session.vault_id);
    // The vault may have opened again by itself after a restart: the old-bills import still runs once.
    if unlocked {
        crate::widget_import::after_unlock(&state, &a.session.username, &a.token, &a.session.csrf);
    }
    Ok(Json(json!({
        "username": a.session.username,
        "role": a.session.role.as_str(),
        "unlocked": unlocked,
        "csrf": a.session.csrf,
        "totp": totp,
        "version": env!("CARGO_PKG_VERSION"),
        // Where a browser can install the app and save data (https), for the Install card.
        "safe_origin": state.cfg().origin.split(',').map(str::trim).find(|o| o.starts_with("https://")),
    })))
}

#[derive(Deserialize)]
pub struct SignupReq {
    invite: String,
    username: String,
    password: Zeroizing<String>,
}

/// Create an account from an invite. Returns the recovery code once.
pub async fn signup(
    State(state): State<AppState>,
    Json(req): Json<SignupReq>,
) -> ApiResult<Json<serde_json::Value>> {
    system::check_username(&req.username)?;
    check_password(&req.password)?;
    let invite = req.invite.clone();
    let ok = state
        .blocking(move |st| Ok(st.system(|s| s.invite_valid(&invite))?))
        .await?;
    if !ok {
        return Err(ApiError::invalid("this invite is not valid"));
    }
    let policy = state.cfg().kdf;
    let pw = req.password.clone();
    let prepared = {
        let _permit = state.kdf_permit().await?;
        state
            .blocking(move |_| Ok(prepare_user(policy, &pw)?))
            .await?
    };
    let (username, invite) = (req.username.clone(), req.invite.clone());
    let new = state
        .blocking(move |st| {
            Ok(st.system(|s| s.commit_user(&username, Role::User, prepared, Some(&invite)))?)
        })
        .await?;
    Ok(Json(json!({
        "username": req.username.trim().to_ascii_lowercase(),
        "recovery": new.recovery.display(),
    })))
}

#[derive(Deserialize)]
pub struct RecoverReq {
    username: String,
    code: Zeroizing<String>,
    new_password: Zeroizing<String>,
    #[serde(default)]
    totp: Option<String>,
}

/// Log in with the recovery code. Sets a new password and issues a NEW recovery
/// code: the old one may have been seen.
pub async fn recover(
    State(state): State<AppState>,
    old: OldToken,
    Json(req): Json<RecoverReq>,
) -> ApiResult<Response> {
    check_password(&req.new_password)?;
    let secret = RecoveryCode::parse_to_secret(&req.code).map_err(|_| ApiError::auth_failed())?;
    let who = verify(&state, req.username.clone(), SlotKind::Recovery, secret).await?;
    let uid = who.user_id.clone();
    let code = req.totp.clone();
    state
        .blocking(move |st| st.system(|s| second_factor(s, &uid, code.as_deref())))
        .await?;
    let policy = state.cfg().kdf;
    let pw = req.new_password.clone();
    let (new_code, pw_p, rc_p) = {
        let _permit = state.kdf_permit().await?;
        state
            .blocking(move |_| {
                let p = prepare_password(policy, &pw)?;
                let (code, rc) = prepare_recovery(policy)?;
                Ok((code, p, rc))
            })
            .await?
    };
    let who = state
        .blocking(move |st| {
            st.system(|s| s.reset_after_recovery(&who, &pw_p, &rc_p))?;
            Ok(who)
        })
        .await?;
    let body = json!({
        "username": req.username.trim().to_ascii_lowercase(),
        "role": who.role.as_str(),
        "recovery": new_code.display(),
    });
    start_session(&state, who, old.0, body).await
}

#[derive(Deserialize)]
pub struct PasswordReq {
    old: Zeroizing<String>,
    new: Zeroizing<String>,
}

/// Change the password. Every session (and device slot) is revoked; this browser
/// gets a fresh session.
pub async fn change_password(
    State(state): State<AppState>,
    a: Authed,
    Json(req): Json<PasswordReq>,
) -> ApiResult<Response> {
    check_password(&req.new)?;
    let who = verify(
        &state,
        a.session.username.clone(),
        SlotKind::Password,
        Zeroizing::new(req.old.as_bytes().to_vec()),
    )
    .await?;
    if who.user_id != a.session.user_id {
        return Err(ApiError::auth_failed());
    }
    let policy = state.cfg().kdf;
    let pw = req.new.clone();
    let p = {
        let _permit = state.kdf_permit().await?;
        state
            .blocking(move |_| Ok(prepare_password(policy, &pw)?))
            .await?
    };
    let who = state
        .blocking(move |st| {
            st.system(|s| s.set_password(&who, &p))?;
            Ok(who)
        })
        .await?;
    start_session(&state, who, None, json!({ "ok": true })).await
}

/// The text as a QR code: its size in modules and one SVG path of the dark ones.
fn qr(text: &str) -> Option<serde_json::Value> {
    let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
    let n = code.size();
    let dark = (0..n).flat_map(|y| (0..n).map(move |x| (x, y)));
    let path: String = dark
        .filter(|(x, y)| code.get_module(*x, *y))
        .map(|(x, y)| format!("M{x} {y}h1v1h-1z"))
        .collect();
    Some(json!({ "size": n, "path": path }))
}

pub async fn totp_begin(
    State(state): State<AppState>,
    a: Authed,
) -> ApiResult<Json<serde_json::Value>> {
    let seed = totp::new_seed()?;
    let uid = a.session.user_id.clone();
    state
        .blocking(move |st| Ok(st.system(|s| s.totp_begin(&uid, &seed))?))
        .await?;
    let uri = totp::uri(&seed, &a.session.username);
    Ok(Json(json!({
        "secret": totp::base32(&seed),
        "qr": qr(&uri),
        "uri": uri,
    })))
}

#[derive(Deserialize)]
pub struct CodeReq {
    code: String,
}

pub async fn totp_confirm(
    State(state): State<AppState>,
    a: Authed,
    Json(req): Json<CodeReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let uid = a.session.user_id.clone();
    let codes = state
        .blocking(move |st| {
            st.system(|s| -> ApiResult<Vec<String>> {
                let seed = s
                    .totp_seed(&uid)?
                    .ok_or_else(|| ApiError::invalid("start two-step setup first"))?;
                if seed.confirmed {
                    return Err(ApiError::invalid("two-step login is already on"));
                }
                let step = totp::check(&seed.seed, &req.code, totp::now())
                    .ok_or_else(|| ApiError::invalid("that code is not right; try the next one"))?;
                s.totp_use_step(&uid, step as i64)?;
                let codes = totp::backup_codes()?;
                let hashes: Vec<[u8; 32]> = codes.iter().map(|c| totp::backup_hash(c)).collect();
                s.totp_confirm(&uid, &hashes)?;
                Ok(codes)
            })
        })
        .await?;
    Ok(Json(json!({ "backup_codes": codes })))
}

#[derive(Deserialize)]
pub struct TotpOffReq {
    password: Zeroizing<String>,
    code: String,
}

pub async fn totp_disable(
    State(state): State<AppState>,
    a: Authed,
    Json(req): Json<TotpOffReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let who = verify(
        &state,
        a.session.username.clone(),
        SlotKind::Password,
        Zeroizing::new(req.password.as_bytes().to_vec()),
    )
    .await?;
    if who.user_id != a.session.user_id {
        return Err(ApiError::auth_failed());
    }
    state
        .blocking(move |st| {
            st.system(|s| {
                second_factor(s, &who.user_id, Some(&req.code))?;
                Ok(s.totp_disable(&who.user_id)?)
            })
        })
        .await?;
    Ok(Json(json!({ "ok": true })))
}

// ------------------------------------------------------------ passcode

/// A device's passcode key: the device secret (only on the device) then the code.
fn passcode_material(secret_b64: &str, passcode: &str) -> ApiResult<Zeroizing<Vec<u8>>> {
    let secret = data_encoding::BASE64
        .decode(secret_b64.as_bytes())
        .ok()
        .filter(|s| s.len() == 32)
        .ok_or_else(ApiError::auth_failed)?;
    let mut m = Zeroizing::new(secret);
    m.extend_from_slice(passcode.as_bytes());
    Ok(m)
}

fn six_digits(p: &str) -> bool {
    p.len() == 6 && p.bytes().all(|b| b.is_ascii_digit())
}

#[derive(Deserialize)]
pub struct PasscodeSetReq {
    password: Zeroizing<String>,
    passcode: Zeroizing<String>,
}

/// Turn on a 6-digit passcode for this device. The password is asked once.
/// The answer holds the device id and secret, kept only by this browser.
pub async fn passcode_set(
    State(state): State<AppState>,
    a: Authed,
    Json(req): Json<PasscodeSetReq>,
) -> ApiResult<Json<serde_json::Value>> {
    if !six_digits(&req.passcode) {
        return Err(ApiError::invalid("The passcode is 6 digits."));
    }
    let who = verify(
        &state,
        a.session.username.clone(),
        SlotKind::Password,
        Zeroizing::new(req.password.as_bytes().to_vec()),
    )
    .await?;
    if who.user_id != a.session.user_id {
        return Err(ApiError::auth_failed());
    }
    let secret = pennywise_crypto::random_bytes::<32>().map_err(|_| ApiError::internal())?;
    let secret_b64 = data_encoding::BASE64.encode(&secret);
    let device_id = uuid::Uuid::now_v7().to_string();
    let material = passcode_material(&secret_b64, &req.passcode)?;
    let dev = device_id.clone();
    state
        .blocking(move |st| {
            Ok(st.system(|s| s.device_slot_set(&who, SlotKind::Device, &dev, &material))?)
        })
        .await?;
    Ok(Json(
        json!({ "device_id": device_id, "secret": secret_b64 }),
    ))
}

#[derive(Deserialize)]
pub struct PasscodeUnlockReq {
    device_id: String,
    secret: Zeroizing<String>,
    passcode: Zeroizing<String>,
}

/// Unlock with this device's passcode. After 5 wrong ones the passcode is
/// removed (`passcode_gone`), and the password is needed.
pub async fn passcode_unlock(
    State(state): State<AppState>,
    a: Authed,
    Json(req): Json<PasscodeUnlockReq>,
) -> ApiResult<Json<serde_json::Value>> {
    if !six_digits(&req.passcode) {
        return Err(ApiError::auth_failed());
    }
    let material = passcode_material(&req.secret, &req.passcode)?;
    match open_with(&state, &a, SlotKind::Device, req.device_id, material).await? {
        true => Ok(Json(json!({ "unlocked": true }))),
        false => Ok(Json(json!({ "unlocked": false, "passcode_gone": true }))),
    }
}

/// Unlock the vault with a device slot. `false`: this device has no such slot
/// (any more), so the password is needed. An error: it is there, but it did not open.
async fn open_with(
    state: &AppState,
    a: &Authed,
    kind: SlotKind,
    device_id: String,
    material: Zeroizing<Vec<u8>>,
) -> ApiResult<bool> {
    let user_id = a.session.user_id.clone();
    let _permit = state.kdf_permit().await?;
    let opened = state
        .blocking(move |st| {
            let who = st.system(|s| s.device_slot_unlock(&user_id, kind, &device_id, &material));
            let out: ApiResult<Result<(), bool>> = match who {
                Ok(who) => {
                    crate::tenancy::unlock(st, &who)?;
                    st.system(|s| s.login_succeeded(&who))?;
                    Ok(Ok(()))
                }
                Err(_) => {
                    let left = st.system(|s| s.device_slot_exists(&user_id, kind, &device_id))?;
                    Ok(Err(left))
                }
            };
            out
        })
        .await?;
    match opened {
        Ok(()) => {
            state.not_away(&a.token);
            crate::widget_import::after_unlock(
                state,
                &a.session.username,
                &a.token,
                &a.session.csrf,
            );
            Ok(true)
        }
        Err(true) => Err(ApiError::auth_failed()),
        Err(false) => Ok(false),
    }
}

#[derive(Deserialize)]
pub struct PasscodeRemoveReq {
    device_id: String,
}

pub async fn passcode_remove(
    State(state): State<AppState>,
    a: Authed,
    Json(req): Json<PasscodeRemoveReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let user_id = a.session.user_id.clone();
    state
        .blocking(move |st| {
            Ok(st.system(|s| s.device_slot_remove(&user_id, SlotKind::Device, &req.device_id))?)
        })
        .await?;
    Ok(Json(json!({ "ok": true })))
}

// ------------------------------------------------------------ fingerprint

/// The 32 bytes that the device's authenticator gives out after a finger or
/// face check (WebAuthn PRF). It is the key itself, so there is no signature to
/// check: nobody without that device can make it.
fn prf_material(prf_b64: &str) -> ApiResult<Zeroizing<Vec<u8>>> {
    data_encoding::BASE64
        .decode(prf_b64.as_bytes())
        .ok()
        .filter(|s| s.len() == 32 && s.iter().any(|b| *b != s[0]))
        .map(Zeroizing::new)
        .ok_or_else(ApiError::auth_failed)
}

fn credential(id: &str) -> ApiResult<&str> {
    let ok = (8..=1400).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then_some(id).ok_or_else(ApiError::auth_failed)
}

#[derive(Deserialize)]
pub struct FingerprintSetReq {
    password: Zeroizing<String>,
    id: String,
    prf: Zeroizing<String>,
}

/// Turn on the fingerprint of this device. It unlocks the vault of a session
/// that is logged in already; it never logs in. The password is asked once.
pub async fn fingerprint_set(
    State(state): State<AppState>,
    a: Authed,
    Json(req): Json<FingerprintSetReq>,
) -> ApiResult<Json<serde_json::Value>> {
    credential(&req.id)?;
    let material = prf_material(&req.prf)?;
    let who = verify(
        &state,
        a.session.username.clone(),
        SlotKind::Password,
        Zeroizing::new(req.password.as_bytes().to_vec()),
    )
    .await?;
    if who.user_id != a.session.user_id {
        return Err(ApiError::auth_failed());
    }
    state
        .blocking(move |st| {
            Ok(st.system(|s| s.device_slot_set(&who, SlotKind::PasskeyPrf, &req.id, &material))?)
        })
        .await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct FingerprintUnlockReq {
    id: String,
    prf: Zeroizing<String>,
}

pub async fn fingerprint_unlock(
    State(state): State<AppState>,
    a: Authed,
    Json(req): Json<FingerprintUnlockReq>,
) -> ApiResult<Json<serde_json::Value>> {
    credential(&req.id)?;
    let material = prf_material(&req.prf)?;
    match open_with(&state, &a, SlotKind::PasskeyPrf, req.id, material).await? {
        true => Ok(Json(json!({ "unlocked": true }))),
        false => Ok(Json(json!({ "unlocked": false, "gone": true }))),
    }
}

#[derive(Deserialize)]
pub struct FingerprintRemoveReq {
    id: String,
}

pub async fn fingerprint_remove(
    State(state): State<AppState>,
    a: Authed,
    Json(req): Json<FingerprintRemoveReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let user_id = a.session.user_id.clone();
    state
        .blocking(move |st| {
            Ok(st.system(|s| s.device_slot_remove(&user_id, SlotKind::PasskeyPrf, &req.id))?)
        })
        .await?;
    Ok(Json(json!({ "ok": true })))
}
