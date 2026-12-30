//! Bills (build step 15): the photo upload, the local reader, the photo itself.
//!
//! The reader (`readers/`, pwread) runs one bill at a time: it uses a local
//! vision model that takes minutes and most of the machine's memory. The
//! photo travels to it on stdin; the reader's own temporary copy lives in
//! `XDG_RUNTIME_DIR` (memory) and is removed when it exits.

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::tenancy::UserDb;
use axum::Json;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::{IntoResponse, Response};
use pennywise_store::{bill, bill_page, delivery, photo_fact, photo_turn};
use serde::Deserialize;
use serde_json::{Value, json};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

/// The largest photo accepted (a phone camera JPEG is 2-6 MB).
pub const MAX_PHOTO: usize = 12 * 1024 * 1024;

/// Bills waiting or being read, by bill id. The model's text is kept in
/// memory only while the bill is read, for the bill's own vault, and dropped
/// when the read ends; it is never logged.
pub type LiveMap = std::sync::Mutex<std::collections::HashMap<String, Live>>;

/// About this many bytes of the model's thinking are kept to show.
const THOUGHT_MAX: usize = 4000;

#[derive(Clone)]
pub struct Live {
    vault: String,
    /// waiting, reading
    stage: &'static str,
    text: String,
    /// The newest words of the model while it thinks, before its answer. Memory only.
    thought: String,
    /// When this bill was queued (its place in the line).
    order: u64,
    /// What the model does with it now: load, prompt, think, write, or nothing yet.
    step: &'static str,
    since: std::time::Instant,
    /// What it is asked for: read, retry or classify.
    job: String,
    model: String,
    /// The model runs on the server at home, not on this computer.
    home: bool,
    /// Why it does not: away, busy, blind, long or failed.
    why: &'static str,
    /// Tokens of the question with its photo (about), and of the answer so far.
    tokens_in: u64,
    tokens: u64,
    /// Tokens of the question that the model has looked at, of all of them.
    looked: (u64, u64),
}

impl Live {
    fn at(&mut self, step: &'static str) {
        if self.step != step {
            (self.step, self.since) = (step, std::time::Instant::now());
        }
    }
    /// A line of the reader about its model.
    fn state(&mut self, m: &Value) {
        let step = match m["step"].as_str() {
            Some("load") => "load",
            // It waits for the server at home: another job uses that.
            Some("home") => "home",
            Some("prompt") => "prompt",
            Some("look") => {
                self.looked = (
                    m["done"].as_u64().unwrap_or(0),
                    m["of"].as_u64().unwrap_or(0),
                );
                return;
            }
            Some("think") => {
                self.tokens += 1;
                self.says(m["said"].as_str().unwrap_or_default());
                "think"
            }
            _ => return,
        };
        self.at(step);
        if let Some(model) = m["model"].as_str() {
            // A new question.
            self.model = model.chars().take(80).collect();
            self.home = m["home"] == json!(true);
            self.why = ["away", "busy", "blind", "long", "failed"]
                .into_iter()
                .find(|w| m["why"] == *w)
                .unwrap_or("");
            self.job = m["job"]
                .as_str()
                .unwrap_or_default()
                .chars()
                .take(20)
                .collect();
            self.tokens_in = m["tokens_in"].as_u64().unwrap_or(0);
            self.tokens = 0;
            self.looked = (0, 0);
            self.thought.clear();
            if self.job == "retry" {
                self.text.clear();
            }
        }
    }
    /// The model's words beside the bill's own text: the newest ones are kept.
    fn says(&mut self, t: &str) {
        self.thought.push_str(t);
        if self.thought.len() > 2 * THOUGHT_MAX {
            let mut at = self.thought.len() - THOUGHT_MAX;
            while !self.thought.is_char_boundary(at) {
                at += 1;
            }
            self.thought.drain(..at);
        }
    }
    fn chunk(&mut self, t: &str) {
        self.at("write");
        self.tokens += 1;
        // The categories come after the bill, and the place of a display before it: not a part of its text.
        if matches!(self.job.as_str(), "classify" | "display" | "kind" | "same") {
            self.says(t);
        } else if self.text.len() + t.len() <= LIVE_TEXT_MAX {
            self.text.push_str(t);
        }
    }
}

/// A bill waits for the reader. Work that nobody waits for makes room.
pub(crate) fn one_waits(st: &AppState) -> bool {
    st.inner
        .bill_live
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .values()
        .any(|l| l.stage == "waiting")
}

/// Photos of this vault wait for the reader or are with it: the vault stays open for them, also when
/// the app is closed on every device.
pub(crate) fn pending(st: &AppState, vault_id: &str) -> bool {
    st.inner
        .bill_live
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .values()
        .any(|l| l.vault == vault_id && l.stage != "failed")
}

/// So many photos can be read at the same time now (a reader says it when it is ready): all places but
/// the `busy` ones that no photo of ours uses, because another program works there.
fn places(st: &AppState, all: usize, busy: usize) {
    let mut now = st
        .inner
        .places
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let ours = now.saturating_sub(st.inner.readers.available_permits());
    let n = all.saturating_sub(busy.saturating_sub(ours)).clamp(1, 4);
    if n > *now {
        st.inner.readers.add_permits(n - *now);
        st.inner.prepared.add_permits(n - *now);
        *now = n;
    }
    // Fewer: only a turn that is free goes away now, the others at the next look.
    while *now > n {
        let (Ok(a), Ok(b)) = (
            st.inner.readers.try_acquire(),
            st.inner.prepared.try_acquire(),
        ) else {
            break;
        };
        a.forget();
        b.forget();
        *now -= 1;
    }
}

