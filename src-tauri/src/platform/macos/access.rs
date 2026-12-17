//! Accessibility: focused-destination capture, verification and direct
//! insertion. Only identities, roles and the few characters before the caret
//! are read; titles and field contents are never stored or logged.

use super::ffi::*;
use crate::core::delivery::TargetInfo;
use crate::core::placement::Rect;
use crate::core::text::contains_normalized;
use objc2_app_kit::NSWorkspace;
use std::ffi::c_void;

#[derive(Clone)]
pub struct Ax(CfOwned);

impl Ax {
    fn attr(&self, name: &str) -> Option<CfOwned> {
        let key = cfstr(name);
        let mut out: CFTypeRef = std::ptr::null();
        let err = unsafe { AXUIElementCopyAttributeValue(self.0.as_ptr(), key.as_ptr(), &mut out) };
        if err == kAXErrorSuccess {
            CfOwned::new(out)
        } else {
            None
        }
    }
    pub fn string(&self, name: &str) -> Option<String> {
        self.attr(name).and_then(|v| string_from_cf(v.as_ptr()))
    }
    pub fn element(&self, name: &str) -> Option<Ax> {
        self.attr(name).map(Ax)
    }
    pub fn settable(&self, name: &str) -> bool {
        let key = cfstr(name);
        let mut b: Boolean = 0;
        let err = unsafe { AXUIElementIsAttributeSettable(self.0.as_ptr(), key.as_ptr(), &mut b) };
        err == kAXErrorSuccess && b != 0
    }
    fn set(&self, name: &str, value: CFTypeRef) -> AXError {
        let key = cfstr(name);
        unsafe { AXUIElementSetAttributeValue(self.0.as_ptr(), key.as_ptr(), value) }
    }
    fn value_of<T: Default>(&self, name: &str, ty: u32) -> Option<T> {
        let v = self.attr(name)?;
        let mut out = T::default();
        let ok = unsafe { AXValueGetValue(v.as_ptr(), ty, &mut out as *mut T as *mut c_void) };
        (ok != 0).then_some(out)
    }
    pub fn selected_range(&self) -> Option<CFRange> {
        self.value_of::<CFRange>("AXSelectedTextRange", kAXValueCFRangeType)
    }
    pub fn frame(&self) -> Option<Rect> {
        let p = self.value_of::<CGPoint>("AXPosition", kAXValueCGPointType)?;
        let s = self.value_of::<CGSize>("AXSize", kAXValueCGSizeType)?;
        Some(Rect::new(p.x, p.y, s.width, s.height))
    }
    fn parameterized(&self, name: &str, range: CFRange) -> Option<CfOwned> {
        let key = cfstr(name);
        let param = CfOwned::new(unsafe { AXValueCreate(kAXValueCFRangeType, &range as *const _ as *const c_void) })?;
        let mut out: CFTypeRef = std::ptr::null();
        let err = unsafe {
            AXUIElementCopyParameterizedAttributeValue(self.0.as_ptr(), key.as_ptr(), param.as_ptr(), &mut out)
        };
        (err == kAXErrorSuccess).then(|| CfOwned::new(out)).flatten()
    }
    pub fn bounds_for_range(&self, range: CFRange) -> Option<Rect> {
        let v = self.parameterized("AXBoundsForRange", range)?;
        let mut r = CGRect::default();
        let ok = unsafe { AXValueGetValue(v.as_ptr(), kAXValueCGRectType, &mut r as *mut _ as *mut c_void) };
        (ok != 0 && r.size.height > 0.0).then(|| Rect::new(r.origin.x, r.origin.y, r.size.width.max(2.0), r.size.height))
    }
    pub fn string_for_range(&self, range: CFRange) -> Option<String> {
        self.parameterized("AXStringForRange", range).and_then(|v| string_from_cf(v.as_ptr()))
    }
    pub fn token(&self) -> u64 {
        unsafe { CFHash(self.0.as_ptr()) as u64 }
    }
    pub fn same(&self, other: &Ax) -> bool {
        unsafe { CFEqual(self.0.as_ptr(), other.0.as_ptr()) != 0 }
    }
}

pub fn is_trusted() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Ask macOS to show the Accessibility prompt (only once per launch).
pub fn prompt_trust() -> bool {
    unsafe {
        let keys = [kAXTrustedCheckOptionPrompt];
        let values = [kCFBooleanTrue];
        let dict = CFDictionaryCreate(
            std::ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            1,
            &kCFTypeDictionaryKeyCallBacks as *const _ as *const c_void,
            &kCFTypeDictionaryValueCallBacks as *const _ as *const c_void,
        );
        let r = AXIsProcessTrustedWithOptions(dict);
        if !dict.is_null() {
            CFRelease(dict);
        }
        r != 0
    }
}

pub fn secure_input_active() -> bool {
    unsafe { IsSecureEventInputEnabled() != 0 }
}

