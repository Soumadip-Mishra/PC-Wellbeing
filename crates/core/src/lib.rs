//! Core logic for PC Wellbeing: data model, calendar grouping, the
//! sessionizer that turns observations into usage spans, and SQLite storage.
//!
//! Platform backends live outside this crate's pure logic and only feed it
//! [`sessionizer::Input`]s, so every rule here is testable with a fake clock.

pub mod background;
pub mod calendar;
pub mod model;
pub mod platform;
pub mod sessionizer;
pub mod storage;