/// Work on pictures that nobody waits for: it goes on when no photo waits or is read.
async fn after_the_photos(st: &AppState) {
    loop {
        let any = st
            .inner
            .bill_live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .values()
            .any(|l| l.stage != "failed");
        if !any {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
}

const LIVE_TEXT_MAX: usize = 256 * 1024;

fn live_set(st: &AppState, id: &str, f: impl FnOnce(&mut Live)) {
    let mut m = st
        .inner
        .bill_live
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(l) = m.get_mut(id) {
        f(l);
    }
}

/// `GET /api/v1/bills/{id}/live`: the read so far, and the bill's place in the line.
pub async fn live(
    State(st): State<AppState>,
    db: UserDb,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let found = {
        let m = st
            .inner
            .bill_live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        m.get(&id).is_some_and(|l| l.vault == db.vault_id())
    };
    if !found {
        // A read the server never finished starts again when someone watches it.
        let id2 = id.clone();
        let reading = db
            .with(move |v| {
                Ok(v.main
                    .query_row(
                        "SELECT state = 'reading' FROM bill WHERE id = ?1 AND deleted_at IS NULL",
                        [&id2],
                        |r| r.get::<_, bool>(0),
                    )
                    .unwrap_or(false))
            })
            .await?;
        if !reading {
            return Err(ApiError::not_found());
        }
        spawn_read(st.clone(), db.clone(), id.clone());
    }
    let mut m = st
        .inner
        .bill_live
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(l) = m.get(&id).filter(|l| l.vault == db.vault_id()).cloned() else {
        return Err(ApiError::not_found());
    };
    if l.stage == "failed" {
        // Told once: the next search starts clean.
        m.remove(&id);
        return Ok(Json(json!({ "stage": "failed", "text": l.text })));
    }
    let mine: Vec<u64> = m
        .values()
        .filter(|o| o.vault == l.vault && o.stage != "failed")
        .map(|o| o.order)
        .collect();
    let place = mine.iter().filter(|o| **o <= l.order).count();
    // What has the model now, while this bill waits.
    let other = m.values().any(|o| !matches!(o.stage, "waiting" | "failed"));
    drop(m);
    let behind = match l.stage {
        "waiting" if other => "bill",
        "waiting" if crate::guess::is_running(&st) => "ai",
        "waiting" => "pictures",
        _ => "",
    };
    Ok(Json(json!({
        "stage": l.stage, "text": l.text, "place": place, "of": mine.len(), "behind": behind,
        "step": l.step, "seconds": l.since.elapsed().as_secs(), "job": l.job, "model": l.model, "home": l.home, "why": l.why,
        "tokens_in": l.tokens_in, "tokens": l.tokens, "thought": l.thought,
        "looked": l.looked.0, "look_of": l.looked.1,
    })))
}

/// The kind of image, from its first bytes (the header is not trusted).
pub(crate) fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UploadQuery {
    /// The payment the bill is for, when the user adds it from that payment.
    txn: Option<String>,
    /// `read=0`: do not run the local reader (an import sends the content
    /// it already has with `bill.read`).
    read: Option<u8>,
    /// The bill this is another photo of (a second screenshot of one order).
    page_of: Option<String>,
    /// When the picture was made, as the phone says it ("2026-12-22 19:51:34"). The photo's own date wins.
    taken: Option<String>,
    /// `weak=1`: that is the date of the file only, which a download changes.
    weak: Option<u8>,
}

/// What the app says about the file, for "Photo info": percent-encoded JSON in a header, because a name in
/// the address could end in the log of a proxy. Not usable: left out, the photo counts.
fn came(h: &HeaderMap) -> photo_fact::Came {
    header_json(h, "x-pw-photo", 4096).unwrap_or_default()
}

/// The items the device read on the photo (`x-pw-items`, JSON in percent encoding).
fn seen(h: &HeaderMap) -> Value {
    header_json(h, "x-pw-items", 16_384).unwrap_or(Value::Null)
}

fn header_json<T: serde::de::DeserializeOwned>(
    h: &HeaderMap,
    name: &str,
    most: usize,
) -> Option<T> {
    h.get(name)
        .filter(|v| v.len() <= most)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| {
            let mut out = Vec::with_capacity(s.len());
            let mut b = s.bytes();
            while let Some(c) = b.next() {
                out.push(if c != b'%' {
                    c
                } else {
                    let hex = [b.next()?, b.next()?];
                    u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?
                });
            }
            serde_json::from_slice(&out).ok()
        })
}

/// `POST /api/v1/bills`: the body is the photo itself.
pub async fn upload(
    State(st): State<AppState>,
    db: UserDb,
    Query(q): Query<UploadQuery>,
    headers: HeaderMap,
    body: Body,
) -> ApiResult<Json<Value>> {
    let mut came = came(&headers);
    let seen = seen(&headers);
    if q.read == Some(0) {
        came.way = Some("import".into());
    }
    let bytes = axum::body::to_bytes(body, MAX_PHOTO)
        .await
        .map_err(|_| ApiError::invalid("the photo is larger than 12 MB"))?;
    let mime =
        sniff(&bytes).ok_or_else(|| ApiError::invalid("a bill is a JPEG, PNG or WebP photo"))?;
    let ((id, new), other) = db
        .with(move |v| {
            let mut other = false;
            let got: ApiResult<(String, bool)> = (|| {
            let blob = bill::put_photo(&v.blobs, &bytes, mime)?;
            photo_fact::keep(&v.blobs, &blob, &photo_fact::read(&bytes), came)?;
            // The very same photo again: the bill that is here already is meant. An import (`read=0`) brings its own reading: always a bill of its own.
            if q.page_of.is_none()
                && q.read != Some(0)
                && let Some((id, txn)) = pennywise_store::bill_copy::of_photo(&v.main, &blob)?
            {
                match (&q.txn, &txn) {
                    (Some(a), None) => {
                        UserDb::server_cmd(v, "bill.link", &json!({ "id": id, "txn_id": a }))?;
                        return Ok((id, false));
                    }
                    // Also when it is the bill of another payment: the same photo is never read again.
                    _ => {
                        other = q.txn.is_some() && q.txn != txn;
                        return Ok((id, false));
                    }
                }
            }
            // The rest of a PDF sent again after a break: a page that this bill has stays one page.
            if let Some(main) = &q.page_of
                && let Some(id) = pennywise_store::bill_copy::page_of_photo(&v.main, main, &blob)?
            {
                return Ok((id, false));
            }
            let own = pennywise_store::exif::photo_info(&bytes).taken;
            let r = UserDb::server_cmd(
                v,
                "bill.add",
                &json!({ "blob_id": blob, "mime": mime, "txn_id": q.txn, "taken": own.clone().or(q.taken), "taken_weak": own.is_none() && q.weak == Some(1), "seen": if seen.is_array() { seen.clone() } else { json!([]) } }),
            )?;
            let id = r["id"].as_str().unwrap_or_default().to_string();
            if let Some(main) = q.page_of {
                let args = json!({ "id": main, "page_id": id });
                if let Err(e) = UserDb::server_cmd(v, "bill.join", &args) {
                    // No bill to join: no stray photo stays behind.
                    UserDb::server_cmd(v, "bill.remove", &json!({ "id": id }))?;
                    return Err(e);
                }
            }
            Ok((id, true))
            })();
            Ok((got?, other))
        })
        .await?;
    db.changed().await;
    if new {
        // The small copy is ready before the list asks for it.
        let (db, id) = (db.clone(), id.clone());
        tokio::spawn(async move { small_photo(db, Path(id)).await.map(drop) });
    }
    if new && q.read != Some(0) {
        spawn_read(st, db, id.clone());
    }
    Ok(Json(json!({ "id": id, "here": !new, "other": other })))
}

/// `POST /api/v1/bills/{id}/read`: read a bill again (after a failure, or a
/// read the server never finished).
pub async fn reread(
    State(st): State<AppState>,
    db: UserDb,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let stage = st
        .inner
        .bill_live
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&id)
        .map(|l| l.stage);
    match stage {
        Some("categories") => {
            return Err(ApiError::invalid(
                "the categories of this bill are being found; try again in a few minutes",
            ));
        }
        Some("failed") | None => {}
        Some(_) => return Ok(Json(json!({ "id": id, "state": "reading" }))),
    }
    let id2 = id.clone();
    db.with(move |v| {
        let manual: Option<bool> = v
            .main
            .query_row(
                "SELECT coalesce(json_extract(details, '$.manual'), 0) = 1 FROM bill \
                 WHERE id = ?1 AND deleted_at IS NULL",
                [&id2],
                |r| r.get(0),
            )
            .ok();
        match manual {
            None => return Err(ApiError::not_found()),
            Some(true) => {
                return Err(ApiError::invalid(
                    "this bill was typed by hand: there is no photo to read",
                ));
            }
            Some(false) => {}
        }
        // Show "Reading..." at once; the read sets read or failed when done.
        UserDb::server_cmd(v, "bill.reading", &json!({ "id": id2 }))?;
        Ok(())
    })
    .await?;
    db.changed().await;
    spawn_read(st, db, id.clone());
    Ok(Json(json!({ "id": id, "state": "reading" })))
}

