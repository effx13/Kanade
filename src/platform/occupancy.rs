//! Reads where the taskbar's buttons are. Windows 11 draws them in XAML, so
//! only the accessibility tree knows.
#![allow(unsafe_code, reason = "calls COM through the windows crate")]

use anyhow::Result;
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::{
            Accessibility::{
                AutomationElementMode_None, CUIAutomation8, IUIAutomation2,
                IUIAutomationCacheRequest, IUIAutomationCondition, TreeScope_Descendants,
                UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId,
                UIA_ControlTypePropertyId,
            },
            WindowsAndMessaging::FindWindowExW,
        },
    },
    core::w,
};

use super::winrt::join_apartment;

pub struct ButtonReader {
    automation: IUIAutomation2,
    request: IUIAutomationCacheRequest,
    buttons: IUIAutomationCondition,
}

impl ButtonReader {
    pub fn new() -> Result<Self> {
        join_apartment()?;
        // SAFETY: every interface comes from the call before it, and the
        // thread has joined an apartment.
        unsafe {
            let automation: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            // Explorer may hang. Give up on it well before the next look.
            automation.SetConnectionTimeout(500)?;
            automation.SetTransactionTimeout(1000)?;
            let request = automation.CreateCacheRequest()?;
            request.SetAutomationElementMode(AutomationElementMode_None)?;
            request.AddProperty(UIA_BoundingRectanglePropertyId)?;
            let buttons = automation.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &UIA_ButtonControlTypeId.0.into(),
            )?;
            Ok(Self {
                automation,
                request,
                buttons,
            })
        }
    }

    /// Screen rectangles of the buttons on `taskbar`.
    pub fn read(&self, taskbar: HWND) -> Result<Vec<RECT>> {
        // SAFETY: stale window handles and elements make the calls fail.
        unsafe {
            // Start below the taskbar window, or the search would enter our
            // own widget and wait for its UI thread.
            let island = [
                w!("Windows.UI.Composition.DesktopWindowContentBridge"),
                w!("ReBarWindow32"),
            ]
            .into_iter()
            .find_map(|class| FindWindowExW(Some(taskbar), None, class, None).ok());
            let Some(island) = island else {
                return Ok(Vec::new());
            };
            let found = self
                .automation
                .ElementFromHandle(island)?
                .FindAllBuildCache(TreeScope_Descendants, &self.buttons, &self.request)?;
            (0..found.Length()?)
                .map(|index| Ok(found.GetElement(index)?.CachedBoundingRectangle()?))
                .filter(|rect| {
                    rect.as_ref()
                        .is_ok_and(|rect: &RECT| rect.right > rect.left)
                })
                .collect()
        }
    }
}
