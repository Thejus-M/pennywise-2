//! Request guard: rate limits, Origin check on writes, security headers, and
//! request logs that name the route template only (never the URI or body).

use crate::error::ApiError;
use crate::state::AppState;
use axum::extract::{ConnectInfo, MatchedPath, Request, State};
use axum::http::{HeaderValue, Method, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Bucket {
    Auth,
    /// The finger check of a session that is logged in: wrong tries are counted per device slot.
    Finger,
    Api,
}

/// The limit a request counts against. Leaving the app and coming back checks no secret, so it
/// never uses up the few tries of the login: a lock that is refused leaves the vault open.
fn bucket_of(method: &Method, route: &str) -> Bucket {
    match route {
        "/api/v1/auth/away" | "/api/v1/auth/trouble" | "/api/v1/auth/uitime" => Bucket::Api,
        "/api/v1/auth/fingerprint/unlock" => Bucket::Finger,
        r if method == Method::POST && r.starts_with("/api/v1/auth/") => Bucket::Auth,
        _ => Bucket::Api,
    }
}

/// Token bucket per (IP, bucket): `per_minute` requests, refilled continuously.
#[derive(Default)]
pub struct Limiter {
    map: Mutex<HashMap<(IpAddr, Bucket), (f64, Instant)>>,
}

impl Limiter {
    pub(crate) fn allow(&self, ip: IpAddr, bucket: Bucket, per_minute: u32) -> bool {
        let cap = f64::from(per_minute.max(1));
        let mut map = self.map.lock().unwrap_or_else(PoisonError::into_inner);
        if map.len() > 50_000 {
            map.retain(|_, (_, t)| t.elapsed().as_secs() < 120);
        }
        let now = Instant::now();
        let (tokens, last) = map.entry((ip, bucket)).or_insert((cap, now));
        *tokens = (*tokens + last.elapsed().as_secs_f64() * cap / 60.0).min(cap);
        *last = now;
        if *tokens >= 1.0 {
            *tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// The client address: the peer, or the last `X-Forwarded-For` hop when the peer is
/// the trusted proxy.
pub(crate) fn client_ip(req: &Request, state: &AppState) -> IpAddr {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip())
        .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    if Some(peer) == state.cfg().trusted_proxy
        && let Some(ip) = req
            .headers()
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .and_then(|v| v.trim().parse().ok())
    {
        return ip;
    }
    peer
}

fn is_safe(m: &Method) -> bool {
    matches!(*m, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn csp() -> &'static str {
    static CSP: std::sync::OnceLock<HeaderValue> = std::sync::OnceLock::new();
    CSP.get_or_init(|| {
        let v = format!(
            "default-src 'self'; script-src 'self' 'wasm-unsafe-eval' {}; \
             style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; connect-src 'self'; \
             object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
            crate::web::script_hashes()
        );
        HeaderValue::from_str(&v).unwrap_or_else(|_| HeaderValue::from_static("default-src 'none'"))
    })
    .to_str()
    .unwrap_or("default-src 'none'")
}

/// `PW_ORIGIN` may list several origins, comma separated; each is allowed.
pub(crate) fn origin_allowed(list: &str, origin: &str) -> bool {
    list.split(',').any(|o| o.trim() == origin)
}

pub(crate) async fn guard(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = req.method().clone();
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| "<unmatched>".into());
    let ip = client_ip(&req, &state);
    let bucket = bucket_of(&method, &route);
    let per_minute = match bucket {
        Bucket::Auth => state.cfg().auth_per_minute,
        Bucket::Finger => state.cfg().auth_per_minute.saturating_mul(4),
        Bucket::Api => state.cfg().api_per_minute,
    };

    let mut res = if !state.inner.limiter.allow(ip, bucket, per_minute) {
        ApiError::rate_limited().into_response()
    } else if !is_safe(&method)
        && !req
            .headers()
            .get(header::ORIGIN)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|o| origin_allowed(&state.cfg().origin, o))
    {
        ApiError::forbidden("bad_origin", "request from another site refused").into_response()
    } else {
        next.run(req).await
    };

    let h = res.headers_mut();
    let set = |h: &mut axum::http::HeaderMap, k: &'static str, v: &'static str| {
        h.insert(k, HeaderValue::from_static(v));
    };
    if let Ok(v) = HeaderValue::from_str(csp()) {
        h.insert("content-security-policy", v);
    }
    set(h, "x-content-type-options", "nosniff");
    set(h, "referrer-policy", "no-referrer");
    set(h, "cross-origin-opener-policy", "same-origin");
    set(h, "cross-origin-resource-policy", "same-origin");
    set(h, "x-frame-options", "DENY");
    set(
        h,
        "permissions-policy",
        "camera=(), microphone=(), geolocation=()",
    );
    if route.starts_with("/api/") {
        set(h, "cache-control", "no-store");
    }
    if state.cfg().secure_cookies {
        set(h, "strict-transport-security", "max-age=63072000");
    }

    tracing::info!(
        method = %method,
        route = %route,
        status = res.status().as_u16(),
        ms = started.elapsed().as_millis() as u64,
        "request"
    );
    res
}

#[cfg(test)]
mod origin_tests {
    use super::origin_allowed;

    #[test]
    fn listed_origins_only() {
        let list = "http://192.168.29.144:8640, http://localhost:8640";
        assert!(origin_allowed(list, "http://192.168.29.144:8640"));
        assert!(origin_allowed(list, "http://localhost:8640"));
        assert!(!origin_allowed(list, "http://evil.example"));
        assert!(!origin_allowed(
            list,
            "http://localhost:8640, http://evil.example"
        ));
        assert!(origin_allowed(
            "https://pw.example.in",
            "https://pw.example.in"
        ));
    }
}

#[cfg(test)]
mod bucket_tests {
    use super::*;

    #[test]
    fn leaving_the_app_never_uses_up_the_tries_of_the_login() {
        let b = |r: &str| bucket_of(&Method::POST, r);
        assert!(b("/api/v1/auth/away") == Bucket::Api);
        assert!(b("/api/v1/auth/trouble") == Bucket::Api);
        assert!(b("/api/v1/auth/uitime") == Bucket::Api);
        assert!(b("/api/v1/auth/fingerprint/unlock") == Bucket::Finger);
        for r in [
            "login",
            "unlock",
            "recover",
            "signup",
            "password",
            "totp/confirm",
            "fingerprint",
        ] {
            assert!(b(&format!("/api/v1/auth/{r}")) == Bucket::Auth, "{r}");
        }
    }
}
