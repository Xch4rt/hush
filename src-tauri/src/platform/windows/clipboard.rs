//! Clipboard-based insertion with restoration, and synthetic keystrokes.
//!
//! 1. Snapshot every memory-backed clipboard format.
//! 2. Write the text plus the formats that keep it out of Windows clipboard
//!    history, cloud clipboard and clipboard monitors.
//! 3. Send Ctrl+V with `SendInput`.
//! 4. Restore the snapshot later, only if nobody changed the clipboard.

use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, VkKeyScanW, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RETURN, VK_RWIN, VK_SHIFT,
};

pub struct Snapshot {
    formats: Vec<(u32, Vec<u8>)>,
}

/// Formats whose handle is not an HGLOBAL (GDI objects) or that Windows
/// synthesises from others. Skipped in snapshots.
fn restorable(format: u32) -> bool {
    // CF_BITMAP 2, CF_METAFILEPICT 3, CF_PALETTE 9, CF_ENHMETAFILE 14,
    // CF_OWNERDISPLAY 0x80, CF_DSPBITMAP 0x82, CF_DSPMETAFILEPICT 0x83,
    // CF_DSPENHMETAFILE 0x8E; synthesised from others: CF_TEXT 1,
    // CF_OEMTEXT 7, CF_DIBV5 17.
    !matches!(format, 1 | 2 | 3 | 7 | 9 | 14 | 17 | 0x80 | 0x82 | 0x83 | 0x8E)
}

/// RAII clipboard opener with a few retries: another process may hold it.
struct Open;
impl Open {
    fn new() -> Option<Self> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Some(Open);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        log::warn!("clipboard busy");
        None
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn read_global(h: HANDLE) -> Option<Vec<u8>> {
    let g = HGLOBAL(h.0);
    unsafe {
        let size = GlobalSize(g);
        let ptr = GlobalLock(g) as *const u8;
        if ptr.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(ptr, size).to_vec();
        let _ = GlobalUnlock(g);
        Some(bytes)
    }
}

fn set_bytes(format: u32, bytes: &[u8]) -> bool {
    unsafe {
        let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else {
            return false;
        };
        let ptr = GlobalLock(g) as *mut u8;
        if ptr.is_null() {
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        let _ = GlobalUnlock(g);
        // On success the system owns the memory.
        SetClipboardData(format, Some(HANDLE(g.0))).is_ok()
    }
}

pub fn snapshot() -> Snapshot {
    let mut formats = Vec::new();
    if let Some(_open) = Open::new() {
        let mut f = 0u32;
        loop {
            f = unsafe { EnumClipboardFormats(f) };
            if f == 0 {
                break;
            }
            if !restorable(f) {
                continue;
            }
            if let Ok(h) = unsafe { GetClipboardData(f) } {
                if let Some(bytes) = read_global(h) {
                    formats.push((f, bytes));
                }
            }
        }
    }
    Snapshot { formats }
}

/// Put `text` on the clipboard. When `transient`, also mark it so Windows
/// clipboard history, cloud sync and well-behaved monitors ignore it.
/// Returns the clipboard sequence number after the write.
pub fn write_text(text: &str, transient: bool) -> Option<u32> {
    let _open = Open::new()?;
    unsafe { EmptyClipboard().ok()? };
    let mut utf16: Vec<u16> = text.encode_utf16().collect();
    utf16.push(0);
    let bytes: Vec<u8> = utf16.iter().flat_map(|u| u.to_le_bytes()).collect();
    if !set_bytes(CF_UNICODETEXT.0 as u32, &bytes) {
        return None;
    }
    if transient {
        let zero = 0u32.to_le_bytes();
        unsafe {
            let exclude = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
            let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
            let cloud = RegisterClipboardFormatW(w!("CanUploadToCloudClipboard"));
            set_bytes(exclude, &[0]);
            set_bytes(history, &zero);
            set_bytes(cloud, &zero);
        }
    }
    drop(_open);
    Some(sequence())
}

pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// Restore a snapshot if the clipboard still holds what we wrote.
pub fn restore(snap: Snapshot, ours: u32) -> bool {
    if sequence() != ours {
        log::info!("clipboard changed by someone else; not restoring");
        return false;
    }
    let Some(_open) = Open::new() else {
        return false;
    };
    if unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    let mut ok = true;
    for (f, bytes) in &snap.formats {
        ok &= set_bytes(*f, bytes);
    }
    ok
}

fn down(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000 != 0 }
}

/// Wait (bounded) until the user released the shortcut's modifiers so the
/// synthetic keystroke is not combined with them.
pub fn wait_modifiers_released(max: Duration) {
    let t = Instant::now();
    while t.elapsed() < max {
        if ![VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(down) {
            return;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) -> bool {
    let n = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    n as usize == inputs.len()
}

/// Virtual key that types `ch` in the current layout (Ctrl+V must follow
/// AZERTY, Dvorak, etc.). Falls back to the ANSI key.
fn vk_for(ch: char, fallback: u16) -> VIRTUAL_KEY {
    let r = unsafe { VkKeyScanW(ch as u16) };
    if r == -1 {
        VIRTUAL_KEY(fallback)
    } else {
        VIRTUAL_KEY((r as u16) & 0xFF)
    }
}

pub fn post_paste() -> bool {
    let v = vk_for('v', 0x56);
    send(&[key(VK_CONTROL, false), key(v, false), key(v, true), key(VK_CONTROL, true)])
}

pub fn post_return() -> bool {
    send(&[key(VK_RETURN, false), key(VK_RETURN, true)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gdi_and_synthesised_formats_are_skipped() {
        assert!(restorable(CF_UNICODETEXT.0 as u32));
        assert!(restorable(8)); // CF_DIB
        assert!(!restorable(2)); // CF_BITMAP
        assert!(!restorable(1)); // CF_TEXT (synthesised)
    }
}
