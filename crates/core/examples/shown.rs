//! Reads "BANK<TAB>narration" lines on stdin and prints "name<TAB>remark"
//! per line (name empty when none). Used by tools/import/parity.py.
use std::io::{BufRead, Write};

fn main() {
    let out = std::io::stdout();
    let mut out = out.lock();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let (bank, text) = line.split_once('\t').unwrap_or(("", &line));
        let s = pennywise_core::display::shown(bank, text);
        let _ = writeln!(out, "{}\t{}", s.name.unwrap_or_default(), s.remark);
    }
}
