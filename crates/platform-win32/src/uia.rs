use std::cell::RefCell;
use std::ptr;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, SAFEARRAY,
};
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationElement,
    IUIAutomationTextPattern, IUIAutomationTextPattern2, IUIAutomationTextRange,
    UIA_TextPattern2Id, UIA_TextPatternId,
};
use windows::core::{BOOL, Interface};

const UIA_TRANSACTION_TIMEOUT_MS: u32 = 50;

thread_local! {
    static UIA_CLIENT: RefCell<Option<Option<IUIAutomation>>> = const { RefCell::new(None) };
}

struct SafeArrayGuard(*mut SAFEARRAY);

impl Drop for SafeArrayGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Guard exclusively owns the SAFEARRAY returned by UIA.
            unsafe {
                let _ = SafeArrayDestroy(self.0);
            }
        }
    }
}

/// Queries the focused element's caret screen position via UI Automation.
///
/// Covers Chromium, Electron, VS Code, and Windows Terminal, which do not
/// expose a Win32 caret through `GetGUIThreadInfo`.
#[must_use]
pub fn uia_caret_point() -> Option<(i32, i32)> {
    UIA_CLIENT.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(init_uia_client());
        }
        let client = slot.as_ref()?.as_ref()?;
        query_caret_with_client(client)
    })
}

fn init_uia_client() -> Option<IUIAutomation> {
    // SAFETY: Initialize STA COM if not already initialized; leave apartment alive for `UIA_CLIENT`.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let client: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))
                .ok()?;
        if let Ok(v2) = client.cast::<IUIAutomation2>() {
            let _ = v2.SetTransactionTimeout(UIA_TRANSACTION_TIMEOUT_MS);
        }
        Some(client)
    }
}

fn query_caret_with_client(client: &IUIAutomation) -> Option<(i32, i32)> {
    // SAFETY: Valid UIA client with a 50 ms transaction timeout.
    let focused = unsafe { client.GetFocusedElement() }.ok()?;
    caret_from_text_pattern2(&focused).or_else(|| caret_from_text_pattern(&focused))
}

fn caret_from_text_pattern2(elem: &IUIAutomationElement) -> Option<(i32, i32)> {
    // SAFETY: Queries `UIA_TextPattern2Id` and reads the active caret range.
    unsafe {
        let pattern: IUIAutomationTextPattern2 =
            elem.GetCurrentPatternAs(UIA_TextPattern2Id).ok()?;
        let mut is_active = BOOL(0);
        let range = pattern.GetCaretRange(&mut is_active).ok()?;
        if !is_active.as_bool() {
            return None;
        }
        point_from_text_range(&range)
    }
}

fn caret_from_text_pattern(elem: &IUIAutomationElement) -> Option<(i32, i32)> {
    // SAFETY: Queries `UIA_TextPatternId` and inspects the first selected range.
    unsafe {
        let pattern: IUIAutomationTextPattern =
            elem.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
        let selection = pattern.GetSelection().ok()?;
        if selection.Length().ok()? <= 0 {
            return None;
        }
        let range = selection.GetElement(0).ok()?;
        point_from_text_range(&range)
    }
}

fn point_from_text_range(range: &IUIAutomationTextRange) -> Option<(i32, i32)> {
    // SAFETY: UIA returns a 1D SAFEARRAY of `f64` quads `[left, top, width, height]`.
    unsafe {
        let raw_arr = range.GetBoundingRectangles().ok()?;
        let _guard = SafeArrayGuard(raw_arr);
        if raw_arr.is_null() {
            return None;
        }
        let lbound = SafeArrayGetLBound(raw_arr, 1).ok()?;
        let ubound = SafeArrayGetUBound(raw_arr, 1).ok()?;
        let span = i64::from(ubound) - i64::from(lbound) + 1;
        if !(4..=4096).contains(&span) {
            return None;
        }
        let count = span as usize;
        let mut data_ptr = ptr::null_mut();
        SafeArrayAccessData(raw_arr, &mut data_ptr).ok()?;
        let pt = if data_ptr.is_null() {
            None
        } else {
            let coords = std::slice::from_raw_parts(data_ptr.cast::<f64>(), count);
            extract_caret_bottom_left(coords)
        };
        let _ = SafeArrayUnaccessData(raw_arr);
        pt
    }
}

fn extract_caret_bottom_left(coords: &[f64]) -> Option<(i32, i32)> {
    if coords.len() < 4 {
        return None;
    }
    let [left, top, width, height] = [coords[0], coords[1], coords[2], coords[3]];
    if !left.is_finite()
        || !top.is_finite()
        || !width.is_finite()
        || !height.is_finite()
        || width < 0.0
        || height <= 0.0
    {
        return None;
    }
    Some((left.round() as i32, (top + height).round() as i32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_bottom_left_of_valid_caret_quad() {
        assert_eq!(
            extract_caret_bottom_left(&[120.4, 240.0, 0.0, 18.2]),
            Some((120, 258))
        );
        assert_eq!(
            extract_caret_bottom_left(&[12.0, 30.0, 8.0, 16.0, 99.0]),
            Some((12, 46))
        );
    }

    #[test]
    fn rejects_empty_or_degenerate_caret_quads() {
        assert_eq!(extract_caret_bottom_left(&[]), None);
        assert_eq!(extract_caret_bottom_left(&[10.0, 20.0, 5.0]), None);
        assert_eq!(extract_caret_bottom_left(&[0.0, 0.0, 0.0, 0.0]), None);
        assert_eq!(extract_caret_bottom_left(&[10.0, 20.0, -1.0, 16.0]), None);
        assert_eq!(extract_caret_bottom_left(&[f64::NAN, 20.0, 0.0, 16.0]), None);
    }
}
