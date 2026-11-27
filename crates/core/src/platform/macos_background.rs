//! The macOS background source: CPU per app from process times, audio from
//! Core Audio, both attributed to app bundles by
//! [`macos_apps::attribute`](super::macos_apps::attribute).
//!
//! Like on Windows, there is no running total for a process tree, so CPU is
//! summed over the processes alive at each sample. A process that starts and
//! exits between two samples (5 s apart) is missed; one that starts between
//! them counts in full at the next sample. Processes of other users and of
//! the system cannot be read and never count.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{c_int, c_void};
use std::time::{SystemTime, UNIX_EPOCH};

use super::macos::bundle_id_at;
use super::macos_apps::{Process, attribute};
use super::macos_audio;
use super::{BackgroundHealth, BackgroundReading, BackgroundSource, PlatformError, Window};
use crate::background::Activity;
use crate::model::AppId;

/// Microseconds since the Unix epoch, the unit of process start times.
fn now_micros() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_micros() as u64)
}

/// Reads one `proc_pidinfo` flavor of `pid` into a `T`.
fn pid_info<T>(pid: u32, flavor: c_int) -> Option<T> {
    let mut info = std::mem::MaybeUninit::<T>::zeroed();
    let size = size_of::<T>() as c_int;
    // SAFETY: `info` is a buffer of `size` bytes that outlives the call, and
    // it is only read once the call reports filling all of it. The libc
    // structs are plain integers, valid for any bytes.
    let written = unsafe {
        libc::proc_pidinfo(
            pid as c_int,
            flavor,
            0,
            info.as_mut_ptr().cast::<c_void>(),
            size,
        )
    };
    // SAFETY: as above.
    (written == size).then(|| unsafe { info.assume_init() })
}

/// The parent and start time of `pid`.
fn parent_and_start(pid: u32) -> Option<(u32, u64)> {
    let info: libc::proc_bsdinfo = pid_info(pid, libc::PROC_PIDTBSDINFO)?;
    let started = info
        .pbi_start_tvsec
        .saturating_mul(1_000_000)
        .saturating_add(info.pbi_start_tvusec);
    Some((info.pbi_ppid, started))
}

/// The full path of `pid`'s program.
fn pid_path(pid: u32) -> Option<String> {
    let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: `buf` holds the given number of bytes and outlives the call.
    let len = unsafe {
        libc::proc_pidpath(
            pid as c_int,
            buf.as_mut_ptr().cast::<c_void>(),
            buf.len() as u32,
        )
    };
    let len = usize::try_from(len).ok().filter(|l| *l > 0)?;
    buf.truncate(len);
    String::from_utf8(buf).ok()
}

/// Every running process ID.
fn list_pids() -> Result<Vec<u32>, PlatformError> {
    // SAFETY: with a null buffer the call only returns the process count.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    let count = usize::try_from(count)
        .map_err(|_| PlatformError(format!("listing processes failed ({count})")))?;
    // Room for processes that start between the two calls.
    let mut pids = vec![0 as libc::pid_t; count + 64];
    // SAFETY: `pids` holds the given number of bytes and outlives the call.
    let filled = unsafe {
        libc::proc_listallpids(
            pids.as_mut_ptr().cast::<c_void>(),
            (pids.len() * size_of::<libc::pid_t>()) as c_int,
        )
    };
    let filled = usize::try_from(filled)
        .map_err(|_| PlatformError(format!("listing processes failed ({filled})")))?;
    pids.truncate(filled.min(pids.len()));
    Ok(pids
        .into_iter()
        .filter_map(|pid| u32::try_from(pid).ok())
        .filter(|pid| *pid > 0)
        .collect())
}

/// The `mach_timebase_info` struct from `<mach/mach_time.h>`. libc's copy
/// is deprecated in favor of the `mach2` crate; this one call does not
/// warrant another dependency.
#[repr(C)]
struct MachTimebaseInfo {
    numer: u32,
    denom: u32,
}

unsafe extern "C" {
    fn mach_timebase_info(info: *mut MachTimebaseInfo) -> c_int;
}

/// Converts process CPU times to nanoseconds. They count Mach absolute time
/// ticks, which are nanoseconds on Intel Macs but not on Apple silicon.
#[derive(Clone, Copy, Debug)]
struct Timebase {
    numer: u32,
    denom: u32,
}

impl Timebase {
    fn read() -> Self {
        let mut info = MachTimebaseInfo { numer: 0, denom: 0 };
        // SAFETY: `info` outlives the call.
        let status = unsafe { mach_timebase_info(&mut info) };
        if status == 0 && info.numer > 0 && info.denom > 0 {
            Self {
                numer: info.numer,
                denom: info.denom,
            }
        } else {
            Self { numer: 1, denom: 1 }
        }
    }

    fn nanos(self, ticks: u64) -> u64 {
        (u128::from(ticks) * u128::from(self.numer) / u128::from(self.denom)) as u64
    }
}

/// Total CPU time (user plus system) of `pid` in nanoseconds, or `None` for
/// processes this user may not read.
fn cpu_nanos(pid: u32, timebase: Timebase) -> Option<u64> {
    let info: libc::proc_taskinfo = pid_info(pid, libc::PROC_PIDTASKINFO)?;
    Some(timebase.nanos(info.pti_total_user.saturating_add(info.pti_total_system)))
}

