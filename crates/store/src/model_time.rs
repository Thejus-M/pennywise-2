//! How long the local model takes (`model_time`): one row for each answer, as
//! the reader reports it. Every answer is kept.

use rusqlite::{Connection, params};
use serde_json::{Value, json};

/// Save one `timing` line of the reader. A line that is not usable is left out:
/// a lost time must never cost a reading.
pub fn add(conn: &Connection, m: &Value, bill_id: Option<&str>) -> crate::Result<()> {
    let num = |k: &str| m[k].as_f64().filter(|n| n.is_finite() && *n >= 0.0);
    let text = |k: &str, most: usize| -> Option<String> {
        m[k].as_str()
            .map(|s| s.chars().take(most).collect::<String>())
            .filter(|s| !s.is_empty())
    };
    let (Some(job), Some(model), Some(seconds)) =
        (text("job", 20), text("model", 64), num("seconds"))
    else {
        return Ok(());
    };
    conn.execute(
        "INSERT INTO model_time (at, job, model, seconds, load_s, prompt_s, answer_s, prompt_tokens, answer_tokens, ok, bill_id, wait_s, why, said) \
         VALUES (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![
            job, model, seconds, num("load_s"), num("prompt_s"), num("answer_s"),
            m["prompt_tokens"].as_i64(), m["answer_tokens"].as_i64(),
            m["ok"].as_bool() != Some(false), bill_id,
            num("wait_s"), text("why", 20), text("said", 20_000)
        ],
    )?;
    Ok(())
}

/// The newest answers, and for each job and model how many, and the usual and longest time.
pub fn view(conn: &Connection, limit: i64) -> crate::Result<Value> {
    let rows = conn
        .prepare(
            "SELECT t.at, t.job, t.model, t.seconds, t.load_s, t.prompt_s, t.answer_s, t.prompt_tokens, t.answer_tokens, t.ok, \
             b.id, b.merchant, t.wait_s, t.why, t.said FROM model_time t LEFT JOIN bill b ON b.id = t.bill_id AND b.deleted_at IS NULL \
             ORDER BY t.id DESC LIMIT ?1",
        )?
        .query_map([limit], |r| {
            Ok(json!({
                "at": r.get::<_, String>(0)?, "job": r.get::<_, String>(1)?, "model": r.get::<_, String>(2)?,
                "seconds": r.get::<_, f64>(3)?, "load_s": r.get::<_, Option<f64>>(4)?,
                "prompt_s": r.get::<_, Option<f64>>(5)?, "answer_s": r.get::<_, Option<f64>>(6)?,
                "prompt_tokens": r.get::<_, Option<i64>>(7)?, "answer_tokens": r.get::<_, Option<i64>>(8)?,
                "ok": r.get::<_, i64>(9)? == 1,
                "bill_id": r.get::<_, Option<String>>(10)?, "merchant": r.get::<_, Option<String>>(11)?,
                "wait_s": r.get::<_, Option<f64>>(12)?, "why": r.get::<_, Option<String>>(13)?, "said": r.get::<_, Option<String>>(14)?,
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    // The median: one stuck answer must not move the usual time.
    let jobs = conn
        .prepare(
            "SELECT job, model, max(n), avg(CASE WHEN rn IN ((n + 1) / 2, (n + 2) / 2) THEN seconds END), max(seconds), sum(seconds), sum(1 - ok) \
             FROM (SELECT job, model, seconds, ok, row_number() OVER (PARTITION BY job, model ORDER BY seconds) AS rn, \
              count(*) OVER (PARTITION BY job, model) AS n FROM model_time) \
             GROUP BY job, model ORDER BY sum(seconds) DESC",
        )?
        .query_map([], |r| {
            Ok(json!({
                "job": r.get::<_, String>(0)?, "model": r.get::<_, String>(1)?, "n": r.get::<_, i64>(2)?,
                "usual_s": r.get::<_, f64>(3)?, "longest_s": r.get::<_, f64>(4)?, "all_s": r.get::<_, f64>(5)?,
                "failed": r.get::<_, i64>(6)?,
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let total: i64 = conn.query_row("SELECT count(*) FROM model_time", [], |r| r.get(0))?;
    Ok(json!({ "rows": rows, "jobs": jobs, "total": total }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_time_is_the_middle_one() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(include_str!("../migrations/main/0032_model_time.sql"))
            .unwrap();
        c.execute_batch(include_str!("../migrations/main/0043_model_work.sql"))
            .unwrap();
        c.execute_batch("CREATE TABLE bill (id TEXT, merchant TEXT, deleted_at TEXT)")
            .unwrap();
        for s in [10.0, 1000.0, 20.0, 30.0] {
            add(
                &c,
                &json!({ "job": "read", "model": "m", "seconds": s }),
                None,
            )
            .unwrap();
        }
        add(
            &c,
            &json!({ "job": "kind", "model": "m", "seconds": 4, "ok": false }),
            Some("gone"),
        )
        .unwrap();
        // Not usable: left out, no error.
        add(
            &c,
            &json!({ "job": "read", "model": "m", "seconds": -1 }),
            None,
        )
        .unwrap();
        add(&c, &json!({ "seconds": 1 }), None).unwrap();
        let v = view(&c, 3).unwrap();
        assert_eq!(
            (v["total"].as_i64(), v["rows"].as_array().unwrap().len()),
            (Some(5), 3)
        );
        assert_eq!(v["rows"][0]["ok"], json!(false));
        assert_eq!(
            (
                &v["jobs"][0]["usual_s"],
                &v["jobs"][0]["longest_s"],
                &v["jobs"][1]["failed"]
            ),
            (&json!(25.0), &json!(1000.0), &json!(1))
        );
    }
}
