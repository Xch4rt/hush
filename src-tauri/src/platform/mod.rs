//! Platform facade. The controller only talks to this module; each OS has
//! its own adapter behind `cfg`. Windows is planned (see docs/roadmap.md)
//! and currently compiles to explicit "unsupported" stubs.

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "macos")]
pub use macos::{
    access::{capture as capture_target, frontmost, is_trusted as ax_trusted, prompt_trust as prompt_ax, Target},
    deliver::{copy as copy_text, deliver, MainRunner, Request},
    panel,
    system::{
        launch_at_login_enabled, microphone_status, observe_interruptions, open_privacy_pane, reduce_transparency,
        request_microphone, set_launch_at_login, Permission,
    },
};

#[cfg(not(target_os = "macos"))]
mod unsupported;
#[cfg(not(target_os = "macos"))]
pub use unsupported::*;
