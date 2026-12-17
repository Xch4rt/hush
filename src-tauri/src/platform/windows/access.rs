//! Focused-destination capture on Windows: foreground window, focused child
//! window, caret and password detection. Only identities (handles, process
//! image name) are read; titles and field contents are never read or stored.

use crate::core::delivery::TargetInfo;
use crate::core::placement::Rect;
use std::cell::RefCell;
use windows::core::{Interface, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, IUIAutomation2};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    GUITHREADINFO, GWL_STYLE,
};

const ES_PASSWORD: isize = 0x20;

/// Destination captured when a session starts (or re-read before writing).
#[derive(Clone)]
pub struct Target {
    pub info: TargetInfo,
    pub caret: Option<Rect>,
    pub window_frame: Option<Rect>,
}

/// Windows has no per-app permission for UI automation or synthetic input,
/// so the "accessibility" grant is always present. Elevation (UIPI) is
/// checked per destination instead, see [`target_elevated`].
pub fn is_trusted() -> bool {
    true
}

pub fn prompt_trust() -> bool {
    true
}

/// No system-wide secure input mode on Windows; password fields are
/// detected per element.
pub fn secure_input_active() -> bool {
    false
}

struct Process(HANDLE);
impl Drop for Process {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn open_process(pid: u32) -> Option<Process> {
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok().map(Process) }
}

fn image_path(pid: u32) -> Option<String> {
    let p = open_process(pid)?;
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe { QueryFullProcessImageNameW(p.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).ok()? };
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

fn token_elevated(process: HANDLE) -> Option<bool> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let token = Process(token);
        let mut elev = TOKEN_ELEVATION::default();
        let mut ret = 0u32;
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some(&mut elev as *mut _ as *mut _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret,
        )
        .ok()?;
        Some(elev.TokenIsElevated != 0)
    }
}

/// Whether `pid` runs elevated while Hush does not. Windows (UIPI) drops
/// synthetic input sent to such windows, so delivery must not be attempted.
/// Unknown (no access to the token, which itself suggests elevation) counts
/// as elevated.
pub fn target_elevated(pid: u32) -> bool {
    let ours = unsafe { token_elevated(GetCurrentProcess()) }.unwrap_or(false);
    if ours {
        return false;
    }
    match open_process(pid) {
        Some(p) => token_elevated(p.0).unwrap_or(true),
        None => true,
    }
}

fn class_name(hwnd: HWND) -> Option<String> {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
}

fn rect(r: RECT) -> Rect {
    Rect::new(r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64)
}

/// `(pid, process image name lowercased, display name)` of the foreground
/// window. The image name (e.g. `windowsterminal.exe`) plays the role of the
/// macOS bundle identifier.
pub fn frontmost() -> Option<(i32, String, String)> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    let path = image_path(pid).unwrap_or_default();
    let file = path.rsplit(['\\', '/']).next().unwrap_or_default().to_string();
    let name = file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(&file).to_string();
    Some((pid as i32, file.to_lowercase(), name))
}

thread_local! {
    static UIA: RefCell<Option<IUIAutomation>> = const { RefCell::new(None) };
}

/// Ask UI Automation whether the focused element is a password field.
/// Bounded by short timeouts so a hung destination cannot block Hush.
fn uia_focused_is_password() -> Option<bool> {
    UIA.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
                if let Ok(u2) = uia.cast::<IUIAutomation2>() {
                    let _ = u2.SetConnectionTimeout(300);
                    let _ = u2.SetTransactionTimeout(300);
                }
                *slot = Some(uia);
            }
        }
        let uia = slot.as_ref()?;
        let el = unsafe { uia.GetFocusedElement() }.ok()?;
        unsafe { el.CurrentIsPassword() }.ok().map(|b| b.as_bool())
    })
}

pub fn capture(_read_context: bool) -> Option<Target> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() {
        return None;
    }
    let (pid, bundle_id, app_name) = frontmost()?;
    let mut info = TargetInfo { pid, bundle_id, app_name, ..Default::default() };
    info.window = Some(hwnd.0 as usize as u64);

    let thread = unsafe { GetWindowThreadProcessId(hwnd, None) };
    let mut gui = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let mut caret = None;
    if unsafe { GetGUIThreadInfo(thread, &mut gui) }.is_ok() {
        let focus = gui.hwndFocus;
        if !focus.is_invalid() {
            info.element = Some(focus.0 as usize as u64);
            info.role = class_name(focus);
            let style = unsafe { GetWindowLongPtrW(focus, GWL_STYLE) };
            let edit = info.role.as_deref().is_some_and(|c| c.eq_ignore_ascii_case("Edit"));
            info.secure = edit && style & ES_PASSWORD != 0;
        }
        let r = gui.rcCaret;
        if !gui.hwndCaret.is_invalid() && r.bottom > r.top {
            let mut tl = POINT { x: r.left, y: r.top };
            if unsafe { ClientToScreen(gui.hwndCaret, &mut tl) }.as_bool() {
                caret = Some(Rect::new(tl.x as f64, tl.y as f64, ((r.right - r.left) as f64).max(2.0), (r.bottom - r.top) as f64));
            }
        }
    }
    // Browsers, Electron and UWP fields are not Win32 edits; ask UIA.
    if !info.secure && uia_focused_is_password() == Some(true) {
        info.secure = true;
    }
    // Direct insertion (UIA ValuePattern) is not implemented yet: always paste.
    info.ax_writable = false;

    let mut wr = RECT::default();
    let window_frame = unsafe { GetWindowRect(hwnd, &mut wr) }.is_ok().then(|| rect(wr));
    Some(Target { info, caret, window_frame })
}
