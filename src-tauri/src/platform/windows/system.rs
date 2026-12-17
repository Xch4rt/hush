//! Permissions, power/lock notifications and launch at login on Windows.

use serde::Serialize;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, RegisterClassW, TranslateMessage, MSG,
    PBT_APMSUSPEND, WINDOW_EX_STYLE, WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WNDCLASSW, WS_OVERLAPPED,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    Granted,
    Denied,
    NotDetermined,
    Restricted,
}

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_VALUE: PCWSTR = w!("Hush");
const MIC_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

fn reg_string(key: &str, value: &str) -> Option<String> {
    let key = HSTRING::from(key);
    let value = HSTRING::from(value);
    let mut buf = [0u16; 512];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            &value,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    if r.is_err() {
        return None;
    }
    let n = (len as usize / 2).saturating_sub(1);
    Some(String::from_utf16_lossy(&buf[..n]))
}

fn reg_dword(key: &str, value: &str) -> Option<u32> {
    let key = HSTRING::from(key);
    let value = HSTRING::from(value);
    let mut out = 0u32;
    let mut len = 4u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &key, &value, RRF_RT_REG_DWORD, None, Some((&mut out as *mut u32).cast()), Some(&mut len))
    };
    r.is_ok().then_some(out)
}

/// Windows privacy settings: the global microphone switch and the one for
/// desktop (unpackaged) apps. Either set to "Deny" blocks capture.
pub fn microphone_status() -> Permission {
    let global = reg_string(MIC_KEY, "Value");
    let desktop = reg_string(&format!(r"{MIC_KEY}\NonPackaged"), "Value");
    if [global, desktop].iter().flatten().any(|v| v.eq_ignore_ascii_case("Deny")) {
        Permission::Denied
    } else {
        Permission::Granted
    }
}

/// Windows shows no per-app prompt for desktop apps; report the setting.
pub fn request_microphone(done: impl Fn(bool) + Send + 'static) {
    done(microphone_status() == Permission::Granted)
}

pub fn open_privacy_pane(which: &str) {
    let uri = match which {
        "microphone" => "ms-settings:privacy-microphone",
        _ => "ms-settings:privacy",
    };
    let _ = std::process::Command::new("explorer.exe").arg(uri).status();
}

type InterruptFn = Box<dyn Fn(&'static str) + Send + Sync>;
static ON_INTERRUPT: std::sync::OnceLock<InterruptFn> = std::sync::OnceLock::new();

const WTS_SESSION_LOCK: usize = 0x7;
const WTS_CONSOLE_DISCONNECT: usize = 0x2;
const WTS_REMOTE_DISCONNECT: usize = 0x4;

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let label = match (msg, wparam.0) {
        (WM_POWERBROADCAST, w) if w == PBT_APMSUSPEND as usize => Some("sleep"),
        (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK) => Some("screen-locked"),
        (WM_WTSSESSION_CHANGE, WTS_CONSOLE_DISCONNECT | WTS_REMOTE_DISCONNECT) => Some("session-resign"),
        _ => None,
    };
    if let (Some(label), Some(cb)) = (label, ON_INTERRUPT.get()) {
        cb(label);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Call `on_interrupt` when the PC sleeps, the session locks or the user
/// session is disconnected. A hidden top-level window on its own thread
/// receives the notifications (message-only windows do not get
/// WM_POWERBROADCAST).
pub fn observe_interruptions(on_interrupt: impl Fn(&'static str) + Send + Sync + 'static) {
    if ON_INTERRUPT.set(Box::new(on_interrupt)).is_err() {
        return;
    }
    std::thread::Builder::new()
        .name("hush-power".into())
        .spawn(|| unsafe {
            let Ok(module) = GetModuleHandleW(None) else {
                return;
            };
            let class = w!("HushPowerWatcher");
            let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module.into(), lpszClassName: class, ..Default::default() };
            RegisterClassW(&wc);
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("Hush"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module.into()),
                None,
            ) else {
                log::error!("power watcher window not created");
                return;
            };
            if let Err(e) = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) {
                log::warn!("session notifications unavailable: {e}");
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        })
        .ok();
}

pub fn set_launch_at_login(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cmd = format!("\"{}\"", exe.display());
        let mut data: Vec<u16> = cmd.encode_utf16().collect();
        data.push(0);
        let r = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                RUN_VALUE,
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                (data.len() * 2) as u32,
            )
        };
        r.ok().map_err(|e| e.to_string())
    } else {
        let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE) };
        // Already absent is fine (ERROR_FILE_NOT_FOUND = 2).
        if r.is_ok() || r.0 == 2 {
            Ok(())
        } else {
            Err(r.to_hresult().message())
        }
    }
}

pub fn launch_at_login_enabled() -> bool {
    reg_string(r"Software\Microsoft\Windows\CurrentVersion\Run", "Hush").is_some()
}

/// The user turned off "Transparency effects" in Personalization.
pub fn reduce_transparency() -> bool {
    reg_dword(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency") == Some(0)
}
