//! Settings: the models that read a person's bills, how long to wait for them, where posters
//! come from. Each person sets their own; they are in their vault (`own_set`). What concerns the whole
//! server is for an admin only, in one small file (`tune.json`) beside `system.db`. Only what differs
//! from the default is written.
//!
//! An admin starts with the home server of this computer: its address and key are files (`PW_LLM_DIR`),
//! because the bar widget reads them there too. Everybody else starts with the model on this computer
//! and can set a home server of their own.

use crate::error::{ApiError, ApiResult};
use crate::state::AppState;
use crate::tenancy::UserDb;
use axum::Json;
use axum::extract::State;
use pennywise_store::vault::Vault;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Copy)]
enum Is {
    Switch(bool),
    /// default, least, most, unit
    Number(i64, i64, i64, &'static str),
    Text(&'static str),
    /// A module that sends something out of this computer. Null: the user was not asked yet, so it is off.
    Module,
    /// The home server: an admin's is a file of `PW_LLM_DIR`. True: never shown.
    Home(&'static str, bool),
}
use Is::*;

/// Its key, its place, its name, its help, its value.
struct Spec(&'static str, Place, &'static str, &'static str, Is);

/// The page of Settings, and the group on it.
type Place = (&'static str, &'static str);
const ALONE: Place = ("ai", "What it does by itself");
const HOME: Place = ("ai", "Home server");
const HERE: Place = ("ai", "This computer");
const CODES: Place = ("banks", "Codes from the bank");
const NET: Place = ("internet", "Modules");
const SERVER: Place = ("server", "For everybody on this server");

/// Seldom changed: folded under "Fine tuning" of its group.
#[rustfmt::skip]
const FINE: &[&str] = &["ai_photo_models", "ai_wait", "ai_quiet", "ai_think", "ai_keep", "ai_width", "ai_minutes", "fetch_minutes", "poster_media"];

#[rustfmt::skip]
const SPECS: &[Spec] = &[
    Spec("ai_auto", ALONE, "Suggest categories", "After a bank fetch. Off: only when you ask.", Switch(true)),
    Spec("item_cut", ALONE, "Cut product photos out of bills", "Off: only with \"Cut product photos again\" on a bill.", Switch(true)),
    Spec("ai_home", HOME, "Use the home server first", "When it does not answer, this computer does the work.", Switch(true)),
    Spec("home_url", HOME, "Address of the home server", "An address in your own network. Another address needs its key again.", Home("url", false)),
    Spec("home_key", HOME, "Key of the home server", "It is saved, but never shown again.", Home("key", true)),
    Spec("ai_photo_models", HOME, "Home models that may read photos", "The start of the model's name. Others see photos too, but read bills badly.", Text("qwen3.5")),
    Spec("ai_wait", HOME, "Wait for a busy home server", "After this time, this computer does the work, and that takes longer than most waits. From 10 minutes on, a photo also waits while the server has a model that sees no photos.", Number(9, 0, 90, "min")),
    Spec("ai_quiet", HOME, "Home server must be idle for", "So that a job between two steps of another program does not disturb it.", Number(20, 0, 120, "s")),
    Spec("ai_local", HERE, "Use this computer when the home server is away", "Off: a photo stays unread until you press Read again.", Switch(true)),
    Spec("ai_model", HERE, "Model on this computer", "A model that Ollama has here, and that sees photos.", Text("gemma4:e2b")),
    Spec("ai_think", HERE, "The model on this computer thinks first", "More exact, but much slower. The home server never thinks first: it was as good without.", Switch(true)),
    Spec("ai_keep", HERE, "Keep the model loaded for", "The next photo starts sooner. It uses memory meanwhile.", Number(30, 0, 240, "min")),
    Spec("ai_width", HERE, "Width of a photo for the model", "Wider: small print is easier to read, and it takes longer.", Number(896, 448, 1600, "px")),
    Spec("ai_minutes", HERE, "Longest time for one photo", "Then the photo counts as not read. The wait for the home server comes on top.", Number(45, 5, 120, "min")),
    Spec("otp_clipboard", CODES, "Take bank codes from this computer's clipboard", "For all banks, only during your own fetch. Each bank also has a switch of its own.", Switch(true)),
    Spec("net_films", NET, "Film posters", "The name of the film goes to Wikipedia. A media server on this computer asks TMDB instead.", Module),
    Spec("poster_auto", NET, "Find a poster by itself", "When a movie ticket has none. Off: only with the button on the ticket.", Switch(true)),
    Spec("net_vehicles", NET, "Vehicle pictures", "The make and the model go to Wikipedia, Wikimedia Commons, BikeWale and CarWale. Never the number plate.", Module),
    Spec("fetch_minutes", SERVER, "Longest time for one bank fetch", "", Number(45, 5, 120, "min")),
    Spec("poster_media", SERVER, "Media server for posters", "A program on this computer that knows films. Empty: Wikipedia only.", Text("")),
    Spec("reminders", SERVER, "Card reminders", "A pop-up here and a push to your phone: a bill due in 7 days, tomorrow and on the day, and use above 30% of a limit.", Switch(true)),
    Spec("widget_import", SERVER, "Bring bills from the old Pennywise", "Each time you unlock, when the widget has new ones.", Switch(true)),
    Spec("lock_minutes", SERVER, "Lock a vault that nobody uses after", "On every device. The lock of the app itself is in Security.", Number(30, 1, 720, "min")),
];

/// What the program fixes. Shown, so that it is no secret; a change needs a new version.
#[rustfmt::skip]
const FIXED: &[(&str, &str)] = &[
    ("Banks fetched at the same time", "5, while there is memory"),
    ("Photos read at the same time", "1"),
    ("Fetch records kept for each bank", "10, with up to 60 pictures each"),
    ("Largest photo of a bill", "12 MB"),
    ("Photos saved on a device for offline use", "200 MB"),
    ("Shortest password", "12 characters"),
    ("Wrong passwords before a pause", "5"),
    ("Wrong passcodes before the password is asked", "5"),
    ("A login on a device lasts", "30 days"),
    ("An invite link lasts", "72 hours"),
    ("A bill finds its payment within", "5 days"),
    ("A ticket finds its payment up to", "120 days before the show"),
    ("The two sides of a transfer are within", "3 days"),
    ("A refund finds its purchase within", "60 days"),
    ("A petrol return finds its payment within", "40 days"),
    ("An order without a date is expected after", "7 days"),
    ("Payments that the AI looks at in one round", "120, 8 at a time"),
];

fn spec(key: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|s| s.0 == key)
}

fn default_of(s: &Spec) -> Value {
    match s.4 {
        Switch(b) => json!(b),
        Number(..) if s.0 == "lock_minutes" => json!(
            std::env::var("PW_IDLE_LOCK_MINUTES")
                .ok()
                .and_then(|m| m.parse::<i64>().ok())
                .unwrap_or(30)
        ),
        Number(n, ..) => json!(n),
        // The start of the service said this before there was a page for it.
        _ if s.0 == "poster_media" => json!(std::env::var("PW_MEDIA").unwrap_or_default()),
        Text(t) => json!(t),
        Home(..) | Module => Value::Null,
    }
}

fn home_file(name: &str) -> Option<PathBuf> {
    std::env::var_os("PW_LLM_DIR").map(|d| Path::new(&d).join(name))
}

/// What somebody set, by key; the rest is the default.
#[derive(Clone, Default)]
pub(crate) struct Set(Map<String, Value>);

impl Set {
    fn get(&self, key: &str) -> Value {
        let own = self.0.get(key).cloned();
        own.unwrap_or_else(|| spec(key).map_or(Value::Null, default_of))
    }

    pub fn on(&self, key: &str) -> bool {
        self.get(key) == json!(true)
    }

    pub fn text(&self, key: &str) -> String {
        self.get(key).as_str().unwrap_or("").to_string()
    }

    pub fn minutes(&self, key: &str) -> std::time::Duration {
        std::time::Duration::from_secs(60 * self.get(key).as_u64().unwrap_or(0))
    }

    /// The longest time a reader may work on one photo, its wait for the home server with it.
    pub fn read_limit(&self) -> std::time::Duration {
        self.minutes("ai_minutes") + self.minutes("ai_wait")
    }

    /// The model settings, put into a reader's request line (readers/src/pwread/tune.py). It goes over
    /// stdin, so the key shows nowhere.
    pub fn with_models(&self, req: &str, admin: bool) -> String {
        let mut ai: Map<String, Value> = SPECS
            .iter()
            .filter(|s| s.0.starts_with("ai_"))
            .map(|s| (s.0.to_string(), self.get(s.0)))
            .collect();
        // An admin's is in the folder of this computer. Nobody else's bill goes there.
        if !admin {
            let (url, key) = (self.text("home_url"), self.text("home_key"));
            let home = (!url.is_empty()).then(|| json!({ "url": url, "key": key }));
            ai.insert("home".into(), json!(home));
        }
        match req.strip_prefix('{') {
            Some(rest) => format!("{{\"set\":{},{rest}", Value::Object(ai)),
            None => req.to_string(),
        }
    }

    /// One photo is read after the other, for everybody: the most that a person who is not an admin may
    /// hold the line.
    fn most(key: &str, most: i64, admin: bool) -> i64 {
        match key {
            "ai_wait" if !admin => 10,
            "ai_minutes" if !admin => 45,
            _ => most,
        }
    }

    fn list(&self, everybody: &Set, admin: bool) -> Vec<Value> {
        SPECS
            .iter()
            .filter(|s| admin || s.1 != SERVER)
            .map(|s| {
                let set = if s.1 == SERVER { everybody } else { self };
                let mut v = json!({ "key": s.0, "page": s.1.0, "group": s.1.1, "fine": FINE.contains(&s.0), "name": s.2, "help": s.3,
                    "value": set.get(s.0), "default": default_of(s) });
                match s.4 {
                    Switch(_) => v["kind"] = json!("switch"),
                    Number(_, least, most, unit) => {
                        v["kind"] = json!("number");
                        (v["least"], v["most"], v["unit"]) = (
                            json!(least),
                            json!(Self::most(s.0, most, admin)),
                            json!(unit),
                        );
                    }
                    Module => v["kind"] = json!("module"),
                    Text(_) => v["kind"] = json!("text"),
                    Home(name, secret) => {
                        let now = if admin {
                            home_file(name).and_then(|f| std::fs::read_to_string(f).ok())
                        } else {
                            Some(self.text(s.0))
                        };
                        let now = now.map(|t| t.trim().to_string()).unwrap_or_default();
                        v["kind"] = json!(if secret { "secret" } else { "text" });
                        v["value"] = if secret {
                            json!(!now.is_empty())
                        } else {
                            json!(now)
                        };
                    }
                }
                v
            })
            .collect()
    }
}

/// Is this a value for this setting? Null: back to the default.
fn check(s: &Spec, value: &Value, admin: bool) -> ApiResult<()> {
    let bad = |m: &str| Err(ApiError::invalid(m.to_string()));
    match (&s.4, value) {
        (_, Value::Null) | (Switch(_) | Module, Value::Bool(_)) => Ok(()),
        (Number(_, least, most, unit), v) => {
            let most = &Set::most(s.0, *most, admin);
            if v.as_i64().is_some_and(|n| (*least..=*most).contains(&n)) {
                return Ok(());
            }
            Err(ApiError::invalid(format!(
                "from {least} to {most} {unit}, please"
            )))
        }
        (Text(_) | Home(..), Value::String(t))
            if t.len() <= 200 && !t.chars().any(char::is_control) =>
        {
            match s.0 {
                "poster_media" if !t.is_empty() && !crate::vehicles::on_this_computer(t) => {
                    bad("an address on this computer, such as http://localhost:4300")
                }
                "ai_model" if t.trim().is_empty() => bad("type the name of the model"),
                "home_url" if !t.trim().is_empty() && !own_network(t.trim(), admin) => {
                    bad("an address in your own network, such as http://192.168.1.20:8080")
                }
                _ => Ok(()),
            }
        }
        _ => bad("that value does not fit"),
    }
}

/// The settings of the whole server.
pub(crate) struct Tune {
    file: PathBuf,
    set: Mutex<Set>,
}

impl Tune {
    pub fn open(data: &Path) -> Tune {
        let file = data.join("tune.json");
        let set = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Tune {
            file,
            set: Mutex::new(Set(set)),
        }
    }

    pub fn now(&self) -> Set {
        self.set
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn put(&self, s: &Spec, value: Value) -> ApiResult<()> {
        let mut set = self.set.lock().unwrap_or_else(PoisonError::into_inner);
        let mut next = set.0.clone();
        if value.is_null() || value == default_of(s) {
            next.remove(s.0);
        } else {
            next.insert(s.0.to_string(), value);
        }
        let text = serde_json::to_vec_pretty(&next).unwrap_or_default();
        write_private(&self.file, &text).map_err(|_| ApiError::internal())?;
        *set = Set(next);
        Ok(())
    }
}

/// The right to send one thing out of this computer: every request to the internet needs it (`vehicles::get`),
/// and only a module that this person turned on gives it.
#[derive(Clone, Copy)]
pub(crate) struct Out(());

#[cfg(test)]
impl Out {
    pub const TEST: Out = Out(());
}

/// The pass of a module.
pub(crate) async fn out(db: &UserDb, module: &str) -> ApiResult<Out> {
    let name = spec(module).filter(|s| matches!(s.4, Module)).map(|s| s.2);
    let name = name.ok_or_else(ApiError::internal)?;
    if mine(db).await?.on(module) {
        return Ok(Out(()));
    }
    Err(ApiError::invalid(format!(
        "{name} is off, so nothing was sent. Turn it on in Settings, Internet."
    )))
}

/// What this person set.
pub(crate) async fn mine(db: &UserDb) -> ApiResult<Set> {
    let mut set = db.with(|v| Ok(own(v)?)).await?;
    // Saved when a longer time was allowed.
    for s in SPECS {
        if let (Number(_, _, most, _), Some(v)) = (&s.4, set.0.get_mut(s.0)) {
            let most = Set::most(s.0, *most, db.admin);
            if v.as_i64().is_some_and(|n| n > most) {
                *v = json!(most);
            }
        }
    }
    Ok(set)
}

fn own(v: &Vault) -> pennywise_store::Result<Set> {
    let rows: Vec<(String, String)> = v
        .blobs
        .prepare("SELECT key, value FROM own_set WHERE value IS NOT NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(Set(rows
        .into_iter()
        .filter_map(|(k, v)| Some((k, serde_json::from_str(&v).ok()?)))
        .collect()))
}

/// The address of this person's home server.
async fn home_now(db: &UserDb) -> ApiResult<String> {
    if db.admin {
        let now = home_file("url").and_then(|f| std::fs::read_to_string(f).ok());
        return Ok(now.unwrap_or_default().trim().to_string());
    }
    Ok(mine(db).await?.text("home_url"))
}

async fn put_own(db: &UserDb, s: &'static Spec, value: Value) -> ApiResult<()> {
    if let (Home(name, _), true) = (&s.4, db.admin) {
        let file = home_file(name).ok_or_else(|| {
            ApiError::invalid("the start of this server does not name a folder for it (PW_LLM_DIR)")
        })?;
        let text = value.as_str().unwrap_or("").trim().to_string();
        return write_private(&file, text.as_bytes())
            .map_err(|_| ApiError::invalid("the folder of the home server cannot be written"));
    }
    let text = (!value.is_null() && value != default_of(s)).then(|| match value {
        Value::String(t) => json!(t.trim()).to_string(),
        v => v.to_string(),
    });
    db.with(move |v| {
        v.blobs
            .execute(
                "INSERT INTO own_set (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                (s.0, text),
            )
            .map_err(pennywise_store::Error::from)?;
        Ok(())
    })
    .await
}

/// `http://` and an address that only your own network knows: a key goes there.
/// Only the owner of this computer names a program on it: for others it is a way to look around in it.
fn own_network(url: &str, admin: bool) -> bool {
    let Some(rest) = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
    else {
        return false;
    };
    let host = rest.trim_end_matches('/');
    let host = host.rsplit_once(':').map_or(
        host,
        |(h, port)| {
            if port.parse::<u16>().is_ok() { h } else { "" }
        },
    );
    host.parse::<std::net::Ipv4Addr>()
        .is_ok_and(|a| a.is_private() || (admin && a.is_loopback()))
}

/// Whole or not at all, and for this user only.
fn write_private(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    // A link (the folder of the home server may hold one) stays a link.
    let file = std::fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    let next = file.with_extension("new");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&next)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    std::fs::rename(&next, &file)
}

/// `GET /api/v1/tune`.
pub async fn get(State(st): State<AppState>, db: UserDb) -> ApiResult<Json<Value>> {
    let fixed: Vec<Value> = FIXED
        .iter()
        .map(|(n, v)| json!({ "name": n, "value": v }))
        .collect();
    let list = mine(&db).await?.list(&st.tune(), db.admin);
    Ok(Json(
        json!({ "settings": list, "fixed": fixed, "demo": db.demo }),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Put {
    key: String,
    /// Null: back to the default.
    value: Value,
}

/// `POST /api/v1/tune`: one setting; it counts from the next job on.
pub async fn put(
    State(st): State<AppState>,
    db: UserDb,
    Json(p): Json<Put>,
) -> ApiResult<Json<Value>> {
    if db.demo {
        return Err(ApiError::invalid("the demo has no models of its own"));
    }
    let s = spec(&p.key)
        .filter(|s| db.admin || s.1 != SERVER)
        .ok_or_else(ApiError::not_found)?;
    check(s, &p.value, db.admin)?;
    if s.1 == SERVER {
        st.inner.tune.put(s, p.value)?;
    } else {
        // The key of one server is not for another one.
        let same = p.value.as_str().map(|t| t.trim().trim_end_matches('/'))
            == Some(home_now(&db).await?.trim_end_matches('/'));
        if s.0 == "home_url"
            && !same
            && let Some(key) = spec("home_key")
        {
            put_own(&db, key, Value::Null).await?;
        }
        put_own(&db, s, p.value).await?;
    }
    get(State(st), db).await
}

/// `GET /api/v1/models`: what this person's home server and this computer have now.
pub async fn models(State(st): State<AppState>, db: UserDb) -> ApiResult<Json<Value>> {
    if db.demo || st.cfg().reader.is_empty() {
        return Err(ApiError::not_found());
    }
    let r = crate::bills::run_reader(&st, &db, "", "{\"t\":\"models\"}\n".into(), "models").await;
    Ok(Json(r.map_err(ApiError::invalid)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_is_checked_saved_and_goes_back() {
        let dir = tempfile::tempdir().unwrap();
        let t = Tune::open(dir.path());
        for (k, v) in [
            ("ai_wait", json!(91)),
            ("ai_wait", json!("3")),
            ("ai_home", json!(1)),
            ("ai_model", json!(" ")),
            ("ai_model", json!("a\nb")),
            ("poster_media", json!("http://example.com:80")),
            ("home_url", json!("http://example.com:80")),
        ] {
            assert!(check(spec(k).unwrap(), &v, true).is_err(), "{k} {v}");
        }
        let wait = spec("ai_wait").unwrap();
        assert!(check(wait, &json!(60), true).is_ok() && check(wait, &json!(60), false).is_err());
        let (home, here) = (spec("home_url").unwrap(), json!("http://127.0.0.1:8080"));
        assert!(check(home, &here, true).is_ok() && check(home, &here, false).is_err());
        assert!(check(home, &json!("http://192.168.1.20:8080"), false).is_ok());
        let s = spec("fetch_minutes").unwrap();
        t.put(s, json!(60)).unwrap();
        assert_eq!(
            Tune::open(dir.path())
                .now()
                .minutes("fetch_minutes")
                .as_secs(),
            3600
        );
        t.put(s, Value::Null).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("tune.json")).unwrap(),
            "{}"
        );
    }

    #[test]
    fn a_bill_goes_to_the_home_server_of_its_owner_only() {
        let mut m = Set::default();
        let set = |m: &Set, admin| -> Value {
            serde_json::from_str::<Value>(&m.with_models("{\"t\":\"read\"}\n", admin)).unwrap()["set"].clone()
        };
        assert_eq!(set(&m, false)["home"], Value::Null);
        assert!(set(&m, false).as_object().unwrap().contains_key("home"));
        assert!(!set(&m, true).as_object().unwrap().contains_key("home"));
        m.0.insert("home_url".into(), json!("http://10.0.0.4:8080"));
        m.0.insert("home_key".into(), json!("demo"));
        assert_eq!(set(&m, false)["home"]["url"], "http://10.0.0.4:8080");
        let shown = json!(m.list(&Set::default(), false)).to_string();
        assert!(
            !shown.contains("demo") && !shown.contains("fetch_minutes"),
            "{shown}"
        );
    }

    #[test]
    fn the_key_goes_to_your_own_network_only() {
        for ok in [
            "http://192.168.1.20:8080",
            "https://10.0.0.4",
            "http://127.0.0.1:1/",
        ] {
            assert!(own_network(ok, true), "{ok}");
        }
        for no in [
            "http://8.8.8.8:80",
            "http://example.com",
            "192.168.1.2",
            "http://192.168.1.2@8.8.8.8",
            "http://192.168.1.2:x",
        ] {
            assert!(!own_network(no, true), "{no}");
        }
    }
}