/// `POST /api/v1/bills/{id}/categories`: find the categories of the bill and
/// its items from their names. No photo is read and nothing else on the bill
/// changes. `live` tells how it goes: gone when done, `failed` with the reason.
pub async fn categories(
    State(st): State<AppState>,
    db: UserDb,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let id2 = id.clone();
    let mut req = db
        .with(move |v| {
            let mut r = bill::to_classify(&v.main, &id2)?.ok_or_else(ApiError::not_found)?;
            r["categories"] = bill::reader_categories(&v.main)?;
            Ok(r)
        })
        .await?;
    if req["items"].as_array().is_none_or(Vec::is_empty) {
        return Err(ApiError::invalid("this bill has no items to go by"));
    }
    if !queue(&st, &db, &id) {
        return Err(ApiError::invalid("this bill is with the reader already"));
    }
    req["t"] = json!("classify");
    let out = json!({ "id": id, "state": "categories" });
    tokio::spawn(async move {
        let found = async {
            let _turn = st
                .inner
                .readers
                .acquire()
                .await
                .map_err(|_| "the server is stopping".to_string())?;
            live_set(&st, &id, |l| (l.stage, l.since) = ("categories", std::time::Instant::now()));
            let found = run_reader(&st, &db, &id, format!("{req}\n"), "categories").await?;
            let args = json!({
                "id": id, "names": req["items"], "category": found["category"], "items": found["items"],
            });
            db.with(move |v| UserDb::server_cmd(v, "bill.categories", &args))
                .await
                .map_err(|_| "the categories could not be saved".to_string())
        }
        .await;
        match found {
            Ok(_) => {
                st.inner
                    .bill_live
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .remove(&id);
            }
            Err(msg) => live_set(&st, &id, |l| {
                l.stage = "failed";
                l.text = msg;
            }),
        }
        db.changed().await;
    });
    Ok(Json(out))
}

/// `GET /api/v1/bills/{id}/photo`.
pub async fn photo(db: UserDb, Path(id): Path<String>) -> ApiResult<Response> {
    let ((mime, bytes), turn) = db
        .read(move |v| {
            let p = bill::photo(&v.main, &v.blobs, &id)?.ok_or_else(ApiError::not_found)?;
            Ok((p, turn_of(v, &id)?))
        })
        .await?;
    upright(&mime, bytes, turn).await
}

fn turn_of(v: &pennywise_store::vault::Vault, id: &str) -> ApiResult<u16> {
    Ok(match photo_turn::blob(&v.main, id)? {
        Some(b) => photo_turn::of(&v.blobs, &b)?.unwrap_or(0),
        None => 0,
    })
}

/// The picture as it is shown: turned upright when it lies on its side or on its head.
async fn upright(mime: &str, bytes: Vec<u8>, turn: u16) -> ApiResult<Response> {
    if turn == 0 {
        return Ok(picture(mime, bytes));
    }
    let _two = BIG.acquire().await;
    let (bytes, turned) = tokio::task::spawn_blocking(move || {
        let t = opened(&bytes).and_then(|i| {
            let i = match turn {
                90 => i.rotate90(),
                180 => i.rotate180(),
                _ => i.rotate270(),
            };
            jpeg(i, 92)
        });
        (bytes, t)
    })
    .await
    .map_err(|_| ApiError::internal())?;
    Ok(match turned {
        Some(j) => picture("image/jpeg", j),
        None => picture(mime, bytes),
    })
}

#[derive(Deserialize)]
pub struct Turn {
    /// Clockwise degrees from the photo as it was sent: 0, 90, 180 or 270.
    #[serde(default)]
    turn: Option<i64>,
}

/// `POST /api/v1/bills/{id}/turn`: the user turned the photo; it stays that way up on every device.
pub async fn turn(
    db: UserDb,
    Path(id): Path<String>,
    Json(t): Json<Turn>,
) -> ApiResult<Json<Value>> {
    let said = t.turn;
    db.with(move |v| {
        // Another user's bill is not found, whatever the body says.
        let blob = photo_turn::blob(&v.main, &id)?.ok_or_else(ApiError::not_found)?;
        let turn = t
            .turn
            .ok_or_else(|| ApiError::invalid("say how far to turn it"))?;
        match photo_turn::keep(&v.blobs, &blob, turn, true)? {
            true => Ok(()),
            false => Err(ApiError::invalid("a photo turns by 90 degrees")),
        }
    })
    .await?;
    db.changed().await;
    Ok(Json(json!({ "turn": said })))
}

/// `GET /api/v1/bills/{id}/photo/small`: the photo for a list. It is made one time and kept in the vault.
pub async fn small_photo(db: UserDb, Path(id): Path<String>) -> ApiResult<Response> {
    let id2 = id.clone();
    // A page asks for dozens of these at once: two at a time, so that its lists always find a reader.
    static READS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let turn = READS.acquire().await;
    let ((blob, jpeg), way) = db
        .read(move |v| {
            let p = bill::small_photo(&v.main, &v.blobs, &id2)?.ok_or_else(ApiError::not_found)?;
            Ok((p, turn_of(v, &id2)?))
        })
        .await?;
    if let Some(j) = jpeg.as_ref().filter(|j| !j.is_empty()) {
        return upright("image/jpeg", j.clone(), way).await;
    }
    let (mime, bytes) = db
        .read(move |v| bill::photo(&v.main, &v.blobs, &id)?.ok_or_else(ApiError::not_found))
        .await?;
    drop(turn);
    if jpeg.is_some() {
        return upright(&mime, bytes, way).await;
    }
    let two = BIG.acquire().await;
    let (bytes, small) = tokio::task::spawn_blocking(move || {
        let s = smaller(&bytes);
        (bytes, s)
    })
    .await
    .map_err(|_| ApiError::internal())?;
    drop(two);
    let keep = small.clone().unwrap_or_default();
    // The answer does not wait for a save that is running.
    tokio::spawn(async move {
        let _ = db
            .aside(move |v| Ok(bill::put_small(&v.blobs, &blob, &keep)?))
            .await;
    });
    match small {
        Some(j) => upright("image/jpeg", j, way).await,
        None => upright(&mime, bytes, way).await,
    }
}

/// A big photo takes tens of MB while it is open: two at a time.
static BIG: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

/// The widest and the highest a small copy may be: a tile of a phone with a sharp screen.
const SMALL: (u32, u32) = (480, 960);

/// A smaller JPEG of a photo, the right way up. None: it does not open, or it is small already.
fn smaller(photo: &[u8]) -> Option<Vec<u8>> {
    if photo.len() < 60_000 {
        return None;
    }
    let i = opened(photo)?;
    let i = if i.width() > SMALL.0 || i.height() > SMALL.1 {
        i.thumbnail(SMALL.0, SMALL.1)
    } else {
        i
    };
    jpeg(i, 80).filter(|out| out.len() < photo.len())
}

fn jpeg(i: image::DynamicImage, quality: u8) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .encode_image(&i.into_rgb8())
        .ok()?;
    Some(out)
}

/// The picture of a photo, the way its Exif says. None: it does not open.
fn opened(photo: &[u8]) -> Option<image::DynamicImage> {
    use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
    let mut r = ImageReader::new(std::io::Cursor::new(photo))
        .with_guessed_format()
        .ok()?;
    // A small file can say that it is huge.
    let mut most = Limits::default();
    most.max_image_width = Some(20_000);
    most.max_image_height = Some(20_000);
    most.max_alloc = Some(256 * 1024 * 1024);
    r.limits(most);
    let mut d = r.into_decoder().ok()?;
    let turn = d.orientation().ok()?;
    let mut i = DynamicImage::from_decoder(d).ok()?;
    i.apply_orientation(turn);
    Some(i)
}

/// The photo of a bill never changes, so the browser may keep it for a day.
fn picture(mime: &str, bytes: Vec<u8>) -> Response {
    let mut h = HeaderMap::new();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(mime).unwrap_or(HeaderValue::from_static("image/jpeg")),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    (h, bytes).into_response()
}

/// `GET /api/v1/bills/{id}/photo/info`: what the photo says about itself, and how it came here. A photo
/// from before this was kept is read now, once.
pub async fn photo_info(db: UserDb, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let (blob, mut info, bytes) = db
        .read(move |v| {
            let (blob, info) =
                photo_fact::view(&v.main, &v.blobs, &id)?.ok_or_else(ApiError::not_found)?;
            let bytes = match info["photo"].is_null() {
                true => bill::photo(&v.main, &v.blobs, &id)?.map(|(_, b)| b),
                false => None,
            };
            Ok((blob, info, bytes))
        })
        .await?;
    if let Some(bytes) = bytes {
        let facts = photo_fact::read(&bytes);
        info["photo"] = facts.clone();
        // The answer does not wait for a save that is running.
        tokio::spawn(async move {
            let none = photo_fact::Came::default();
            let _ = db
                .aside(move |v| Ok(photo_fact::keep(&v.blobs, &blob, &facts, none)?))
                .await;
        });
    }
    Ok(Json(info))
}