/// Destination captured when a session starts (or re-read before writing).
#[derive(Clone)]
pub struct Target {
    pub info: TargetInfo,
    pub element: Option<Ax>,
    pub window: Option<Ax>,
    pub caret: Option<Rect>,
    pub window_frame: Option<Rect>,
}

const TEXT_ROLES: &[&str] = &["AXTextField", "AXTextArea", "AXComboBox", "AXSearchField"];

pub fn frontmost() -> Option<(i32, String, String)> {
    let ws = NSWorkspace::sharedWorkspace();
    let app = ws.frontmostApplication()?;
    let pid = app.processIdentifier();
    let bundle = app.bundleIdentifier().map(|s| s.to_string()).unwrap_or_default();
    let name = app.localizedName().map(|s| s.to_string()).unwrap_or_default();
    Some((pid, bundle, name))
}

pub fn capture(read_context: bool) -> Option<Target> {
    let (pid, bundle_id, app_name) = frontmost()?;
    let mut info = TargetInfo { pid, bundle_id, app_name, ..Default::default() };
    if !is_trusted() {
        return Some(Target { info, element: None, window: None, caret: None, window_frame: None });
    }
    let app = Ax(CfOwned::new(unsafe { AXUIElementCreateApplication(pid) })?);
    unsafe { AXUIElementSetMessagingTimeout(app.0.as_ptr(), 0.25) };
    let mut element = app.element("AXFocusedUIElement");
    if element.is_none() {
        // Chromium/Electron build their tree lazily.
        let _ = app.set("AXManualAccessibility", unsafe { kCFBooleanTrue });
        element = app.element("AXFocusedUIElement");
    }
    let window = app.element("AXFocusedWindow").or_else(|| element.as_ref().and_then(|e| e.element("AXWindow")));
    info.window = window.as_ref().map(Ax::token);
    info.element = element.as_ref().map(Ax::token);
    let mut caret = None;
    if let Some(el) = &element {
        let role = el.string("AXRole");
        let subrole = el.string("AXSubrole");
        info.secure = subrole.as_deref() == Some("AXSecureTextField") || role.as_deref() == Some("AXSecureTextField");
        let is_text = role.as_deref().is_some_and(|r| TEXT_ROLES.contains(&r));
        info.ax_writable = is_text && el.settable("AXSelectedText") && el.string("AXValue").is_some();
        info.role = role;
        if let Some(range) = el.selected_range() {
            caret = el.bounds_for_range(CFRange { location: range.location, length: range.length.max(0) });
            if read_context && is_text && !info.secure && !info.is_terminal() {
                let start = (range.location - 40).max(0);
                info.text_before =
                    el.string_for_range(CFRange { location: start, length: range.location - start });
            }
        }
    }
    let window_frame = window.as_ref().and_then(Ax::frame);
    Some(Target { info, element, window, caret, window_frame })
}

#[derive(Debug, PartialEq, Eq)]
pub enum AxInsert {
    /// Value read back contains the text where expected.
    Verified,
    /// The write had no visible effect; nothing changed, safe to fall back.
    NoEffect,
    /// Something changed but not as expected: do not retry automatically.
    Ambiguous,
}

pub fn insert(el: &Ax, text: &str) -> AxInsert {
    let before = el.string("AXValue");
    let value = cfstr(text);
    let err = el.set("AXSelectedText", value.as_ptr());
    let after = el.string("AXValue");
    classify(before.as_deref(), after.as_deref(), text, err == kAXErrorSuccess)
}

fn occurrences(hay: &str, needle: &str) -> usize {
    let n = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let needle = n(needle);
    if needle.is_empty() {
        return 0;
    }
    n(hay).matches(&needle).count()
}

/// Decide what an AX write did from the field value before and after.
pub fn classify(before: Option<&str>, after: Option<&str>, text: &str, write_ok: bool) -> AxInsert {
    match (before, after) {
        (Some(b), Some(a)) if a == b => AxInsert::NoEffect,
        (Some(b), Some(a)) if occurrences(a, text) > occurrences(b, text) => AxInsert::Verified,
        (None, Some(a)) if write_ok && contains_normalized(a, text) => AxInsert::Verified,
        (_, None) if !write_ok => AxInsert::NoEffect,
        _ => AxInsert::Ambiguous,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_ax_writes() {
        assert_eq!(classify(Some("a"), Some("a"), "x", true), AxInsert::NoEffect);
        assert_eq!(classify(Some("En B, "), Some("En B, revisá"), "revisá", true), AxInsert::Verified);
        // Text already present once: a second copy is required.
        assert_eq!(classify(Some("hola"), Some("hola hola"), "hola", true), AxInsert::Verified);
        assert_eq!(classify(Some("hola"), Some("ho"), "hola", true), AxInsert::Ambiguous);
        assert_eq!(classify(None, None, "x", false), AxInsert::NoEffect);
    }
}
