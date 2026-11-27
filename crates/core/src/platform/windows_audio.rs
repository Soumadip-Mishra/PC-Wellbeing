//! Which processes play audio, from the WASAPI session manager of every
//! active output device.
//!
//! A session is active while at least one of its streams runs, the same
//! meaning as a running PipeWire stream on Linux. System sounds (the
//! Windows notification sounds) never count.

use std::collections::BTreeSet;

use windows::Win32::Foundation::S_OK;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
    IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::Interface;

use super::PlatformError;

/// Keeps COM initialized on this thread while the audio objects live.
struct Com {
    /// Whether this thread's COM was initialized here and must be undone.
    owned: bool,
}

impl Com {
    fn init() -> Self {
        // SAFETY: plain call. Fails with RPC_E_CHANGED_MODE when the thread
        // already uses another apartment model; COM is usable then too, but
        // not ours to uninitialize.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self { owned: hr.is_ok() }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.owned {
            // SAFETY: balances the successful CoInitializeEx above.
            unsafe { CoUninitialize() };
        }
    }
}

/// Lists the processes with an active audio session. Must stay on the
/// thread that created it.
pub struct AudioSessions {
    // Declared before `_com` so it is released while COM is still up.
    enumerator: IMMDeviceEnumerator,
    _com: Com,
}

impl AudioSessions {
    pub fn new() -> Result<Self, PlatformError> {
        let com = Com::init();
        // SAFETY: COM is initialized on this thread.
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?;
        Ok(Self {
            enumerator,
            _com: com,
        })
    }

    /// The processes with an active session on any output device. Devices
    /// are listed again on every call, so plugging in headphones is noticed.
    pub fn playing_pids(&self) -> Result<BTreeSet<u32>, PlatformError> {
        let mut pids = BTreeSet::new();
        // SAFETY: COM calls on interfaces this thread created.
        unsafe {
            let devices = self
                .enumerator
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for i in 0..devices.GetCount()? {
                // A device can vanish between the count and the lookup.
                let Ok(device) = devices.Item(i) else {
                    continue;
                };
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    continue;
                };
                let sessions = manager.GetSessionEnumerator()?;
                for j in 0..sessions.GetCount()? {
                    let Ok(session) = sessions.GetSession(j) else {
                        continue;
                    };
                    if session.GetState().ok() != Some(AudioSessionStateActive) {
                        continue;
                    }
                    let Ok(session) = session.cast::<IAudioSessionControl2>() else {
                        continue;
                    };
                    if session.IsSystemSoundsSession() == S_OK {
                        continue;
                    }
                    // For a session shared by several processes this is the
                    // one that created it, which attribution then follows up
                    // to its app.
                    if let Ok(pid) = session.GetProcessId()
                        && pid != 0
                    {
                        pids.insert(pid);
                    }
                }
            }
        }
        Ok(pids)
    }
}
