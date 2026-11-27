//! Which processes play audio, from Core Audio's process objects.
//!
//! A process counts while it runs audio output IO, the same meaning as a
//! running PipeWire stream on Linux or an active WASAPI session on Windows.
//! Process objects arrived in macOS 14; on macOS 13 audio is reported as
//! unavailable and background time falls back to CPU only.

use std::collections::BTreeSet;
use std::ffi::c_void;
use std::ptr::NonNull;

use objc2_core_audio::{
    AudioObjectGetPropertyData, AudioObjectGetPropertyDataSize, AudioObjectID,
    AudioObjectPropertyAddress, AudioObjectPropertySelector,
    kAudioHardwarePropertyProcessObjectList, kAudioObjectPropertyElementMain,
    kAudioObjectPropertyScopeGlobal, kAudioObjectSystemObject,
    kAudioProcessPropertyIsRunningOutput, kAudioProcessPropertyPID,
};

use super::PlatformError;

/// `kAudioHardwareUnknownPropertyError` ('who?'): the system has no such
/// property, which for the process list means macOS 13.
const UNKNOWN_PROPERTY: i32 = i32::from_be_bytes(*b"who?");

fn address(selector: AudioObjectPropertySelector) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: kAudioObjectPropertyScopeGlobal,
        mElement: kAudioObjectPropertyElementMain,
    }
}

/// Reads a fixed-size property of `object` into a `T`.
fn read<T: Copy + Default>(
    object: AudioObjectID,
    selector: AudioObjectPropertySelector,
) -> Result<T, i32> {
    let mut address = address(selector);
    let mut value = T::default();
    let mut size = size_of::<T>() as u32;
    // SAFETY: `value` is a buffer of `size` bytes, and every pointer
    // outlives the call.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut value).cast::<c_void>(),
        )
    };
    if status == 0 && size as usize == size_of::<T>() {
        Ok(value)
    } else {
        Err(status)
    }
}

/// Every Core Audio process object: one per process that uses audio.
fn process_objects() -> Result<Vec<AudioObjectID>, PlatformError> {
    let system = kAudioObjectSystemObject as AudioObjectID;
    let mut address = address(kAudioHardwarePropertyProcessObjectList);
    let fail = |status: i32| {
        PlatformError(if status == UNKNOWN_PROPERTY {
            "audio per app needs macOS 14 or later".to_owned()
        } else {
            format!("Core Audio error {status} listing audio processes")
        })
    };
    let mut size = 0u32;
    // SAFETY: the pointers outlive the call, which only writes `size`.
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            system,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
        )
    };
    if status != 0 {
        return Err(fail(status));
    }
    // Room for a few processes that start between the two calls.
    let mut objects = vec![0 as AudioObjectID; size as usize / size_of::<AudioObjectID>() + 8];
    let mut size = (objects.len() * size_of::<AudioObjectID>()) as u32;
    // SAFETY: `objects` holds `size` bytes, and the pointers outlive the call.
    let status = unsafe {
        AudioObjectGetPropertyData(
            system,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::new(objects.as_mut_ptr().cast::<c_void>()).expect("a Vec is never null"),
        )
    };
    if status != 0 {
        return Err(fail(status));
    }
    objects.truncate(size as usize / size_of::<AudioObjectID>());
    Ok(objects)
}

/// The processes running audio output now.
pub fn playing_pids() -> Result<BTreeSet<u32>, PlatformError> {
    let mut pids = BTreeSet::new();
    for object in process_objects()? {
        // A process can exit between the list and these reads.
        if read::<u32>(object, kAudioProcessPropertyIsRunningOutput).unwrap_or(0) == 0 {
            continue;
        }
        if let Ok(pid) = read::<i32>(object, kAudioProcessPropertyPID)
            && let Ok(pid) = u32::try_from(pid)
            && pid > 0
        {
            pids.insert(pid);
        }
    }
    Ok(pids)
}
