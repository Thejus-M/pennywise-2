//! The calendar feed of card due dates: one all-day event per card bill still
//! to pay, with a reminder the evening before. A calendar app cannot log in,
//! so a secret token in the link guards it. The setting (on or off, the token,
//! amounts shown or not) lives in the vault like every other setting; the
//! server keeps the built feed in memory only.

use crate::Result;
use crate::card::CardView;
use crate::db::Db;
use serde::{Deserialize, Serialize};

/// The vault setting that holds [`FeedSetting`].
pub const KEY: &str = "calendar.feed";

/// Bills due this many days ago or later stay in the feed.
const PAST_DAYS: i64 = 60;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedSetting {
    #[serde(default)]
    pub enabled: bool,
    /// 64 hex characters (32 random bytes), or none.
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub amounts: bool,
}

/// A token the server made: 64 lowercase hex characters.
pub fn token_ok(t: &str) -> bool {
    t.len() == 64
        && t.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The feed setting; off when missing or not well formed.
pub fn get(db: &Db) -> Result<FeedSetting> {
    let v = crate::settings::get(db, KEY)?;
    let mut s: FeedSetting = v
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    if s.token.as_deref().is_some_and(|t| !token_ok(t)) {
        s.token = None;
    }
    if s.token.is_none() {
        s.enabled = false;
    }
    Ok(s)
}

/// Indian digit grouping, whole rupees: 1234567 → "12,34,567".
fn grouped(rupees: i64) -> String {
    let s = rupees.unsigned_abs().to_string();
    if s.len() <= 3 {
        return s;
    }
    let (head, tail) = s.split_at(s.len() - 3);
    let mut out = String::new();
    for (i, c) in head.chars().enumerate() {
        if i > 0 && (head.len() - i) % 2 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{out},{tail}")
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace(['\r', '\n'], "\\n")
}

/// RFC 5545 folding: lines of at most 75 octets, continued with one space.
fn fold(line: &str, out: &mut String) {
    let mut width = 0;
    for c in line.chars() {
        let n = c.len_utf8();
        if width + n > 75 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += n;
    }
    out.push_str("\r\n");
}

/// The feed for these cards. `stamp` is the DTSTAMP (UTC, `YYYYMMDDTHHMMSSZ`).
pub fn ics(cards: &[CardView], amounts: bool, stamp: &str) -> String {
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".into(),
        "PRODID:-//pennywise//card bills//EN".into(),
        "CALSCALE:GREGORIAN".into(),
        "METHOD:PUBLISH".into(),
        "X-WR-CALNAME:pennywise card bills".into(),
        "REFRESH-INTERVAL;VALUE=DURATION:PT6H".into(),
        "X-PUBLISHED-TTL:PT6H".into(),
    ];
    for card in cards {
        let label = match card.last4.as_deref() {
            Some(l) if !card.name.contains(l) => format!("{} ••{l}", card.name),
            _ => card.name.clone(),
        };
        for s in &card.statements {
            if s.paid_marked || s.left_minor <= 0 || s.days_left < -PAST_DAYS {
                continue;
            }
            let day: String = s.due_on.chars().filter(char::is_ascii_digit).collect();
            if day.len() != 8 {
                continue;
            }
            let mut summary = format!("{label} card bill due");
            if amounts {
                summary.push_str(&format!(" · ₹{}", grouped((s.left_minor + 50) / 100)));
            }
            let summary = escape(&summary);
            lines.extend([
                "BEGIN:VEVENT".to_string(),
                format!("UID:pw-due-{}@pennywise", escape(&s.id)),
                format!("DTSTAMP:{stamp}"),
                format!("DTSTART;VALUE=DATE:{day}"),
                format!("SUMMARY:{summary}"),
                "TRANSP:TRANSPARENT".into(),
                "BEGIN:VALARM".into(),
                "ACTION:DISPLAY".into(),
                format!("DESCRIPTION:{summary}"),
                "TRIGGER:-PT15H".into(),
                "END:VALARM".into(),
                "END:VEVENT".into(),
            ]);
        }
    }
    lines.push("END:VCALENDAR".into());
    let mut out = String::new();
    for l in &lines {
        fold(l, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::StatementView;

    fn st(id: &str, due: &str, left: i64, marked: bool, days_left: i64) -> StatementView {
        StatementView {
            id: id.into(),
            closes_on: "2026-11-12".into(),
            due_on: due.into(),
            amount_minor: left,
            min_due_minor: None,
            paid_marked: marked,
            paid_minor: 0,
            left_minor: left,
            state: "not_paid".into(),
            days_left,
            payments: vec![],
        }
    }

    fn cards() -> Vec<CardView> {
        vec![CardView {
            account_id: "a".into(),
            name: "HDFC Millennia".into(),
            last4: Some("0220".into()),
            limit_minor: None,
            statement_day: None,
            due_day: None,
            next_closes_on: None,
            next_due_on: None,
            statements: vec![
                st("s1", "2026-12-02", 1_093_000, false, 5),
                st("s2", "2026-11-02", 50_000, true, -25),
                st("s3", "2026-10-02", 0, false, -55),
                st("s4", "2026-06-02", 900, false, -180),
            ],
        }]
    }

    #[test]
    fn one_event_per_bill_left_and_no_amounts_by_default() {
        let text = ics(&cards(), false, "20261121T000000Z");
        assert_eq!(text.matches("BEGIN:VEVENT").count(), 1);
        assert!(text.contains("UID:pw-due-s1@pennywise\r\n"));
        assert!(text.contains("DTSTART;VALUE=DATE:20261202\r\n"));
        assert!(text.contains("SUMMARY:HDFC Millennia ••0220 card bill due\r\n"));
        assert!(!text.contains('₹'));
        assert!(text.ends_with("END:VCALENDAR\r\n"));
    }

    #[test]
    fn amounts_when_turned_on() {
        let text = ics(&cards(), true, "20261121T000000Z");
        assert!(text.contains("SUMMARY:HDFC Millennia ••0220 card bill due · ₹10\\,930\r\n"));
    }

    #[test]
    fn long_lines_fold() {
        let mut c = cards();
        c[0].name = "A very long card name that goes on and on past the line".into();
        let text = ics(&c, true, "20261121T000000Z");
        for l in text.split("\r\n") {
            assert!(l.len() <= 75, "{l}");
        }
        assert!(text.contains("\r\n "));
    }

    #[test]
    fn grouping_and_tokens() {
        assert_eq!(grouped(1_234_567), "12,34,567");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(10_930), "10,930");
        assert!(token_ok(&"ab".repeat(32)));
        assert!(!token_ok(&"AB".repeat(32)));
        assert!(!token_ok("abc"));
    }
}
