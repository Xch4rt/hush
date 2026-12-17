//! Permissions, power/lock notifications and launch at login.

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceScreensDidSleepNotification, NSWorkspaceSessionDidResignActiveNotification,
    NSWorkspaceWillSleepNotification,
};
use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSString};
use serde::Serialize;
use std::ptr::NonNull;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    Granted,
    Denied,
    NotDetermined,
    Restricted,
}

pub fn microphone_status() -> Permission {
    use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
    let Some(media) = (unsafe { AVMediaTypeAudio }) else {
        return Permission::Restricted;
    };
    let s = unsafe { AVCaptureDevice::authorizationStatusForMediaType(media) };
    match s {
        AVAuthorizationStatus::Authorized => Permission::Granted,
        AVAuthorizationStatus::Denied => Permission::Denied,
        AVAuthorizationStatus::Restricted => Permission::Restricted,
        _ => Permission::NotDetermined,
    }
}

/// Show the system microphone prompt; `done` runs on an arbitrary queue.
pub fn request_microphone(done: impl Fn(bool) + Send + 'static) {
    use objc2_av_foundation::{AVCaptureDevice, AVMediaTypeAudio};
    let Some(media) = (unsafe { AVMediaTypeAudio }) else {
        done(false);
        return;
    };
    let block = RcBlock::new(move |granted: Bool| done(granted.as_bool()));
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(media, &block) };
}

/// Open the relevant System Settings privacy pane.
pub fn open_privacy_pane(which: &str) {
    let anchor = match which {
        "microphone" => "Privacy_Microphone",
        "accessibility" => "Privacy_Accessibility",
        _ => "Privacy",
    };
    let url = format!("x-apple.systempreferences:com.apple.preference.security?{anchor}");
    let _ = std::process::Command::new("/usr/bin/open").arg(url).status();
}

/// Call `on_interrupt` when the Mac sleeps, the screen sleeps or locks, or
/// the user session is switched. Observers live for the whole process.
pub fn observe_interruptions(on_interrupt: impl Fn(&'static str) + Send + Sync + 'static) {
    let cb = std::sync::Arc::new(on_interrupt);
    let ws_center = NSWorkspace::sharedWorkspace().notificationCenter();
    let names: [(&'static str, &NSString); 3] = unsafe {
        [
            ("sleep", NSWorkspaceWillSleepNotification),
            ("screens-sleep", NSWorkspaceScreensDidSleepNotification),
            ("session-resign", NSWorkspaceSessionDidResignActiveNotification),
        ]
    };
    for (label, name) in names {
        let cb = cb.clone();
        let block = RcBlock::new(move |_n: NonNull<NSNotification>| cb(label));
        let token = unsafe { ws_center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block) };
        std::mem::forget(token);
    }
    let dist = NSDistributedNotificationCenter::defaultCenter();
    let cb2 = cb.clone();
    let block = RcBlock::new(move |_n: NonNull<NSNotification>| cb2("screen-locked"));
    let name = NSString::from_str("com.apple.screenIsLocked");
    let token = unsafe { dist.addObserverForName_object_queue_usingBlock(Some(&name), None, None, &block) };
    std::mem::forget(token);
}

pub fn set_launch_at_login(enabled: bool) -> Result<(), String> {
    use objc2_service_management::SMAppService;
    let svc = unsafe { SMAppService::mainAppService() };
    let r = unsafe {
        if enabled {
            svc.registerAndReturnError()
        } else {
            svc.unregisterAndReturnError()
        }
    };
    r.map_err(|e| e.localizedDescription().to_string())
}

pub fn launch_at_login_enabled() -> bool {
    use objc2_service_management::{SMAppService, SMAppServiceStatus};
    let svc = unsafe { SMAppService::mainAppService() };
    unsafe { svc.status() == SMAppServiceStatus::Enabled }
}

/// The user asked macOS to reduce transparency.
pub fn reduce_transparency() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
}
