//! Delivery policy: given the destination captured at start and the one
//! focused now, decide whether and how text may be written. Pure, so every
//! safety rule is unit-tested; platform adapters only execute the plan.

use super::session::ErrorKind;

/// Bundle identifiers (macOS) and lowercased process image names (Windows)
/// of terminal emulators. In a terminal Hush cannot tell an agent prompt
/// from a shell, so it never sends Return there.
pub const TERMINAL_BUNDLES: &[&str] = &[
    "com.apple.Terminal",
    "com.googlecode.iterm2",
    "dev.warp.Warp-Stable",
    "dev.warp.Warp",
    "net.kovidgoyal.kitty",
    "com.mitchellh.ghostty",
    "io.alacritty",
    "org.alacritty",
    "com.github.wez.wezterm",
    "co.zeit.hyper",
    "com.raphaelamorim.rio",
    "org.tabby",
    // Windows
    "windowsterminal.exe",
    "openconsole.exe",
    "conhost.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "wezterm-gui.exe",
    "alacritty.exe",
    "warp.exe",
    "tabby.exe",
    "hyper.exe",
    "mintty.exe",
    "rio.exe",
];

pub fn is_terminal_bundle(bundle: &str) -> bool {
    TERMINAL_BUNDLES.contains(&bundle)
}

/// What the platform could learn about the focused destination. Opaque ids
/// are compared for identity only; titles and contents are never stored.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TargetInfo {
    pub pid: i32,
    pub bundle_id: String,
    pub app_name: String,
    /// Identity token of the focused window (if readable).
    pub window: Option<u64>,
    /// Identity token of the focused element (if readable).
    pub element: Option<u64>,
    pub role: Option<String>,
    pub secure: bool,
    /// The element accepts `AXSelectedText` writes and exposes its value.
    pub ax_writable: bool,
    /// Text immediately before the caret, when readable.
    pub text_before: Option<String>,
}

