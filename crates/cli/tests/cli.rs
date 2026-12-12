//! End-to-end: `pw init`, `pw user add`, `pw user ls`, `pw vault check`.

use std::io::Write;
use std::process::{Command, Output, Stdio};

fn pw(data: &std::path::Path, args: &[&str], stdin: Option<&str>) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_pw"))
        .arg("--data")
        .arg(data)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(s) = stdin {
        c.stdin.take().unwrap().write_all(s.as_bytes()).unwrap();
    }
    c.wait_with_output().unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn init_add_list_and_check() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");

    let o = pw(&data, &["init"], None);
    assert!(o.status.success(), "{}", text(&o));
    assert!(
        !pw(&data, &["init"], None).status.success(),
        "init twice is refused"
    );

    let o = pw(
        &data,
        &["user", "add", "Anu", "--password-stdin"],
        Some("anu-long-password-1\n"),
    );
    assert!(o.status.success(), "{}", text(&o));
    let out = text(&o);
    assert!(out.contains("RECOVERY CODE"));
    let code_line = out
        .lines()
        .find(|l| l.starts_with("    ") && l.trim().len() == 39)
        .unwrap();
    assert_eq!(code_line.trim().split('-').count(), 8);

    let o = pw(
        &data,
        &["user", "add", "anu", "--password-stdin"],
        Some("another-password-2\n"),
    );
    assert!(!o.status.success());
    assert!(text(&o).contains("taken"));

    let o = pw(&data, &["user", "ls"], None);
    assert!(text(&o).contains("anu") && text(&o).contains("user"));

    let o = pw(
        &data,
        &["vault", "check", "anu", "--password-stdin"],
        Some("anu-long-password-1\n"),
    );
    assert!(o.status.success(), "{}", text(&o));
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "ok");

    let o = pw(
        &data,
        &["vault", "check", "anu", "--password-stdin"],
        Some("wrong-password-xx\n"),
    );
    assert!(!o.status.success());
    assert!(text(&o).contains("wrong username or password"));

    let o = pw(&data, &["invite", "--origin", "http://pw.test/"], None);
    assert!(o.status.success(), "{}", text(&o));
    let link = String::from_utf8_lossy(&o.stdout).trim().to_string();
    assert!(
        link.starts_with("http://pw.test/signup#")
            && link.len() == "http://pw.test/signup#".len() + 64
    );

    // Folder permissions: only this OS user can enter the data and vault folders.
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(data.join("vaults"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o700);
}
