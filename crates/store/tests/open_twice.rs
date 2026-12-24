//! One user logs in on two devices at once: the vault opens again while the open copy
//! writes, and while an old copy closes. No login may fail with "database is locked".
use pennywise_crypto::Dek;
use pennywise_store::{ledger, vault::Vault};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

#[test]
fn logins_at_the_same_time_all_open_the_vault() {
    let dir = tempfile::tempdir().unwrap();
    let dek = Dek::generate().unwrap();
    let id = "01234567-89ab-4def-8123-456789abcdef";
    Vault::create(dir.path(), id, &dek)
        .unwrap()
        .close()
        .unwrap();
    let opening = Mutex::new(());
    let open = || -> Result<Vault, String> {
        let _one = opening.lock().unwrap();
        let mut v = Vault::open(dir.path(), id, &dek).map_err(|e| format!("open: {e}"))?;
        ledger::seed(&mut v.main).map_err(|e| format!("seed: {e:?}"))?;
        Ok(v)
    };
    let entry = Mutex::new(open().unwrap());
    let done = AtomicBool::new(false);
    let bad = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        let logins: Vec<_> = (0..3)
            .map(|_| {
                s.spawn(|| {
                    for _ in 0..12 {
                        match open() {
                            Ok(v) => {
                                let old = std::mem::replace(&mut *entry.lock().unwrap(), v);
                                if let Err(e) = old.close() {
                                    bad.lock().unwrap().push(format!("close: {e}"));
                                }
                            }
                            Err(e) => bad.lock().unwrap().push(e),
                        }
                    }
                })
            })
            .collect();
        s.spawn(|| {
            let mut n = 0;
            while !done.load(Ordering::Relaxed) {
                n += 1;
                let v = entry.lock().unwrap();
                if let Err(e) = v.main.execute(
                    "INSERT OR REPLACE INTO vault_meta (key, value) VALUES ('t', ?1)",
                    [n],
                ) {
                    bad.lock().unwrap().push(format!("write: {e}"));
                }
                drop(v);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        });
        for l in logins {
            l.join().unwrap();
        }
        done.store(true, Ordering::Relaxed);
    });
    assert_eq!(bad.into_inner().unwrap(), Vec::<String>::new());
}
