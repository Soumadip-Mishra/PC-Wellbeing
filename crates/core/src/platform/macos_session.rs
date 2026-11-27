//! macOS permissions: starting at login as a launch agent registered with
//! SMAppService (macOS 13+), notifications, and Accessibility, which window
//! titles need.
//!
//! Each status and grant runs on a plain thread and never blocks for long:
//! the notification calls answer through completion handlers that are
//! waited for with a timeout.

use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString};
use objc2_foundation::{NSError, NSString};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNNotificationSettings, UNUserNotificationCenter,
};

use super::macos::{is_bundled, open_url};
use crate::permissions::{Permission, PermissionError, PermissionId, PermissionStatus};

/// The launch agent inside the app bundle, at
/// `Contents/Library/LaunchAgents/`. It starts the app with
/// [`crate::permissions::AUTOSTART_FLAG`], so it opens in the menu bar only.
pub const AUTOSTART_AGENT: &str = "io.github.soumadip_mishra.PCWellbeing.autostart.plist";

/// How long to wait for the notification center to answer.
const NOTIFICATION_TIMEOUT: Duration = Duration::from_secs(5);
/// How long to wait for the user to answer the notification prompt.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(120);

/// Pages of System Settings. Apple does not document these links; the
/// legacy forms still open the right page on macOS 13 and later when opened
/// through NSWorkspace.
const ACCESSIBILITY_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
const NOTIFICATION_SETTINGS: &str = "x-apple.systempreferences:com.apple.preference.notifications";

fn not_bundled(what: &str) -> PermissionError {
    PermissionError(format!(
        "{what} only works in the installed app, not in a development build"
    ))
}

/// Starting at login through the bundled launch agent.
pub struct Autostart;

impl Autostart {
    fn service() -> Option<objc2::rc::Retained<SMAppService>> {
        // SAFETY: plain call with a valid string.
        is_bundled().then(|| unsafe {
            SMAppService::agentServiceWithPlistName(&NSString::from_str(AUTOSTART_AGENT))
        })
    }
}

impl Permission for Autostart {
    fn id(&self) -> PermissionId {
        PermissionId::Autostart
    }

    /// Granted only once the user allows it: a registered agent that the
    /// user turned off in System Settings > Login Items requires approval.
    fn status(&self) -> PermissionStatus {
        // SAFETY: plain call on a service object.
        match Self::service().map(|s| unsafe { s.status() }) {
            Some(SMAppServiceStatus::Enabled) => PermissionStatus::Granted,
            _ => PermissionStatus::Missing,
        }
    }

    fn request(&self) -> Result<PermissionStatus, PermissionError> {
        let service = Self::service().ok_or_else(|| not_bundled("Start at login"))?;
        // SAFETY: plain calls on a service object.
        unsafe {
            match service.status() {
                SMAppServiceStatus::Enabled => return Ok(PermissionStatus::Granted),
                // Registered but switched off: only the user can switch it
                // back on, in System Settings.
                SMAppServiceStatus::RequiresApproval => {
                    SMAppService::openSystemSettingsLoginItems()
                }
                _ => {
                    if let Err(e) = service.registerAndReturnError() {
                        if service.status() == SMAppServiceStatus::RequiresApproval {
                            SMAppService::openSystemSettingsLoginItems();
                        } else {
                            return Err(PermissionError(format!(
                                "could not add the login item: {}",
                                e.localizedDescription()
                            )));
                        }
                    }
                }
            }
        }
        Ok(self.status())
    }

    fn revoke(&self) -> Result<(), PermissionError> {
        let service = Self::service().ok_or_else(|| not_bundled("Start at login"))?;
        // SAFETY: plain calls on a service object.
        unsafe {
            if service.status() == SMAppServiceStatus::NotRegistered {
                return Ok(());
            }
            service.unregisterAndReturnError().map_err(|e| {
                PermissionError(format!(
                    "could not remove the login item: {}",
                    e.localizedDescription()
                ))
            })
        }
    }
}

