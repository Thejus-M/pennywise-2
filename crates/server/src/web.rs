//! The PWA: `web/build` embedded in the binary (read from disk in debug builds).
//! Unknown non-API paths get `index.html` (SPA routing).

use crate::error::ApiError;
use axum::body::Body;
use axum::extract::Request;
use axum::http::{Method, StatusCode, header};
use axum::response::{IntoResponse, Response};
use data_encoding::BASE64;
use pennywise_crypto as crypto;
use std::sync::OnceLock;

#[derive(rust_embed::RustEmbed)]
#[folder = "../../web/build"]
#[allow_missing = true]
struct Web;

/// `'sha256-…'` sources for every inline `<script>` in `index.html`, so the CSP can
/// allow SvelteKit's start-up script without `'unsafe-inline'`.
pub(crate) fn script_hashes() -> &'static str {
    static HASHES: OnceLock<String> = OnceLock::new();
    HASHES.get_or_init(|| {
        let Some(f) = Web::get("index.html") else {
            return String::new();
        };
        let html = String::from_utf8_lossy(&f.data).to_string();
        inline_script_hashes(&html)
    })
}

pub(crate) fn inline_script_hashes(html: &str) -> String {
    let mut out = vec![];
    let mut rest = html;
    while let Some(i) = rest.find("<script") {
        let after = &rest[i..];
        let Some(open_end) = after.find('>') else {
            break;
        };
        let tag = &after[..open_end];
        let body_start = &after[open_end + 1..];
        let Some(close) = body_start.find("</script>") else {
            break;
        };
        if !tag.contains("src=") {
            let body = &body_start[..close];
            out.push(format!(
                "'sha256-{}'",
                BASE64.encode(&crypto::sha256(body.as_bytes()))
            ));
        }
        rest = &body_start[close + "</script>".len()..];
    }
    out.join(" ")
}

pub(crate) async fn serve(req: Request) -> Response {
    let path = req.uri().path();
    if path.starts_with("/api/") || !matches!(*req.method(), Method::GET | Method::HEAD) {
        return ApiError::not_found().into_response();
    }
    let path = path.trim_start_matches('/');
    let (file, path) = match Web::get(path) {
        Some(f) if !path.is_empty() => (f, path.to_string()),
        // An app file of another build is not there: the page must know, and not get a page back.
        _ if path.starts_with("_app/") => return ApiError::not_found().into_response(),
        _ => match Web::get("index.html") {
            Some(f) => (f, "index.html".to_string()),
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    "web app not built: run `just web`, then rebuild the server",
                )
                    .into_response();
            }
        },
    };
    let mime = mime_guess::from_path(&path).first_or_octet_stream();
    let cache = if path.starts_with("_app/immutable/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    Response::builder()
        .header(header::CONTENT_TYPE, mime.as_ref())
        .header(header::CACHE_CONTROL, cache)
        .body(Body::from(file.data.into_owned()))
        .unwrap_or_else(|_| ApiError::internal().into_response())
}

#[cfg(test)]
mod tests {
    #[test]
    fn hashes_only_inline_scripts() {
        let html = r#"<script src="/a.js"></script><p>x</p><script>
  start();
</script>"#;
        let h = super::inline_script_hashes(html);
        assert_eq!(h.matches("'sha256-").count(), 1);
    }
}
