//! End-to-end API tests through the router (no network): tenancy, leaks, auth.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use pennywise_server::{Access, AppState, Config, ROUTES, router};
use pennywise_store::system::{KdfPolicy, Role, System};
use serde_json::{Value, json};
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tower::ServiceExt;

const ORIGIN: &str = "https://pw.test";
const COOKIE: &str = "__Host-pw";

struct T {
    app: Router,
    state: AppState,
    dir: tempfile::TempDir,
}

#[derive(Clone, Default)]
struct Who {
    cookie: Option<String>,
    csrf: Option<String>,
}

struct Res {
    status: StatusCode,
    body: Value,
    raw: String,
    set_cookie: Option<String>,
}

/// A stand-in for `pwfetch.run` (docs/PROTOCOL.md): asks for an OTP, checks
/// the login it was handed on stdin, then reports one account and one line
/// whose text is Anu's canary.
///
/// For HDFC (a QR bank) it shows a login QR, then a new one, and reads the
/// lines only after the test has seen each code (the `qr-*-seen` files).
fn fake_fetcher(dir: &std::path::Path) -> String {
    let path = dir.join("fake-fetcher.sh");
    let seen = dir.display().to_string();
    std::fs::write(
        &path,
        r#"read -r hello
case "$hello" in *'"connector":"hdfc"'*)
  case "$hello" in *'"credentials":{}'*) ;; *) echo '{"t":"error","code":"fetch","msg":"a QR bank got a login"}'; exit 1;; esac
  echo '{"t":"hello","protocol":1,"connector":"hdfc","version":"test"}'
  echo '{"t":"progress","stage":"login","msg":"Opening the HDFC QR"}'
  echo '{"t":"qr","png_b64":"UVItT05F","expires_at":"2026-12-10T10:00:30Z"}'
  echo '{"t":"progress","stage":"detail","msg":"Click \"Later\"","detail":true}'
  n=0; until [ -f "SEEN/qr-1-seen" ] || [ $n -gt 600 ]; do sleep 0.05; n=$((n+1)); done
  echo '{"t":"qr","png_b64":"UVItVFdP","expires_at":"2026-12-10T10:01:00Z"}'
  n=0; until [ -f "SEEN/qr-2-seen" ] || [ $n -gt 600 ]; do sleep 0.05; n=$((n+1)); done
  echo '{"t":"progress","stage":"savings","msg":"Reading the HDFC savings account"}'
  echo '{"t":"account","ext_ref":"hdfc:savings:4321","kind":"savings","last4":"4321","name":"HDFC savings","currency":"INR"}'
  echo '{"t":"line","ext_ref":"hdfc:savings:4321","posted_on":"2026-04-03","text":"QR-LINE","amount_minor":-10000,"balance_minor":90000,"status_hint":"settled","ordinal":0,"raw":"100.00"}'
  echo '{"t":"balance","ext_ref":"hdfc:savings:4321","as_of":"2026-04-03","amount_minor":90000}'
  echo '{"t":"end","ok":true,"counts":{}}'
  exit 0;;
esac
# Axis: a code of its own, a picture before and after the login, then it reads until the test says so.
case "$hello" in *'"connector":"axis"'*)
  wait_for() { n=0; until [ -f "SEEN/$1" ] || [ $n -gt 600 ]; do sleep 0.05; n=$((n+1)); done; }
  echo '{"t":"progress","stage":"login","msg":"Logging in to Axis"}'
  echo '{"t":"screen","jpeg_b64":"/9jAAA==","keep":"The login page"}'
  echo '{"t":"need_otp","digits":6}'; read -r otp
  case "$otp" in *222222*) ;; *) echo '{"t":"error","code":"fetch","msg":"wrong otp"}'; exit 1;; esac
  echo '{"t":"progress","stage":"login","msg":"Logged in","logged_in":true}'
  echo '{"t":"screen","jpeg_b64":"/9jBBA==","keep":"Savings"}'
  echo '{"t":"screen","jpeg_b64":"/9jCCA=="}'
  if [ ! -f "SEEN/axis-one-photo" ]; then echo '{"t":"screen","jpeg_b64":"/9jDDA==","keep":"Card"}'; fi
  wait_for axis-ask
  if [ -f "SEEN/axis-fail" ]; then echo '{"t":"error","code":"fetch","msg":"The page changed."}'; exit 1; fi
  echo '{"t":"need_otp","digits":6}'; read -r otp
  case "$otp" in *333333*) ;; *) echo '{"t":"error","code":"fetch","msg":"wrong otp"}'; exit 1;; esac
  echo '{"t":"account","ext_ref":"axis:savings:7777","kind":"savings","last4":"7777","name":"Axis savings","currency":"INR"}'
  echo '{"t":"line","ext_ref":"axis:savings:7777","posted_on":"2026-04-03","text":"AXIS-LINE","amount_minor":-10000,"balance_minor":90000,"ordinal":0}'
  echo '{"t":"end","ok":true,"counts":{}}'
  exit 0;;
esac
echo '{"t":"hello","protocol":1,"connector":"sbi","version":"test"}'
echo '{"t":"progress","stage":"login","msg":"Logging in"}'
echo '{"t":"need_otp","digits":6,"channel":"sms","hint":"otp"}'
read -r otp
case "$otp" in *111111*) echo '{"t":"need_otp","digits":6,"channel":"sms","hint":"again"}'; read -r otp;; esac
case "$otp" in *123456*) ;; *) echo '{"t":"error","code":"fetch","msg":"wrong otp"}'; exit 1;; esac
case "$hello" in *anu-bank-pass*) ;; *) echo '{"t":"error","code":"fetch","msg":"wrong login"}'; exit 1;; esac
case "$hello" in *'"open_cards":['*) ;; *) echo '{"t":"error","code":"fetch","msg":"no list of cards"}'; exit 1;; esac
case "$hello" in *'"session_state":null'*|*'"session_state":"cHJvZmlsZQ=="'*) ;; *) echo '{"t":"error","code":"fetch","msg":"profile lost"}'; exit 1;; esac
echo '{"t":"account","ext_ref":"sbi:savings:1234","kind":"savings","last4":"1234","name":"SBI savings","currency":"INR"}'
echo '{"t":"line","ext_ref":"sbi:savings:1234","posted_on":"2026-04-02","text":"CANARY-anu-''7f3c2e91","amount_minor":-25000,"balance_minor":75000,"status_hint":"settled","ordinal":0,"raw":"250.00"}'
echo '{"t":"balance","ext_ref":"sbi:savings:1234","as_of":"2026-04-02","amount_minor":75000}'
echo '{"t":"session_state","b64":"cHJvZmlsZQ=="}'
echo '{"t":"end","ok":true,"counts":{}}'
"#
        .replace("SEEN", &seen),
    )
    .unwrap();
    path.to_string_lossy().into_owned()
}

/// A bill reader that answers without a model: it checks the photo arrived
/// and the category list came with it.
fn fake_reader(dir: &std::path::Path) -> String {
    let path = dir.join("fake-reader.sh");
    std::fs::write(
        &path,
        r#"read -r req
case "$req" in *'"seen":[{'*) printf '%s' "$req" | grep -o '"seen":\[[^]]*\]' > "$(dirname "$0")/seen";; esac
# The categories from the names alone: no photo comes with it.
case "$req" in *'"t":"classify"'*)
  case "$req" in *'"image_b64"'*) echo '{"t":"error","msg":"a photo came"}'; exit 1;; esac
  case "$req" in *'"items":["Tea"]'*) ;; *) echo '{"t":"error","msg":"no names"}'; exit 1;; esac
  if [ -e "$(dirname "$0")/no-model" ]; then echo '{"t":"error","msg":"the local model is not running"}'; exit 1; fi
  echo '{"t":"categories","category":{"category":"Food Out","subcategory":""},"items":[{"category":"Food Out","subcategory":"Cafe"}]}'
  exit 0;; esac
# The category guess: "Shopping", or "Groceries" once the note says so.
case "$req" in *'"t":"guess"'*)
  case "$req" in *'"image_b64"'*) exit 1;; esac
  if [ -e "$(dirname "$0")/slow-guess" ]; then echo run >> "$(dirname "$0")/guess.runs"; exec sleep 60; fi
  id=$(printf %s "$req" | sed -n 's/.*"id":"\([^"]*\)".*/\1/p')
  cat=Shopping; case "$req" in *'"note":"1kg chicken"'*) cat=Groceries;; esac
  echo "{\"t\":\"guess\",\"model\":\"fake\",\"done\":1,\"results\":[{\"id\":\"$id\",\"category\":\"$cat\",\"subcategory\":\"\",\"reason\":\"Because of $cat.\"}]}"
  echo '{"t":"done"}'
  exit 0;; esac
# The small looks: a photo that says "same picture" looks like every other one that says so.
case "$req" in *'"t":"look"'*)
  l="$(grep -o '"[A-Za-z0-9+/=]*"' <<EOF | grep '/9j/' | while read -r p; do
$req
EOF
  if printf %s "$p" | tr -d '"' | base64 -d 2>/dev/null | grep -qa 'same picture'; then g=80; else g=$(printf %s "$p" | cksum | cut -c1-2); fi
  printf '"1500:%s",' "$g$g$g$g"; done)"
  echo "{\"t\":\"look\",\"looks\":[${l%,}]}"; exit 0;; esac
case "$req" in *'"t":"twin"'*)
  if [ "$(printf %s "$req" | grep -o 'c2FtZSBwaWN0dXJl' | wc -l)" -ge 2 ]; then echo '{"t":"twin","same":true}'; else echo '{"t":"twin","same":false}'; fi; exit 0;; esac
# A photo that says "dashboard": the old reader found nothing on it, the new one looked at it as a bill too.
case "$req" in *'"image_b64":"/9j/4AAAZGFzaGJvYXJk'*) echo run >> "$(dirname "$0")/dash.runs"
  p=; if [ -e "$(dirname "$0")/new-reader" ]; then p=',"paper":false'; fi
  echo "{\"t\":\"bill\",\"date\":\"2026-04-02\",\"kind\":\"petrol\",\"trip\":{\"trip_tenths\":null,\"odometer_km\":null,\"fuel_bars\":null$p}}"; exit 0;; esac
# A photo of zero bytes stands for a reader that dies without a word.
case "$req" in *'"image_b64":"/9j/4AAAAAAAAAAA'*) echo run >> "$(dirname "$0")/crash.runs"; sleep 0.3; exit 1;; esac
case "$req" in *'"image_b64":"/9j/'*) ;; *) echo '{"t":"error","msg":"no photo"}'; exit 1;; esac
case "$req" in *'"categories":[{'*) ;; *) echo '{"t":"error","msg":"no categories"}'; exit 1;; esac
# A reader that prepares its photo first: it says so, and waits for the model's turn.
if [ -e "$(dirname "$0")/places" ]; then
  case "$req" in *'"hold":true'*) ;; *) echo '{"t":"error","msg":"no hold"}'; exit 1;; esac
  echo ready >> "$(dirname "$0")/turns"
  echo "{\"t\":\"ready\",\"places\":$(cat "$(dirname "$0")/places")}"
  read -r go
  echo "go $go" >> "$(dirname "$0")/turns"
  echo '{"t":"state","step":"prompt","model":"fake-model","home":true,"job":"read","tokens_in":9}'
  echo '{"t":"state","step":"look","done":450,"of":900}'
  sleep 1.5
  echo '{"t":"task","id":77}'
  echo done >> "$(dirname "$0")/turns"
fi
echo '{"t":"progress","msg":"Reading the bill"}'
echo '{"t":"state","step":"prompt","model":"fake-model","home":false,"job":"read","tokens_in":1234}'
if [ -e "$(dirname "$0")/slow-guess" ]; then sleep 2; fi
echo '{"t":"chunk","text":"{\\"merchant\\": \\"Demo"}'
echo '{"t":"bill","merchant":"Demo Cafe","date":"2026-04-02","total":99.5,"tax_total":4.74,"delivery_date":"2026-04-05","items":[{"description":"Tea","amount":99.5}]}'
"#,
    )
    .unwrap();
    path.to_string_lossy().into_owned()
}

fn setup(auth_per_minute: u32) -> T {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let mut sys = System::init(&data, KdfPolicy::INSECURE_TESTS).unwrap();
    sys.add_user("boss", Role::Admin, "boss-long-password")
        .unwrap();
    sys.close().unwrap();
    serve(dir, auth_per_minute)
}

/// The server stops and starts again on the same data.
fn restart(t: T) -> T {
    t.state.lock_all();
    let T { app, state, dir } = t;
    drop((app, state));
    serve(dir, 1000)
}

fn serve(dir: tempfile::TempDir, auth_per_minute: u32) -> T {
    let state = AppState::open(Config {
        data: dir.path().join("data"),
        origin: ORIGIN.into(),
        secure_cookies: true,
        trusted_proxy: None,
        idle_lock: Duration::from_secs(1800),
        kdf: KdfPolicy::INSECURE_TESTS,
        auth_per_minute,
        api_per_minute: 10_000,
        fetcher: vec!["sh".into(), fake_fetcher(dir.path())],
        reader: vec!["sh".into(), fake_reader(dir.path())],
        cropper: Vec::new(),
        mirage: false,
        demo: true,
        // The test's own "clipboard": a file.
        clipboard: vec!["cat".into(), dir.path().join("clip").display().to_string()],
    })
    .unwrap();
    T {
        app: router(state.clone()),
        state,
        dir,
    }
}

impl T {
    async fn bytes(&self, who: &Who, path: &str) -> Vec<u8> {
        let c = who.cookie.as_deref().unwrap_or("");
        let q = Request::builder()
            .uri(path)
            .header(header::COOKIE, format!("{COOKIE}={c}"));
        let r = self
            .app
            .clone()
            .oneshot(q.body(Body::empty()).unwrap())
            .await
            .unwrap();
        r.into_body().collect().await.unwrap().to_bytes().to_vec()
    }

    async fn call(&self, method: &str, path: &str, who: &Who, body: Option<Value>) -> Res {
        self.call_with(method, path, who, body, true).await
    }