/// The authorization status the notification center reports, or `None`
/// when it does not answer in time.
fn notification_status() -> Option<UNAuthorizationStatus> {
    let (tx, rx) = mpsc::sync_channel(1);
    let handler = RcBlock::new(move |settings: std::ptr::NonNull<UNNotificationSettings>| {
        // SAFETY: the center passes valid settings for the call's duration.
        let status = unsafe { settings.as_ref() }.authorizationStatus();
        let _ = tx.try_send(status);
    });
    UNUserNotificationCenter::currentNotificationCenter()
        .getNotificationSettingsWithCompletionHandler(&handler);
    rx.recv_timeout(NOTIFICATION_TIMEOUT).ok()
}

/// Notifications for break reminders. Grant asks with the system prompt the
/// first time; once the user has said no, only System Settings can turn
/// them on, so Grant opens it.
pub struct Notifications;

impl Permission for Notifications {
    fn id(&self) -> PermissionId {
        PermissionId::Notifications
    }

    fn status(&self) -> PermissionStatus {
        if !is_bundled() {
            return PermissionStatus::Missing;
        }
        match notification_status() {
            Some(
                UNAuthorizationStatus::Authorized
                | UNAuthorizationStatus::Provisional
                | UNAuthorizationStatus::Ephemeral,
            ) => PermissionStatus::Granted,
            _ => PermissionStatus::Missing,
        }
    }

    fn request(&self) -> Result<PermissionStatus, PermissionError> {
        if !is_bundled() {
            return Err(not_bundled("Notifications"));
        }
        match notification_status() {
            Some(UNAuthorizationStatus::NotDetermined) => {
                let (tx, rx) = mpsc::sync_channel(1);
                let handler = RcBlock::new(move |_granted: Bool, _error: *mut NSError| {
                    let _ = tx.try_send(());
                });
                UNUserNotificationCenter::currentNotificationCenter()
                    .requestAuthorizationWithOptions_completionHandler(
                        UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                        &handler,
                    );
                // The prompt waits for the user; the card checks again later
                // if they take longer.
                let _ = rx.recv_timeout(PROMPT_TIMEOUT);
            }
            Some(UNAuthorizationStatus::Denied) => {
                if !open_url(NOTIFICATION_SETTINGS) {
                    return Err(PermissionError("could not open System Settings".into()));
                }
            }
            Some(_) => return Ok(PermissionStatus::Granted),
            None => {
                return Err(PermissionError(
                    "the notification center did not answer".into(),
                ));
            }
        }
        Ok(self.status())
    }
}

/// Accessibility, which reading the focused window's title needs. Only
/// listed while title recording is on, since it is not needed otherwise.
pub struct WindowTitles;

impl Permission for WindowTitles {
    fn id(&self) -> PermissionId {
        PermissionId::WindowTitles
    }

    fn status(&self) -> PermissionStatus {
        // SAFETY: plain call.
        if unsafe { AXIsProcessTrusted() } {
            PermissionStatus::Granted
        } else {
            PermissionStatus::Missing
        }
    }

    /// Adds the app to the Accessibility list with the system prompt and
    /// opens that page of System Settings, where the user switches it on.
    /// The card then checks again until it is granted.
    fn request(&self) -> Result<PermissionStatus, PermissionError> {
        if self.status() == PermissionStatus::Granted {
            return Ok(PermissionStatus::Granted);
        }
        // SAFETY: the option key is a valid CFString constant.
        let key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
        let options =
            CFDictionary::<CFString, CFBoolean>::from_slices(&[key], &[CFBoolean::new(true)]);
        // SAFETY: the dictionary holds the documented option types.
        unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) };
        if !open_url(ACCESSIBILITY_SETTINGS) {
            return Err(PermissionError("could not open System Settings".into()));
        }
        Ok(self.status())
    }

    fn only_with_titles(&self) -> bool {
        true
    }
}
