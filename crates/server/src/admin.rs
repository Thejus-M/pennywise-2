//! Admin routes. They see user metadata only: never a vault, never financial data.

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::tenancy::AdminCtx;
use axum::Json;
use axum::extract::{Path, State};
use pennywise_store::system::Role;
use serde::Deserialize;
use serde_json::json;

pub async fn users(
    State(state): State<AppState>,
    _a: AdminCtx,
) -> ApiResult<Json<serde_json::Value>> {
    let rows = state.blocking(|st| Ok(st.system(|s| s.users())?)).await?;
    let list: Vec<_> = rows
        .into_iter()
        .map(|u| {
            json!({
                "username": u.username, "role": u.role, "state": u.state,
                "created_at": u.created_at, "last_login_at": u.last_login_at, "totp": u.totp,
            })
        })
        .collect();
    Ok(Json(json!({ "users": list })))
}

#[derive(Deserialize)]
pub struct InviteReq {
    #[serde(default)]
    role: Option<String>,
}

pub async fn invite(
    State(state): State<AppState>,
    a: AdminCtx,
    Json(req): Json<InviteReq>,
) -> ApiResult<Json<serde_json::Value>> {
    let role = match req.role.as_deref() {
        None => Role::User,
        Some(r) => Role::parse(r).ok_or_else(|| ApiError::invalid("role: admin or user"))?,
    };
    let by = a.session.user_id.clone();
    let token = state
        .blocking(move |st| Ok(st.system(|s| s.create_invite(Some(&by), role))?))
        .await?;
    Ok(Json(
        json!({ "token": token, "path": format!("/signup#{token}") }),
    ))
}

async fn set_state(
    state: &AppState,
    a: &AdminCtx,
    username: String,
    active: bool,
) -> ApiResult<()> {
    if !active && username.eq_ignore_ascii_case(&a.session.username) {
        return Err(ApiError::invalid("you cannot disable yourself"));
    }
    state
        .blocking(move |st| {
            let uid = st.system(|s| s.set_user_state(&username, active))?;
            if !active {
                let vault = st.system(|s| s.vault_id_of(&uid))?;
                crate::jobs::abandon(st, &vault);
                st.inner.registry.lock_vault(&vault);
                st.inner.feeds.drop_vault(&vault);
            }
            Ok(())
        })
        .await
}

pub async fn disable(
    State(state): State<AppState>,
    a: AdminCtx,
    Path(username): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    set_state(&state, &a, username, false).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn enable(
    State(state): State<AppState>,
    a: AdminCtx,
    Path(username): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    set_state(&state, &a, username, true).await?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clear {
    /// The username again, typed by the admin to confirm.
    confirm: String,
}

/// Erase all of a user's data (payments, accounts, banks, bills, settings).
/// The login, the password and the role stay; the next unlock starts with an
/// empty vault. The admin never sees the data: the files are removed whole.
pub async fn clear(
    State(state): State<AppState>,
    _a: AdminCtx,
    Path(username): Path<String>,
    Json(body): Json<Clear>,
) -> ApiResult<Json<serde_json::Value>> {
    if !body.confirm.trim().eq_ignore_ascii_case(username.trim()) {
        return Err(ApiError::invalid("type the username to confirm"));
    }
    state
        .blocking(move |st| {
            if username
                .trim()
                .eq_ignore_ascii_case(pennywise_store::system::DEMO_USER)
            {
                return Err(ApiError::invalid("the demo is rebuilt at each start"));
            }
            let uid = st.system(|s| s.user_id_by_name(&username))?;
            let vault = st.system(|s| s.vault_id_of(&uid))?;
            if crate::jobs::running(st, &vault) {
                return Err(ApiError::invalid(
                    "a bank fetch is running for this user; wait for it to end",
                ));
            }
            st.inner.registry.lock_vault(&vault);
            st.inner.feeds.drop_vault(&vault);
            st.system(|s| s.revoke_user_sessions(&uid))?;
            pennywise_store::vault::clear(&st.cfg().data, &vault)?;
            tracing::info!("an admin cleared a vault");
            Ok(())
        })
        .await?;
    Ok(Json(json!({ "ok": true })))
}
