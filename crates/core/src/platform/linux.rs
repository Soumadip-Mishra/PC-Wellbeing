//! The Linux background source: CPU from cgroups, audio from PipeWire, both
//! attributed to apps through [`Attributor`].

use std::collections::BTreeSet;

use super::linux_audio::{AudioMonitor, AudioOwner};
use super::linux_proc::{Attributor, CpuMeter};
use super::{BackgroundHealth, BackgroundReading, BackgroundSource, PlatformError, Window};
use crate::background::Activity;
use crate::model::AppId;

pub struct LinuxBackground {
    attributor: Attributor,
    cpu: CpuMeter,
    audio: AudioMonitor,
}

impl LinuxBackground {
    /// Starts the PipeWire monitor. Fails when cgroup v2 or the systemd user
    /// manager is missing, since then no process can be attributed.
    pub fn start() -> Result<Self, PlatformError> {
        Ok(Self {
            attributor: Attributor::new()?,
            cpu: CpuMeter::new(),
            audio: AudioMonitor::start(),
        })
    }
}

impl BackgroundSource for LinuxBackground {
    fn sample(&mut self) -> BackgroundReading {
        self.attributor.forget_exited_windows();
        let mut health = BackgroundHealth::default();
        let cpu = self.cpu.sample(&mut self.attributor).unwrap_or_else(|e| {
            health.cpu = Some(e);
            Default::default()
        });
        let audio = self.playing().unwrap_or_else(|e| {
            health.audio = Some(e);
            BTreeSet::new()
        });
        BackgroundReading {
            activity: Activity { cpu, audio },
            health,
        }
    }

    fn playing(&mut self) -> Result<BTreeSet<AppId>, PlatformError> {
        let owners = self.audio.playing()?;
        Ok(owners
            .into_iter()
            .filter_map(|owner| match owner {
                AudioOwner::App(app) => Some(app),
                AudioOwner::Pid(pid) => self.attributor.app_for_pid(pid),
            })
            .collect())
    }

    fn window_focused(&mut self, window: &Window) {
        let app = &window.focus.app_id;
        if let Some(pid) = window.pid
            && !app.is_system()
            && app != &AppId::unknown()
        {
            self.attributor.learn_window(pid, app);
        }
    }
}