/// `GET /api/v1/bills/{id}/items/{line}/photo`.
pub async fn item_photo(
    db: UserDb,
    Path((id, line)): Path<(String, String)>,
) -> ApiResult<Response> {
    // A line that is not a number is just a photo that is not there.
    let line: i64 = line.parse().unwrap_or(-1);
    let (mime, bytes) = db
        .read(move |v| {
            bill::item_photo(&v.main, &v.blobs, &id, line)?.ok_or_else(ApiError::not_found)
        })
        .await?;
    let mut h = HeaderMap::new();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&mime).unwrap_or(HeaderValue::from_static("image/png")),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=300"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok((h, bytes).into_response())
}

/// `POST /api/v1/bills/{id}/item-photos`: cut a photo of each item out of the
/// bill photo. The cropper runs in the sandbox; the bill goes in on stdin and
/// the pictures come back on stdout, so nothing is written outside the vault.
pub async fn item_photos(
    State(st): State<AppState>,
    db: UserDb,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    Ok(Json(crop(&st, &db, id).await?))
}

/// Photos that are here twice go away by themselves (`bill_copy` says which). Nothing is logged when
/// there is none.
async fn drop_copies(db: &UserDb) {
    let n = db
        .with(|v| {
            let pairs: Vec<Value> = pennywise_store::bill_copy::find(&v.main)?
                .into_iter()
                .map(|(keep, drop)| json!({ "keep": keep, "drop": drop }))
                .collect();
            if pairs.is_empty() {
                return Ok(json!(0));
            }
            Ok(UserDb::server_cmd(v, "bill.drop_copies", &json!({ "pairs": pairs }))?["n"].clone())
        })
        .await;
    if n.is_ok_and(|n| n != json!(0)) {
        db.changed().await;
    }
}

/// A pump's slip could be taken for a dashboard, with every field empty. Each of those photos is
/// read once more, one after the other: a new photo of the user goes in between.
async fn dashboards_again(st: &AppState, db: &UserDb) {
    let ids = db
        .with(|v| Ok(pennywise_store::bill_kind::empty_dashboards(&v.main)?))
        .await
        .unwrap_or_default();
    for id in ids.into_iter().take(12) {
        spawn_read(st.clone(), db.clone(), id.clone());
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let m = st
                .inner
                .bill_live
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !busy(&m, &id) {
                break;
            }
        }
        // Locked meanwhile: the next start goes on from here.
        if db.with(|_| Ok(())).await.is_err() {
            return;
        }
    }
}

fn looked(st: &AppState) -> std::sync::MutexGuard<'_, Vec<String>> {
    st.inner
        .looked
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Older photos: which way up is each one? Without a model, and only when no photo waits.
async fn turn_old(st: &AppState, db: &UserDb) {
    if st.cfg().reader.is_empty() {
        return;
    }
    let ids = db
        .with(|v| Ok(photo_turn::unknown(&v.main, &v.blobs, 2000)?))
        .await
        .unwrap_or_default();
    for id in ids {
        after_the_photos(st).await;
        let (of, blob_of) = (id.clone(), id.clone());
        // Locked meanwhile: the next visit goes on from here.
        let Ok(Some((_, bytes))) = db
            .with(move |v| Ok(bill::photo(&v.main, &v.blobs, &of)?))
            .await
        else {
            return;
        };
        let req = format!(
            "{}\n",
            json!({ "t": "turn", "image_b64": data_encoding::BASE64.encode(&bytes) })
        );
        drop(bytes);
        let turn = match run_reader(st, db, &id, req, "turn").await {
            Ok(m) => m["turn"].as_i64().unwrap_or(0),
            Err(_) => 0,
        };
        let _ = keep_turn(db, blob_of, turn).await;
        if turn != 0 {
            db.changed().await;
        }
    }
}

async fn keep_turn(db: &UserDb, id: String, turn: i64) -> ApiResult<()> {
    db.with(move |v| {
        if let Some(b) = photo_turn::blob(&v.main, &id)? {
            photo_turn::keep(&v.blobs, &b, turn, false)?;
        }
        Ok(())
    })
    .await
}

/// Look for copies, then cut the pictures of the older bills, one at a time and never beside the
/// reader. Once for each vault while the server runs; a bill that was looked at
/// is not looked at again.
fn crop_old(st: &AppState, db: &UserDb) {
    let vault = db.vault_id().to_string();
    if db.demo {
        return;
    }
    {
        let mut l = looked(st);
        if l.contains(&vault) {
            return;
        }
        l.push(vault.clone());
    }
    let (st, db) = (st.clone(), db.clone().quiet());
    let cut = cutter(&st);
    tokio::spawn(async move {
        drop_copies(&db).await;
        if let Ok(_turn) = st.inner.readers.acquire().await {
            same_photos(&st, &db, None).await;
        }
        turn_old(&st, &db).await;
        dashboards_again(&st, &db).await;
        if st.cfg().cropper.is_empty()
            || !crate::tune::mine(&db).await.is_ok_and(|s| s.on("item_cut"))
        {
            return;
        }
        let mut ids = db.with(move |v| Ok(bill::uncropped(&v.main, cut)?)).await;
        for id in ids.as_mut().map(std::mem::take).unwrap_or_default() {
            let Ok(_turn) = st.inner.readers.acquire().await else {
                return;
            };
            // Locked meanwhile: the next visit goes on from here.
            if db.with(|_| Ok(())).await.is_err() {
                ids = Err(ApiError::not_found());
                break;
            }
            if crop(&st, &db, id).await.is_err() {
                tracing::warn!("the pictures of a bill's items could not be cut");
            }
        }
        if ids.is_err() {
            looked(&st).retain(|v| *v != vault);
        }
    });
}

/// Which cutter this server has (`bill::ItemPhotos::cut`). Raised when it finds
/// more than before, so that old bills get one more look: 5 and 6 also find
/// small flat products (a shoe) beside their names, at every screen size.
pub(crate) fn cutter(st: &AppState) -> i64 {
    if st.cfg().mirage { 6 } else { 5 }
}

