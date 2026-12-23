//! Seeking in Apple Music, which offers it to no one else: Windows' media
//! controls say its position can't be changed. Its own slider can be moved the
//! way a screen reader would.
#![allow(unsafe_code, reason = "calls COM through the windows crate")]

use std::time::Duration;

use anyhow::{Context as _, Result};
use windows::{
    Win32::{
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::{
            Accessibility::{
                CUIAutomation8, IUIAutomation2, IUIAutomationRangeValuePattern,
                TreeScope_Descendants, UIA_AutomationIdPropertyId, UIA_RangeValuePatternId,
            },
            WindowsAndMessaging::FindWindowExW,
        },
    },
    core::{BSTR, w},
};

const APP: &str = "AppleInc.AppleMusicWin_";
const SLIDER: &str = "LCDScrubber";

pub fn is_app(source: &str) -> bool {
    source.starts_with(APP)
}

/// Moves the slider. Needs the app's window to exist, though not to be in
/// front. The calling thread must have joined an apartment.
pub fn seek(position: Duration) -> Result<()> {
    // SAFETY: every interface comes from the call before it, and stale window
    // handles make the calls fail.
    unsafe {
        let automation: IUIAutomation2 =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        automation.SetConnectionTimeout(500)?;
        automation.SetTransactionTimeout(1000)?;
        let is_slider = automation
            .CreatePropertyCondition(UIA_AutomationIdPropertyId, &BSTR::from(SLIDER).into())?;
        let mut window = None;
        loop {
            // Other apps have windows of this class too, but not the slider.
            window = Some(
                FindWindowExW(None, window, w!("WinUIDesktopWin32WindowClass"), None)
                    .context("Apple Music has no window")?,
            );
            let slider = window
                .map(|window| automation.ElementFromHandle(window))
                .transpose()?
                .and_then(|root| root.FindFirst(TreeScope_Descendants, &is_slider).ok());
            if let Some(slider) = slider {
                let range: IUIAutomationRangeValuePattern =
                    slider.GetCurrentPatternAs(UIA_RangeValuePatternId)?;
                return Ok(range.SetValue(position.as_secs_f64())?);
            }
        }
    }
}