impl TargetInfo {
    pub fn is_terminal(&self) -> bool {
        is_terminal_bundle(&self.bundle_id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Write through the accessibility API and read the value back.
    AxInsert,
    /// Temporary clipboard + simulated ⌘V, clipboard restored afterwards.
    Paste,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sanitize {
    Terminal,
    General,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub method: Method,
    pub sanitize: Sanitize,
    pub send: bool,
    /// The send was requested but is not allowed for this destination.
    pub send_refused: bool,
}

#[derive(Debug, Clone)]
pub struct PolicyInput<'a> {
    pub own_pid: i32,
    pub ax_trusted: bool,
    pub initial: Option<&'a TargetInfo>,
    pub current: Option<&'a TargetInfo>,
    /// The user explicitly confirmed the current destination (retry).
    pub confirmed: bool,
    pub send_requested: bool,
    /// Bundles the user has authorised for "finish and send".
    pub send_allowed: &'a [String],
    /// System-wide secure keyboard entry is on (password prompt somewhere).
    pub secure_input_active: bool,
}

pub fn plan(input: &PolicyInput) -> Result<Plan, ErrorKind> {
    if !input.ax_trusted {
        return Err(ErrorKind::AccessibilityMissing);
    }
    let current = input.current.ok_or(ErrorKind::TargetUnknown)?;
    if current.pid == input.own_pid || current.pid <= 0 {
        return Err(ErrorKind::TargetUnknown);
    }
    if current.secure || input.secure_input_active {
        return Err(ErrorKind::SecureField);
    }
    if !input.confirmed {
        let initial = input.initial.ok_or(ErrorKind::TargetUnknown)?;
        if initial.secure {
            return Err(ErrorKind::SecureField);
        }
        if initial.pid != current.pid || initial.bundle_id != current.bundle_id {
            return Err(ErrorKind::TargetChanged);
        }
        // We need at least one stable identity besides the process.
        if initial.window.is_none() && initial.element.is_none() {
            return Err(ErrorKind::TargetUnknown);
        }
        if initial.window != current.window {
            return Err(ErrorKind::TargetChanged);
        }
        if initial.element.is_some() && initial.element != current.element {
            return Err(ErrorKind::TargetChanged);
        }
    }

    let terminal = current.is_terminal();
    let authorised = input.send_allowed.iter().any(|b| b == &current.bundle_id);
    let send = input.send_requested && !terminal && authorised && !input.confirmed;
    Ok(Plan {
        method: if current.ax_writable && !terminal { Method::AxInsert } else { Method::Paste },
        sanitize: if terminal { Sanitize::Terminal } else { Sanitize::General },
        send,
        send_refused: input.send_requested && !send,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(bundle: &str) -> TargetInfo {
        TargetInfo {
            pid: 42,
            bundle_id: bundle.into(),
            app_name: "App".into(),
            window: Some(1),
            element: Some(7),
            role: Some("AXTextArea".into()),
            secure: false,
            ax_writable: true,
            text_before: None,
        }
    }

    fn input<'a>(i: &'a TargetInfo, c: &'a TargetInfo) -> PolicyInput<'a> {
        PolicyInput {
            own_pid: 1,
            ax_trusted: true,
            initial: Some(i),
            current: Some(c),
            confirmed: false,
            send_requested: false,
            send_allowed: &[],
            secure_input_active: false,
        }
    }

    #[test]
    fn same_text_field_uses_ax() {
        let t = target("com.apple.TextEdit");
        let p = plan(&input(&t, &t)).unwrap();
        assert_eq!(p.method, Method::AxInsert);
        assert_eq!(p.sanitize, Sanitize::General);
        assert!(!p.send);
    }

    #[test]
    fn terminal_pastes_flattened_and_never_sends() {
        let t = target("com.apple.Terminal");
        let allowed = vec!["com.apple.Terminal".to_string()];
        let mut i = input(&t, &t);
        i.send_requested = true;
        i.send_allowed = &allowed;
        let p = plan(&i).unwrap();
        assert_eq!(p.method, Method::Paste);
        assert_eq!(p.sanitize, Sanitize::Terminal);
        assert!(!p.send);
        assert!(p.send_refused);
    }

    #[test]
    fn send_requires_explicit_authorisation() {
        let t = target("com.example.Chat");
        let mut i = input(&t, &t);
        i.send_requested = true;
        assert!(!plan(&i).unwrap().send);
        let allowed = vec!["com.example.Chat".to_string()];
        i.send_allowed = &allowed;
        assert!(plan(&i).unwrap().send);
    }

    #[test]
    fn changed_app_window_or_field_is_refused() {
        let a = target("com.apple.TextEdit");
        let mut b = a.clone();
        b.pid = 43;
        assert_eq!(plan(&input(&a, &b)), Err(ErrorKind::TargetChanged));
        let mut b = a.clone();
        b.window = Some(2);
        assert_eq!(plan(&input(&a, &b)), Err(ErrorKind::TargetChanged));
        let mut b = a.clone();
        b.element = Some(8);
        assert_eq!(plan(&input(&a, &b)), Err(ErrorKind::TargetChanged));
    }

    #[test]
    fn unknown_identity_is_refused_unless_confirmed() {
        let mut a = target("com.example.App");
        a.window = None;
        a.element = None;
        assert_eq!(plan(&input(&a, &a)), Err(ErrorKind::TargetUnknown));
        let mut i = input(&a, &a);
        i.confirmed = true;
        assert!(plan(&i).is_ok());
    }

    #[test]
    fn secure_fields_are_always_refused() {
        let mut a = target("com.apple.Safari");
        a.secure = true;
        let mut i = input(&a, &a);
        i.confirmed = true;
        assert_eq!(plan(&i), Err(ErrorKind::SecureField));
        let b = target("com.apple.Safari");
        let mut i = input(&b, &b);
        i.secure_input_active = true;
        assert_eq!(plan(&i), Err(ErrorKind::SecureField));
    }

    #[test]
    fn no_accessibility_means_manual_copy() {
        let a = target("com.apple.TextEdit");
        let mut i = input(&a, &a);
        i.ax_trusted = false;
        assert_eq!(plan(&i), Err(ErrorKind::AccessibilityMissing));
    }

    #[test]
    fn never_targets_hush_itself() {
        let mut a = target("dev.hush.app");
        a.pid = 1;
        assert_eq!(plan(&input(&a, &a)), Err(ErrorKind::TargetUnknown));
    }

    #[test]
    fn confirmed_retry_never_sends() {
        let t = target("com.example.Chat");
        let allowed = vec!["com.example.Chat".to_string()];
        let mut i = input(&t, &t);
        i.confirmed = true;
        i.send_requested = true;
        i.send_allowed = &allowed;
        assert!(!plan(&i).unwrap().send);
    }
}
