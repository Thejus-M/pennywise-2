//! pennywised: the multi-user daemon (`docs/ARCHITECTURE.md`).

pub mod admin;
pub mod api;
pub mod auth;
pub mod bills;
mod colours;
pub mod enrich;
pub mod error;
pub mod feed;
mod guess;
pub mod jobs;
pub mod poster;
pub mod remind;
pub mod security;
pub mod state;
pub mod tenancy;
mod totp;
pub mod tune;
pub mod vehicles;
mod web;
mod widget_import;

pub use state::{AppState, Config};

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;

/// Who may call a route. The tenancy tests walk this table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Public,
    Session,
    Vault,
    Admin,
}

/// `method!(GET)` is `axum::routing::get`.
macro_rules! method {
    (GET) => {
        axum::routing::get
    };
    (POST) => {
        axum::routing::post
    };
}

/// One list makes both [`ROUTES`] (walked by the tenancy tests) and the router, so
/// a route can never be mounted without being in the walk.
macro_rules! routes {
    ($($m:ident $path:literal $access:ident $handler:path;)*) => {
        /// Every route: method, path, access. `router()` mounts exactly these.
        pub const ROUTES: &[(&str, &str, Access)] =
            &[$((stringify!($m), $path, Access::$access),)*];

        fn mount(r: Router<AppState>) -> Router<AppState> {
            r$(.route($path, method!($m)($handler)))*
        }
    };
}

