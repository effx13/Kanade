//! Hears when an app starts to make sound. Only reads the level that the
//! volume mixer shows, never the sound itself.
#![allow(unsafe_code, reason = "calls COM through the windows crate")]

use std::{
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;
use windows::{
    Win32::{
        Media::Audio::{
            Endpoints::IAudioMeterInformation, IAudioSessionControl2, IAudioSessionManager2,
            IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender,
        },
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
    },
    core::Interface as _,
};

use super::winrt::join_apartment;

const POLL: Duration = Duration::from_millis(8);
/// Anything below this is silence.
const THRESHOLD: f32 = 0.000_02;

/// Waits for `program` to fall silent and then to sound again. Returns `None`
/// if that doesn't happen in time, such as between songs without a gap.
pub fn next_onset(program: &str, timeout: Duration) -> Result<Option<Instant>> {
    join_apartment()?;
    let meters = meters(program)?;
    let start = Instant::now();
    let mut was_silent = false;
    while start.elapsed() < timeout {
        // SAFETY: the meters live as long as `meters`.
        let is_silent = meters
            .iter()
            .all(|meter| unsafe { meter.GetPeakValue() }.unwrap_or(0.) < THRESHOLD);
        if was_silent && !is_silent {
            return Ok(Some(Instant::now()));
        }
        was_silent = is_silent;
        thread::sleep(POLL);
    }
    Ok(None)
}

/// The level meters of `program` on the default output.
fn meters(program: &str) -> Result<Vec<IAudioMeterInformation>> {
    // SAFETY: every interface comes from the call before it. The identifier is
    // copied before it is freed, once, by the allocator documented for it.
    unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
        let manager: IAudioSessionManager2 = devices
            .GetDefaultAudioEndpoint(eRender, eMultimedia)?
            .Activate(CLSCTX_INPROC_SERVER, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        let mut meters = Vec::new();
        for index in 0..sessions.GetCount()? {
            let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
            let Ok(identifier) = session.GetSessionIdentifier() else {
                continue;
            };
            let name = identifier.to_string().unwrap_or_default();
            CoTaskMemFree(Some(identifier.as_ptr().cast()));
            if name.contains(program) {
                meters.push(session.cast()?);
            }
        }
        Ok(meters)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::apple_music::PLAYER;

    #[test]
    #[ignore = "needs Apple Music to have played on this computer's output"]
    fn apple_music_has_a_meter() {
        join_apartment().unwrap();
        assert!(!meters(PLAYER).unwrap().is_empty());
        next_onset(PLAYER, Duration::from_millis(50)).unwrap();
    }
}
