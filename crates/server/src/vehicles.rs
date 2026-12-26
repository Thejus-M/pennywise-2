//! The user's vehicles: their pictures, and a look at public pages for a model.
//!
//! The lookup and the film posters (poster.rs) are the only places where the server
//! asks a site on the internet that is not a bank. The lookup runs only when the user presses the button, and it
//! sends nothing but the model that the user typed ("Honda Activa").

use crate::error::{ApiError, ApiResult};
use crate::tenancy::UserDb;
use crate::tune::Out;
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
    let lists = db
        .read_kept("vehicles", |v| {
            let open = pennywise_store::refund::fuel_returns(&v.main, "", true)?;
            Ok((
                vehicle::list(&v.main)?,
                open.iter().filter(|f| f.sure).count(),
            ))
        })
        .await?;
    let (v, open) = &*lists;
    // Petrol returns that one tap would put in their payments.
    Ok(Json(json!({ "vehicles": v, "returns_open": open })))
}

/// `GET /api/v1/vehicles/{id}/photo`.
pub async fn photo(db: UserDb, Path(id): Path<String>) -> ApiResult<Response> {
    let (mime, bytes) = db
        .read(move |v| vehicle::photo(&v.main, &v.blobs, &id)?.ok_or_else(ApiError::not_found))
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
    if q.source_url.as_deref().is_some_and(|u| {
        !u.is_empty()
            && !u.starts_with("https://en.wikipedia.org/wiki/")
            && !u.starts_with("https://commons.wikimedia.org/wiki/File:")
            && !crate::colours::is_page(u)
    }) {
        return Err(ApiError::invalid("the source is a page of the lookup"));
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
    /// `car`, `bike`, `scooter`: where to look.
    #[serde(default)]
    kind: String,
}

/// `POST /api/v1/vehicles/lookup`: the colours of the model (colours.rs), then pages of
/// Wikipedia and photos of Wikimedia Commons that fit the model, each with its picture (as data, the page never loads it from there).
pub async fn lookup(db: UserDb, Json(q): Json<Lookup>) -> ApiResult<Json<Value>> {
    let model = q.model.trim();
    if model.is_empty() || model.chars().count() > 80 || model.chars().any(char::is_control) {
        return Err(ApiError::invalid("type the model first"));
    }
    if db.demo {
        return Err(ApiError::invalid("the demo does not ask the internet"));
    }
    let pass = crate::tune::out(&db, "net_vehicles").await?;
    let start = std::time::Instant::now();
    let away = || ApiError::invalid("No site answered. Try again, or add your own photo.");
    // Wikipedia has one picture and the text of a model; Commons has more pictures of it.
    let json = |raw: Option<Vec<u8>>| raw.and_then(|r| serde_json::from_slice::<Value>(&r).ok());
    let (wiki, commons) = (search_url(model), commons_url(model));
    // The search of Commons often says that it is busy: one more try.
    let twice = async {
        let first = get(pass, &commons, 512 * 1024).await;
        let busy =
            |b: &Vec<u8>| serde_json::from_slice::<Value>(b).is_ok_and(|v| v["error"].is_object());
        if !first.as_ref().is_some_and(busy) {
            return first;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
        get(pass, &commons, 512 * 1024).await
    };
    let (wiki, commons, mut all) = tokio::join!(
        get(pass, &wiki, 512 * 1024),
        twice,
        crate::colours::find(pass, model, &q.kind)
    );
    let (wiki, commons) = (json(wiki), json(commons));
    if wiki.is_none() && commons.is_none() && all.is_empty() {
        return Err(away());
    }
    all.extend(pages(&wiki.unwrap_or_default()));
    all.extend(photos(&commons.unwrap_or_default()));
    // A few at a time: kind to the sites, and still quick.
    let mut out = Vec::new();
    for some in all.chunks(8) {
        // The page waits 70 seconds: what is here by then is better than nothing.
        if start.elapsed() > Duration::from_secs(45) {
            break;
        }
        let mut set = tokio::task::JoinSet::new();
        for (i, (page, picture)) in some.iter().cloned().enumerate() {
            set.spawn(async move {
                let b = get(pass, &picture, 2 * 1024 * 1024).await?;
                Some((i, page, crate::bills::sniff(&b)?, b))
            });
        }
        let mut got: Vec<_> = set.join_all().await.into_iter().flatten().collect();
        got.sort_by_key(|g| g.0);
        for (_, mut page, mime, b) in got {
            page["mime"] = json!(mime);
            page["image_b64"] = json!(data_encoding::BASE64.encode(&b));
            out.push(page);
        }
    }
    Ok(Json(json!({ "found": out })))
}

pub(crate) fn encoded(words: &str) -> String {
    words
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

fn search_url(model: &str) -> String {
    let words = encoded(model);
    format!(
        "https://en.wikipedia.org/w/api.php?action=query&format=json&generator=search&gsrsearch={words}\
         &gsrlimit=4&prop=pageimages%7Cdescription%7Cextracts%7Cinfo&inprop=url&piprop=thumbnail\
         &pithumbsize=640&exintro=1&explaintext=1&exsentences=2&exlimit=4"
    )
}

/// A picture on Wikimedia; a logo (SVG) does not count.
pub(crate) fn on_wikimedia(url: &str) -> bool {
    url.strip_prefix("https://")
        .and_then(|u| u.split('/').next())
        .is_some_and(|h| {
            h.ends_with(".wikimedia.org")
                && h.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
        })
        && !url.to_ascii_lowercase().contains(".svg")
}

const COMMONS: &str = "https://commons.wikimedia.org/";

fn commons_url(model: &str) -> String {
    format!(
        "{COMMONS}w/api.php?action=query&format=json&generator=search&gsrsearch={}&gsrnamespace=6&gsrlimit=8\
         &prop=imageinfo&iiprop=url%7Cmime%7Cextmetadata&iiurlwidth=640&iiextmetadatafilter=Artist%7CLicenseShortName",
        encoded(model)
    )
}

/// The photos of a Commons answer, each with who made it and under which licence.
fn photos(found: &Value) -> Vec<(Value, String)> {
    let mut all: Vec<&Value> = found["query"]["pages"]
        .as_object()
        .map(|m| m.values().collect())
        .unwrap_or_default();
    all.sort_by_key(|p| p["index"].as_i64().unwrap_or(i64::MAX));
    all.into_iter()
        .filter_map(|p| {
            let i = &p["imageinfo"][0];
            let (url, page) = (i["thumburl"].as_str()?, i["descriptionurl"].as_str()?);
            if i["mime"] != "image/jpeg"
                || !on_wikimedia(url)
                || !page.starts_with(&format!("{COMMONS}wiki/File:"))
            {
                return None;
            }
            let said = |k: &str| words_of(i["extmetadata"][k]["value"].as_str().unwrap_or(""));
            let title = p["title"].as_str()?.trim_start_matches("File:");
            let title = title.rsplit_once('.').map_or(title, |t| t.0);
            let by: Vec<String> = [said("Artist"), said("LicenseShortName")]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect();
            Some((
                json!({ "title": title.chars().take(60).collect::<String>(), "what": null,
                    "about": format!("Photo: {}", if by.is_empty() { "Wikimedia Commons".into() } else { by.join(", ") }),
                    "source_url": page }),
                url.to_string(),
            ))
        })
        .take(6)
        .collect()
}

/// The words of a small piece of HTML.
fn words_of(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect()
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
            let page = p["canonicalurl"].as_str()?;
            if !on_wikimedia(url)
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
pub(crate) async fn get(_: Out, url: &str, max: usize) -> Option<Vec<u8>> {
    fetch(url, max, "=https").await
}

/// The same from a program on this very computer, which has no HTTPS.
pub(crate) async fn get_here(_: Out, url: &str, max: usize) -> Option<Vec<u8>> {
    if !on_this_computer(url) {
        return None;
    }
    fetch(url, max, "=http").await
}

/// `http://localhost:PORT…` or `http://127.0.0.1:PORT…`, and no other host.
pub(crate) fn on_this_computer(url: &str) -> bool {
    ["http://localhost:", "http://127.0.0.1:"].iter().any(|h| {
        url.strip_prefix(h).is_some_and(|rest| {
            let port = rest.split(['/', '?', '#']).next().unwrap_or("");
            port.parse::<u16>().is_ok_and(|p| p > 0)
        })
    })
}

async fn fetch(url: &str, max: usize, proto: &str) -> Option<Vec<u8>> {
    let mut cmd = Command::new("curl");
    cmd.args(["-q", "-g", "-sSf", "--proto", proto, "--max-time", "12"])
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
    fn only_a_program_here_is_asked_without_https() {
        assert!(on_this_computer("http://localhost:4300/api?query=x"));
        assert!(on_this_computer("http://127.0.0.1:4300"));
        for bad in [
            "http://localhost:4300@evil.example/",
            "http://localhost.evil.example/",
            "http://127.0.0.1:/",
            "https://a.example",
        ] {
            assert!(!on_this_computer(bad), "{bad}");
        }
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
        // Commons: only photos, with the name of who made them and the licence.
        let f = |i: i64, mime: &str, page: &str| {
            json!({ "index": i, "title": "File:Red bike.jpg", "imageinfo": [{ "mime": mime,
                "thumburl": "https://upload.wikimedia.org/t.jpg", "descriptionurl": page,
                "extmetadata": { "Artist": { "value": "<a href=\"x\">A  Person</a>" }, "LicenseShortName": { "value": "CC BY 4.0" } } }] })
        };
        let v = json!({ "query": { "pages": {
            "1": f(1, "image/jpeg", "https://commons.wikimedia.org/wiki/File:Red_bike.jpg"),
            "2": f(2, "application/pdf", "https://commons.wikimedia.org/wiki/File:Book.pdf"),
            "3": f(3, "image/jpeg", "https://evil.example/wiki/File:Red_bike.jpg"),
        } } });
        let got = photos(&v);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].0["title"], json!("Red bike"));
        assert_eq!(got[0].0["about"], json!("Photo: A Person, CC BY 4.0"));
    }
}
