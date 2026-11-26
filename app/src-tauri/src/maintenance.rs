//! Housekeeping while the app runs: history older than the retention
//! setting is deleted at startup and then every hour.

use std::time::Duration;

use jiff::Timestamp;
use pcw_core::settings::Settings;
use tauri::{AppHandle, Manager, Runtime};

use crate::logging::{log_info, log_warn};
use crate::{AppState, lock};

const INTERVAL: Duration = Duration::from_secs(60 * 60);

pub fn spawn<R: Runtime>(app: AppHandle<R>) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("maintenance".into())
        .spawn(move || {
            loop {
                clean_up(&app);
                std::thread::sleep(INTERVAL);
            }
        })?;
    Ok(())
}

/// Deletes spans that ended before the retention cutoff.
pub fn clean_up<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let db = lock(&state.db);
    let result = Settings::load(&db).and_then(|settings| {
        let deleted = db.delete_ended_before(settings.retention_cutoff(Timestamp::now()))?;
        Ok((deleted, settings.retention_days))
    });
    match result {
        Ok((0, _)) => {}
        Ok((deleted, days)) => log_info!("Deleted {deleted} spans older than {days} days."),
        Err(e) => log_warn!("Could not delete old history: {e}"),
    }
}