    async fn call_with(
        &self,
        method: &str,
        path: &str,
        who: &Who,
        body: Option<Value>,
        origin: bool,
    ) -> Res {
        let mut b = Request::builder().method(method).uri(path);
        if origin {
            b = b.header(header::ORIGIN, ORIGIN);
        }
        if let Some(c) = &who.cookie {
            b = b.header(header::COOKIE, format!("{COOKIE}={c}"));
        }
        if let Some(c) = &who.csrf {
            b = b.header("x-pw-csrf", c);
        }
        let req = match body {
            Some(v) => b
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(v.to_string())),
            None => b.body(Body::empty()),
        }
        .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let set_cookie = res
            .headers()
            .get(header::SET_COOKIE)
            .map(|v| v.to_str().unwrap().to_string());
        let raw = if path.ends_with("/changes") && status == StatusCode::OK {
            // SSE never ends; read the first frame only.
            let mut body = res.into_body();
            let frame = body.frame().await.unwrap().unwrap();
            String::from_utf8_lossy(&frame.into_data().unwrap()).to_string()
        } else {
            String::from_utf8_lossy(&res.into_body().collect().await.unwrap().to_bytes())
                .to_string()
        };
        let body = serde_json::from_str(&raw).unwrap_or(Value::Null);
        Res {
            status,
            body,
            raw,
            set_cookie,
        }
    }

    /// Poll the user's fetch job until it reaches `status` (or fails).
    async fn wait_job(&self, who: &Who, status: &str) -> Value {
        for _ in 0..200 {
            let r = self.call("GET", "/api/v1/jobs/current", who, None).await;
            let job = r.body["job"].clone();
            if job["status"] == json!(status) {
                return job;
            }
            assert!(
                !matches!(job["status"].as_str(), Some("failed" | "cancelled")),
                "job ended: {job}"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("job never reached {status}");
    }

    async fn login(&self, user: &str, pw: &str) -> Who {
        let r = self
            .call(
                "POST",
                "/api/v1/auth/login",
                &Who::default(),
                Some(json!({"username": user, "password": pw})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
        let sc = r.set_cookie.unwrap();
        assert!(sc.starts_with("__Host-pw=") && sc.contains("HttpOnly"));
        assert!(sc.contains("Secure") && sc.contains("SameSite=Strict"));
        let token = sc["__Host-pw=".len()..]
            .split(';')
            .next()
            .unwrap()
            .to_string();
        Who {
            cookie: Some(token),
            csrf: Some(r.body["csrf"].as_str().unwrap().to_string()),
        }
    }

    async fn invite(&self, admin: &Who) -> String {
        let r = self
            .call("POST", "/api/v1/admin/invites", admin, Some(json!({})))
            .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
        r.body["token"].as_str().unwrap().to_string()
    }

    async fn signup(&self, admin: &Who, user: &str, pw: &str) -> String {
        let token = self.invite(admin).await;
        let r = self
            .call(
                "POST",
                "/api/v1/auth/signup",
                &Who::default(),
                Some(json!({"invite": token, "username": user, "password": pw})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
        r.body["recovery"].as_str().unwrap().to_string()
    }

    async fn upload(&self, who: &Who, path: &str, bytes: Vec<u8>) -> (StatusCode, Value) {
        self.upload_as(who, path, bytes, "").await
    }
    /// `came`: what the app says about the file (the x-pw-photo header).
    async fn upload_as(
        &self,
        who: &Who,
        path: &str,
        bytes: Vec<u8>,
        came: &str,
    ) -> (StatusCode, Value) {
        self.upload_items(who, path, bytes, came, "").await
    }
    /// `items`: what the device read on the photo (the x-pw-items header).
    async fn upload_items(
        &self,
        who: &Who,
        path: &str,
        bytes: Vec<u8>,
        came: &str,
        items: &str,
    ) -> (StatusCode, Value) {
        let req = Request::builder()
            .header("x-pw-photo", came)
            .header("x-pw-items", items)
            .method("POST")
            .uri(path)
            .header(header::ORIGIN, ORIGIN)
            .header(
                header::COOKIE,
                format!("{COOKIE}={}", who.cookie.as_ref().unwrap()),
            )
            .header("x-pw-csrf", who.csrf.as_ref().unwrap())
            .header(header::CONTENT_TYPE, "image/jpeg")
            .body(Body::from(bytes))
            .unwrap();
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let raw = res.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&raw).unwrap_or(Value::Null))
    }

    async fn set(&self, who: &Who, cmd_id: &str, key: &str, value: Value) -> Res {
        self.call(
            "POST",
            "/api/v1/commands",
            who,
            Some(json!({"cmd_id": cmd_id, "name": "setting.set", "args": {"key": key, "value": value}})),
        )
        .await
    }
}

/// Every file under `dir`, as bytes.
fn all_bytes(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push((p.display().to_string(), std::fs::read(&p).unwrap()));
            }
        }
    }
    out
}

