//! Which way up a bill photo is (`photo_turn` in blobs.db). Only how it is shown: the photo and the bill
//! stay as they are.

use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;

/// Clockwise degrees for the photo `blob_id`. None: nobody looked yet.
pub fn of(blobs: &Connection, blob_id: &str) -> crate::Result<Option<u16>> {
    Ok(blobs
        .query_row(
            "SELECT turn FROM photo_turn WHERE blob_id = ?1",
            [blob_id],
            |r| r.get(0),
        )
        .optional()?)
}

/// The turn that the user chose. The reader takes it as it is.
pub fn chosen(blobs: &Connection, blob_id: &str) -> crate::Result<Option<u16>> {
    Ok(blobs
        .query_row(
            "SELECT turn FROM photo_turn WHERE blob_id = ?1 AND by_user = 1",
            [blob_id],
            |r| r.get(0),
        )
        .optional()?)
}

/// Keep it. The user's own turn stays when the reader says something else. False: no such turn.
pub fn keep(blobs: &Connection, blob_id: &str, turn: i64, by_user: bool) -> crate::Result<bool> {
    if !matches!(turn, 0 | 90 | 180 | 270) {
        return Ok(false);
    }
    blobs.execute(
        "INSERT INTO photo_turn (blob_id, turn, by_user) VALUES (?1, ?2, ?3) ON CONFLICT (blob_id) \
         DO UPDATE SET turn = excluded.turn, by_user = excluded.by_user WHERE excluded.by_user >= by_user",
        params![blob_id, turn, by_user],
    )?;
    Ok(true)
}

/// The bills whose photo is shown turned, by their id.
pub fn list(main: &Connection, blobs: &Connection) -> crate::Result<BTreeMap<String, u16>> {
    let turned: BTreeMap<String, u16> = blobs
        .prepare("SELECT blob_id, turn FROM photo_turn WHERE turn <> 0")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut out = BTreeMap::new();
    let mut of = main.prepare("SELECT id FROM bill WHERE blob_id = ?1 AND deleted_at IS NULL")?;
    for (blob, turn) in turned {
        for id in of.query_map([&blob], |r| r.get::<_, String>(0))? {
            out.insert(id?, turn);
        }
    }
    Ok(out)
}

/// The photo of a bill: its id in blobs.db.
pub fn blob(main: &Connection, bill_id: &str) -> crate::Result<Option<String>> {
    Ok(main
        .query_row(
            "SELECT blob_id FROM bill WHERE id = ?1 AND deleted_at IS NULL",
            [bill_id],
            |r| r.get(0),
        )
        .optional()?)
}

/// The photos that nobody looked at yet, newest first: a bill of each.
pub fn unknown(main: &Connection, blobs: &Connection, most: usize) -> crate::Result<Vec<String>> {
    let known: std::collections::HashSet<String> = blobs
        .prepare("SELECT blob_id FROM photo_turn")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let all: Vec<(String, String)> = main
        .prepare(
            "SELECT id, blob_id FROM bill WHERE blob_id IS NOT NULL AND deleted_at IS NULL ORDER BY created_at DESC",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    Ok(all
        .into_iter()
        .filter(|(_, b)| !known.contains(b))
        .map(|(id, _)| id)
        .take(most)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_turn_of_the_user_stays() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(include_str!("../migrations/blobs/0009_photo_turn.sql"))
            .unwrap();
        assert_eq!(of(&c, "a").unwrap(), None);
        assert!(keep(&c, "a", 180, false).unwrap());
        assert_eq!(of(&c, "a").unwrap(), Some(180));
        assert!(keep(&c, "a", 90, true).unwrap());
        assert!(keep(&c, "a", 0, false).unwrap());
        assert_eq!(of(&c, "a").unwrap(), Some(90));
        assert!(!keep(&c, "a", 45, true).unwrap());
    }
}
