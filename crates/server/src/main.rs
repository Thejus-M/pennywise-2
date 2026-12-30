//! pennywised: the multi-user daemon.
//!
//! Environment:
//! - `PW_DATA` data folder (default `data`)
//! - `PW_BIND` listen address (default `127.0.0.1:8640`); a comma list listens on each
//! - `PW_TLS_BIND` HTTPS listen address(es), a comma list (needs `PW_TLS_CERT` and `PW_TLS_KEY`,
//!   PEM files). Browsers install the app and keep it offline only on HTTPS or localhost
//! - `PW_ORIGIN` the exact browser origin, e.g. `https://pw.example.in` (required);
//!   a comma list allows each (e.g. the LAN address and `http://localhost:8640`)
//! - `PW_INSECURE_COOKIES=1` plain-HTTP development only (no `Secure` cookie)
//! - `PW_TRUSTED_PROXY` the proxy address whose `X-Forwarded-For` is trusted
//! - `PW_IDLE_LOCK_MINUTES` (default 30)
//! - `PW_MEDIA` the media server on this computer (`http://localhost:4300`), for film posters
//! - `PW_DEMO=1` a shared demo login with made-up data, rebuilt at each start
//! - `PW_PROBE_DIR` a folder for the fetcher's control-label probe (off when unset)
//! - `PW_OTP_CLIPBOARD=0` never take a bank's OTP from this PC's Wayland clipboard (an admin's banks do, unless the box in Settings is off)
//! - `PW_SANDBOX=0` run the bank fetcher and the bill reader without bubblewrap
//!   (default: inside it whenever `/usr/bin/bwrap` exists)

use pennywise_server::{AppState, Config, router};
use pennywise_store::system::KdfPolicy;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

const BWRAP: &str = "/usr/bin/bwrap";

/// PW_MIRAGE, when the engine and the model are really there.
fn mirage_dir() -> Option<String> {
    env("PW_MIRAGE").filter(|p| {
        ["libcactus.so", "mirage.cact"]
            .iter()
            .all(|f| std::path::Path::new(p).join(f).is_file())
    })
}