fn contains(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

#[derive(Clone)]
struct Buf(Arc<Mutex<Vec<u8>>>);
impl Write for Buf {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn tenancy_and_leak_scan() {
    let logs = Buf(Arc::new(Mutex::new(vec![])));
    let l2 = logs.clone();
    let sub = tracing_subscriber::fmt()
        .with_writer(move || l2.clone())
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .finish();
    // Global, so callsites hit first by parallel tests are not cached as off.
    tracing::subscriber::set_global_default(sub).unwrap();

    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    t.signup(&boss, "ravi", "ravi-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;
    let ravi = t.login("ravi", "ravi-long-password-1").await;

    let canary = "CANARY-anu-7f3c2e91";
    let r = t.set(&anu, "anu-cmd-0001", "note", json!(canary)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    assert!(r.body["seq"].as_i64().unwrap() > 0);
    // Replay returns the stored result.
    let r = t.set(&anu, "anu-cmd-0001", "note", json!(canary)).await;
    assert_eq!(r.body["replayed"], json!(true));

    // Ravi sees only his own (empty) vault.
    let r = t.call("GET", "/api/v1/views/settings", &ravi, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body["settings"], json!({}));
    assert!(!r.raw.contains(canary));
    // Ravi cannot undo Anu's command: it does not exist in his vault.
    let r = t
        .call(
            "POST",
            "/api/v1/commands",
            &ravi,
            Some(json!({"cmd_id": "ravi-cmd-0001", "name": "undo", "args": {"target": "anu-cmd-0001"}})),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", r.raw);
    assert!(!r.raw.contains(canary));
    let r = t.call("GET", "/api/v1/views/settings", &anu, None).await;
    assert_eq!(r.body["settings"]["note"], json!(canary));

    // Anu's ledger comes from her bank: a fake fetcher, a fake OTP.
    let cmd = |id: &str, name: &str, args: Value| json!({"cmd_id": id, "name": name, "args": args});
    let r = t
        .call(
            "POST",
            "/api/v1/banks",
            &anu,
            Some(json!({"username": "anu", "password": "anu-bank-pass"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let bank = r.body["id"].as_str().unwrap().to_string();
    let r = t.call("GET", "/api/v1/views/banks", &anu, None).await;
    assert!(
        !r.raw.contains("anu-bank-pass"),
        "the login never comes back"
    );
    assert_eq!(r.body["banks"][0]["has_login"], json!(true), "{}", r.raw);
    for (round, added) in [(1, 1), (2, 0)] {
        let r = t
            .call(
                "POST",
                &format!("/api/v1/banks/{bank}/fetch"),
                &anu,
                Some(json!({})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "round {round}: {}", r.raw);
        let job = t.wait_job(&anu, "need_otp").await;
        assert_eq!(job["need"]["kind"], json!("otp"));
        // Ravi has no job to answer.
        let r = t
            .call(
                "POST",
                "/api/v1/jobs/current/answer",
                &ravi,
                Some(json!({"value": "123456"})),
            )
            .await;
        assert_eq!(r.status, StatusCode::NOT_FOUND);
        let r = t
            .call(
                "POST",
                "/api/v1/jobs/current/answer",
                &anu,
                Some(json!({"value": "123456"})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
        let job = t.wait_job(&anu, "done").await;
        assert_eq!(job["result"]["added"], json!(added), "round {round}: {job}");
    }
    let r = t
        .call("GET", "/api/v1/views/txns?month=2026-04", &anu, None)
        .await;
    assert!(r.raw.contains(canary), "{}", r.raw);
    let anu_txn = r.body["txns"][0]["id"].as_str().unwrap().to_string();
    let acct = r.body["txns"][0]["account_id"]
        .as_str()
        .unwrap()
        .to_string();
    let r = t
        .call("GET", &format!("/api/v1/views/txns/{anu_txn}"), &anu, None)
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    assert!(r.raw.contains(canary));
    let r = t
        .call("GET", "/api/v1/views/overview?month=2026-04", &anu, None)
        .await;
    assert_eq!(r.body["month"]["expense_minor"], json!(25_000), "{}", r.raw);
    // Anu's import placed every line, and her accounts carry their health.
    // No transfers in Anu's read, so nothing waits and the filter is empty.
    assert_eq!(r.body["transfers_suggested"], json!(0), "{}", r.raw);
    assert_eq!(r.body["refunds_suggested"], json!(0), "{}", r.raw);
    assert_eq!(r.body["duplicates"], json!(0), "{}", r.raw);
    let r = t
        .call("GET", "/api/v1/views/txns?transfer=suggested", &anu, None)
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    assert_eq!(r.body["txns"], json!([]), "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/payees", &anu, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    assert!(r.body["payees"].is_array(), "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/held", &anu, None).await;
    assert_eq!(r.body["held"], json!([]), "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/accounts", &anu, None).await;
    assert_eq!(r.body["health"][0]["held"], json!(0), "{}", r.raw);
    assert!(r.body["health"][0]["fetched_at"].is_string(), "{}", r.raw);
    // Every list is read on a connection that cannot write.
    for list in [
        "insights?month=2026-04",
        "people",
        "recurring",
        "plan",
        "wealth",
        "cards",
        "duplicates",
        "split_picks",
        "bills",
        "goods",
        "activity",
        "rules",
        "trips",
        "vehicles",
        "envelopes?month=2026-04",
        "guesses",
        "model_times",
        "categories",
        "months/2026-04",
        "banks",
    ] {
        let r = t
            .call(
                "GET",
                &format!(
                    "/api/v1/views/{list}{}today=2026-04-20",
                    if list.contains('?') { "&" } else { "?" }
                ),
                &anu,
                None,
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{list}: {}", r.raw);
    }
    // Enrich (imports): update only. txn.create is refused; a note is allowed.
    let r = t
        .call("GET", "/api/v1/views/txns?month=2026-04", &anu, None)
        .await;
    let first = r.body["txns"][0]["id"]
        .as_str()
        .expect("a payment")
        .to_string();
    let r = t
        .call(
            "POST",
            "/api/v1/enrich/command",
            &anu,
            Some(cmd(
                "anu-enr-0001",
                "txn.create",
                json!({"account_id": "x"}),
            )),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/enrich/command",
            &anu,
            Some(cmd(
                "anu-enr-0002",
                "txn.note",
                json!({"id": first, "note": "from the widget"}),
            )),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    // The list was read before: it is not the kept one now.
    let r = t
        .call("GET", "/api/v1/views/txns?month=2026-04", &anu, None)
        .await;
    assert!(r.raw.contains("from the widget"), "{}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/enrich/match",
            &anu,
            Some(json!({"bank": "nobank", "kind": "savings", "date": "2026-04-02", "amount_minor": -1})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    assert_eq!(r.body["matches"], json!([]), "{}", r.raw);
    // Ravi cannot change Anu's payment: it is not in his vault.
    let r = t
        .call(
            "POST",
            "/api/v1/enrich/command",
            &ravi,
            Some(cmd(
                "rav-enr-0001",
                "txn.note",
                json!({"id": first, "note": "x"}),
            )),
        )
        .await;
    assert_ne!(r.status, StatusCode::OK, "{}", r.raw);
    // Payments come from the bank only: nobody can add one by hand.
    let r = t
        .call(
            "POST",
            "/api/v1/commands",
            &anu,
            Some(cmd(
                "anu-cmd-0003",
                "txn.create",
                json!({"account_id": acct, "booked_on": "2026-04-02", "direction": "out", "amount": "1", "text": "x"}),
            )),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.raw);
    // Ravi cannot use Anu's account, payment or bank ids: they do not exist for him.
    for (name, args) in [
        (
            "txn.categorise",
            json!({"id": anu_txn, "category_id": null}),
        ),
        ("txn.review", json!({"id": anu_txn, "reviewed": true})),
        ("account.archive", json!({"id": acct, "archived": true})),
        (
            "import.resolve_new",
            json!({"observation_id": "no-such-line"}),
        ),
        (
            "transfer.link",
            json!({"out_txn_id": anu_txn, "kind": "card_bill"}),
        ),
        ("transfer.confirm", json!({"id": "no-such-link"})),
        ("refund.expect", json!({"purchase_txn_id": anu_txn})),
        ("refund.confirm", json!({"id": "no-such-link"})),
        (
            "payee.teach",
            json!({"txn_id": anu_txn, "category_id": null}),
        ),
        ("txn.hide_duplicate", json!({"id": anu_txn})),
    ] {
        let r = t
            .call(
                "POST",
                "/api/v1/commands",
                &ravi,
                Some(cmd(&format!("ravi-{}", name.replace('.', "-")), name, args)),
            )
            .await;
        assert_eq!(
            r.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{name}: {}",
            r.raw
        );
    }
    for path in ["fetch", "remove"] {
        let r = t
            .call(
                "POST",
                &format!("/api/v1/banks/{bank}/{path}"),
                &ravi,
                Some(json!({})),
            )
            .await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{path}: {}", r.raw);
    }

    // Walk every route as Ravi, and with no session.
    for &(method, path, access) in ROUTES {
        if path.ends_with("/logout") {
            continue; // ends Ravi's session; checked after the walk
        }
        let path = path
            .replace("{username}", "anu")
            .replace("{id}", &anu_txn)
            .replace("{month}", "2026-04")
            .replace("{seq}", "1")
            .replace("{n}", "1");
        let body = (method == "POST").then(|| json!({}));
        let anon = t.call(method, &path, &Who::default(), body.clone()).await;
        let as_ravi = t.call(method, &path, &ravi, body).await;
        assert!(
            !anon.raw.contains(canary) && !as_ravi.raw.contains(canary),
            "{path}"
        );
        if path.contains(&anu_txn) {
            assert_eq!(as_ravi.status, StatusCode::NOT_FOUND, "{method} {path}");
        }
        match access {
            Access::Public => {}
            Access::Session | Access::Vault => {
                assert_eq!(anon.status, StatusCode::UNAUTHORIZED, "{method} {path}")
            }
            Access::Admin => {
                assert_eq!(anon.status, StatusCode::UNAUTHORIZED, "{method} {path}");
                assert_eq!(as_ravi.status, StatusCode::NOT_FOUND, "{method} {path}");
            }
        }
    }
    let r = t
        .call(
            "POST",
            "/api/v1/auth/logout",
            &Who::default(),
            Some(json!({})),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = t
        .call("POST", "/api/v1/auth/logout", &ravi, Some(json!({})))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = t.call("GET", "/api/v1/views/settings", &ravi, None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    // An unknown route is 404.
    let r = t.call("GET", "/api/v1/views/nope", &anu, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // The admin sees users, never vault content, and has no vault route of anu.
    let r = t.call("GET", "/api/v1/admin/users", &boss, None).await;
    assert!(r.raw.contains("\"anu\"") && !r.raw.contains(canary));

    // The change feed sends sequence numbers only.
    let r = t.call("GET", "/api/v1/changes", &anu, None).await;
    assert!(r.raw.starts_with("event: seq"), "{}", r.raw);
    assert!(!r.raw.contains(canary));

    // CSRF: a write without the header, or from another origin, is refused.
    let no_csrf = Who {
        csrf: None,
        ..anu.clone()
    };
    let r = t.set(&no_csrf, "anu-cmd-0002", "x", json!(1)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = t
        .call_with("POST", "/api/v1/commands", &anu, Some(json!({})), false)
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.body["error"], json!("bad_origin"));

    // Restart: vaults lock, sessions stay; 423 until the user unlocks.
    t.state.lock_all();
    let r = t.call("GET", "/api/v1/views/settings", &anu, None).await;
    assert_eq!(r.status, StatusCode::LOCKED);
    let r = t
        .call(
            "POST",
            "/api/v1/auth/unlock",
            &anu,
            Some(json!({"password": "wrong-password-x"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = t
        .call(
            "POST",
            "/api/v1/auth/unlock",
            &anu,
            Some(json!({"password": "anu-long-password-1"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/settings", &anu, None).await;
    assert_eq!(r.body["settings"]["note"], json!(canary));

    // Security headers on every answer.
    let r = t
        .app
        .clone()
        .oneshot(
            Request::get("/api/v1/auth/session")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let h = r.headers();
    assert!(
        h["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("frame-ancestors 'none'")
    );
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert_eq!(h["cache-control"], "no-store");
    assert!(h.contains_key("strict-transport-security"));

    // Leak scan: no canary or password in any file (system.db, WAL, vaults) or log.
    t.state.lock_all();
    for (name, bytes) in all_bytes(t.dir.path()) {
        for secret in [canary, "anu-long-password-1", "ravi-long-password-1"] {
            assert!(!contains(&bytes, secret), "{secret} found in {name}");
        }
    }
    let log = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    assert!(
        log.contains("route=/api/v1/commands"),
        "logs name the route: {}",
        log.lines()
            .filter(|l| l.contains("request"))
            .take(5)
            .collect::<Vec<_>>()
            .join("\n")
    );
    for secret in [
        canary,
        "anu-long-password-1",
        anu.cookie.as_deref().unwrap(),
    ] {
        assert!(!log.contains(secret), "{secret} found in logs");
    }
}

/// A QR bank needs no login, shows each new login code to its owner only,
/// takes no answer while the code is up, and then saves what it read.
#[tokio::test]
async fn qr_bank_shows_each_code_then_saves() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    t.signup(&boss, "ravi", "ravi-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;
    let ravi = t.login("ravi", "ravi-long-password-1").await;

    // HDFC keeps no user id or password.
    let r = t
        .call(
            "POST",
            "/api/v1/banks",
            &anu,
            Some(json!({"bank": "hdfc", "username": "u", "password": "p"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.raw);
    let r = t
        .call("POST", "/api/v1/banks", &anu, Some(json!({"bank": "nope"})))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.raw);
    let r = t
        .call("POST", "/api/v1/banks", &anu, Some(json!({"bank": "hdfc"})))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let bank = r.body["id"].as_str().unwrap().to_string();
    let r = t.call("GET", "/api/v1/views/banks", &anu, None).await;
    assert_eq!(r.body["banks"][0]["bank"], json!("hdfc"), "{}", r.raw);
    assert_eq!(r.body["banks"][0]["label"], json!("HDFC"), "{}", r.raw);
    assert_eq!(r.body["banks"][0]["has_login"], json!(true), "{}", r.raw);
    assert_eq!(r.body["banks"][0]["login_saved"], json!(false), "{}", r.raw);
    // ICICI and HDFC are QR banks that may keep a login (optional).
    let r = t
        .call(
            "POST",
            "/api/v1/banks",
            &anu,
            Some(json!({"bank": "icici"})),
        )
        .await;
    let icici = r.body["id"].as_str().unwrap().to_string();
    let r = t
        .call(
            "POST",
            &format!("/api/v1/banks/{icici}/login"),
            &anu,
            Some(json!({"username": "u", "password": "p"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);

    let r = t
        .call(
            "POST",
            &format!("/api/v1/banks/{bank}/fetch"),
            &anu,
            Some(json!({})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let job = t.wait_job(&anu, "qr").await;
    assert_eq!(job["need"]["kind"], json!("qr"), "{job}");
    assert_eq!(job["need"]["png_b64"], json!("UVItT05F"), "{job}");
    assert_eq!(job["need"]["expires_at"], json!("2026-12-10T10:00:30Z"));
    // Nothing is typed for a QR, and Ravi sees no job at all.
    let r = t
        .call(
            "POST",
            "/api/v1/jobs/current/answer",
            &anu,
            Some(json!({"value": "123456"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.raw);
    let r = t.call("GET", "/api/v1/jobs/current", &ravi, None).await;
    assert_eq!(r.body["job"], Value::Null, "{}", r.raw);
    std::fs::write(t.dir.path().join("qr-1-seen"), "").unwrap();

    // The new code replaces the old one in the same job.
    let mut second = Value::Null;
    for _ in 0..400 {
        let r = t.call("GET", "/api/v1/jobs/current", &anu, None).await;
        if r.body["job"]["need"]["png_b64"] == json!("UVItVFdP") {
            second = r.body["job"].clone();
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(second["status"], json!("qr"), "{second}");
    assert_eq!(second["need"]["expires_at"], json!("2026-12-10T10:01:00Z"));
    std::fs::write(t.dir.path().join("qr-2-seen"), "").unwrap();

    let job = t.wait_job(&anu, "done").await;
    assert_eq!(job["need"], Value::Null, "the code is gone after the scan");
    assert_eq!(job["result"]["added"], json!(1), "{job}");
    let r = t
        .call("GET", "/api/v1/views/txns?month=2026-04", &anu, None)
        .await;
    assert!(r.raw.contains("QR-LINE"), "{}", r.raw);
}

#[tokio::test]
async fn idle_vaults_lock() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let r = t.call("GET", "/api/v1/views/settings", &boss, None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(t.state.sweep_idle(), 0, "not idle yet");
    tokio::time::sleep(Duration::from_millis(5)).await;
    assert_eq!(t.state.sweep_idle_after(Duration::from_millis(1)), 1);
    let r = t.call("GET", "/api/v1/views/settings", &boss, None).await;
    assert_eq!(r.status, StatusCode::LOCKED);
    // Two unlocks at once (a double tap, two tabs) both work: opens are one at a time.
    let body = || Some(json!({"password": "boss-long-password"}));
    let (a, b) = tokio::join!(
        t.call("POST", "/api/v1/auth/unlock", &boss, body()),
        t.call("POST", "/api/v1/auth/unlock", &boss, body())
    );
    assert_eq!(
        (a.status, b.status),
        (StatusCode::OK, StatusCode::OK),
        "{} {}",
        a.raw,
        b.raw
    );
    let r = t.call("GET", "/api/v1/views/settings", &boss, None).await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn totp_recovery_password_and_disable() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let code1 = t.signup(&boss, "anu", "anu-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;

    // Turn on TOTP.
    let r = t
        .call("POST", "/api/v1/auth/totp/begin", &anu, Some(json!({})))
        .await;
    let secret = r.body["secret"].as_str().unwrap().to_string();
    assert!(
        r.body["uri"]
            .as_str()
            .unwrap()
            .starts_with("otpauth://totp/Pennywise:anu?")
    );
    let seed = data_encoding::BASE32_NOPAD
        .decode(secret.as_bytes())
        .unwrap();
    let totp = totp_rs::Builder::new().with_secret(seed).build().unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let r = t
        .call(
            "POST",
            "/api/v1/auth/totp/confirm",
            &anu,
            Some(json!({"code": totp.generate(now).to_string()})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let backups: Vec<String> = serde_json::from_value(r.body["backup_codes"].clone()).unwrap();
    assert_eq!(backups.len(), 10);

    // Password alone is no longer enough.
    let login = |totp: Option<String>| json!({"username": "anu", "password": "anu-long-password-1", "totp": totp});
    let r = t
        .call(
            "POST",
            "/api/v1/auth/login",
            &Who::default(),
            Some(login(None)),
        )
        .await;
    assert_eq!(r.body["error"], json!("totp_required"));
    // The code just used cannot be used again.
    let r = t
        .call(
            "POST",
            "/api/v1/auth/login",
            &Who::default(),
            Some(login(Some(totp.generate(now).to_string()))),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    // The next step's code works once.
    let next = totp.generate(now + 30).to_string();
    let r = t
        .call(
            "POST",
            "/api/v1/auth/login",
            &Who::default(),
            Some(login(Some(next))),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    // A backup code works once.
    let r = t
        .call(
            "POST",
            "/api/v1/auth/login",
            &Who::default(),
            Some(login(Some(backups[0].clone()))),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/auth/login",
            &Who::default(),
            Some(login(Some(backups[0].clone()))),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    // Recovery: needs the second factor too, sets a new password and a NEW code.
    let rec = |c: &str, totp: Option<&str>| json!({"username": "anu", "code": c, "new_password": "anu-new-password-22", "totp": totp});
    let r = t
        .call(
            "POST",
            "/api/v1/auth/recover",
            &Who::default(),
            Some(rec(&code1, None)),
        )
        .await;
    assert_eq!(r.body["error"], json!("totp_required"));
    let r = t
        .call(
            "POST",
            "/api/v1/auth/recover",
            &Who::default(),
            Some(rec(&code1, Some(&backups[1]))),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let code2 = r.body["recovery"].as_str().unwrap().to_string();
    assert_ne!(code1, code2);
    let r = t
        .call(
            "POST",
            "/api/v1/auth/recover",
            &Who::default(),
            Some(rec(&code1, Some(&backups[2]))),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::UNAUTHORIZED,
        "old recovery code is dead"
    );

    // Password change revokes the other sessions.
    let r = t
        .call(
            "POST",
            "/api/v1/auth/login",
            &Who::default(),
            Some(json!({"username": "anu", "password": "anu-new-password-22", "totp": backups[3]})),
        )
        .await;
    let sc = r.set_cookie.unwrap();
    let a1 = Who {
        cookie: Some(sc["__Host-pw=".len()..].split(';').next().unwrap().into()),
        csrf: Some(r.body["csrf"].as_str().unwrap().into()),
    };
    let a2 = {
        let r = t
            .call(
                "POST",
                "/api/v1/auth/login",
                &Who::default(),
                Some(json!({"username": "anu", "password": "anu-new-password-22", "totp": backups[4]})),
            )
            .await;
        let sc = r.set_cookie.unwrap();
        Who {
            cookie: Some(sc["__Host-pw=".len()..].split(';').next().unwrap().into()),
            csrf: Some(r.body["csrf"].as_str().unwrap().into()),
        }
    };
    let r = t
        .call(
            "POST",
            "/api/v1/auth/password",
            &a1,
            Some(json!({"old": "anu-new-password-22", "new": "anu-third-password-3"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let r = t.call("GET", "/api/v1/auth/session", &a2, None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "other sessions end");
    let r = t.call("GET", "/api/v1/auth/session", &a1, None).await;
    assert_eq!(
        r.status,
        StatusCode::UNAUTHORIZED,
        "old cookie of this browser ends too"
    );

    // A lost phone: the other devices go, this one stays.
    let mut who = Vec::new();
    for b in [&backups[6], &backups[7]] {
        let body = json!({"username": "anu", "password": "anu-third-password-3", "totp": b});
        let r = t
            .call("POST", "/api/v1/auth/login", &Who::default(), Some(body))
            .await;
        let sc = r.set_cookie.unwrap();
        who.push(Who {
            cookie: Some(sc["__Host-pw=".len()..].split(';').next().unwrap().into()),
            csrf: Some(r.body["csrf"].as_str().unwrap().into()),
        });
    }
    let r = t
        .call(
            "POST",
            "/api/v1/auth/logout-others",
            &who[1],
            Some(json!({})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    assert!(r.body["ended"].as_u64().unwrap() >= 1, "{}", r.raw);
    for (w, want) in [
        (&who[0], StatusCode::UNAUTHORIZED),
        (&who[1], StatusCode::OK),
    ] {
        let r = t.call("GET", "/api/v1/auth/session", w, None).await;
        assert_eq!(r.status, want);
    }

    // Admin disable ends sessions and locks the vault; enable lets the user back in.
    let fresh = |b: &str| json!({"username": "anu", "password": "anu-third-password-3", "totp": b});
    let r = t
        .call(
            "POST",
            "/api/v1/auth/login",
            &Who::default(),
            Some(fresh(&backups[5])),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/admin/users/anu/disable",
            &boss,
            Some(json!({})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = t
        .call(
            "POST",
            "/api/v1/auth/login",
            &Who::default(),
            Some(fresh(&backups[6])),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = t
        .call(
            "POST",
            "/api/v1/admin/users/boss/disable",
            &boss,
            Some(json!({})),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::BAD_REQUEST,
        "an admin cannot disable themself"
    );
}

#[tokio::test]
async fn auth_routes_are_rate_limited() {
    let t = setup(3);
    let bad = json!({"username": "boss", "password": "wrong-password-xx"});
    for _ in 0..3 {
        let r = t
            .call(
                "POST",
                "/api/v1/auth/login",
                &Who::default(),
                Some(bad.clone()),
            )
            .await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
    let r = t
        .call("POST", "/api/v1/auth/login", &Who::default(), Some(bad))
        .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn web_app_is_served_with_a_hashed_csp() {
    let t = setup(1000);
    for path in ["/", "/login", "/admin"] {
        let r = t
            .app
            .clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK, "{path}");
        let csp = r.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .to_string();
        assert!(csp.contains("'sha256-"), "{csp}");
        assert!(!csp.contains("script-src 'self' 'unsafe-inline'"));
        let body = r.into_body().collect().await.unwrap().to_bytes();
        assert!(String::from_utf8_lossy(&body).contains("<html"), "{path}");
    }
    let r = t.call("GET", "/api/v1/nope", &Who::default(), None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(r.body["error"], json!("not_found"));
}

#[tokio::test]
async fn demo_login_is_made_up_and_fenced() {
    let t = setup(1000);
    t.state.reset_demo().unwrap();
    // A second start rebuilds it (the old one is removed, not added to).
    t.state.reset_demo().unwrap();
    let r = t
        .call("GET", "/api/v1/auth/demo", &Who::default(), None)
        .await;
    assert_eq!(r.body["enabled"], json!(true));
    let (u, p) = (
        r.body["username"].as_str().unwrap().to_string(),
        r.body["password"].as_str().unwrap().to_string(),
    );
    let demo = t.login(&u, &p).await;
    // The demo shows ready-made category guesses; it cannot run the model, but
    // can say no to a guess.
    let r = t.call("GET", "/api/v1/views/guesses", &demo, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let n = r.body["guesses"].as_array().unwrap().len();
    assert!(n > 0, "{}", r.raw);
    let first = r.body["guesses"][0]["txn_id"].as_str().unwrap().to_string();
    let r = t
        .call("POST", "/api/v1/guess/run", &demo, Some(json!({})))
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/guess/dismiss",
            &demo,
            Some(json!({"ids": [first]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let r = t
        .call("GET", &format!("/api/v1/views/txns/{first}"), &demo, None)
        .await;
    assert_eq!(r.body["guess"], json!(null), "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/guesses", &demo, None).await;
    assert_eq!(r.body["guesses"].as_array().unwrap().len(), n - 1);
    assert_eq!(r.body["fresh"], json!(n - 1));
    // Undo of the no, then a yes for all of them.
    let r = t
        .call(
            "POST",
            "/api/v1/guess/restore",
            &demo,
            Some(json!({"ids": [first]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/guesses", &demo, None).await;
    let ids: Vec<_> = r.body["guesses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["txn_id"].clone())
        .collect();
    assert_eq!(ids.len(), n);
    let r = t
        .call(
            "POST",
            "/api/v1/commands",
            &demo,
            Some(json!({"cmd_id": "accept-all-1", "name": "guess.accept", "args": {"ids": ids}})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/guesses", &demo, None).await;
    assert_eq!(r.body["guesses"], json!([]));
    let r = t.call("GET", "/api/v1/views/accounts", &demo, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    assert_eq!(r.body["accounts"].as_array().unwrap().len(), 3, "{}", r.raw);
    // Not admin, and no bank logins, bill reads or login changes.
    let r = t.call("GET", "/api/v1/admin/users", &demo, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    for path in [
        "/api/v1/banks",
        "/api/v1/bills",
        "/api/v1/auth/password",
        "/api/v1/auth/logout-others",
        "/api/v1/auth/totp/begin",
    ] {
        let r = t.call("POST", path, &demo, Some(json!({}))).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(r.body["error"], json!("demo"), "{path}");
    }
}

#[tokio::test]
async fn a_silent_reader_crash_fails_once() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
    jpeg.resize(4096, 0);
    let (st, r) = t.upload(&boss, "/api/v1/bills", jpeg).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let id = r["id"].as_str().unwrap().to_string();
    let live = format!("/api/v1/bills/{id}/live");
    // The page polls while the read runs: polls never start a second read.
    let mut bill = Value::Null;
    for _ in 0..200 {
        let (_a, _b) = tokio::join!(
            t.call("GET", &live, &boss, None),
            t.call("GET", &live, &boss, None)
        );
        let r = t.call("GET", "/api/v1/views/bills", &boss, None).await;
        bill = r.body["bills"][0].clone();
        if bill["state"] != json!("reading") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(bill["state"], json!("failed"), "{bill}");
    // The read leaves the list right after its result is saved, never before.
    for _ in 0..100 {
        if t.call("GET", &live, &boss, None).await.status == StatusCode::NOT_FOUND {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    for _ in 0..5 {
        let r = t.call("GET", &live, &boss, None).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND);
    }
    let runs = std::fs::read_to_string(t.dir.path().join("crash.runs")).unwrap();
    assert_eq!(runs.lines().count(), 1, "the reader ran more than once");
    // An import brings its own reading of a photo: never the bill that is here.
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
    jpeg.resize(4000, 1);
    let mut ids = Vec::new();
    for _ in 0..2 {
        let (_, r) = t.upload(&boss, "/api/v1/bills?read=0", jpeg.clone()).await;
        assert_eq!(r["here"], json!(false));
        ids.push(r["id"].clone());
    }
    assert_ne!(ids[0], ids[1]);
}

#[tokio::test]
async fn bills_upload_read_and_stay_private() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    t.signup(&boss, "ravi", "ravi-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;
    let ravi = t.login("ravi", "ravi-long-password-1").await;

    // Not an image: refused before anything is stored.
    let (st, _) = t
        .upload(&anu, "/api/v1/bills", b"%PDF-1.7 not a photo".to_vec())
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    // Larger than the 64 KiB JSON limit is fine on this route.
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
    jpeg.resize(300 * 1024, 7);
    let (st, r) = t.upload(&anu, "/api/v1/bills", jpeg.clone()).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let id = r["id"].as_str().unwrap().to_string();
    assert_eq!(r["here"], json!(false));
    // The very same photo again is the same bill, for its owner only.
    let (_, r) = t.upload(&anu, "/api/v1/bills", jpeg.clone()).await;
    assert_eq!(
        (r["id"].as_str(), &r["here"]),
        (Some(id.as_str()), &json!(true))
    );

    let mut bill = Value::Null;
    for _ in 0..200 {
        let r = t.call("GET", "/api/v1/views/bills", &anu, None).await;
        bill = r.body["bills"][0].clone();
        if bill["state"] != json!("reading") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(bill["state"], json!("read"), "{bill}");
    assert_eq!(bill["merchant"], json!("Demo Cafe"));
    assert_eq!(bill["total_minor"], json!(9950));
    assert_eq!(bill["details"]["items"][0]["description"], json!("Tea"));

    // Read again: the bill shows "reading" at once, then read again.
    let again = format!("/api/v1/bills/{id}/read");
    let r = t.call("POST", &again, &anu, Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.body);
    assert_eq!(r.body["state"], json!("reading"));
    for _ in 0..200 {
        let r = t.call("GET", "/api/v1/views/bills", &anu, None).await;
        bill = r.body["bills"][0].clone();
        if bill["state"] != json!("reading") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(bill["state"], json!("read"), "{bill}");
    assert_eq!(bill["details"]["delivery_date"], json!("2026-04-05"));

    // Another photo of the same bill: a page of it, read like any photo.
    let (st, r) = t
        .upload(&ravi, &format!("/api/v1/bills?page_of={id}"), jpeg.clone())
        .await;
    assert_eq!(st, StatusCode::UNPROCESSABLE_ENTITY, "{r}");
    let r = t.call("GET", "/api/v1/views/bills", &ravi, None).await;
    assert_eq!(r.body["bills"], json!([]), "no stray photo stays");
    let (st, r) = t
        .upload(&anu, &format!("/api/v1/bills?page_of={id}"), jpeg.clone())
        .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let page = r["id"].as_str().unwrap().to_string();
    let mut b = Value::Null;
    for _ in 0..200 {
        let r = t.call("GET", "/api/v1/views/bills", &anu, None).await;
        assert_eq!(r.body["bills"].as_array().unwrap().len(), 1);
        assert_eq!(
            (&r.body["same_order"], &r.body["deliveries"]),
            (&json!([]), &json!([]))
        );
        b = r.body["bills"][0].clone();
        if b["pages"][0]["state"] == json!("read") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    // The same page sent again (a PDF after a break) is not a second page.
    let (st, r) = t
        .upload(&anu, &format!("/api/v1/bills?page_of={id}"), jpeg.clone())
        .await;
    assert_eq!(
        (st, &r["id"], &r["here"]),
        (StatusCode::OK, &json!(page), &json!(true))
    );
    assert_eq!(
        (&b["id"], &b["pages"][0]["id"]),
        (&json!(id), &json!(page)),
        "{b}"
    );
    assert_eq!(
        b["items"].as_array().unwrap().len(),
        1,
        "the tea counts once"
    );
    let r = t
        .call("GET", &format!("/api/v1/bills/{page}/photo"), &anu, None)
        .await;
    assert_eq!(r.status, StatusCode::OK);

    // Its categories alone, from the names: the rest of the bill stays.
    let find = format!("/api/v1/bills/{id}/categories");
    let watch = format!("/api/v1/bills/{id}/live");
    let r = t.call("POST", &find, &ravi, Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    // The model does not run: the reason comes once, and the bill is as it was.
    std::fs::write(t.dir.path().join("no-model"), "").unwrap();
    for (ok, stage) in [(false, "failed"), (true, "")] {
        if ok {
            std::fs::remove_file(t.dir.path().join("no-model")).unwrap();
        }
        let r = t.call("POST", &find, &anu, Some(json!({}))).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.body);
        let mut last = Value::Null;
        for _ in 0..200 {
            let r = t.call("GET", &watch, &anu, None).await;
            if r.status == StatusCode::NOT_FOUND {
                break;
            }
            last = r.body;
            if last["stage"] == json!("failed") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        if !ok {
            assert_eq!(last["stage"], json!(stage));
            assert_eq!(last["text"], json!("the local model is not running"));
        }
        let r = t.call("GET", "/api/v1/views/bills", &anu, None).await;
        let b = &r.body["bills"][0];
        assert_eq!(b["state"], json!("read"));
        assert_eq!(b["total_minor"], json!(9950));
        assert_eq!(
            b["items"][0]["category"],
            if ok { json!("Food Out") } else { Value::Null }
        );
    }

    let path = format!("/api/v1/bills/{id}/photo");
    let r = t.call("GET", &path, &anu, None).await;
    assert_eq!(r.status, StatusCode::OK);
    // After the read the live text is gone; another user never sees it.
    let live = format!("/api/v1/bills/{id}/live");
    let r = t.call("GET", &live, &anu, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = t.call("GET", &live, &ravi, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    // Another user cannot see the bill or its photo.
    let r = t.call("GET", &path, &ravi, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = t.call("GET", "/api/v1/views/bills", &ravi, None).await;
    assert_eq!(r.body["bills"], json!([]));
    // The reader's commands are the server's only.
    let r = t
        .call(
            "POST",
            "/api/v1/commands",
            &anu,
            Some(json!({"cmd_id": "anu-bill-0001", "name": "bill.read", "args": {"id": id}})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = t
        .call(
            "POST",
            "/api/v1/commands",
            &ravi,
            Some(json!({"cmd_id": "ravi-bill-0001", "name": "bill.remove", "args": {"id": id}})),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = t
        .call(
            "POST",
            "/api/v1/commands",
            &anu,
            Some(json!({"cmd_id": "anu-bill-0002", "name": "bill.remove", "args": {"id": id}})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
}

/// SBI's security answers are saved with the login, merge on a change of
/// login ("" forgets one), show only as question ids, and are refused for
/// an unknown question or another bank.
#[tokio::test]
async fn sbi_security_answers_are_saved_and_never_shown() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;
    let r = t
        .call(
            "POST",
            "/api/v1/banks",
            &anu,
            Some(json!({"bank": "sbi", "username": "u", "password": "p",
                        "answers": {"pet": "Tommy-canary", "school": " KV "}})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let bank = r.body["id"].as_str().unwrap().to_string();
    let r = t.call("GET", "/api/v1/views/banks", &anu, None).await;
    let mut ids: Vec<String> =
        serde_json::from_value(r.body["banks"][0]["answers_saved"].clone()).unwrap();
    ids.sort();
    assert_eq!(ids, ["pet", "school"]);
    assert!(!r.raw.contains("Tommy-canary"));

    let login =
        |answers: serde_json::Value| json!({"username": "u", "password": "p2", "answers": answers});
    let path = format!("/api/v1/banks/{bank}/login");
    let r = t
        .call(
            "POST",
            &path,
            &anu,
            Some(login(json!({"pet": "", "car": "Maruti 800"}))),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let r = t
        .call(
            "POST",
            &path,
            &anu,
            Some(json!({"username": "u", "password": "p3"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/banks", &anu, None).await;
    let mut ids: Vec<String> =
        serde_json::from_value(r.body["banks"][0]["answers_saved"].clone()).unwrap();
    ids.sort();
    assert_eq!(ids, ["car", "school"]);

    let r = t
        .call("POST", &path, &anu, Some(login(json!({"colour": "red"}))))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/banks",
            &anu,
            Some(
                json!({"bank": "axis", "username": "u", "password": "p", "answers": {"pet": "x"}}),
            ),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.raw);
}

/// An admin can erase a user's data. The login stays, the next login starts
/// with an empty vault, and the confirm must name the user.
#[tokio::test]
async fn admin_clears_a_users_data_and_keeps_the_login() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;
    let r = t
        .call(
            "POST",
            "/api/v1/banks",
            &anu,
            Some(json!({"bank": "sbi", "username": "u", "password": "p"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);

    let r = t
        .call(
            "POST",
            "/api/v1/admin/users/anu/clear",
            &boss,
            Some(json!({"confirm": "ravi"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/admin/users/anu/clear",
            &anu,
            Some(json!({"confirm": "anu"})),
        )
        .await;
    assert_ne!(r.status, StatusCode::OK, "not for a plain user: {}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/admin/users/anu/clear",
            &boss,
            Some(json!({"confirm": "anu"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);

    // The old session is gone; the password still works and the vault is empty.
    let r = t.call("GET", "/api/v1/views/banks", &anu, None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.raw);
    let anu = t.login("anu", "anu-long-password-1").await;
    let r = t.call("GET", "/api/v1/views/banks", &anu, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    assert_eq!(r.body["banks"], json!([]), "{}", r.raw);
    // And it works again on the next login (the marker is gone).
    let anu = t.login("anu", "anu-long-password-1").await;
    let r = t.call("GET", "/api/v1/views/banks", &anu, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
}

/// A phone that was left locks by itself; the user's other device goes on.
#[tokio::test]
async fn a_session_that_was_left_locks_alone() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    let phone = t.login("anu", "anu-long-password-1").await;
    let laptop = t.login("anu", "anu-long-password-1").await;
    let away = "/api/v1/auth/away";
    let view = "/api/v1/views/settings";
    // The name of a browser error goes to the log; nothing else fits in.
    let trouble = "/api/v1/auth/trouble";
    for (body, want) in [
        (
            json!({"step": "upright", "name": "NotAllowedError"}),
            StatusCode::OK,
        ),
        (
            json!({"step": "upright", "name": "card 1234"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({"step": "other", "name": "NotAllowedError"}),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let r = t.call("POST", trouble, &phone, Some(body)).await;
        assert_eq!(r.status, want, "{}", r.raw);
    }
    // Back in time: nothing locks.
    t.call("POST", away, &phone, Some(json!({"after": 60})))
        .await;
    t.call("POST", away, &phone, Some(json!({}))).await;
    let r = t.call("GET", view, &phone, None).await;
    assert_eq!(r.status, StatusCode::OK);
    let r = t
        .call("POST", away, &phone, Some(json!({"after": 0})))
        .await;
    assert_eq!(r.body["locked"], json!(true), "{}", r.raw);
    // To say "I am back", or to ask for a later time, never opens it.
    t.call("POST", away, &phone, Some(json!({}))).await;
    t.call("POST", away, &phone, Some(json!({"after": 600})))
        .await;
    let r = t.call("GET", view, &phone, None).await;
    assert_eq!(r.status, StatusCode::LOCKED);
    let r = t.call("GET", "/api/v1/auth/session", &phone, None).await;
    assert_eq!(r.body["unlocked"], json!(false));
    let r = t.call("GET", view, &laptop, None).await;
    assert_eq!(r.status, StatusCode::OK);
    let pw = json!({"password": "anu-long-password-1"});
    let r = t
        .call("POST", "/api/v1/auth/unlock", &phone, Some(pw))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let r = t.call("GET", view, &phone, None).await;
    assert_eq!(r.status, StatusCode::OK);
}

/// The fingerprint opens a locked vault of a session that is logged in; it never logs in.
#[tokio::test]
async fn a_fingerprint_unlocks_the_vault_and_never_logs_in() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;
    let key = |b: u8| {
        let mut k = [b; 32];
        k[0] = 1;
        data_encoding::BASE64.encode(&k)
    };
    let at = |p: &str| format!("/api/v1/auth/fingerprint{p}");
    let set = |pw: &str, prf: String| json!({"password": pw, "id": "cred-0001_x", "prf": prf});
    // The password is asked once, and an empty key is no key.
    for (pw, prf) in [
        ("wrong-password-x", key(7)),
        (
            "anu-long-password-1",
            data_encoding::BASE64.encode(&[0; 32]),
        ),
        ("anu-long-password-1", "AAAA".to_string()),
    ] {
        let r = t.call("POST", &at(""), &anu, Some(set(pw, prf))).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.raw);
    }
    let r = t
        .call(
            "POST",
            &at(""),
            &anu,
            Some(set("anu-long-password-1", key(7))),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);

    let open = |id: &str, prf: String| json!({"id": id, "prf": prf});
    t.state.lock_all();
    // Another user's session cannot use it, and another key does not open it.
    let r = t
        .call(
            "POST",
            &at("/unlock"),
            &boss,
            Some(open("cred-0001_x", key(7))),
        )
        .await;
    assert_eq!(r.body["gone"], json!(true), "{}", r.raw);
    let r = t
        .call(
            "POST",
            &at("/unlock"),
            &anu,
            Some(open("cred-0001_x", key(8))),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/settings", &anu, None).await;
    assert_eq!(r.status, StatusCode::LOCKED);
    let r = t
        .call(
            "POST",
            &at("/unlock"),
            &anu,
            Some(open("cred-0001_x", key(7))),
        )
        .await;
    assert_eq!(r.body["unlocked"], json!(true), "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/settings", &anu, None).await;
    assert_eq!(r.status, StatusCode::OK);
    // A log out ends it: with no session the finger opens nothing.
    t.call("POST", "/api/v1/auth/logout", &anu, Some(json!({})))
        .await;
    let r = t
        .call(
            "POST",
            &at("/unlock"),
            &anu,
            Some(open("cred-0001_x", key(7))),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.raw);
    // A new password removes it.
    let anu = t.login("anu", "anu-long-password-1").await;
    let new = json!({"old": "anu-long-password-1", "new": "anu-long-password-2"});
    let r = t
        .call("POST", "/api/v1/auth/password", &anu, Some(new))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let anu = t.login("anu", "anu-long-password-2").await;
    let r = t
        .call(
            "POST",
            &at("/unlock"),
            &anu,
            Some(open("cred-0001_x", key(7))),
        )
        .await;
    assert_eq!(r.body["gone"], json!(true), "{}", r.raw);
}

#[tokio::test]
async fn a_device_passcode_unlocks_and_five_wrong_ones_remove_it() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;
    let set = |pw: &'static str, code: &'static str| json!({"password": pw, "passcode": code});
    let r = t
        .call(
            "POST",
            "/api/v1/auth/passcode",
            &anu,
            Some(set("anu-long-password-1", "12ab56")),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/auth/passcode",
            &anu,
            Some(set("wrong-password-x", "123456")),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/auth/passcode",
            &anu,
            Some(set("anu-long-password-1", "123456")),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let (dev, secret) = (r.body["device_id"].clone(), r.body["secret"].clone());

    t.state.lock_all();
    let try_code =
        |code: &'static str| json!({"device_id": dev, "secret": secret, "passcode": code});
    let r = t
        .call(
            "POST",
            "/api/v1/auth/passcode/unlock",
            &anu,
            Some(try_code("123456")),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    assert_eq!(r.body["unlocked"], json!(true));
    let r = t.call("GET", "/api/v1/views/settings", &anu, None).await;
    assert_eq!(r.status, StatusCode::OK);

    // The right code with another device's secret fails.
    t.state.lock_all();
    let other = json!({"device_id": dev, "secret": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=", "passcode": "123456"});
    let r = t
        .call("POST", "/api/v1/auth/passcode/unlock", &anu, Some(other))
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.raw);
    for _ in 0..3 {
        let r = t
            .call(
                "POST",
                "/api/v1/auth/passcode/unlock",
                &anu,
                Some(try_code("000000")),
            )
            .await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{}", r.raw);
    }
    // The 5th wrong try removes the passcode; then even the right one is refused.
    let r = t
        .call(
            "POST",
            "/api/v1/auth/passcode/unlock",
            &anu,
            Some(try_code("000000")),
        )
        .await;
    assert_eq!(r.body["passcode_gone"], json!(true), "{}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/auth/passcode/unlock",
            &anu,
            Some(try_code("123456")),
        )
        .await;
    assert_eq!(r.body["unlocked"], json!(false), "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/settings", &anu, None).await;
    assert_eq!(r.status, StatusCode::LOCKED);
}

#[tokio::test]
async fn calendar_feed_by_secret_link() {
    let t = setup(1000);
    t.state.reset_demo().unwrap();
    let r = t
        .call("GET", "/api/v1/auth/demo", &Who::default(), None)
        .await;
    let (u, p) = (
        r.body["username"].as_str().unwrap().to_string(),
        r.body["password"].as_str().unwrap().to_string(),
    );
    let demo = t.login(&u, &p).await;
    let r = t.call("GET", "/api/v1/calendar", &demo, None).await;
    assert_eq!(
        r.body,
        json!({"enabled": false, "token": null, "amounts": false})
    );
    let r = t
        .call(
            "POST",
            "/api/v1/calendar",
            &demo,
            Some(json!({"enabled": true})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let token = r.body["token"].as_str().unwrap().to_string();
    assert_eq!(token.len(), 64);
    let feed = |tok: &str| format!("/api/v1/calendar.ics?token={tok}");
    let r = t.call("GET", &feed(&token), &Who::default(), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    assert!(r.raw.starts_with("BEGIN:VCALENDAR\r\n"), "{}", r.raw);
    assert!(r.raw.contains("BEGIN:VEVENT"), "{}", r.raw);
    assert!(!r.raw.contains('₹'), "no amounts by default");
    // A wrong token and no token get the same answer.
    for bad in [
        feed(&"0".repeat(64)),
        feed("x"),
        "/api/v1/calendar.ics".into(),
    ] {
        let r = t.call("GET", &bad, &Who::default(), None).await;
        assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE, "{bad}");
    }
    let r = t
        .call(
            "POST",
            "/api/v1/calendar",
            &demo,
            Some(json!({"amounts": true})),
        )
        .await;
    assert_eq!(r.body["token"], json!(token), "same link");
    let r = t.call("GET", &feed(&token), &Who::default(), None).await;
    assert!(r.raw.contains('₹'), "{}", r.raw);
    // Fetching the feed is not use: the vault still locks when idle.
    tokio::time::sleep(Duration::from_millis(5)).await;
    let _ = t.call("GET", &feed(&token), &Who::default(), None).await;
    assert_eq!(t.state.sweep_idle_after(Duration::from_millis(1)), 1);
    // Locked: the last feed is still served.
    let r = t.call("GET", &feed(&token), &Who::default(), None).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(r.raw.contains('₹'));
    let r = t
        .call(
            "POST",
            "/api/v1/auth/unlock",
            &demo,
            Some(json!({"password": p})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    // A new link cuts off the old one.
    let r = t
        .call(
            "POST",
            "/api/v1/calendar",
            &demo,
            Some(json!({"rotate": true})),
        )
        .await;
    let new = r.body["token"].as_str().unwrap().to_string();
    assert_ne!(new, token);
    let r = t.call("GET", &feed(&token), &Who::default(), None).await;
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE);
    let r = t.call("GET", &feed(&new), &Who::default(), None).await;
    assert_eq!(r.status, StatusCode::OK);
    // Turned off: gone.
    let r = t
        .call(
            "POST",
            "/api/v1/calendar",
            &demo,
            Some(json!({"enabled": false})),
        )
        .await;
    assert_eq!(r.body["enabled"], json!(false));
    let r = t.call("GET", &feed(&new), &Who::default(), None).await;
    assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE);
}

/// Boss starts an HDFC fetch, which waits at its first QR code.
async fn fetch_at_qr(t: &T, who: &Who) {
    let r = t
        .call("POST", "/api/v1/banks", who, Some(json!({"bank": "hdfc"})))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let bank = r.body["id"].as_str().unwrap().to_string();
    let r = t
        .call(
            "POST",
            &format!("/api/v1/banks/{bank}/fetch"),
            who,
            Some(json!({})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    t.wait_job(who, "qr").await;
}

/// Both codes scanned: the fetcher reads the lines and ends.
fn scan(t: &T) {
    std::fs::write(t.dir.path().join("qr-1-seen"), "").unwrap();
    std::fs::write(t.dir.path().join("qr-2-seen"), "").unwrap();
}

#[tokio::test]
async fn a_fetch_saves_after_another_login_and_an_idle_sweep() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    fetch_at_qr(&t, &boss).await;
    // Another device or a script logs in: that opens the vault again.
    t.login("boss", "boss-long-password").await;
    // Nobody touches the app while the bank waits: the fetch keeps it open.
    tokio::time::sleep(Duration::from_millis(5)).await;
    assert_eq!(t.state.sweep_idle_after(Duration::from_millis(1)), 0);
    scan(&t);
    let job = t.wait_job(&boss, "done").await;
    assert_eq!(job["result"]["added"], json!(1), "{job}");
    // The fetch is over: the idle lock works again.
    tokio::time::sleep(Duration::from_millis(5)).await;
    assert_eq!(t.state.sweep_idle_after(Duration::from_millis(1)), 1);
}

/// The guesses once no run works any more.
async fn guesses(t: &T, who: &Who) -> Value {
    for _ in 0..400 {
        let r = t.call("GET", "/api/v1/views/guesses", who, None).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
        if r.body["run"]["running"] == json!(false) {
            return r.body;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the guess run never ended");
}

#[tokio::test]
async fn a_fetch_and_a_note_ask_the_local_model() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    fetch_at_qr(&t, &boss).await;
    scan(&t);
    t.wait_job(&boss, "done").await;
    // The fetch alone starts a run; the answer waits and is new.
    let mut g = guesses(&t, &boss).await;
    for _ in 0..100 {
        if g["fresh"] == json!(1) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        g = guesses(&t, &boss).await;
    }
    assert_eq!(g["fresh"], json!(1), "{g}");
    assert_eq!(g["guesses"][0]["reason"], "Because of Shopping.");
    assert_eq!(g["guesses"][0]["change"], json!(false));
    let id = g["guesses"][0]["txn_id"].as_str().unwrap().to_string();
    // Approved: it is the owner's pick, and the reason stays readable.
    let cmd = |id: &str, name: &str, args: Value| json!({"cmd_id": id, "name": name, "args": args});
    let r = t
        .call(
            "POST",
            "/api/v1/commands",
            &boss,
            Some(cmd("yes-0001", "guess.accept", json!({"ids": [id]}))),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let g = guesses(&t, &boss).await;
    assert_eq!(g["guesses"], json!([]));
    assert_eq!(g["reasons"][&id], "Because of Shopping.");
    // A note on it asks again, and the pick stays until the owner agrees.
    let r = t
        .call(
            "POST",
            "/api/v1/commands",
            &boss,
            Some(cmd(
                "note-0001",
                "txn.note",
                json!({"id": id, "note": "1kg chicken"}),
            )),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let g = guesses(&t, &boss).await;
    assert_eq!(g["guesses"][0]["change"], json!(true), "{g}");
    assert_eq!(g["run"]["answers"][&id], "waiting");
    let r = t
        .call("GET", &format!("/api/v1/views/txns/{id}"), &boss, None)
        .await;
    assert_eq!(r.body["guess"]["reason"], "Because of Groceries.");
    // Asked by hand about a payment that does not exist.
    let r = t
        .call(
            "POST",
            "/api/v1/guess/run",
            &boss,
            Some(json!({"ids": ["nope"]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.raw);
}

/// Somebody waits for a photo, and nobody for the categories: the photo goes first, and the
/// page can say what the model does with it. The categories go on after it.
#[tokio::test]
async fn a_photo_goes_before_a_category_run() {
    let t = setup(1000);
    let slow = t.dir.path().join("slow-guess");
    std::fs::write(&slow, "").unwrap();
    std::fs::write(t.dir.path().join("places"), "1").unwrap();
    let boss = t.login("boss", "boss-long-password").await;
    fetch_at_qr(&t, &boss).await;
    scan(&t);
    t.wait_job(&boss, "done").await;
    for _ in 0..200 {
        if t.dir.path().join("guess.runs").exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(t.dir.path().join("guess.runs").exists(), "no run started");
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
    jpeg.extend(b"another photo".repeat(40));
    let (st, r) = t.upload(&boss, "/api/v1/bills", jpeg).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let live = format!("/api/v1/bills/{}/live", r["id"].as_str().unwrap());
    let (mut waited, mut works, mut bill) = (Value::Null, Value::Null, Value::Null);
    for _ in 0..400 {
        let r = t.call("GET", &live, &boss, None).await.body;
        if r["stage"] == json!("waiting") {
            waited = r["behind"].clone();
        } else if r["step"] == json!("prompt") {
            works = r;
            // The run comes back right after the photo: it must find a quick model then.
            let _ = std::fs::remove_file(&slow);
        }
        let r = t.call("GET", "/api/v1/views/bills", &boss, None).await;
        bill = r.body["bills"][0].clone();
        if bill["state"] == json!("read") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(bill["state"], json!("read"), "{bill}");
    assert_eq!(waited, json!("ai"));
    assert_eq!(works["model"], json!("fake-model"), "{works}");
    // The held reader or the reading itself: either one says how much it reads.
    assert!(
        [json!(9), json!(1234)].contains(&works["tokens_in"]),
        "{works}"
    );
    // The run that made room goes on by itself.
    for _ in 0..100 {
        if guesses_now(&t, &boss).await["guesses"][0]["reason"] == json!("Because of Shopping.") {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the categories did not go on");
}

async fn guesses_now(t: &T, who: &Who) -> Value {
    t.call("GET", "/api/v1/views/guesses", who, None).await.body
}

#[tokio::test]
async fn a_fetch_that_ends_while_locked_saves_after_the_unlock() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    fetch_at_qr(&t, &boss).await;
    let r = t.call("POST", "/api/v1/auth/logout", &boss, None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    scan(&t);
    tokio::time::sleep(Duration::from_millis(800)).await;
    let boss = t.login("boss", "boss-long-password").await;
    let job = t.wait_job(&boss, "done").await;
    assert_eq!(job["result"]["added"], json!(1), "{job}");
    let r = t
        .call("GET", "/api/v1/views/txns?month=2026-04", &boss, None)
        .await;
    assert_eq!(r.raw.matches("QR-LINE").count(), 1, "{}", r.raw);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_admins_otp_comes_from_the_clipboard_unless_it_is_off() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let clip = |s: &str| std::fs::write(t.dir.path().join("clip"), s).unwrap();
    let login = json!({"username": "boss", "password": "anu-bank-pass"});
    let r = t
        .call("POST", "/api/v1/banks", &boss, Some(login.clone()))
        .await;
    let bank = r.body["id"].as_str().unwrap().to_string();
    let on = |r: &Res| r.body["banks"][0]["otp_clipboard"].clone();
    let r = t.call("GET", "/api/v1/views/banks", &boss, None).await;
    assert_eq!(on(&r), json!(true), "on by default: {}", r.raw);

    let fetch = format!("/api/v1/banks/{bank}/fetch");
    // A code from before the fetch is never sent, nor one of another length.
    clip("654321");
    t.call("POST", &fetch, &boss, Some(json!({}))).await;
    let job = t.wait_job(&boss, "need_otp").await;
    assert_eq!(job["need"]["clipboard"], json!(true));
    tokio::time::sleep(Duration::from_millis(1300)).await;
    clip("1234567");
    tokio::time::sleep(Duration::from_millis(1300)).await;
    assert_eq!(t.wait_job(&boss, "need_otp").await["asks"], json!(1));
    // A wrong one is sent once; the bank asks again; the right one ends it.
    clip("111111\n");
    for _ in 0..80 {
        if t.wait_job(&boss, "need_otp").await["asks"] == json!(2) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(1300)).await;
    assert_eq!(t.wait_job(&boss, "need_otp").await["asks"], json!(2));
    clip("123456 ");
    let job = t.wait_job(&boss, "done").await;
    assert!(!job.to_string().contains("123456"), "{job}");

    // Off: kept over a new password, and the clipboard is left alone.
    let options = format!("/api/v1/banks/{bank}/options");
    let off = json!({"otp_clipboard": false});
    let r = t.call("POST", &options, &boss, Some(off.clone())).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    t.call(
        "POST",
        &format!("/api/v1/banks/{bank}/login"),
        &boss,
        Some(login),
    )
    .await;
    let r = t.call("GET", "/api/v1/views/banks", &boss, None).await;
    assert_eq!(on(&r), json!(false), "{}", r.raw);
    clip("");
    t.call("POST", &fetch, &boss, Some(json!({}))).await;
    let job = t.wait_job(&boss, "need_otp").await;
    assert_eq!(job["need"]["clipboard"], json!(false));
    clip("123456");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(t.wait_job(&boss, "need_otp").await["asks"], json!(1));
    t.call(
        "POST",
        "/api/v1/jobs/current/answer",
        &boss,
        Some(json!({"value": "123456"})),
    )
    .await;
    t.wait_job(&boss, "done").await;

    // Another user is not offered it, and their fetch does not read it.
    t.signup(&boss, "anu", "anu-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;
    let r = t
        .call(
            "POST",
            "/api/v1/banks",
            &anu,
            Some(json!({"username": "anu", "password": "anu-bank-pass"})),
        )
        .await;
    let hers = r.body["id"].as_str().unwrap().to_string();
    let r = t.call("GET", "/api/v1/views/banks", &anu, None).await;
    assert_eq!(on(&r), Value::Null, "{}", r.raw);
    let r = t.call("POST", &options, &anu, Some(off)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    t.call(
        "POST",
        &format!("/api/v1/banks/{hers}/fetch"),
        &anu,
        Some(json!({})),
    )
    .await;
    let job = t.wait_job(&anu, "need_otp").await;
    assert_eq!(job["need"]["clipboard"], json!(false));
}

/// The fetch log of a bank is for its owner only: another user's bank id is 404.
#[tokio::test]
async fn the_fetch_log_is_private_to_the_owner_of_the_bank() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    t.signup(&boss, "ravi", "ravi-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;
    let ravi = t.login("ravi", "ravi-long-password-1").await;

    let r = t
        .call("POST", "/api/v1/banks", &anu, Some(json!({"bank": "hdfc"})))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let bank = r.body["id"].as_str().unwrap().to_string();
    let r = t
        .call("GET", &format!("/api/v1/banks/{bank}/log"), &anu, None)
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    assert_eq!(r.body["logs"], json!([]), "{}", r.raw);
    let r = t
        .call("GET", &format!("/api/v1/banks/{bank}/log"), &ravi, None)
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.raw);
    for who in [&ravi, &anu] {
        let r = t
            .call(
                "GET",
                &format!("/api/v1/banks/{bank}/log/1/lines"),
                who,
                None,
            )
            .await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.raw);
    }
}

/// A vehicle and its picture are for their owner only, and a picture is a picture.
#[tokio::test]
async fn a_vehicle_and_its_picture_are_private() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;
    let cmd = |id: &str, name: &str, args: Value| json!({"cmd_id": id, "name": name, "args": args});
    let body = cmd(
        "anu-veh-0001",
        "vehicle.add",
        json!({"name": "Bike", "kind": "bike"}),
    );
    let r = t.call("POST", "/api/v1/commands", &anu, Some(body)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let id = r.body["result"]["id"].as_str().unwrap().to_string();
    let url = format!("/api/v1/vehicles/{id}/photo");
    let r = t.call("GET", &url, &anu, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.raw);
    // Not a picture.
    let r = t.call("POST", &url, &anu, Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.raw);
    // Another user cannot set one, and does not see the vehicle.
    let r = t.call("POST", &url, &boss, Some(json!({}))).await;
    assert_ne!(r.status, StatusCode::OK, "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/vehicles", &boss, None).await;
    assert_eq!(r.body["vehicles"], json!([]), "{}", r.raw);
    let r = t.call("GET", "/api/v1/views/vehicles", &anu, None).await;
    assert_eq!(r.body["vehicles"][0]["name"], json!("Bike"), "{}", r.raw);
    // The server sets the picture, never a command of the page.
    let body = cmd(
        "anu-veh-0002",
        "vehicle.picture",
        json!({"id": id, "blob_id": "x"}),
    );
    let r = t.call("POST", "/api/v1/commands", &anu, Some(body)).await;
    assert_ne!(r.status, StatusCode::OK, "{}", r.raw);
}

impl T {
    fn put(&self, file: &str, text: &str) {
        std::fs::write(self.dir.path().join(file), text).unwrap();
    }
    async fn add_bank(&self, who: &Who, bank: &str) -> String {
        let body = json!({"bank": bank, "username": "anu", "password": "anu-bank-pass"});
        let r = self.call("POST", "/api/v1/banks", who, Some(body)).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
        r.body["id"].as_str().unwrap().to_string()
    }
    async fn fetch_many(&self, who: &Who, ids: &[&str]) -> Value {
        let body = json!({ "ids": ids });
        let r = self
            .call("POST", "/api/v1/banks/fetch-many", who, Some(body))
            .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
        r.body
    }
    /// The bank's job, as it is now.
    async fn job_now(&self, who: &Who, bank: &str) -> Value {
        let r = self.call("GET", "/api/v1/jobs/current", who, None).await;
        let all = r.body["jobs"].as_array().unwrap().clone();
        all.into_iter()
            .find(|j| j["connector_id"] == json!(bank))
            .unwrap_or(Value::Null)
    }
    /// Until the bank's job has this status and asked this many questions.
    async fn job_at(&self, who: &Who, bank: &str, status: &str, asks: u64) -> Value {
        for _ in 0..600 {
            let j = self.job_now(who, bank).await;
            if j["status"] == json!(status) && j["asks"].as_u64() == Some(asks) {
                return j;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("never {status}: {}", self.job_now(who, bank).await);
    }
    async fn answer(&self, who: &Who, job: &str, code: &str, asks: u64) -> StatusCode {
        let body = json!({"value": code, "asks": asks});
        self.call(
            "POST",
            &format!("/api/v1/jobs/{job}/answer"),
            who,
            Some(body),
        )
        .await
        .status
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_banks_fetch_together_and_a_code_reaches_only_its_own_bank() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let axis = t.add_bank(&boss, "axis").await;
    let sbi = t.add_bank(&boss, "sbi").await;
    t.fetch_many(&boss, &[&axis, &sbi]).await;
    // Both log in at once, and nobody knows whose a copied code is: it goes to no bank.
    let a = t.job_at(&boss, &axis, "need_otp", 1).await;
    let s = t.job_at(&boss, &sbi, "need_otp", 1).await;
    let (a, s) = (a["id"].as_str().unwrap(), s["id"].as_str().unwrap());
    t.put("clip", "222222");
    tokio::time::sleep(Duration::from_millis(2500)).await;
    for bank in [&axis, &sbi] {
        // It is not lost: each bank offers it, and the user says which one it is for.
        let j = t.job_now(&boss, bank).await;
        assert_eq!(j["status"], json!("need_otp"));
        assert_eq!(j["need"]["copied"], json!("22"), "{j}");
        assert!(!j.to_string().contains("222222"));
    }
    assert_eq!(t.answer(&boss, a, "copied", 1).await, StatusCode::OK);
    t.job_at(&boss, &axis, "running", 1).await;
    // A second question from Axis: two banks wait again, and a copied code goes to nobody.
    t.put("axis-ask", "");
    t.job_at(&boss, &axis, "need_otp", 2).await;
    t.put("clip", "123456");
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(t.job_now(&boss, &axis).await["status"], json!("need_otp"));
    assert_eq!(t.job_now(&boss, &sbi).await["status"], json!("need_otp"));
    // Which one is meant must be said, and for which question.
    assert_eq!(
        t.answer(&boss, "current", "333333", 2).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        t.answer(&boss, a, "333333", 1).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(t.answer(&boss, a, "333333", 2).await, StatusCode::OK);
    t.job_at(&boss, &axis, "done", 2).await;
    // Alone again, SBI still does not take what was copied while two waited.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(t.job_now(&boss, &sbi).await["status"], json!("need_otp"));
    assert_eq!(t.answer(&boss, s, "123456", 1).await, StatusCode::OK);
    let j = t.job_at(&boss, &sbi, "done", 1).await;
    assert_eq!(j["result"]["added"], json!(1), "{j}");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_bank_fails_the_other_saves_and_stop_all_ends_every_fetch() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let axis = t.add_bank(&boss, "axis").await;
    let sbi = t.add_bank(&boss, "sbi").await;
    let r = t.fetch_many(&boss, &[&axis, "no-such-bank", &sbi]).await;
    assert_eq!(r["not_started"][0]["id"], json!("no-such-bank"), "{r}");
    let j = t.job_at(&boss, &axis, "need_otp", 1).await;
    t.answer(&boss, j["id"].as_str().unwrap(), "222222", 1)
        .await;
    let j = t.job_at(&boss, &sbi, "need_otp", 1).await;
    t.put("axis-fail", "");
    t.put("axis-ask", "");
    t.job_at(&boss, &axis, "failed", 1).await;
    t.answer(&boss, j["id"].as_str().unwrap(), "123456", 1)
        .await;
    t.job_at(&boss, &sbi, "done", 1).await;
    // Both again; "stop all" ends the two that log in, and none of them "failed".
    t.fetch_many(&boss, &[&sbi, &axis]).await;
    t.job_at(&boss, &sbi, "need_otp", 1).await;
    t.job_at(&boss, &axis, "need_otp", 1).await;
    // The same bank twice: one fetch.
    let r = t.fetch_many(&boss, &[&sbi]).await;
    assert_eq!(r["not_started"][0]["code"], json!("busy"), "{r}");
    let r = t
        .call("POST", "/api/v1/jobs/all/cancel", &boss, Some(json!({})))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    for bank in [&axis, &sbi] {
        for _ in 0..400 {
            let s = t.job_now(&boss, bank).await["status"].clone();
            if !["running", "need_otp", "waiting"].contains(&s.as_str().unwrap()) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        let j = t.job_now(&boss, bank).await;
        assert_eq!(j["status"], json!("cancelled"), "{j}");
    }
}

/// The fetcher reads a page and does not hear the stop: it shows at once, and the server ends it.
#[tokio::test(flavor = "multi_thread")]
async fn a_fetcher_that_does_not_listen_is_stopped() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let axis = t.add_bank(&boss, "axis").await;
    t.fetch_many(&boss, &[&axis]).await;
    let j = t.job_at(&boss, &axis, "need_otp", 1).await;
    let id = j["id"].as_str().unwrap().to_string();
    t.answer(&boss, &id, "222222", 1).await;
    for _ in 0..200 {
        if t.job_now(&boss, &axis).await["logged_in"] == json!(true) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let url = format!("/api/v1/jobs/{id}/cancel");
    let r = t.call("POST", &url, &boss, Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let j = t.job_now(&boss, &axis).await;
    let last = j["progress"].as_array().unwrap().last().unwrap();
    assert_eq!(last, &json!("Stopping…"));
    let began = std::time::Instant::now();
    while t.job_now(&boss, &axis).await["status"] != json!("cancelled") {
        assert!(began.elapsed() < Duration::from_secs(20), "still running");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // The bank can be fetched again.
    let r = t.fetch_many(&boss, &[&axis]).await;
    assert_eq!(r["jobs"].as_array().map(Vec::len), Some(1), "{r}");
}

/// Its log and pictures would come back into the vault, where nobody can see or empty them.
#[tokio::test(flavor = "multi_thread")]
async fn a_bank_that_is_removed_stops_its_own_fetch_only() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let axis = t.add_bank(&boss, "axis").await;
    let sbi = t.add_bank(&boss, "sbi").await;
    t.fetch_many(&boss, &[&axis, &sbi]).await;
    t.job_at(&boss, &axis, "need_otp", 1).await;
    let r = t
        .call(
            "POST",
            &format!("/api/v1/banks/{axis}/remove"),
            &boss,
            Some(json!({})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    // The other bank goes on.
    let s = t.job_at(&boss, &sbi, "need_otp", 1).await;
    t.job_at(&boss, &axis, "cancelled", 1).await;
    t.answer(&boss, s["id"].as_str().unwrap(), "123456", 1)
        .await;
    t.job_at(&boss, &sbi, "done", 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_log_keeps_pictures_after_the_login_only_and_only_for_the_owner() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let axis = t.add_bank(&boss, "axis").await;
    t.put("axis-fail", "");
    t.put("axis-ask", "");
    for round in 1..=11u32 {
        // The last fetch has one picture: it empties the second one of the fetch it overwrites.
        if round == 11 {
            t.put("axis-one-photo", "");
        }
        t.fetch_many(&boss, &[&axis]).await;
        let j = t.job_at(&boss, &axis, "need_otp", 1).await;
        t.answer(&boss, j["id"].as_str().unwrap(), "222222", 1)
            .await;
        t.job_at(&boss, &axis, "failed", 1).await;
        // The log is written just after the end.
        for _ in 0..200 {
            let r = t
                .call("GET", &format!("/api/v1/banks/{axis}/log"), &boss, None)
                .await;
            if r.body["logs"][0]["seq"] == json!(round) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    let r = t
        .call("GET", &format!("/api/v1/banks/{axis}/log"), &boss, None)
        .await;
    assert!(r.body["logs"].is_array(), "{} {}", r.status, r.raw);
    let logs = r.body["logs"].as_array().unwrap();
    assert_eq!(logs.len(), 10, "{}", r.raw);
    let steps = |l: &Value| -> Vec<String> {
        l["photos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["step"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(steps(&logs[0]), ["Savings"]);
    assert_eq!(steps(&logs[1]), ["Savings", "Card"]);
    assert!(!r.raw.contains("The login page") && !r.raw.contains("jpeg"));
    let photo = |seq: u32, n: u32| format!("/api/v1/banks/{axis}/log/{seq}/photos/{n}");
    assert_eq!(
        t.call("GET", &photo(11, 0), &boss, None).await.status,
        StatusCode::OK
    );
    // The overwritten fetch, an empty place and "no fetch" have nothing.
    for (seq, n) in [(1, 0), (11, 1), (0, 0)] {
        let r = t.call("GET", &photo(seq, n), &boss, None).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{seq}/{n}");
    }
    // Another user of this server, logged in, gets nothing either.
    t.signup(&boss, "ravi", "ravi-long-password-1").await;
    let ravi = t.login("ravi", "ravi-long-password-1").await;
    let r = t.call("GET", &photo(11, 0), &ravi, None).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.raw);
    let nobody = Who::default();
    let r = t.call("GET", &photo(11, 0), &nobody, None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

/// The speed of the app goes to the log as names of its parts; a value of the user is refused.
#[tokio::test]
async fn the_times_of_the_app_hold_names_only() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let url = "/api/v1/auth/uitime";
    let part = |page: &str, doing: &str, what: &str| json!({"parts": [{"page": page, "doing": doing, "what": what, "ms": 40}]});
    let good = part(
        "/trips/[id]",
        "tap button.row",
        "wait for bills/:id/item-photos",
    );
    let r = t.call("POST", url, &boss, Some(good)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    for bad in [
        part("/trips/42", "tap", "script"),
        part("/", "tap Demo Shop", "script"),
        part("/", "tap", "a\nb"),
        part("/", "", "script"),
    ] {
        let r = t.call("POST", url, &boss, Some(bad)).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.raw);
    }
}

/// The long lists read on their own connections: they show a save at once, they close with the
/// vault, and a second login does not disturb the first.
#[tokio::test]
async fn the_long_lists_see_each_save_and_close_with_the_vault() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    let phone = t.login("anu", "anu-long-password-1").await;
    let people = "/api/v1/views/people";
    for (n, name) in ["Demo One", "Demo Two", "Demo Three"].iter().enumerate() {
        let body = json!({"cmd_id": format!("test-person-{n}"), "name": "person.add", "args": {"name": name}});
        let r = t.call("POST", "/api/v1/commands", &phone, Some(body)).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
        // Both reading connections, one after the other and at once.
        let (a, b, c) = tokio::join!(
            t.call("GET", people, &phone, None),
            t.call("GET", people, &phone, None),
            t.call("GET", "/api/v1/views/accounts", &phone, None)
        );
        for r in [&a, &b] {
            assert_eq!(r.body["people"].as_array().unwrap().len(), n + 1);
        }
        assert_eq!(c.status, StatusCode::OK);
        if n == 1 {
            let laptop = t.login("anu", "anu-long-password-1").await;
            let r = t.call("GET", people, &laptop, None).await;
            assert_eq!(r.body["people"].as_array().unwrap().len(), 2);
            t.call("POST", "/api/v1/auth/logout", &laptop, Some(json!({})))
                .await;
        }
    }
    // Every list of the first screen works on a connection that cannot write.
    for v in [
        "accounts",
        "bills",
        "banks",
        "cards",
        "goods",
        "guesses",
        "recurring",
        "trips",
        "vehicles",
    ] {
        let r = t
            .call(
                "GET",
                &format!("/api/v1/views/{v}?today=2026-12-26"),
                &phone,
                None,
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{v}: {}", r.raw);
    }
    t.call("POST", "/api/v1/auth/logout", &phone, Some(json!({})))
        .await;
    assert_eq!(
        t.call("GET", people, &phone, None).await.status,
        StatusCode::UNAUTHORIZED
    );
}

/// The same picture in another file (from the old Pennywise, or sent again) goes away by itself: before
/// it is read when it waits, and after its reading came when an import brings it.
#[tokio::test]
async fn the_same_picture_in_another_file_goes_away() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let jpeg = |tail: &str| {
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0];
        j.extend(format!("same picture {tail}").repeat(9).bytes());
        j
    };
    let bills = async |n: usize| {
        for _ in 0..200 {
            let r = t.call("GET", "/api/v1/views/bills", &boss, None).await;
            let b = r.body["bills"].as_array().unwrap().clone();
            if b.len() == n && b.iter().all(|b| b["state"] == json!("read")) {
                return b;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the copy is still here");
    };
    let (_, first) = t.upload(&boss, "/api/v1/bills", jpeg("one")).await;
    bills(1).await;
    // Sent again by the phone, in another size.
    let (_, r) = t.upload(&boss, "/api/v1/bills", jpeg("two!")).await;
    assert_eq!(r["here"], json!(false));
    tokio::time::sleep(Duration::from_millis(300)).await;
    let b = bills(1).await;
    assert_eq!(b[0]["id"], first["id"]);
    // Brought by the import, with a reading of its own.
    let (_, r) = t.upload(&boss, "/api/v1/bills?read=0", jpeg("three")).await;
    let read = json!({"cmd_id": "import-read-1", "name": "bill.read", "args": {"id": r["id"], "merchant": "DEMO CAFE", "date": "2026-04-02", "total": 99.0, "details": {"import_key": "old-1"}}});
    let r = t
        .call("POST", "/api/v1/enrich/command", &boss, Some(read))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let b = bills(1).await;
    assert_eq!(b[0]["id"], first["id"]);
    // Another picture stays.
    let mut other = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0];
    other.extend(b"another photo".repeat(20));
    t.upload(&boss, "/api/v1/bills", other).await;
    bills(2).await;
}

/// The old reader took a pump's slip for a dashboard with nothing on it. After the update each such photo
/// is read once more by itself: not at the next visit or the next start, and never one whose kind the
/// user chose.
#[tokio::test]
async fn an_old_empty_dashboard_is_read_once_more_and_only_once() {
    let t = setup(1000);
    let runs = |t: &T| {
        let f = std::fs::read_to_string(t.dir.path().join("dash.runs"));
        f.unwrap_or_default().lines().count()
    };
    let visit = async |t: &T, who: &Who| {
        for _ in 0..200 {
            let r = t.call("GET", "/api/v1/views/bills", who, None).await;
            let b = r.body["bills"].as_array().unwrap().clone();
            if b.iter().all(|b| b["state"] == json!("read")) {
                return b;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("a photo is still being read");
    };
    let photo = |n: &str| {
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0];
        j.extend(format!("dashboard {n} ").repeat(9).bytes());
        j
    };
    let boss = t.login("boss", "boss-long-password").await;
    // The first visit has nothing to look at again, so the photos below are read once each.
    visit(&t, &boss).await;
    let (_, a) = t.upload(&boss, "/api/v1/bills", photo("one")).await;
    let (_, b) = t.upload(&boss, "/api/v1/bills", photo("two")).await;
    assert_eq!(visit(&t, &boss).await.len(), 2);
    assert_eq!(runs(&t), 2);
    let args = json!({ "id": b["id"], "kind": "petrol" });
    let own = json!({ "cmd_id": "own-kind-1", "name": "bill.kind", "args": args });
    let r = t.call("POST", "/api/v1/commands", &boss, Some(own)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let wait = async |t: &T, n: usize| {
        for _ in 0..100 {
            if runs(t) >= n {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        // Longer than the loop waits between two photos: a second one would show.
        tokio::time::sleep(Duration::from_millis(2600)).await;
        runs(t)
    };

    // The choice may have read it again: count from here.
    let before = wait(&t, 2).await;
    std::fs::write(t.dir.path().join("new-reader"), "").unwrap();
    let t = restart(t);
    let boss = t.login("boss", "boss-long-password").await;
    visit(&t, &boss).await;
    assert_eq!(
        wait(&t, before + 1).await,
        before + 1,
        "only the first photo"
    );
    let bills = visit(&t, &boss).await;
    let of = |id: &Value| bills.iter().find(|x| x["id"] == *id).unwrap()["details"].clone();
    assert_eq!(of(&a["id"])["trip"]["paper"], json!(false));
    assert_eq!(of(&b["id"])["trip"]["paper"], Value::Null);
    assert_eq!(of(&b["id"])["kind_set"], json!("petrol"));

    let t = restart(t);
    let boss = t.login("boss", "boss-long-password").await;
    visit(&t, &boss).await;
    assert_eq!(
        wait(&t, before + 1).await,
        before + 1,
        "not at the next start"
    );
}

/// Each person has settings of their own; those of the whole server are for an admin.
#[tokio::test]
async fn each_person_sets_their_own_models() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;
    let tune = "/api/v1/tune";
    let value = |r: &Value, k: &str| {
        let all = r["settings"].as_array().unwrap();
        all.iter().find(|s| s["key"] == json!(k)).unwrap()["value"].clone()
    };
    let r = t.call("GET", tune, &boss, None).await;
    assert_eq!(value(&r.body, "ai_home"), json!(true));
    let set = |k: &str, v: Value| Some(json!({"key": k, "value": v}));
    let r = t.call("POST", tune, &boss, set("ai_wait", json!(12))).await;
    assert_eq!(value(&r.body, "ai_wait"), json!(12), "{}", r.raw);
    let r = t
        .call("POST", tune, &boss, set("ai_wait", json!(1000)))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    // Anu has her own, and none of the server.
    let r = t.call("GET", tune, &anu, None).await;
    assert_eq!(value(&r.body, "ai_wait"), json!(9));
    assert!(!r.raw.contains("fetch_minutes"));
    let r = t
        .call("POST", tune, &anu, set("fetch_minutes", json!(60)))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    t.call(
        "POST",
        tune,
        &anu,
        set("home_url", json!("http://10.0.0.4:8080")),
    )
    .await;
    let r = t
        .call("POST", tune, &anu, set("home_key", json!("a-secret-key")))
        .await;
    assert_eq!(value(&r.body, "home_url"), json!("http://10.0.0.4:8080"));
    assert_eq!(value(&r.body, "home_key"), json!(true));
    let all = t.call("GET", "/api/v1/views/settings", &anu, None).await;
    assert!(!r.raw.contains("a-secret-key") && !all.raw.contains("a-secret-key"));
    let r = t
        .call("POST", tune, &boss, set("fetch_minutes", json!(60)))
        .await;
    assert_eq!(value(&r.body, "fetch_minutes"), json!(60), "{}", r.raw);
    let r = t.call("GET", tune, &boss, None).await;
    assert_eq!(value(&r.body, "ai_wait"), json!(12));
}

/// A list asks for the small copy of a photo: it is made one time, and only for its owner.
#[tokio::test(flavor = "multi_thread")]
async fn a_list_gets_a_small_copy_of_a_photo() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let mut n = 7u32;
    let i = image::RgbImage::from_fn(900, 1200, |_, _| {
        n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        image::Rgb([(n >> 16) as u8, (n >> 20) as u8, (n >> 24) as u8])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    i.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let png = png.into_inner();
    let (_, r) = t.upload(&boss, "/api/v1/bills?read=0", png.clone()).await;
    let url = format!("/api/v1/bills/{}/photo/small", r["id"].as_str().unwrap());
    let get = async |who: &Who| {
        let mut q = Request::builder().uri(&url);
        if let Some(c) = &who.cookie {
            q = q.header(header::COOKIE, format!("{COOKIE}={c}"));
        }
        let r = t
            .app
            .clone()
            .oneshot(q.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let (s, h) = (r.status(), r.headers().get(header::CONTENT_TYPE).cloned());
        let b = r.into_body().collect().await.unwrap().to_bytes();
        (s, h, b)
    };
    let (s, h, one) = get(&boss).await;
    assert_eq!(
        (s, h.unwrap().to_str().unwrap()),
        (StatusCode::OK, "image/jpeg")
    );
    assert!(one.len() * 4 < png.len(), "{} of {}", one.len(), png.len());
    assert_eq!(get(&boss).await.2, one, "the kept one");
    t.signup(&boss, "ravi", "ravi-long-password-1").await;
    let ravi = t.login("ravi", "ravi-long-password-1").await;
    assert_eq!(get(&ravi).await.0, StatusCode::NOT_FOUND);
}

/// Two banks ask at once, and the whole SMS is copied: its bank gets the code, the other one never does.
#[tokio::test(flavor = "multi_thread")]
async fn a_copied_sms_goes_to_the_bank_that_it_names() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let axis = t.add_bank(&boss, "axis").await;
    let sbi = t.add_bank(&boss, "sbi").await;
    t.fetch_many(&boss, &[&axis, &sbi]).await;
    t.job_at(&boss, &axis, "need_otp", 1).await;
    t.job_at(&boss, &sbi, "need_otp", 1).await;
    t.put(
        "clip",
        "222222 is the OTP for your Axis Bank login. Do not share it.",
    );
    t.job_at(&boss, &axis, "running", 1).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let j = t.job_now(&boss, &sbi).await;
    assert_eq!(j["status"], json!("need_otp"));
    assert_eq!(j["need"].get("copied"), None, "{j}");
    t.put("clip", "Dear customer, 123456 is your State Bank OTP.");
    t.job_at(&boss, &sbi, "done", 1).await;
}

/// Nothing goes out before this person turned the module on.
#[tokio::test]
async fn a_module_that_asks_the_internet_is_off_until_the_user_says_yes() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let r = t.call("GET", "/api/v1/tune", &boss, None).await;
    let all = r.body["settings"].as_array().unwrap();
    let modules: Vec<_> = all
        .iter()
        .filter(|s| s["kind"] == json!("module"))
        .collect();
    assert!(modules.len() == 2 && modules.iter().all(|m| m["value"].is_null()));
    let ask = Some(json!({"model": "Demo Car", "kind": "car"}));
    for value in [Value::Null, json!(false)] {
        let set = Some(json!({"key": "net_vehicles", "value": value}));
        t.call("POST", "/api/v1/tune", &boss, set).await;
        let url = "/api/v1/vehicles/lookup";
        let r = t.call("POST", url, &boss, ask.clone()).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST);
        assert!(r.raw.contains("nothing was sent"), "{}", r.raw);
    }
}

/// SBI is stopped while it waits for its code. The SMS of SBI comes after that and is copied: it is not for Axis.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_code_of_a_stopped_bank_goes_to_nobody() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let axis = t.add_bank(&boss, "axis").await;
    let sbi = t.add_bank(&boss, "sbi").await;
    t.fetch_many(&boss, &[&axis, &sbi]).await;
    t.job_at(&boss, &axis, "need_otp", 1).await;
    let s = t.job_at(&boss, &sbi, "need_otp", 1).await;
    let url = format!("/api/v1/jobs/{}/cancel", s["id"].as_str().unwrap());
    let r = t.call("POST", &url, &boss, Some(json!({}))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    t.job_at(&boss, &sbi, "cancelled", 1).await;
    t.put("clip", "123456");
    tokio::time::sleep(Duration::from_millis(3000)).await;
    let j = t.job_now(&boss, &axis).await;
    assert_eq!(j["status"], json!("need_otp"), "{j}");
}

/// The same when the other bank starts only after the stop: a new round does not forget the old code.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_code_is_not_for_a_bank_that_starts_after_the_stop() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let axis = t.add_bank(&boss, "axis").await;
    let sbi = t.add_bank(&boss, "sbi").await;
    t.fetch_many(&boss, &[&sbi]).await;
    let s = t.job_at(&boss, &sbi, "need_otp", 1).await;
    let url = format!("/api/v1/jobs/{}/cancel", s["id"].as_str().unwrap());
    t.call("POST", &url, &boss, Some(json!({}))).await;
    t.job_at(&boss, &sbi, "cancelled", 1).await;
    t.fetch_many(&boss, &[&axis]).await;
    t.job_at(&boss, &axis, "need_otp", 1).await;
    t.put("clip", "123456");
    tokio::time::sleep(Duration::from_millis(3000)).await;
    let j = t.job_now(&boss, &axis).await;
    assert_eq!(j["status"], json!("need_otp"), "{j}");
}

/// A made-up JPEG with a camera, a time and a place (15.5 N, 73.01 W).
fn photo_with_a_place() -> Vec<u8> {
    let w = |v: u32| v.to_le_bytes();
    let entry = |tag: u16, kind: u16, n: u32, v: [u8; 4]| {
        [&tag.to_le_bytes()[..], &kind.to_le_bytes(), &w(n), &v].concat()
    };
    let frac = |v: [u32; 6]| v.iter().flat_map(|x| w(*x)).collect::<Vec<u8>>();
    // The main directory (4 entries) ends at 62, the time's one at 80 + 20, the place's one at 154.
    let t = [
        b"II*\0".to_vec(),
        w(8).to_vec(),
        4u16.to_le_bytes().to_vec(),
        entry(0x0110, 2, 4, *b"X1a\0"),
        entry(0x0131, 2, 3, *b"OS\0\0"),
        entry(0x8769, 4, 1, w(62)),
        entry(0x8825, 4, 1, w(100)),
        w(0).to_vec(),
        1u16.to_le_bytes().to_vec(),
        entry(0x9003, 2, 20, w(80)),
        w(0).to_vec(),
        b"2026:12:22 19:51:34\0".to_vec(),
        4u16.to_le_bytes().to_vec(),
        entry(1, 2, 2, *b"N\0\0\0"),
        entry(2, 5, 3, w(154)),
        entry(3, 2, 2, *b"W\0\0\0"),
        entry(4, 5, 3, w(178)),
        w(0).to_vec(),
        frac([15, 1, 30, 1, 0, 1]),
        frac([73, 1, 0, 1, 36, 1]),
    ]
    .concat();
    let app1 = [b"Exif\0\0".to_vec(), t].concat();
    let mut j = vec![0xFF, 0xD8, 0xFF, 0xE1];
    j.extend((app1.len() as u16 + 2).to_be_bytes());
    j.extend(app1);
    j.extend([0xFF, 0xDA]);
    j.resize(3000, 7);
    j
}

/// What a photo says about itself is kept in the vault, for its owner only, and changes no bill.
#[tokio::test]
async fn photo_info_is_kept_and_private_and_changes_nothing() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    t.signup(&boss, "anu", "anu-long-password-1").await;
    let anu = t.login("anu", "anu-long-password-1").await;
    let name = "%7B%22name%22%3A%22IMG%20%E0%A4%9A%E0%A4%BE%E0%A4%AF.jpg%22%7D";
    let (s, r) = t
        .upload_as(&boss, "/api/v1/bills?read=0", photo_with_a_place(), name)
        .await;
    assert_eq!(s, StatusCode::OK);
    let info = format!("/api/v1/bills/{}/photo/info", r["id"].as_str().unwrap());
    let before = t.call("GET", "/api/v1/views/bills", &boss, None).await.body;
    let got = t.call("GET", &info, &boss, None).await.body;
    assert_eq!(got["photo"]["place"]["lat"], json!(15.5));
    assert_eq!(got["photo"]["place"]["lon"], json!(-73.01));
    assert_eq!(got["photo"]["taken"], json!("2026-12-22 19:51:34"));
    assert_eq!(got["photo"]["camera"], json!("X1a"));
    assert_eq!(got["name"], json!("IMG चाय.jpg"));
    assert_eq!(got["way"], json!("import"));
    assert_eq!(got["bytes"], json!(3000));
    assert_eq!(
        t.call("GET", &info, &anu, None).await.status,
        StatusCode::NOT_FOUND
    );
    // The place is in no list, and looking changes no bill.
    let after = t.call("GET", "/api/v1/views/bills", &boss, None).await.body;
    assert_eq!(before["bills"], after["bills"]);
    for path in ["/api/v1/views/bills", "/api/v1/views/activity"] {
        let all = t.call("GET", path, &boss, None).await.body.to_string();
        assert!(!all.contains("73.01") && !all.contains("IMG "), "{path}");
    }
    // What the app says can be nonsense: the photo counts.
    for bad in ["%", "%zz", "%E0%A4", "[1]", "{\"name\":5}", "plain"] {
        let mut p = photo_with_a_place();
        p.extend(bad.as_bytes());
        let (s, r) = t.upload_as(&boss, "/api/v1/bills?read=0", p, bad).await;
        assert_eq!(s, StatusCode::OK, "{bad}");
        let info = format!("/api/v1/bills/{}/photo/info", r["id"].as_str().unwrap());
        let got = t.call("GET", &info, &boss, None).await.body;
        assert_eq!(got["name"], Value::Null);
        assert_eq!(got["photo"]["place"]["lat"], json!(15.5));
    }
}

async fn photos(t: &T, who: &Who, from: u8, n: u8) -> Vec<String> {
    let mut ids = Vec::new();
    for i in from..from + n {
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
        jpeg.extend(format!("made-up photo {i}").repeat(40 + i as usize).bytes());
        let (st, r) = t.upload(who, "/api/v1/bills", jpeg).await;
        assert_eq!(st, StatusCode::OK, "{r}");
        ids.push(r["id"].as_str().unwrap().to_string());
    }
    ids
}

fn turns(t: &T) -> Vec<String> {
    std::fs::read_to_string(t.dir.path().join("turns"))
        .unwrap_or_default()
        .lines()
        .map(|l| l.split(' ').next().unwrap().to_string())
        .collect()
}

/// The next photo is prepared while one is read, and starts right after it. The vault stays open for
/// the photos that wait, though every device is gone.
#[tokio::test]
async fn photos_follow_each_other_at_once_and_go_on_when_the_app_is_closed() {
    let t = setup(1000);
    std::fs::write(t.dir.path().join("places"), "1").unwrap();
    let mut boss = t.login("boss", "boss-long-password").await;
    let ids = photos(&t, &boss, 1, 3).await;
    let mut seen = Value::Null;
    for _ in 0..100 {
        for id in &ids {
            let r = t
                .call("GET", &format!("/api/v1/bills/{id}/live"), &boss, None)
                .await
                .body;
            if r["look_of"] == json!(900) {
                seen = r;
            }
        }
        if !seen.is_null() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(seen["looked"], json!(450), "{seen}");
    // Nobody asks for anything now: the vault must not lock.
    for _ in 0..200 {
        let locked = t.state.sweep_idle_after(Duration::from_millis(1));
        // The last photo can end during the look: then nothing waits any more, and the vault may lock.
        if turns(&t).iter().filter(|x| *x == "done").count() == 3 {
            if locked > 0 {
                boss = t.login("boss", "boss-long-password").await;
            }
            break;
        }
        assert_eq!(locked, 0);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let said = turns(&t);
    assert_eq!(said.iter().filter(|x| *x == "done").count(), 3, "{said:?}");
    // One at a time with the model, and the second was ready before the first was done.
    let first_done = said.iter().position(|x| x == "done").unwrap();
    assert_eq!(
        said[..first_done].iter().filter(|x| *x == "ready").count(),
        2,
        "{said:?}"
    );
    assert_eq!(
        said[..first_done].iter().filter(|x| *x == "go").count(),
        1,
        "{said:?}"
    );
    // The next reader knows which job was ours: it does not wait to find that out.
    let all = std::fs::read_to_string(t.dir.path().join("turns")).unwrap();
    assert!(
        all.lines()
            .rfind(|l| l.starts_with("go"))
            .unwrap()
            .contains("77"),
        "{all}"
    );
    for _ in 0..100 {
        let b = t.call("GET", "/api/v1/views/bills", &boss, None).await.body;
        let read = b["bills"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|b| b["state"] == json!("read"))
            .count();
        if read == 3 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("not every photo was read");
}

/// A server at home with two places reads two photos at the same time.
#[tokio::test]
async fn two_places_read_two_photos_together() {
    let t = setup(1000);
    std::fs::write(t.dir.path().join("places"), "2").unwrap();
    let boss = t.login("boss", "boss-long-password").await;
    photos(&t, &boss, 1, 4).await;
    for _ in 0..200 {
        if turns(&t).iter().filter(|x| *x == "done").count() == 4 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let said = turns(&t);
    let first_done = said.iter().position(|x| x == "done").unwrap();
    assert_eq!(
        said[..first_done].iter().filter(|x| *x == "go").count(),
        2,
        "{said:?}"
    );
}

/// A photo stands upright by itself: the reader says how far it is turned. The user's own turn stays.
/// The same photo again, for another payment too, is the bill that is here: it is not read again.
#[tokio::test]
async fn a_photo_is_shown_upright_and_the_same_photo_is_never_read_twice() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
        .encode_image(&image::RgbImage::from_fn(60, 20, |x, _| {
            image::Rgb(if x < 30 { [255, 0, 0] } else { [0, 0, 255] })
        }))
        .unwrap();
    let (st, r) = t.upload(&boss, "/api/v1/bills", jpeg.clone()).await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let id = r["id"].as_str().unwrap().to_string();
    let size = |bytes: Vec<u8>| {
        let i = image::load_from_memory(&bytes).unwrap();
        (i.width(), i.height())
    };
    for (turn, shape) in [(90, (20, 60)), (180, (60, 20)), (0, (60, 20))] {
        let path = format!("/api/v1/bills/{id}/turn");
        let r = t
            .call("POST", &path, &boss, Some(json!({ "turn": turn })))
            .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
        for end in ["photo", "photo/small"] {
            let b = t.bytes(&boss, &format!("/api/v1/bills/{id}/{end}")).await;
            assert_eq!(size(b), shape, "{turn} {end}");
        }
        let list = t.call("GET", "/api/v1/views/bills", &boss, None).await.body;
        assert_eq!(list["turns"][&id].as_i64().unwrap_or(0), turn);
    }
    let path = format!("/api/v1/bills/{id}/turn");
    let r = t
        .call("POST", &path, &boss, Some(json!({ "turn": 45 })))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let (_, r) = t.upload(&boss, "/api/v1/bills", jpeg).await;
    assert_eq!((&r["id"], &r["here"]), (&json!(id), &json!(true)));
}

/// The items that the phone read on a waiting photo go to the reader with it: one item keeps one name.
#[tokio::test]
async fn the_phone_items_go_to_the_reader() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
    jpeg.extend(b"a photo with items".repeat(30));
    let items = "%5B%7B%22d%22%3A%22Paneer%20Tikka%22%2C%22a%22%3A240%7D%5D";
    let (st, r) = t
        .upload_items(&boss, "/api/v1/bills", jpeg, "", items)
        .await;
    assert_eq!(st, StatusCode::OK, "{r}");
    let f = t.dir.path().join("seen");
    for _ in 0..600 {
        if f.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let seen = std::fs::read_to_string(&f).unwrap_or_default();
    assert!(
        seen.contains("Paneer Tikka") && seen.contains("240"),
        "{seen}"
    );
}

/// A phone asks for reminders: the subscription is kept outside the vault, a bad one is refused,
/// and a test reminder waits in the plan.
#[tokio::test]
async fn a_phone_asks_for_reminders() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let bad = t
        .call(
            "POST",
            "/api/v1/push/subscribe",
            &boss,
            Some(json!({ "sub": { "endpoint": "http://x" } })),
        )
        .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{}", bad.raw);
    let sub =
        json!({ "endpoint": "https://push.example/abc", "keys": { "p256dh": "k", "auth": "a" } });
    let r = t
        .call(
            "POST",
            "/api/v1/push/subscribe",
            &boss,
            Some(json!({ "sub": sub })),
        )
        .await;
    assert_eq!(r.body["phones"], json!(1), "{}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/push/subscribe",
            &boss,
            Some(json!({ "sub": sub })),
        )
        .await;
    assert_eq!(r.body["phones"], json!(1), "the same phone once");
    t.call("POST", "/api/v1/push/test", &boss, Some(json!({})))
        .await;
    let f: Vec<_> = std::fs::read_dir(t.dir.path().join("data/remind"))
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .collect();
    assert_eq!(f.len(), 1);
    // The test goes out at once (in the background): then it is marked sent.
    let mut saved = String::new();
    for _ in 0..200 {
        saved = std::fs::read_to_string(f[0].path()).unwrap();
        if saved.contains("\"test:") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(saved.contains("\"test:"), "{saved}");
    let r = t
        .call(
            "POST",
            "/api/v1/push/subscribe",
            &boss,
            Some(json!({ "sub": sub, "on": false })),
        )
        .await;
    assert_eq!(r.body["phones"], json!(0));
}

/// A "No", then "Ask the AI" again: the answer shows again, also when it is the same one.
#[tokio::test]
async fn a_no_then_asking_again_shows_the_answer() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    fetch_at_qr(&t, &boss).await;
    scan(&t);
    t.wait_job(&boss, "done").await;
    let mut g = guesses(&t, &boss).await;
    for _ in 0..100 {
        if g["guesses"].as_array().is_some_and(|a| !a.is_empty()) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        g = guesses(&t, &boss).await;
    }
    let id = g["guesses"][0]["txn_id"].as_str().unwrap().to_string();
    for round in 0..2 {
        let r = t
            .call(
                "POST",
                "/api/v1/guess/dismiss",
                &boss,
                Some(json!({"ids": [id]})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
        assert_eq!(guesses(&t, &boss).await["guesses"], json!([]));
        let r = t
            .call(
                "POST",
                "/api/v1/guess/run",
                &boss,
                Some(json!({"ids": [id]})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "round {round}: {}", r.raw);
        let g = guesses(&t, &boss).await;
        assert_eq!(g["run"]["answers"][&id], "waiting", "round {round}: {g}");
        assert_eq!(g["guesses"][0]["txn_id"], json!(id), "round {round}: {g}");
        let r = t
            .call("GET", &format!("/api/v1/views/txns/{id}"), &boss, None)
            .await;
        assert_eq!(
            r.body["guess"]["reason"], "Because of Shopping.",
            "round {round}"
        );
    }
}

/// A fault of the page goes to the log, but never a digit of the user's data.
#[tokio::test]
async fn a_page_fault_is_logged_without_digits() {
    let t = setup(1000);
    let boss = t.login("boss", "boss-long-password").await;
    let send = |name: &str| json!({"step": "page fault", "name": name});
    let r = t
        .call(
            "POST",
            "/api/v1/auth/trouble",
            &boss,
            Some(send("TypeError: x is undefined (reading 'a')")),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.raw);
    let r = t
        .call(
            "POST",
            "/api/v1/auth/trouble",
            &boss,
            Some(send("Error: 1500 paid")),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.raw);
}
