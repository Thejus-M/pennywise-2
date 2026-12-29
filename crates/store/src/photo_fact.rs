//! The facts of a bill photo for "Photo info" (`photo_fact` in blobs.db): what the photo says about itself
//! (`exif`), read once and kept, with what the app and the reader know about it. For the user's eyes only:
//! no bill, payment or suggestion is made from it.

use crate::exif;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

/// How the photo came: said by the app at the upload.
#[derive(Debug, Default, serde::Deserialize)]
pub struct Came {
    pub name: Option<String>,
    /// "pdf 2/3", "offline", "import".
    pub way: Option<String>,
}

fn short(s: Option<String>, most: usize) -> Option<String> {
    let s: String = s?.chars().filter(|c| !c.is_control()).take(most).collect();
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// What the photo says about itself.
pub fn read(bytes: &[u8]) -> Value {
    json!(exif::photo_info(bytes))
}

/// Keep it with the photo. The first name of a photo stays.
pub fn keep(blobs: &Connection, blob_id: &str, facts: &Value, came: Came) -> crate::Result<()> {
    blobs.execute(
        "INSERT INTO photo_fact (blob_id, facts, name, way) VALUES (?1, ?2, ?3, ?4) ON CONFLICT (blob_id) \
         DO UPDATE SET name = coalesce(name, excluded.name), way = coalesce(way, excluded.way)",
        params![blob_id, facts.to_string(), short(came.name, 200), short(came.way, 40)],
    )?;
    Ok(())
}

/// (The photo's id, its facts). `null` in "photo": its own data was not read yet.
pub fn view(
    main: &Connection,
    blobs: &Connection,
    bill_id: &str,
) -> crate::Result<Option<(String, Value)>> {
    let bill: Option<(String, String, Option<String>, bool)> = main
        .query_row(
            "SELECT blob_id, created_at, json_extract(details, '$.taken'), coalesce(json_extract(details, '$.taken_weak'), 0) = 1 \
             FROM bill WHERE id = ?1 AND deleted_at IS NULL",
            [bill_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((blob, added, said, weak)) = bill else {
        return Ok(None);
    };
    let file: Option<(String, i64)> = blobs
        .query_row("SELECT mime, size FROM blob WHERE id = ?1", [&blob], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?;
    let Some((mime, bytes)) = file else {
        return Ok(None);
    };
    let kept: Option<(String, Option<String>, Option<String>)> = blobs
        .query_row(
            "SELECT facts, name, way FROM photo_fact WHERE blob_id = ?1",
            [&blob],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let (facts, name, way) = match kept {
        Some((f, n, w)) => (serde_json::from_str(&f).unwrap_or(Value::Null), n, w),
        None => (Value::Null, None, None),
    };
    // The answer that the bill was made from: the last one that worked.
    let read = main
        .query_row(
            "SELECT at, model, seconds FROM model_time WHERE bill_id = ?1 AND ok = 1 AND job IN ('read', 'retry') \
             ORDER BY id DESC LIMIT 1",
            [bill_id],
            |r| {
                Ok(json!({ "at": r.get::<_, String>(0)?, "model": r.get::<_, String>(1)?, "seconds": r.get::<_, f64>(2)? }))
            },
        )
        .optional()?;
    let v = json!({
        "mime": mime, "bytes": bytes, "photo": facts, "name": name, "way": way, "added": added,
        "said": said, "said_weak": weak, "read": read,
    });
    Ok(Some((blob, v)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_name_stays_and_a_long_one_is_cut() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(include_str!("../migrations/blobs/0008_photo_fact.sql"))
            .unwrap();
        let name = |n: &str| Came {
            name: Some(n.into()),
            way: None,
        };
        let got = |id: &str| -> (Option<String>, Option<String>) {
            c.query_row(
                "SELECT name, way FROM photo_fact WHERE blob_id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
        };
        keep(&c, "a", &json!({}), Came::default()).unwrap();
        keep(&c, "a", &json!({}), name("IMG_1.jpg")).unwrap();
        keep(&c, "a", &json!({}), name("other.jpg")).unwrap();
        assert_eq!(got("a"), (Some("IMG_1.jpg".into()), None));
        keep(&c, "b", &json!({}), name(&"न".repeat(500))).unwrap();
        assert_eq!(got("b").0.unwrap().chars().count(), 200);
        keep(&c, "c", &json!({}), name(" \n\0 ")).unwrap();
        assert_eq!(got("c").0, None);
    }
}
