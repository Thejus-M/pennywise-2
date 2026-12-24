//! Two programs (server and `pw`) open one old vault at the same moment.
use pennywise_store::{
    db::Db,
    migrate::{self, Kind},
};
use std::sync::Barrier;

#[test]
fn h4_two_programs_migrate_one_old_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut bad = Vec::new();
    for n in 0..8 {
        let path = dir.path().join(format!("m{n}.db"));
        let mut d = Db::open_plain(&path).unwrap();
        migrate::migrate_to(&mut d, Kind::Main, migrate::latest(Kind::Main) - 4).unwrap();
        drop(d);
        let gate = Barrier::new(2);
        std::thread::scope(|s| {
            let h: Vec<_> = (0..2)
                .map(|_| {
                    s.spawn(|| {
                        let mut d = Db::open_plain(&path).unwrap();
                        gate.wait();
                        migrate::migrate(&mut d, Kind::Main).map_err(|e| e.to_string())
                    })
                })
                .collect();
            for x in h {
                if let Err(e) = x.join().unwrap() {
                    bad.push(e)
                }
            }
        });
    }
    assert_eq!(bad, Vec::<String>::new());
}
