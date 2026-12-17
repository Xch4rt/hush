//! Minimal bindings to stable C APIs: CoreFoundation, Accessibility (HIServices),
//! CoreGraphics events, Carbon secure input and Text Input Sources.
#![allow(non_upper_case_globals, non_camel_case_types, dead_code)]

use std::ffi::c_void;

pub type CFTypeRef = *const c_void;
pub type CFStringRef = *const c_void;
pub type CFDictionaryRef = *const c_void;
pub type CFDataRef = *const c_void;
pub type CFIndex = isize;
pub type CFTypeID = usize;
pub type Boolean = u8;
pub type AXUIElementRef = *const c_void;
pub type AXValueRef = *const c_void;
pub type AXError = i32;
pub type CGEventRef = *mut c_void;
pub type CGEventSourceRef = *mut c_void;
pub type CGEventFlags = u64;
pub type CGKeyCode = u16;
pub type pid_t = i32;

pub const kAXErrorSuccess: AXError = 0;
pub const kAXErrorNoValue: AXError = -25212;
pub const kCFStringEncodingUTF8: u32 = 0x0800_0100;

// AXValueType
pub const kAXValueCGPointType: u32 = 1;
pub const kAXValueCGSizeType: u32 = 2;
pub const kAXValueCGRectType: u32 = 3;
pub const kAXValueCFRangeType: u32 = 4;

pub const kCGEventSourceStateCombinedSessionState: i32 = 0;
pub const kCGEventSourceStateHIDSystemState: i32 = 1;
pub const kCGHIDEventTap: u32 = 0;
pub const kCGSessionEventTap: u32 = 1;

pub const kCGEventFlagMaskShift: u64 = 0x0002_0000;
pub const kCGEventFlagMaskControl: u64 = 0x0004_0000;
pub const kCGEventFlagMaskAlternate: u64 = 0x0008_0000;
pub const kCGEventFlagMaskCommand: u64 = 0x0010_0000;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct CGSize {
    pub width: f64,
    pub height: f64,
}
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct CGRect {
    pub origin: CGPoint,
    pub size: CGSize,
}
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct CFRange {
    pub location: CFIndex,
    pub length: CFIndex,
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    pub static kCFBooleanTrue: CFTypeRef;
    pub static kCFBooleanFalse: CFTypeRef;
    pub static kCFTypeDictionaryKeyCallBacks: c_void;
    pub static kCFTypeDictionaryValueCallBacks: c_void;
    pub fn CFRelease(cf: CFTypeRef);
    pub fn CFRetain(cf: CFTypeRef) -> CFTypeRef;
    pub fn CFEqual(a: CFTypeRef, b: CFTypeRef) -> Boolean;
    pub fn CFHash(cf: CFTypeRef) -> usize;
    pub fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
    pub fn CFStringGetTypeID() -> CFTypeID;
    pub fn CFBooleanGetTypeID() -> CFTypeID;
    pub fn CFBooleanGetValue(b: CFTypeRef) -> Boolean;
    pub fn CFStringCreateWithBytes(
        alloc: *const c_void,
        bytes: *const u8,
        len: CFIndex,
        encoding: u32,
        external: Boolean,
    ) -> CFStringRef;
    pub fn CFStringGetLength(s: CFStringRef) -> CFIndex;
    pub fn CFStringGetBytes(
        s: CFStringRef,
        range: CFRange,
        encoding: u32,
        loss_byte: u8,
        external: Boolean,
        buffer: *mut u8,
        max_len: CFIndex,
        used: *mut CFIndex,
    ) -> CFIndex;
    pub fn CFDictionaryCreate(
        alloc: *const c_void,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        n: CFIndex,
        key_cb: *const c_void,
        value_cb: *const c_void,
    ) -> CFDictionaryRef;
    pub fn CFDataGetBytePtr(d: CFDataRef) -> *const u8;
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    pub static kAXTrustedCheckOptionPrompt: CFStringRef;
    pub fn AXIsProcessTrusted() -> Boolean;
    pub fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> Boolean;
    pub fn AXUIElementCreateApplication(pid: pid_t) -> AXUIElementRef;
    pub fn AXUIElementCreateSystemWide() -> AXUIElementRef;
    pub fn AXUIElementCopyAttributeValue(el: AXUIElementRef, attr: CFStringRef, value: *mut CFTypeRef) -> AXError;
    pub fn AXUIElementSetAttributeValue(el: AXUIElementRef, attr: CFStringRef, value: CFTypeRef) -> AXError;
    pub fn AXUIElementIsAttributeSettable(el: AXUIElementRef, attr: CFStringRef, settable: *mut Boolean) -> AXError;
    pub fn AXUIElementCopyParameterizedAttributeValue(
        el: AXUIElementRef,
        attr: CFStringRef,
        param: CFTypeRef,
        value: *mut CFTypeRef,
    ) -> AXError;
    pub fn AXUIElementSetMessagingTimeout(el: AXUIElementRef, seconds: f32) -> AXError;
    pub fn AXUIElementGetPid(el: AXUIElementRef, pid: *mut pid_t) -> AXError;
    pub fn AXValueGetValue(v: AXValueRef, ty: u32, out: *mut c_void) -> Boolean;
    pub fn AXValueCreate(ty: u32, value: *const c_void) -> AXValueRef;

    pub fn CGEventSourceCreate(state: i32) -> CGEventSourceRef;
    pub fn CGEventCreateKeyboardEvent(src: CGEventSourceRef, key: CGKeyCode, down: bool) -> CGEventRef;
    pub fn CGEventSetFlags(ev: CGEventRef, flags: CGEventFlags);
    pub fn CGEventPost(tap: u32, ev: CGEventRef);
    pub fn CGEventSourceFlagsState(state: i32) -> CGEventFlags;
    pub fn CGEventSourceSetLocalEventsSuppressionInterval(src: CGEventSourceRef, seconds: f64);
}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    pub fn IsSecureEventInputEnabled() -> Boolean;
    pub static kTISPropertyUnicodeKeyLayoutData: CFStringRef;
    pub fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> CFTypeRef;
    pub fn TISGetInputSourceProperty(src: CFTypeRef, key: CFStringRef) -> CFTypeRef;
    pub fn LMGetKbdType() -> u8;
    pub fn UCKeyTranslate(
        layout: *const c_void,
        key_code: u16,
        key_action: u16,
        modifier_state: u32,
        keyboard_type: u32,
        options: u32,
        dead_key_state: *mut u32,
        max_len: usize,
        actual_len: *mut usize,
        unicode: *mut u16,
    ) -> i32;
}