/// A process seen in the process list.
struct Tracked {
    /// Start time, which also tells a reused PID apart.
    started: u64,
    path: Option<String>,
    /// CPU time at the last sample, `None` before the first.
    cpu_at_sample: Option<u64>,
}

impl Tracked {
    fn new(pid: u32, started: u64) -> Self {
        Self {
            started,
            path: pid_path(pid),
            cpu_at_sample: None,
        }
    }
}

pub struct MacosBackground {
    tracked: HashMap<u32, Tracked>,
    /// The process tree as of the last refresh, for attribution.
    table: HashMap<u32, Process>,
    /// When CPU was last sampled, in microseconds since the epoch.
    last_sample: Option<u64>,
    timebase: Timebase,
    /// App IDs by bundle path; reading a bundle is not free.
    bundles: HashMap<String, AppId>,
}

impl MacosBackground {
    /// Starts the source. Audio that cannot be read (macOS 13) is reported
    /// in every reading's health instead of failing the source.
    pub fn start() -> Result<Self, PlatformError> {
        let mut source = Self {
            tracked: HashMap::new(),
            table: HashMap::new(),
            last_sample: None,
            timebase: Timebase::read(),
            bundles: HashMap::new(),
        };
        source.refresh()?;
        Ok(source)
    }

    /// Reads the process list again, learning about new processes and
    /// forgetting exited ones.
    fn refresh(&mut self) -> Result<(), PlatformError> {
        let pids = list_pids()?;
        let alive: HashSet<u32> = pids.iter().copied().collect();
        self.tracked.retain(|pid, _| alive.contains(pid));
        let mut table = HashMap::with_capacity(pids.len());
        for pid in pids {
            let Some((parent, started)) = parent_and_start(pid) else {
                // Exited since the list was read.
                self.tracked.remove(&pid);
                continue;
            };
            let tracked = self
                .tracked
                .entry(pid)
                .and_modify(|t| {
                    if t.started != started {
                        // The PID was reused by a new process.
                        *t = Tracked::new(pid, started);
                    }
                })
                .or_insert_with(|| Tracked::new(pid, started));
            table.insert(
                pid,
                Process {
                    pid,
                    parent,
                    started,
                    path: tracked.path.clone(),
                },
            );
        }
        self.table = table;
        Ok(())
    }

    /// The app `pid` counts for, if any.
    fn app_of(&mut self, pid: u32) -> Option<AppId> {
        let bundle = attribute(&self.table, pid)?;
        Some(
            self.bundles
                .entry(bundle.to_owned())
                .or_insert_with(|| {
                    AppId::new(bundle_id_at(bundle).unwrap_or_else(|| bundle.to_owned()))
                })
                .clone(),
        )
    }

    /// CPU per app since the previous sample, in percent of one core.
    fn sample_cpu(&mut self) -> Result<BTreeMap<AppId, f64>, PlatformError> {
        self.refresh()?;
        let now = now_micros();
        let last = self.last_sample.replace(now);
        let mut busy = Vec::new();
        for (pid, tracked) in &mut self.tracked {
            let Some(cpu) = cpu_nanos(*pid, self.timebase) else {
                continue;
            };
            let used = match (tracked.cpu_at_sample.replace(cpu), last) {
                (Some(before), Some(_)) => cpu.saturating_sub(before),
                // Started since the last sample: all its CPU time is new.
                (None, Some(last)) if tracked.started >= last => cpu,
                _ => 0,
            };
            if used > 0 {
                busy.push((*pid, used));
            }
        }

        let mut per_app = BTreeMap::new();
        let Some(elapsed_nanos) = last
            .map(|last| now.saturating_sub(last).saturating_mul(1_000))
            .filter(|e| *e > 0)
        else {
            return Ok(per_app);
        };
        for (pid, used) in busy {
            if let Some(app) = self.app_of(pid) {
                *per_app.entry(app).or_insert(0.0) += used as f64 / elapsed_nanos as f64 * 100.0;
            }
        }
        Ok(per_app)
    }
}

impl BackgroundSource for MacosBackground {
    fn sample(&mut self) -> BackgroundReading {
        let mut health = BackgroundHealth::default();
        let cpu = self.sample_cpu().unwrap_or_else(|e| {
            health.cpu = Some(e);
            BTreeMap::new()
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
        let pids = macos_audio::playing_pids()?;
        // A player started since the last refresh is not in the tree yet.
        if pids.iter().any(|pid| !self.table.contains_key(pid)) {
            self.refresh()?;
        }
        Ok(pids
            .into_iter()
            .filter_map(|pid| self.app_of(pid))
            .collect())
    }

    /// Nothing to learn: every app process is found through its bundle.
    fn window_focused(&mut self, _window: &Window) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timebase_converts_ticks() {
        let apple_silicon = Timebase {
            numer: 125,
            denom: 3,
        };
        assert_eq!(apple_silicon.nanos(24_000_000), 1_000_000_000);
        assert_eq!(Timebase { numer: 1, denom: 1 }.nanos(42), 42);
        assert_eq!(
            apple_silicon.nanos(3 * 1_000_000_000_000_000),
            125 * 1_000_000_000_000_000,
            "large values do not overflow"
        );
    }
}
