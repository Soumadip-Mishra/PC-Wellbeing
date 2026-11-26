//! Core logic for PC Wellbeing: data model, calendar grouping, the
//! sessionizer that turns observations into usage spans, SQLite storage, the
//! tracking loop shared by the app and `pcw-cli`, and reports for the UI.
//!
//! Platform backends live outside this crate's pure logic and only feed it
//! [`sessionizer::Input`]s, so every rule here is testable with a fake clock.

pub mod background;
pub mod breaks;
pub mod calendar;
pub mod categories;
pub mod lock;
pub mod model;
pub mod paths;
pub mod permissions;
pub mod platform;
pub mod report;
pub mod sessionizer;
pub mod settings;
pub mod storage;
pub mod tracker;
