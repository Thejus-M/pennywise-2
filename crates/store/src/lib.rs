//! Storage for Pennywise 2.0 (`docs/ARCHITECTURE.md`, `docs/PRINCIPLES.md`).
//!
//! - [`db::Db`]: a connection with the pennywise SQL functions registered
//!   (the purge switch used by the delete guard).
//! - [`migrate`]: numbered SQL migrations for `main.db`, `blobs.db` and `system.db`.
//! - [`history`]: history and delete-guard triggers, generated from the live schema
//!   after every migration, so no user table can skip them.
//! - [`vault`]: one user's encrypted SQLCipher files.
//! - [`command`]: the command bus (`cmd_id` replay, `command_log`, undo).
//! - [`cmd`]: the typed commands clients may send, and their dispatch.
//! - [`derive`]: keeps the `d_*` tables equal to a recompute, inside each command.
//! - [`check`]: invariants (reference checks in every command; `pw check`).
//! - [`ledger`]: accounts, payments, splits and the category seed.
//! - [`held`]: bank lines waiting for the user, and fetched-account health.
//! - [`views`]: read models for the web app.
//! - [`system`]: logins, key slots and vault provisioning in `system.db`.

pub mod activity;
pub mod audit;
pub mod bank;
pub mod bill;
pub mod bill_copy;
mod bill_diff;
pub mod bill_kind;
pub mod bill_page;
pub mod card;
pub mod category;
pub mod check;
pub mod cmd;
pub mod command;
pub mod db;
pub mod delivery;
pub mod demo;
pub mod derive;
pub mod enrich;
pub mod envelope;
pub mod exif;
pub mod feed;
pub mod goal;
pub mod goods;
pub mod guess;
pub mod held;
pub mod history;
pub mod insights;
pub mod items;
pub mod ledger;
pub mod lock;
pub mod migrate;
pub mod model_time;
pub mod opening;
pub mod payee;
pub mod person;
pub mod photo_fact;
pub mod photo_turn;
pub mod plan;
pub mod recurring;
pub mod refund;
pub mod rule;
pub mod settings;
pub mod split;
pub mod system;
pub mod transfer;
pub mod trip;
pub mod vault;
pub mod vehicle;
pub mod views;
pub mod wealth;

/// UTC timestamp in the form stored everywhere (`2026-12-10T09:30:00.123Z`).
pub(crate) const NOW_SQL: &str = "strftime('%Y-%m-%dT%H:%M:%fZ','now')";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("crypto: {0}")]
    Crypto(#[from] pennywise_crypto::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("schema: {0}")]
    Schema(String),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}