async fn crop(st: &AppState, db: &UserDb, id: String) -> ApiResult<Value> {
    let id2 = id.clone();
    let (photo, items, kind) = db
        .with(move |v| {
            let p = bill::photo(&v.main, &v.blobs, &id2)?.ok_or_else(ApiError::not_found)?;
            Ok((
                p,
                bill::items_for_crop(&v.main, &id2)?,
                bill::cut_kind(&v.main, &id2)?,
            ))
        })
        .await?;
    if items.is_empty() && kind != "movie" {
        return Err(ApiError::invalid("this bill has no items"));
    }
    let Some((prog, args)) = st.cfg().cropper.split_first() else {
        return Err(ApiError::invalid(
            "cropping product photos is not set up on this server",
        ));
    };
    let mut cmd = Command::new(prog);
    cmd.args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    for k in ["PATH", "HOME", "LANG"] {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    let mut child = cmd
        .spawn()
        .map_err(|_| ApiError::invalid("the cropper could not start"))?;
    let req = json!({
        "name": "bill",
        "kind": kind,
        "image_b64": data_encoding::BASE64.encode(&photo.1),
        "mime": photo.0,
        "items": items.iter().map(|(_, d, q, a)| json!({ "description": d, "qty": q, "amount": a })).collect::<Vec<_>>(),
    })
    .to_string();
    drop(photo);
    let mut stdin = child.stdin.take().expect("piped");
    let mut stdout = child.stdout.take().expect("piped");
    tokio::spawn(async move {
        let _ = stdin.write_all(req.as_bytes()).await;
        let _ = stdin.shutdown().await;
    });
    let mut buf = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(200), async {
        (&mut stdout)
            .take(40 * 1024 * 1024)
            .read_to_end(&mut buf)
            .await
    })
    .await;
    let _ = child.kill().await;
    if !matches!(read, Ok(Ok(_))) {
        return Err(ApiError::invalid("the cropper did not finish"));
    }
    let out: Value = serde_json::from_slice(&buf)
        .map_err(|_| ApiError::invalid("the cropper sent something unreadable"))?;
    if let Some(e) = out.get("error").and_then(Value::as_str) {
        return Err(ApiError::invalid(e.chars().take(120).collect::<String>()));
    }
    // The look counts for what really ran. A poster needs no Mirage.
    let cut = if kind == "movie" || out["mirage"] == json!(true) {
        cutter(st)
    } else {
        1
    };
    let poster: Option<(Vec<u8>, Value)> = out.get("poster").and_then(|p| {
        let png = data_encoding::BASE64
            .decode(p.get("png_b64")?.as_str()?.as_bytes())
            .ok()?;
        (png.starts_with(b"\x89PNG") && png.len() < 4_000_000).then(|| (png, p.clone()))
    });
    let crops: Vec<(usize, Vec<u8>, Value)> = out
        .get("items")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    let i = c.get("i")?.as_u64()? as usize;
                    let png = data_encoding::BASE64
                        .decode(c.get("png_b64")?.as_str()?.as_bytes())
                        .ok()?;
                    (i < items.len() && png.starts_with(b"\x89PNG") && png.len() < 4_000_000)
                        .then(|| (i, png, c.clone()))
                })
                .collect()
        })
        .unwrap_or_default();
    let lines: Vec<(i64, String)> = items.iter().map(|x| (x.0, x.1.clone())).collect();
    let id3 = id.clone();
    let poster_of = id.clone();
    let photos = db
        .with(move |v| {
            let mut out = Vec::new();
            // A poster that is there (found before, or picked by the user) stays.
            let has = bill::item_photo(&v.main, &v.blobs, &poster_of, bill::POSTER)?.is_some();
            if let Some((png, p)) = poster.filter(|_| !has) {
                let blob = bill::put_photo(&v.blobs, &png, "image/png")?;
                let c = p.get("crop").cloned().unwrap_or(Value::Null);
                out.push(json!({ "line": 0, "poster": true, "blob_id": blob,
                    "x": c.get("x"), "y": c.get("y"), "w": c.get("w"), "h": c.get("h") }));
            }
            for (i, png, c) in crops {
                let blob = bill::put_photo(&v.blobs, &png, "image/png")?;
                let crop = c.get("crop").cloned().unwrap_or(Value::Null);
                out.push(json!({
                    "line": lines[i].0, "name": lines[i].1, "blob_id": blob,
                    "x": crop.get("x"), "y": crop.get("y"), "w": crop.get("w"), "h": crop.get("h"),
                    "confidence": c.get("confidence"),
                }));
            }
            Ok(out)
        })
        .await?;
    tracing::info!(cut, pictures = photos.len(), "item pictures looked for");
    let args = json!({ "id": id3, "photos": photos, "cut": cut });
    let saved = db
        .with(move |v| UserDb::server_cmd(v, "bill.item_photos", &args))
        .await?;
    // Nothing new to show: an open tab does not have to ask again (that would count as use).
    if saved["n"] != json!(0) {
        db.changed().await;
    }
    Ok(json!({ "id": id, "found": saved["n"], "lines": items.len() }))
}

/// `GET /api/v1/views/bills`.
pub async fn list(State(st): State<AppState>, db: UserDb) -> ApiResult<Json<Value>> {
    let lists = db
        .read_kept("bills", |v| {
            let today = delivery::today(&v.main)?;
            Ok((
                bill::list(&v.main)?,
                bill::unread(&v.main)?,
                bill_page::suggest(&v.main)?,
                delivery::list(&v.main, today)?,
                photo_turn::list(&v.main, &v.blobs)?,
            ))
        })
        .await?;
    let (bills, unread, same_order, deliveries, turns) = &*lists;
    // A read the server never finished (it stopped, or the vault locked)
    // starts again.
    let stuck: Vec<String> = {
        let m = st
            .inner
            .bill_live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        unread.iter().filter(|id| !busy(&m, id)).cloned().collect()
    };
    for id in stuck {
        // The list can be a moment old: is it still not read?
        let id2 = id.clone();
        let open = db
            .with(move |v| Ok(bill::unread(&v.main)?.contains(&id2)))
            .await;
        if !open.unwrap_or(false) {
            continue;
        }
        spawn_read(st.clone(), db.clone(), id);
    }
    crop_old(&st, &db);
    let same_order = with_adds(&st, &db, same_order.clone()).await?;
    Ok(Json(
        json!({ "bills": bills, "same_order": same_order, "deliveries": deliveries, "turns": turns }),
    ))
}

/// A bill that waits for the reader or is with it (not one whose last try failed).
fn busy(m: &std::collections::HashMap<String, Live>, id: &str) -> bool {
    m.get(id).is_some_and(|l| l.stage != "failed")
}

/// Put a bill in the reader's line. False: it is there already. Polls race, so
/// only the first caller starts the work.
fn queue(st: &AppState, db: &UserDb, id: &str) -> bool {
    static ORDER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut m = st
        .inner
        .bill_live
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if busy(&m, id) {
        return false;
    }
    m.insert(
        id.to_string(),
        Live {
            vault: db.vault_id().to_string(),
            stage: "waiting",
            text: String::new(),
            thought: String::new(),
            order: ORDER.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            step: "",
            since: std::time::Instant::now(),
            job: String::new(),
            model: String::new(),
            home: false,
            why: "",
            tokens_in: 0,
            tokens: 0,
            looked: (0, 0),
        },
    );
    true
}

fn spawn_read(st: AppState, db: UserDb, id: String) {
    if !queue(&st, &db, &id) {
        return;
    }
    tokio::spawn(async move {
        let outcome = read_one(&st, &db, &id).await;
        if matches!(&outcome, Err(e) if e == HERE_ALREADY) {
            st.inner
                .bill_live
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(&id);
            db.changed().await;
            return;
        }
        if let Some(t) = outcome.as_ref().ok().and_then(|b| b["turn"].as_i64()) {
            let _ = keep_turn(&db, id.clone(), t).await;
        }
        let (name, args) = match outcome {
            Ok(bill) => ("bill.read", bill_args(&id, bill)),
            Err(msg) => ("bill.failed", json!({ "id": id, "error": msg })),
        };
        // The vault may have locked meanwhile: the bill then stays "reading"
        // and the bills page offers to read it again.
        let r = db.with(move |v| UserDb::server_cmd(v, name, &args)).await;
        if r.is_err() {
            tracing::warn!("a bill read could not be saved");
        }
        // Only now: while the result is unsaved the bill still says
        // "reading", and a poll without this entry would start a second read.
        st.inner
            .bill_live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&id);
        db.changed().await;
        drop_copies(&db).await;
        // The first photo could not be read, and this one could: the failed one goes.
        let id2 = id.clone();
        let again = r.is_ok()
            && name == "bill.read"
            && db
                .with(move |v| {
                    Ok(pennywise_store::bill_copy::like_a_failed_one(
                        &v.main, &v.blobs, &id2,
                    )?)
                })
                .await
                .unwrap_or(false);
        if again && let Ok(_turn) = st.inner.readers.acquire().await {
            same_photos(&st, &db, Some(&id)).await;
        }
        // A shop bill has pictures of its items, a movie ticket its poster: it is there before the
        // ticket is opened.
        let id2 = id.clone();
        let kind = db
            .with(move |v| Ok(bill::cut_kind(&v.main, &id2)?))
            .await
            .unwrap_or_default();
        let Ok(set) = crate::tune::mine(&db).await else {
            return; // locked
        };
        let read = r.is_ok() && name == "bill.read";
        let poster = read
            && kind == "movie"
            && set.on("net_films")
            && set.on("poster_auto")
            && crate::poster::by_itself(&st, &db, &id).await;
        let shop = (kind == "bill" || kind == "movie") && !poster;
        let cut = shop && set.on("item_cut") && read && !st.cfg().cropper.is_empty();
        // No items (another kind of photo) is not a fault.
        if cut {
            after_the_photos(&st).await;
        }
        if cut && let Ok(_turn) = st.inner.readers.acquire().await {
            let _ = crop(&st, &db, id).await;
        }
    });
}