/// Owned CoreFoundation reference, released on drop.
pub struct CfOwned(pub CFTypeRef);

// SAFETY: CF/AX objects are immutable references-counted handles; the AX API
// is documented as callable from any thread.
unsafe impl Send for CfOwned {}
unsafe impl Sync for CfOwned {}

impl CfOwned {
    /// Wrap a +1 reference (from a Create/Copy function).
    pub fn new(r: CFTypeRef) -> Option<Self> {
        (!r.is_null()).then_some(Self(r))
    }
    pub fn as_ptr(&self) -> CFTypeRef {
        self.0
    }
    pub fn retain(r: CFTypeRef) -> Option<Self> {
        if r.is_null() {
            None
        } else {
            unsafe { CFRetain(r) };
            Some(Self(r))
        }
    }
}

impl Clone for CfOwned {
    fn clone(&self) -> Self {
        unsafe { CFRetain(self.0) };
        Self(self.0)
    }
}

impl Drop for CfOwned {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

pub fn cfstr(s: &str) -> CfOwned {
    let r = unsafe {
        CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as CFIndex, kCFStringEncodingUTF8, 0)
    };
    CfOwned::new(r).expect("CFString")
}

pub fn string_from_cf(s: CFTypeRef) -> Option<String> {
    unsafe {
        if s.is_null() || CFGetTypeID(s) != CFStringGetTypeID() {
            return None;
        }
        let len = CFStringGetLength(s);
        let range = CFRange { location: 0, length: len };
        let mut needed: CFIndex = 0;
        CFStringGetBytes(s, range, kCFStringEncodingUTF8, 0, 0, std::ptr::null_mut(), 0, &mut needed);
        let mut buf = vec![0u8; needed as usize];
        CFStringGetBytes(s, range, kCFStringEncodingUTF8, 0, 0, buf.as_mut_ptr(), needed, &mut needed);
        String::from_utf8(buf).ok()
    }
}