routes! {
    POST "/api/v1/auth/login" Public auth::login;
    GET "/api/v1/auth/demo" Public auth::demo;
    POST "/api/v1/auth/signup" Public auth::signup;
    POST "/api/v1/auth/recover" Public auth::recover;
    GET "/api/v1/auth/session" Session auth::session;
    POST "/api/v1/auth/unlock" Session auth::unlock;
    POST "/api/v1/auth/passcode" Session auth::passcode_set;
    POST "/api/v1/auth/passcode/unlock" Session auth::passcode_unlock;
    POST "/api/v1/auth/passcode/remove" Session auth::passcode_remove;
    POST "/api/v1/auth/fingerprint" Session auth::fingerprint_set;
    POST "/api/v1/auth/fingerprint/unlock" Session auth::fingerprint_unlock;
    POST "/api/v1/auth/fingerprint/remove" Session auth::fingerprint_remove;
    POST "/api/v1/auth/away" Session auth::away;
    POST "/api/v1/auth/trouble" Session auth::trouble;
    POST "/api/v1/auth/uitime" Session auth::uitime;
    POST "/api/v1/auth/logout" Session auth::logout;
    POST "/api/v1/auth/logout-others" Session auth::logout_others;
    POST "/api/v1/auth/password" Session auth::change_password;
    POST "/api/v1/auth/totp/begin" Session auth::totp_begin;
    POST "/api/v1/auth/totp/confirm" Session auth::totp_confirm;
    POST "/api/v1/auth/totp/disable" Session auth::totp_disable;
    GET "/api/v1/views/settings" Vault api::settings;
    GET "/api/v1/views/overview" Vault api::overview;
    GET "/api/v1/views/insights" Vault api::insights;
    GET "/api/v1/views/people" Vault api::people;
    GET "/api/v1/views/recurring" Vault api::recurring;
    GET "/api/v1/views/plan" Vault api::plan;
    GET "/api/v1/views/wealth" Vault api::wealth;
    GET "/api/v1/views/cards" Vault api::cards;
    GET "/api/v1/push/key" Session api::push_key;
    POST "/api/v1/push/subscribe" Vault api::push_subscribe;
    POST "/api/v1/push/test" Vault api::push_test;
    GET "/api/v1/views/accounts" Vault api::accounts;
    GET "/api/v1/views/accounts/{id}/audit" Vault api::account_audit;
    GET "/api/v1/views/held" Vault api::held;
    GET "/api/v1/views/duplicates" Vault api::duplicates;
    GET "/api/v1/views/split_picks" Vault api::split_picks;
    GET "/api/v1/views/payees" Vault api::payees;
    GET "/api/v1/views/bills" Vault bills::list;
    POST "/api/v1/bills/{id}/turn" Vault bills::turn;
    GET "/api/v1/views/goods" Vault api::goods;
    GET "/api/v1/views/activity" Vault api::activity;
    GET "/api/v1/views/rules" Vault api::rules;
    GET "/api/v1/views/rules/why/{id}" Vault api::rules_why;
    POST "/api/v1/views/rules/preview" Vault api::rules_preview;
    GET "/api/v1/views/trips" Vault api::trips;
    GET "/api/v1/views/vehicles" Vault vehicles::list;
    POST "/api/v1/vehicles/lookup" Vault vehicles::lookup;
    GET "/api/v1/vehicles/{id}/photo" Vault vehicles::photo;
    POST "/api/v1/vehicles/{id}/photo" Vault vehicles::set_photo;
    GET "/api/v1/views/envelopes" Vault api::envelopes;
    POST "/api/v1/bills" Vault bills::upload;
    POST "/api/v1/bills/{id}/read" Vault bills::reread;
    POST "/api/v1/bills/{id}/categories" Vault bills::categories;
    GET "/api/v1/bills/{id}/photo" Vault bills::photo;
    GET "/api/v1/bills/{id}/photo/info" Vault bills::photo_info;
    GET "/api/v1/bills/{id}/photo/small" Vault bills::small_photo;
    POST "/api/v1/bills/{id}/poster" Vault poster::find;
    POST "/api/v1/bills/{id}/item-photos" Vault bills::item_photos;
    GET "/api/v1/bills/{id}/items/{line}/photo" Vault bills::item_photo;
    GET "/api/v1/bills/{id}/live" Vault bills::live;
    GET "/api/v1/views/guesses" Vault guess::view;
    GET "/api/v1/views/model_times" Vault guess::times;
    POST "/api/v1/guess/run" Vault guess::start;
    POST "/api/v1/guess/dismiss" Vault guess::dismiss;
    POST "/api/v1/guess/restore" Vault guess::restore;
    GET "/api/v1/views/categories" Vault api::categories;
    GET "/api/v1/views/txns" Vault api::txns;
    GET "/api/v1/views/txns/{id}" Vault api::txn;
    GET "/api/v1/views/months/{month}" Vault api::month;
    POST "/api/v1/commands" Vault api::command;
    GET "/api/v1/views/banks" Vault api::banks;
    POST "/api/v1/banks" Vault api::bank_add;
    POST "/api/v1/banks/{id}/login" Vault api::bank_login;
    POST "/api/v1/banks/{id}/options" Vault api::bank_options;
    POST "/api/v1/banks/{id}/legacy-lines" Vault api::bank_legacy_lines;
    POST "/api/v1/banks/{id}/remove" Vault api::bank_remove;
    POST "/api/v1/banks/{id}/fetch" Vault api::bank_fetch;
    GET "/api/v1/banks/{id}/log" Vault api::bank_log;
    GET "/api/v1/banks/{id}/log/{seq}/lines" Vault api::bank_lines;
    GET "/api/v1/jobs/current" Vault api::job;
    GET "/api/v1/banks/{id}/log/{seq}/photos/{n}" Vault api::bank_photo;
    POST "/api/v1/banks/fetch-many" Vault api::banks_fetch;
    GET "/api/v1/jobs/{id}/screen" Vault api::job_screen;
    POST "/api/v1/jobs/{id}/answer" Vault api::job_answer;
    POST "/api/v1/jobs/{id}/cancel" Vault api::job_cancel;
    GET "/api/v1/changes" Vault api::changes;
    POST "/api/v1/enrich/match" Vault enrich::find;
    POST "/api/v1/enrich/command" Vault enrich::command;
    GET "/api/v1/calendar" Vault feed::get;
    POST "/api/v1/calendar" Vault feed::set;
    GET "/api/v1/calendar.ics" Public feed::ics;
    GET "/api/v1/admin/users" Admin admin::users;
    GET "/api/v1/tune" Vault tune::get;
    POST "/api/v1/tune" Vault tune::put;
    GET "/api/v1/models" Vault tune::models;
    POST "/api/v1/admin/invites" Admin admin::invite;
    POST "/api/v1/admin/users/{username}/disable" Admin admin::disable;
    POST "/api/v1/admin/users/{username}/enable" Admin admin::enable;
    POST "/api/v1/admin/users/{username}/clear" Admin admin::clear;
}

pub fn router(state: AppState) -> Router {
    mount(Router::new())
        .fallback(web::serve)
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            security::guard,
        ))
        .with_state(state)
}