/// The reader's bill line, as `bill.read` takes it.
fn bill_args(id: &str, b: Value) -> Value {
    let mut details = serde_json::Map::new();
    for k in [
        "items",
        "taxes",
        "fees",
        "category",
        "time",
        "gstin",
        "invoice_no",
        "subtotal",
        "discount",
        "round_off",
        "platform",
        "order_id",
        "delivery_date",
        "payment_method",
        "saved",
        "warnings",
        "confidence",
        "kind",
        "kind_sure",
        "upi",
        "ticket",
        "salary",
        "trip",
        "fuel",
        "same_lines",
        "printed_on",
    ] {
        if let Some(v) = b.get(k).filter(|v| !v.is_null()) {
            details.insert(k.into(), v.clone());
        }
    }
    json!({
        "id": id,
        "merchant": b.get("merchant").and_then(Value::as_str),
        "date": b.get("date").and_then(Value::as_str),
        "total": b.get("total").and_then(Value::as_f64),
        "tax_total": b.get("tax_total").and_then(Value::as_f64),
        "details": Value::Object(details),
    })
}

async fn read_one(st: &AppState, db: &UserDb, id: &str) -> Result<Value, String> {
    let _prepared = st
        .inner
        .prepared
        .acquire()
        .await
        .map_err(|_| "the server is stopping".to_string())?;
    // The same picture is here already, in another file: nothing to read.
    if first_read(db, id).await && same_photos(st, db, Some(id)).await {
        return Err(HERE_ALREADY.into());
    }
    let id2 = id.to_string();
    let (photo, cats, kind, taken, weak, turn, seen) = db
        .with(move |v| {
            let p = bill::photo(&v.main, &v.blobs, &id2)?.ok_or_else(ApiError::not_found)?;
            let kind = pennywise_store::bill_kind::chosen(&v.main, &id2)?;
            let (taken, weak): (Option<String>, bool) = v
                .main
                .query_row(
                    "SELECT json_extract(details, '$.taken'), coalesce(json_extract(details, '$.taken_weak'), 0) = 1 FROM bill WHERE id = ?1",
                    [&id2],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(pennywise_store::Error::from)?;
            let seen: Option<String> = v
                .main
                .query_row("SELECT json_extract(details, '$.seen') FROM bill WHERE id = ?1", [&id2], |r| r.get(0))
                .map_err(pennywise_store::Error::from)?;
            let seen: Value = seen.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
            let turn = match photo_turn::blob(&v.main, &id2)? {
                Some(b) => photo_turn::chosen(&v.blobs, &b)?,
                None => None,
            };
            Ok((
                p,
                bill::reader_categories(&v.main)?,
                kind,
                taken,
                weak,
                turn,
                seen,
            ))
        })
        .await
        .map_err(|_| "the bill is no longer there".to_string())?;
    let ext = match photo.0.as_str() {
        "image/png" => "bill.png",
        "image/webp" => "bill.webp",
        _ => "bill.jpg",
    };
    let mut req = json!({
        "t": "read", "name": ext, "categories": cats, "kind": kind, "taken": taken, "weak": weak, "turn": turn, "hold": true, "seen": seen,
        "image_b64": data_encoding::BASE64.encode(&photo.1),
    })
    .to_string();
    req.push('\n');
    drop(photo);
    let mut turn = None;
    let mut read = run_reader_held(st, db, id, req, "bill", Some(&mut turn)).await?;
    // One more photo of a bill: which of its lines are on the bill already.
    let (id2, details) = (id.to_string(), read.clone());
    let ask = db
        .with(move |v| {
            let Some(main) = bill_page::main_of(&v.main, &id2)? else {
                return Ok(None);
            };
            let ask = bill_page::adds_new(&v.main, &main, &id2, &details)?["ask"].clone();
            Ok((!ask.is_null()).then_some((main, ask)))
        })
        .await;
    if let Ok(Some((main, ask))) = ask {
        if turn.is_none() {
            turn = st.inner.readers.acquire().await.ok();
        }
        let names = same_names(st, db, id, &ask).await.unwrap_or_default();
        read["same_lines"] = json!({ "main": main, "names": names });
    }
    drop(turn);
    Ok(read)
}

/// Ask the local model which lines of a photo are on the bill already. None: it
/// gave no answer, so each line counts as one more (shown twice, never lost).
async fn same_names(st: &AppState, db: &UserDb, id: &str, ask: &Value) -> Option<Vec<String>> {
    let mut req = ask.clone();
    req["t"] = json!("same");
    let found = run_reader(st, db, id, format!("{req}\n"), "same").await;
    let on: Vec<usize> = serde_json::from_value(found.ok()?["same"].clone()).ok()?;
    Some(photo_names(ask, &on))
}

fn photo_names(ask: &Value, on: &[usize]) -> Vec<String> {
    on.iter()
        .filter_map(|n| ask["photo"].get(*n)?["name"].as_str().map(String::from))
        .collect()
}

/// What the model said about a pair: which lines (by number) are on the bill.
#[derive(Clone)]
enum Answer {
    /// The model is at it.
    Asked,
    Lines(Vec<usize>),
    /// The pixels: is it the same picture?
    Twin(bool),
    /// It gave no answer then.
    Failed(std::time::Instant),
}

/// The answers for two bills that may be one, by vault and question, in memory
/// only. Only numbers are kept: no name of an item outlives the vault's lock.
static PAIRS: std::sync::Mutex<std::collections::BTreeMap<String, Answer>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn pairs_known() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<String, Answer>> {
    PAIRS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The answer to one question, and whether the caller must ask it now. The look
/// and the mark are one step, so two visits at once ask the model once.
fn answer_for(key: &str, can: bool) -> (Answer, bool) {
    const AGAIN: std::time::Duration = std::time::Duration::from_secs(15 * 60);
    let mut known = pairs_known();
    match known.get(key) {
        Some(Answer::Failed(at)) if at.elapsed() >= AGAIN && can => {}
        Some(a) => return (a.clone(), false),
        None if !can => return (Answer::Failed(std::time::Instant::now()), false),
        None => {}
    }
    known.insert(key.to_string(), Answer::Asked);
    (Answer::Asked, true)
}

/// Are the photos of two bills the same picture? Compared once, without a model.
/// None: not known yet. The same picture is no question: the copy goes away by
/// itself, and when both bills hold something of the user, both stay.
fn twins(st: &AppState, db: &UserDb, main: &str, page: &str, can: bool) -> Option<bool> {
    static ONE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let key = format!("{}/twin/{main}/{page}", db.vault_id());
    let (answer, start) = answer_for(&key, can);
    if start {
        let (st, db) = (st.clone(), db.clone());
        let (main, page) = (main.to_string(), page.to_string());
        tokio::spawn(async move {
            let _one = ONE.acquire().await;
            let same = same_picture(&st, &db, &main, &page).await;
            let mut tell = true;
            if same == Some(true) && !drop_twin(&db, main.clone(), page.clone()).await {
                // Both stay and nobody is asked: no open page has anything new to show.
                tell = db
                    .read(move |v| {
                        Ok(pennywise_store::bill_copy::read_apart(
                            &v.main, &main, &page,
                        )?)
                    })
                    .await
                    .unwrap_or(true);
            }
            let failed = Answer::Failed(std::time::Instant::now());
            pairs_known().insert(key, same.map_or(failed, Answer::Twin));
            if tell {
                db.changed().await;
            }
        });
    }
    match answer {
        Answer::Twin(same) => Some(same),
        Answer::Asked => None,
        _ => Some(false),
    }
}

async fn same_picture(st: &AppState, db: &UserDb, main: &str, page: &str) -> Option<bool> {
    let (m, g) = (main.to_string(), page.to_string());
    let (a, b) = db
        .with(move |v| {
            let of = |id: &str| bill_page::photos(&v.main, &v.blobs, id);
            Ok((of(&m)?, of(&g)?))
        })
        .await
        .ok()?;
    let b = b.first()?;
    if a.contains(b) {
        return Some(true);
    }
    let text = |x: &Vec<u8>| data_encoding::BASE64.encode(x);
    let req = json!({ "t": "twin", "a": a.iter().map(text).collect::<Vec<_>>(), "b": text(b) });
    let r = run_reader(st, db, page, format!("{req}\n"), "twin").await;
    r.ok()?["same"].as_bool()
}

const HERE_ALREADY: &str = "the same picture is here already";

/// This photo was never read before (a photo that is read again stays).
async fn first_read(db: &UserDb, id: &str) -> bool {
    let id = id.to_string();
    db.with(move |v| {
        Ok(v.main
            .query_row(
                "SELECT merchant IS NULL AND total_minor IS NULL AND bill_on IS NULL FROM bill WHERE id = ?1",
                [&id],
                |r| r.get(0),
            )
            .unwrap_or(false))
    })
    .await
    .unwrap_or(false)
}

/// Is a photo here already, in another file (sent again, or brought from the old Pennywise)? The copy
/// goes away by itself. `only`: this bill; else every bill whose photo was never looked at. True when
/// `only` was the copy. One at a time: two photos of one picture must not both go.
async fn same_photos(st: &AppState, db: &UserDb, only: Option<&str>) -> bool {
    if db.demo || st.cfg().reader.is_empty() {
        return false;
    }
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    let one = only.map(str::to_string);
    let list = db
        .with(move |v| {
            Ok(pennywise_store::bill_copy::no_look(
                &v.main,
                &v.blobs,
                one.as_deref(),
            )?)
        })
        .await
        .unwrap_or_default();
    // First all looks, then the pairs: a pair needs both.
    for some in list.chunks(6) {
        let ids: Vec<String> = some.iter().map(|(id, _)| id.clone()).collect();
        let photos = db
            .with(move |v| {
                let mut out = Vec::new();
                for id in &ids {
                    let p = bill::photo(&v.main, &v.blobs, id)?.map(|(_, b)| b);
                    out.push(data_encoding::BASE64.encode(&p.unwrap_or_default()));
                }
                Ok(out)
            })
            .await;
        let Ok(photos) = photos else { return false };
        let req = format!("{}\n", json!({ "t": "look", "photos": photos }));
        let Ok(r) = run_reader(st, db, &some[0].0, req, "look").await else {
            continue;
        };
        let looks: Vec<(String, String)> = some
            .iter()
            .zip(r["looks"].as_array().into_iter().flatten())
            .map(|((_, blob), l)| (blob.clone(), l.as_str().unwrap_or("").to_string()))
            .collect();
        let _ = db
            .with(move |v| {
                for (blob, look) in &looks {
                    pennywise_store::bill_copy::keep_look(&v.blobs, blob, look)?;
                }
                Ok(())
            })
            .await;
    }
    let mut gone = std::collections::HashSet::new();
    for (id, _) in list {
        let of = id.clone();
        let pairs = db
            .with(move |v| {
                Ok(pennywise_store::bill_copy::may_be_same(
                    &v.main, &v.blobs, &of,
                )?)
            })
            .await
            .unwrap_or_default();
        for (keep, drop) in pairs {
            if gone.contains(&keep) || gone.contains(&drop) {
                continue;
            }
            if same_picture(st, db, &keep, &drop).await == Some(true)
                && drop_twin(db, keep, drop.clone()).await
            {
                gone.insert(drop);
            }
        }
    }
    if !gone.is_empty() {
        db.changed().await;
    }
    only.is_some_and(|id| gone.contains(id))
}

/// A reading came from outside (`bill.read` by the import): is its photo here already?
pub(crate) fn brought(st: AppState, db: UserDb, id: String) {
    tokio::spawn(async move {
        if let Ok(_turn) = st.inner.readers.acquire().await {
            same_photos(&st, &db, Some(&id)).await;
        }
    });
}

/// True when one of the two went away.
async fn drop_twin(db: &UserDb, a: String, b: String) -> bool {
    // Mostly there is nothing to drop: a reader finds that out, and nobody waits for the vault.
    let look = db
        .read(move |v| {
            let alike = [pennywise_core::bill_join::pair_key(&a, &b)].into();
            let pairs: Vec<Value> = pennywise_store::bill_copy::find_with(&v.main, &alike)?
                .into_iter()
                .filter(|(k, d)| [k, d].iter().all(|x| **x == a || **x == b))
                .map(|(keep, drop)| json!({ "keep": keep, "drop": drop }))
                .collect();
            if pairs.is_empty() {
                let why = pennywise_store::bill_copy::why_both(&v.main, &a, &b)?;
                tracing::info!(why, "two bills with the same picture both stay");
            }
            Ok(pairs)
        })
        .await;
    // The command looks at the pairs once more: a change in between is seen.
    let r = match look {
        Ok(pairs) if pairs.is_empty() => Ok(false),
        Ok(pairs) => {
            db.with(move |v| {
                let args = json!({ "pairs": pairs, "same_picture": true });
                Ok(UserDb::server_cmd(v, "bill.drop_copies", &args)?["n"] != json!(0))
            })
            .await
        }
        Err(e) => Err(e),
    };
    if r.is_err() {
        tracing::warn!("a copy of a bill photo could not be put away");
    }
    r.unwrap_or(false)
}

/// Say on each "Same order?" pair what the second photo adds. Lines only the
/// model can tell apart are asked about once; meanwhile the pair says `checking`.
/// Bills that changed since are another question.
async fn with_adds(st: &AppState, db: &UserDb, pairs: Vec<Value>) -> ApiResult<Vec<Value>> {
    use sha2::{Digest, Sha256};
    let can = !db.demo && !st.cfg().reader.is_empty();
    // The same picture goes away by itself, and nobody is asked, unless the readings name two orders.
    let (mut other, mut twin) = (Vec::new(), Vec::new());
    for p in pairs {
        let id = |k: &str| p[k].as_str().unwrap_or("").to_string();
        let (main, page) = (id("id"), id("page_id"));
        let same = if db.demo {
            Some(false)
        } else {
            twins(st, db, &main, &page, can)
        };
        match same {
            Some(false) => other.push((p, main, page)),
            Some(true) => twin.push((p, main, page)),
            None => {}
        }
    }
    if other.is_empty() && twin.is_empty() {
        return Ok(Vec::new());
    }
    // One look at the vault for all pairs.
    let asked = db
        .read(move |v| {
            let ids: Vec<_> = twin
                .iter()
                .map(|(_, a, b)| (a.clone(), b.clone()))
                .collect();
            let apart = pennywise_store::bill_copy::all_read_apart(&v.main, &ids)?;
            let two = twin.into_iter().zip(apart).filter(|(_, a)| *a);
            let mut out = Vec::new();
            for (p, main, page) in other.into_iter().chain(two.map(|(t, _)| t)) {
                let gives = bill_page::adds(&v.main, &main, &page, &[])?;
                out.push((p, main, page, gives));
            }
            Ok(out)
        })
        .await?;
    let mut out = Vec::new();
    for (mut p, main, page, mut gives) in asked {
        let ask = gives["ask"].clone();
        let (mut same, mut checking) = (Vec::new(), false);
        if !ask.is_null() {
            let q = Sha256::digest(format!("{main}/{page}/{ask}"));
            let key = format!("{}/{}", db.vault_id(), data_encoding::HEXLOWER.encode(&q));
            let (answer, start) = answer_for(&key, can);
            if start {
                let (st, db, page, ask) = (st.clone(), db.clone(), page.clone(), ask.clone());
                tokio::spawn(async move {
                    let names = match st.inner.readers.acquire().await {
                        Ok(_turn) => same_names(&st, &db, &page, &ask).await,
                        Err(_) => None,
                    };
                    let answer = names.map_or(Answer::Failed(std::time::Instant::now()), |n| {
                        let of = |x: &Value| n.iter().any(|n| x["name"].as_str() == Some(n));
                        let photo = ask["photo"].as_array().into_iter().flatten();
                        Answer::Lines(
                            photo
                                .enumerate()
                                .filter(|(_, x)| of(x))
                                .map(|(i, _)| i)
                                .collect(),
                        )
                    });
                    pairs_known().insert(key, answer);
                    db.changed().await;
                });
            }
            checking = matches!(answer, Answer::Asked);
            if let Answer::Lines(on) = answer {
                same = photo_names(&ask, &on);
                let (m, g, s) = (main.clone(), page.clone(), same.clone());
                gives = db
                    .read(move |v| Ok(bill_page::adds(&v.main, &m, &g, &s)?))
                    .await?;
            }
        }
        p["checking"] = json!(checking);
        p["what"] = gives["what"].clone();
        p["items"] = gives["items"].clone();
        p["same"] = json!(same);
        out.push(p);
    }
    Ok(out)
}

/// Run the reader on one request line. Its answer is the line of kind `want`.
pub(crate) async fn run_reader(
    st: &AppState,
    db: &UserDb,
    id: &str,
    req: String,
    want: &str,
) -> Result<Value, String> {
    run_reader_held(st, db, id, req, want, None).await
}

/// The newest jobs of the server at home that were ours: the next reader does not wait to see if they
/// were another program's.
static OURS: std::sync::Mutex<std::collections::VecDeque<i64>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

/// As `run_reader`. `turn`: a request with `hold` prepares its photo first and asks for the model's turn
/// only then, so that one photo is prepared while another one is read. The turn stays with the caller.
async fn run_reader_held<'a>(
    st: &'a AppState,
    db: &UserDb,
    id: &str,
    req: String,
    want: &str,
    turn: Option<&mut Option<tokio::sync::SemaphorePermit<'a>>>,
) -> Result<Value, String> {
    let argv = &st.cfg().reader;
    let Some((prog, args)) = argv.split_first() else {
        return Err("bill reading is not set up on this server".into());
    };
    let mut cmd = Command::new(prog);
    cmd.args(args)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for k in [
        "PATH",
        "HOME",
        "LANG",
        "TMPDIR",
        "XDG_CACHE_HOME",
        "XDG_RUNTIME_DIR",
    ] {
        if let Ok(v) = std::env::var(k) {
            cmd.env(k, v);
        }
    }
    let mut child = cmd.spawn().map_err(|_| {
        tracing::error!("could not start the bill reader");
        "the bill reader could not start".to_string()
    })?;
    let set = crate::tune::mine(db)
        .await
        .map_err(|_| "the vault is locked".to_string())?;
    let req = set.with_models(&req, db.admin);
    let mut stdin = child.stdin.take().expect("piped");
    let stdout = child.stdout.take().expect("piped");
    let mut stderr = child.stderr.take().expect("piped");
    let (go, went) = tokio::sync::oneshot::channel::<String>();
    // With no turn to give, the channel closes at once.
    let mut go = turn.is_some().then_some(go);
    tokio::spawn(async move {
        let _ = stdin.write_all(req.as_bytes()).await;
        if let Ok(line) = went.await {
            let _ = stdin.write_all(line.as_bytes()).await;
        }
        let _ = stdin.shutdown().await;
    });
    tokio::spawn(async move {
        let mut sink = [0u8; 8192];
        while matches!(stderr.read(&mut sink).await, Ok(n) if n > 0) {}
    });
    let lines = async {
        let mut turn = turn;
        let mut r = BufReader::new(stdout).lines();
        let mut end = tokio::time::Instant::now() + set.read_limit();
        loop {
            let l = match tokio::time::timeout_at(end, r.next_line()).await {
                Err(_) => return Err("reading the bill took too long".to_string()),
                Ok(Ok(Some(l))) => l,
                Ok(_) => break,
            };
            if l.len() > 1_000_000 {
                return Err("the bill reader sent too much".to_string());
            }
            let Ok(m) = serde_json::from_str::<Value>(&l) else {
                continue;
            };
            match m.get("t").and_then(Value::as_str) {
                Some(t) if t == want => return Ok(m),
                Some("ready") => {
                    let n = |k: &str| m[k].as_u64().unwrap_or(0) as usize;
                    places(st, n("places"), n("busy"));
                    let mine = st.inner.readers.acquire().await;
                    if let (Some(t), Ok(p)) = (turn.as_mut(), mine) {
                        **t = Some(p);
                    }
                    live_set(st, id, |l| {
                        (l.stage, l.since) = ("reading", std::time::Instant::now())
                    });
                    // The wait for the turn is not the reader's time.
                    end = tokio::time::Instant::now() + set.read_limit();
                    static AT: std::sync::atomic::AtomicUsize =
                        std::sync::atomic::AtomicUsize::new(0);
                    let at = AT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let ours: Vec<i64> = OURS
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .iter()
                        .copied()
                        .collect();
                    if let Some(go) = go.take() {
                        let _ = go.send(format!("{}\n", json!({ "ours": ours, "at": at })));
                    }
                }
                Some("task") => {
                    if let Some(n) = m["id"].as_i64() {
                        let mut q = OURS
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        q.push_back(n);
                        if q.len() > 16 {
                            q.pop_front();
                        }
                    }
                }
                Some("chunk") => {
                    if let Some(t) = m.get("text").and_then(Value::as_str) {
                        live_set(st, id, |l| l.chunk(t));
                    }
                }
                Some("state") => live_set(st, id, |l| l.state(&m)),
                Some("timing") => {
                    let bill = id.to_string();
                    let _ = db
                        .with(move |v| {
                            Ok(pennywise_store::model_time::add(&v.main, &m, Some(&bill))?)
                        })
                        .await;
                }
                Some("error") => {
                    let msg = m
                        .get("msg")
                        .and_then(Value::as_str)
                        .unwrap_or("the bill could not be read");
                    return Err(msg.chars().take(200).collect());
                }
                _ => {}
            }
        }
        Err("the bill reader stopped without an answer".to_string())
    };
    let out = lines.await;
    let _ = child.start_kill();
    let _ = child.wait().await;
    out
}

#[cfg(test)]
mod small_tests {
    use super::*;

    #[test]
    fn a_small_copy_is_small_and_a_bad_photo_gives_none() {
        // Noise, so that the file is as big as a real photo.
        let mut n = 7u32;
        let i = image::RgbImage::from_fn(1500, 3000, |_, _| {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            image::Rgb([(n >> 16) as u8, (n >> 20) as u8, (n >> 24) as u8])
        });
        let mut png = std::io::Cursor::new(Vec::new());
        i.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let png = png.into_inner();
        let s = smaller(&png).unwrap();
        let back = image::load_from_memory(&s).unwrap();
        assert_eq!((back.width(), back.height()), (480, 960));
        assert!(s.len() * 4 < png.len());
        assert!(smaller(&png[..70_000]).is_none());
        assert!(smaller(&[0xFF; 80_000]).is_none());
    }
}
