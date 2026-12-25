//! The user's vehicles: their pictures, and a look at Wikipedia for a model.
//!
//! The lookup is the only place where the server asks a site on the internet
//! that is not a bank. It runs only when the user presses the button, and it
//! sends nothing but the model that the user typed ("Honda Activa").

use crate::error::{ApiError, ApiResult};
use crate::tenancy::UserDb;
use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use pennywise_store::{bill, vehicle};
use serde::Deserialize;
use serde_json::{Value, json};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

const MAX_PICTURE: usize = 8 * 1024 * 1024;

/// `GET /api/v1/views/vehicles`.
pub async fn list(db: UserDb) -> ApiResult<Json<Value>> {
    let v = db.with(|v| Ok(vehicle::list(&v.main)?)).await?;
    Ok(Json(json!({ "vehicles": v })))
}

/// `GET /api/v1/vehicles/{id}/photo`.
pub async fn photo(db: UserDb, Path(id): Path<String>) -> ApiResult<Response> {
    let (mime, bytes) = db
        .with(move |v| vehicle::photo(&v.main, &v.blobs, &id)?.ok_or_else(ApiError::not_found))
        .await?;
    let mut h = HeaderMap::new();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&mime).unwrap_or(HeaderValue::from_static("image/jpeg")),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok((h, bytes).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhotoQuery {
    /// Text about the model and the page that it comes from.
    about: Option<String>,
    source_url: Option<String>,
}

/// `POST /api/v1/vehicles/{id}/photo[?about=&source_url=]`: a new picture. An
/// empty body keeps no picture.
pub async fn set_photo(
    db: UserDb,
    Path(id): Path<String>,
    Query(q): Query<PhotoQuery>,
    body: Body,
) -> ApiResult<Json<Value>> {
    let own = id.clone();
    db.with(move |v| {
        vehicle::list(&v.main)?
            .iter()
            .any(|x| x.id == own)
            .then_some(())
            .ok_or_else(ApiError::not_found)
    })
    .await?;
    let bytes = axum::body::to_bytes(body, MAX_PICTURE)
        .await
        .map_err(|_| ApiError::invalid("the picture is larger than 8 MB"))?;
    let mime = if bytes.is_empty() {
        None
    } else {
        Some(
            crate::bills::sniff(&bytes)
                .ok_or_else(|| ApiError::invalid("the picture is a JPEG, PNG or WebP photo"))?,
        )
    };
    if q.source_url
        .as_deref()
        .is_some_and(|u| !u.is_empty() && !u.starts_with("https://en.wikipedia.org/wiki/"))
    {
        return Err(ApiError::invalid("the source is a page of Wikipedia"));
    }
    db.with(move |v| {
        let blob = match mime {
            Some(m) => Some(bill::put_photo(&v.blobs, &bytes, m)?),
            None => None,
        };
        UserDb::server_cmd(
            v,
            "vehicle.picture",
            &json!({ "id": id, "blob_id": blob, "about": q.about, "source_url": q.source_url }),
        )
    })
    .await?;
    db.changed().await;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lookup {
    model: String,
}

/// `POST /api/v1/vehicles/lookup`: up to four pages of Wikipedia that fit the
/// model, each with its picture (as data, the page never loads it from there).
pub async fn lookup(_db: UserDb, Json(q): Json<Lookup>) -> ApiResult<Json<Value>> {
    let model = q.model.trim();
    if model.is_empty() || model.chars().count() > 80 || model.chars().any(char::is_control) {
        return Err(ApiError::invalid("type the model first"));
    }
    let away = || ApiError::invalid("Wikipedia did not answer. Try again, or add your own photo.");
    let raw = get(&search_url(model), 512 * 1024).await.ok_or_else(away)?;
    let found: Value = serde_json::from_slice(&raw).map_err(|_| away())?;
    let mut out = Vec::new();
    for (mut page, picture) in pages(&found) {
        if let Some(b) = get(&picture, 2 * 1024 * 1024).await
            && let Some(mime) = crate::bills::sniff(&b)
        {
            page["mime"] = json!(mime);
            page["image_b64"] = json!(data_encoding::BASE64.encode(&b));
            out.push(page);
        }
    }
    Ok(Json(json!({ "found": out })))
}

fn search_url(model: &str) -> String {
    let words: String = model
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect();
    format!(
        "https://en.wikipedia.org/w/api.php?action=query&format=json&generator=search&gsrsearch={words}\
         &gsrlimit=4&prop=pageimages%7Cdescription%7Cextracts%7Cinfo&inprop=url&piprop=thumbnail\
         &pithumbsize=640&exintro=1&explaintext=1&exsentences=2&exlimit=4"
    )
}

/// The pages of an answer in its own order, each with the address of its
/// picture. Only pictures on Wikimedia; a logo (SVG) is not a vehicle.
fn pages(found: &Value) -> Vec<(Value, String)> {
    let mut all: Vec<&Value> = found["query"]["pages"]
        .as_object()
        .map(|m| m.values().collect())
        .unwrap_or_default();
    all.sort_by_key(|p| p["index"].as_i64().unwrap_or(i64::MAX));
    all.into_iter()
        .filter_map(|p| {
            let url = p["thumbnail"]["source"].as_str()?;
            let host = url.strip_prefix("https://")?.split('/').next()?;
            let page = p["canonicalurl"].as_str()?;
            if !host.ends_with(".wikimedia.org")
                || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
                || url.to_ascii_lowercase().contains(".svg")
                || !page.starts_with("https://en.wikipedia.org/wiki/")
            {
                return None;
            }
            let about: String = p["extract"].as_str().unwrap_or("").chars().take(900).collect();
            Some((
                json!({ "title": p["title"], "what": p["description"], "about": about, "source_url": page }),
                url.to_string(),
            ))
        })
        .collect()
}

/// One page of the internet, over HTTPS only and with no redirect. `curl` does
/// it: the server itself has no web client. The name it gives says nothing
/// about the user.
async fn get(url: &str, max: usize) -> Option<Vec<u8>> {
    let mut cmd = Command::new("curl");
    cmd.args(["-q", "-g", "-sSf", "--proto", "=https", "--max-time", "12"])
        .args(["-A", "vehicle-lookup/1.0", "--url", url])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if let Ok(p) = std::env::var("PATH") {
        cmd.env("PATH", p);
    }
    let mut child = cmd.spawn().ok()?;
    let mut buf = Vec::new();
    let mut out = child.stdout.take()?.take(max as u64 + 1);
    tokio::time::timeout(Duration::from_secs(15), out.read_to_end(&mut buf))
        .await
        .ok()?
        .ok()?;
    if buf.len() > max {
        return None;
    }
    let ok = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
    (ok.ok()?.ok()?.success() && !buf.is_empty()).then_some(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_model_is_sent_and_nothing_in_it_can_change_the_address() {
        let u = search_url("Activa 6G&action=x#@evil/é");
        assert!(u.starts_with("https://en.wikipedia.org/w/api.php?action=query&"));
        assert!(u.contains("gsrsearch=Activa%206G%26action%3Dx%23%40evil%2F%C3%A9&gsrlimit"));
    }

    #[test]
    fn pictures_come_from_wikimedia_only_and_logos_are_left_out() {
        let p = |i: i64, img: &str| {
            json!({ "index": i, "title": format!("P{i}"), "description": "Type of motorcycle", "extract": "Text.",
                "canonicalurl": "https://en.wikipedia.org/wiki/P", "thumbnail": { "source": img } })
        };
        let v = json!({ "query": { "pages": {
            "9": p(2, "https://upload.wikimedia.org/a.jpg"),
            "8": p(1, "https://thumb.wikimedia.org/b.jpg?x=1"),
            "7": p(3, "https://thumb.wikimedia.org/Logo.svg/960px-Logo.svg.png"),
            "6": p(4, "https://evil.example/upload.wikimedia.org/c.jpg"),
            "5": p(5, "http://127.0.0.1/d.jpg"),
            "3": p(7, "https://127.0.0.1:1#.wikimedia.org/e.jpg"),
            "2": p(8, "https://127.0.0.1:1?.wikimedia.org/f.jpg"),
            "4": { "index": 6, "title": "No picture" },
        } } });
        let got: Vec<_> = pages(&v)
            .into_iter()
            .map(|(p, _)| p["title"].clone())
            .collect();
        assert_eq!(got, [json!("P1"), json!("P2")]);
        assert!(pages(&json!({})).is_empty());
    }
}
