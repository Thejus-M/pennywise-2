//! One error type for every route. The body is `{"error": code, "message": text}`.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use pennywise_store::command::CmdError;
use pennywise_store::system::AUTH_FAILED;
use serde_json::{Value, json};

#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    pub detail: Option<Value>,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        ApiError {
            status,
            code,
            message: message.into(),
            detail: None,
        }
    }
    pub fn unauthenticated() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "unauthenticated", "log in first")
    }
    pub fn auth_failed() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "auth_failed", AUTH_FAILED)
    }
    pub fn totp_required() -> Self {
        Self::new(
            StatusCode::UNAUTHORIZED,
            "totp_required",
            "enter the code from your authenticator app",
        )
    }
    pub fn locked() -> Self {
        Self::new(
            StatusCode::LOCKED,
            "locked",
            "your vault is locked; unlock it",
        )
    }
    pub fn not_found() -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", "not found")
    }
    pub fn forbidden(code: &'static str, message: &str) -> Self {
        Self::new(StatusCode::FORBIDDEN, code, message)
    }
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid", message)
    }
    pub fn rate_limited() -> Self {
        Self::new(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "too many requests; wait a minute",
        )
    }
    pub fn internal() -> Self {
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "something went wrong",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut body = json!({ "error": self.code, "message": self.message });
        if let Some(d) = self.detail {
            body["detail"] = d;
        }
        (self.status, Json(body)).into_response()
    }
}

impl From<pennywise_store::Error> for ApiError {
    fn from(e: pennywise_store::Error) -> Self {
        match e {
            pennywise_store::Error::Invalid(m) if m == AUTH_FAILED => ApiError::auth_failed(),
            pennywise_store::Error::Invalid(m) => ApiError::invalid(m),
            other => {
                // Store errors name tables and columns, never row values.
                tracing::error!(error = %other, "store error");
                ApiError::internal()
            }
        }
    }
}

impl From<CmdError> for ApiError {
    fn from(e: CmdError) -> Self {
        match e {
            CmdError::Rejected(m) => ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, "rejected", m),
            CmdError::Conflict(current) => ApiError {
                detail: Some(current),
                ..ApiError::new(
                    StatusCode::CONFLICT,
                    "conflict",
                    "this changed since you loaded it",
                )
            },
            CmdError::Store(e) => e.into(),
        }
    }
}

impl From<tokio::task::JoinError> for ApiError {
    fn from(e: tokio::task::JoinError) -> Self {
        tracing::error!(error = %e, "blocking task failed");
        ApiError::internal()
    }
}

pub type ApiResult<T> = Result<T, ApiError>;