/// The command line of a helper (the fetchers/ or readers/ uv project, `dir`)
/// that runs `python -m module`.
///
/// With `sandbox`, it runs in bubblewrap (build step 17): its own empty /tmp
/// and home, no view of the real home or the data folder, system files and
/// the project read-only, and the network shared (the bank's site; Ollama on
/// 127.0.0.1). It starts the project's own .venv python, so nothing in the
/// sandbox needs to write the uv cache: run `uv sync` in the project first.
fn helper(dir: &str, module: &str, sandbox: bool) -> Vec<String> {
    let abs = std::fs::canonicalize(dir).unwrap_or_else(|_| PathBuf::from(dir));
    let python = abs.join(".venv/bin/python");
    if !sandbox || !python.exists() {
        if sandbox {
            tracing::warn!(
                "{module}: no .venv in its project (run uv sync); it runs without a sandbox"
            );
        }
        return [
            "uv",
            "run",
            "--quiet",
            "--project",
            dir,
            "python",
            "-m",
            module,
        ]
        .map(String::from)
        .to_vec();
    }
    let home = PathBuf::from(env("HOME").unwrap_or_else(|| "/root".into()));
    let s = |p: &std::path::Path| p.to_string_lossy().into_owned();
    let uv_python = s(&home.join(".local/share/uv/python"));
    let browsers = s(&home.join(".cache/ms-playwright"));
    let easyocr = s(&home.join(".EasyOCR"));
    let project = s(&abs);
    let mut a: Vec<String> = [
        BWRAP,
        "--die-with-parent",
        "--new-session",
        "--unshare-all",
        "--ro-bind",
        "/usr",
        "/usr",
        "--symlink",
        "usr/bin",
        "/bin",
        "--symlink",
        "usr/bin",
        "/sbin",
        "--symlink",
        "usr/lib",
        "/lib",
        "--symlink",
        "usr/lib",
        "/lib64",
        "--ro-bind",
        "/etc",
        "/etc",
        "--ro-bind-try",
        "/run/systemd/resolve",
        "/run/systemd/resolve",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--tmpfs",
        "/tmp",
        "--dir",
        "/tmp/home",
        "--setenv",
        "HOME",
        "/tmp/home",
        "--setenv",
        "TMPDIR",
        "/tmp",
        "--unsetenv",
        "XDG_RUNTIME_DIR",
        "--unsetenv",
        "XDG_CACHE_HOME",
        "--chdir",
        "/tmp",
    ]
    .map(String::from)
    .to_vec();
    for (flag, p) in [
        ("--ro-bind", &project),
        ("--ro-bind-try", &uv_python),
        ("--ro-bind-try", &browsers),
        ("--ro-bind-try", &easyocr),
    ] {
        a.extend([flag.to_string(), p.clone(), p.clone()]);
    }
    a.extend([
        "--setenv".into(),
        "PLAYWRIGHT_BROWSERS_PATH".into(),
        browsers,
        "--setenv".into(),
        "PW_SANDBOXED".into(),
        "1".into(),
    ]);
    // The cutter works on pixels alone: it gets no network.
    if module != "pwread.crop" {
        a.push("--share-net".into());
    }
    // PW_MIRAGE: the folder with the Mirage engine and model (pwread/mirage.py), read only.
    if let Some(p) = mirage_dir().filter(|_| module == "pwread.crop") {
        a.extend([
            "--ro-bind-try".into(),
            p.clone(),
            p.clone(),
            "--setenv".into(),
            "PW_MIRAGE".into(),
            p,
        ]);
    }
    // PW_PRODCROP: the program that cuts product photos out of a bill photo
    // (only the cropper uses it); it is bound read only.
    if let Some(p) = env("PW_PRODCROP") {
        a.extend([
            "--ro-bind-try".into(),
            p.clone(),
            p.clone(),
            "--setenv".into(),
            "PRODCROP".into(),
            p,
        ]);
    }
    // PW_LLM_DIR: the address and key of the model server at home (readers/src/pwread/home_llm.py).
    // Only the reader gets it, as a folder: a key in argv would show in the process list.
    if let Some(p) = env("PW_LLM_DIR").filter(|_| module.starts_with("pwread")) {
        a.extend([
            "--ro-bind-try".into(),
            p.clone(),
            p.clone(),
            "--setenv".into(),
            "PW_LLM_DIR".into(),
            p,
        ]);
    }
    // PW_PROBE_DIR (off by default): where the fetcher writes the labels of a
    // bank page's date controls (fetchers/src/pwfetch/probe.py).
    if let Some(dir) = env("PW_PROBE_DIR") {
        a.extend(["--bind-try".into(), dir.clone(), dir]);
    }
    a.extend(["--".into(), s(&python), "-m".into(), module.into()]);
    a
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env() // axum::rejection logs parser messages, which may quote request values.
                .unwrap_or_else(|_| "info,axum::rejection=off".into()),
        )
        .init();
    let Some(origin) = env("PW_ORIGIN") else {
        eprintln!("pennywised: set PW_ORIGIN to the exact browser origin");
        return std::process::ExitCode::FAILURE;
    };
    let sandbox = env("PW_SANDBOX").as_deref() != Some("0") && std::path::Path::new(BWRAP).exists();
    if !sandbox {
        tracing::warn!("the bank fetcher and the bill reader run without a sandbox");
    }
    let cfg = Config {
        data: PathBuf::from(env("PW_DATA").unwrap_or_else(|| "data".into())),
        origin,
        secure_cookies: env("PW_INSECURE_COOKIES").as_deref() != Some("1"),
        trusted_proxy: env("PW_TRUSTED_PROXY").and_then(|v| v.parse().ok()),
        idle_lock: Duration::from_secs(
            60 * env("PW_IDLE_LOCK_MINUTES")
                .and_then(|v| v.parse().ok())
                .unwrap_or(30u64),
        ),
        kdf: KdfPolicy::PRODUCTION,
        auth_per_minute: 10,
        api_per_minute: 600,
        // PW_FETCHER_DIR: the fetchers/ uv project (default: ./fetchers). The
        // path may hold spaces, so it is one argv item, never a split string.
        fetcher: helper(
            &env("PW_FETCHER_DIR").unwrap_or_else(|| "fetchers".into()),
            "pwfetch.run",
            sandbox,
        ),
        // PW_READER_DIR: the readers/ uv project (default: ./readers).
        demo: env("PW_DEMO").as_deref() == Some("1"),
        clipboard: if env("PW_OTP_CLIPBOARD").as_deref() == Some("0") {
            Vec::new()
        } else {
            ["wl-paste", "--no-newline", "--type", "text"]
                .map(String::from)
                .to_vec()
        },
        reader: helper(
            &env("PW_READER_DIR").unwrap_or_else(|| "readers".into()),
            "pwread.run",
            sandbox,
        ),
        // The cropper needs the prodcrop program (PW_PRODCROP); without it, no re-crop.
        mirage: mirage_dir().is_some(),
        cropper: if env("PW_PRODCROP").is_some_and(|p| std::path::Path::new(&p).is_file()) {
            helper(
                &env("PW_READER_DIR").unwrap_or_else(|| "readers".into()),
                "pwread.crop",
                sandbox,
            )
        } else {
            Vec::new()
        },
    };
    let binds: Vec<SocketAddr> = env("PW_BIND")
        .unwrap_or_else(|| "127.0.0.1:8640".into())
        .split(',')
        .map(|b| {
            b.trim()
                .parse()
                .expect("PW_BIND must be addresses like 127.0.0.1:8640")
        })
        .collect();
    let bind = binds[0];
    let state = match AppState::open(cfg) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("pennywised: {e}");
            return std::process::ExitCode::FAILURE;
        }
    };
    if bind.ip().is_loopback() && state.cfg().secure_cookies && state.cfg().trusted_proxy.is_none()
    {
        tracing::warn!(
            "bound to loopback with secure cookies but no PW_TRUSTED_PROXY: behind a proxy every \
             client shares one rate-limit bucket; set PW_TRUSTED_PROXY=127.0.0.1"
        );
    }
    state.spawn_idle_sweeper();
    pennywise_server::remind::spawn(state.clone());
    state.expect_a_login();
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .expect("cannot bind PW_BIND");
    tracing::info!(%bind, "listening");
    // The demo vault is rebuilt after the server listens (it took about 20 s before):
    // the demo login shows up when it is ready.
    if state.cfg().demo {
        let st = state.clone();
        tokio::task::spawn_blocking(move || match st.reset_demo() {
            Ok(()) => tracing::info!("demo login ready"),
            Err(e) => tracing::error!(error = %e, "demo login is off"),
        });
    }
    let app = router(state.clone());
    // More addresses (PW_BIND as a list): the same app on each.
    for extra in binds.iter().skip(1).copied() {
        let l = tokio::net::TcpListener::bind(extra)
            .await
            .expect("cannot bind PW_BIND");
        tracing::info!(bind = %extra, "listening");
        let app = app.clone();
        tokio::spawn(async move {
            let _ = axum::serve(l, app.into_make_service_with_connect_info::<SocketAddr>()).await;
        });
    }
    if let (Some(cert), Some(key), Some(tls_bind)) =
        (env("PW_TLS_CERT"), env("PW_TLS_KEY"), env("PW_TLS_BIND"))
    {
        let rustls = axum_server::tls_rustls::RustlsConfig::from_pem_file(cert, key)
            .await
            .expect("PW_TLS_CERT / PW_TLS_KEY must be readable PEM files");
        for b in tls_bind.split(',') {
            let addr: SocketAddr = b
                .trim()
                .parse()
                .expect("PW_TLS_BIND must be addresses like 192.168.1.5:8641");
            tracing::info!(bind = %addr, "listening (https)");
            let app = app.clone();
            let rustls = rustls.clone();
            tokio::spawn(async move {
                let _ = axum_server::bind_rustls(addr, rustls)
                    .serve(app.into_make_service_with_connect_info::<SocketAddr>())
                    .await;
            });
        }
    }
    let shutdown = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    let r = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown)
    .await;
    state.lock_all();
    match r {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pennywised: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
