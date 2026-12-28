//! System theme detection and token application via `origiri-theme`, and
//! Windows 11 Mica backdrop via `origiri-windows`.

use std::sync::OnceLock;

use omniput_surface::theme::{self, SystemAppearance};
use origiri_theme::system::Watch;
use origiri_windows::backdrop::{self, Backdrop};
use slint::ComponentHandle;
use slint::winit_030::WinitWindowAccessor;

use crate::{InstallerWindow, Tokens};

fn backdrop_active() -> bool {
    static ACTIVE: OnceLock<bool> = OnceLock::new();
    *ACTIVE.get_or_init(backdrop::is_supported)
}

pub fn apply_system(window: &InstallerWindow) {
    apply_os(window, &origiri_theme::system::detect());
}

pub fn follow_system(window: &InstallerWindow) -> Option<Watch> {
    let weak = window.as_weak();
    origiri_theme::system::watch(move |os| {
        let _ = weak.upgrade_in_event_loop(move |window| apply_os(&window, &os));
    })
    .ok()
}

fn apply_os(window: &InstallerWindow, os: &SystemAppearance) {
    let resolved = theme::resolve(os, backdrop_active());
    omniput_surface::push_tokens!(window.global::<Tokens>(), &resolved);
    if backdrop_active() {
        apply_backdrop(window, os.color_scheme.is_dark());
    }
}

fn apply_backdrop(window: &InstallerWindow, is_dark: bool) {
    let weak = window.as_weak();
    let _ = slint::spawn_local(async move {
        let Some(window) = weak.upgrade() else {
            return;
        };
        if let Ok(native) = window.window().winit_window().await {
            let _ = backdrop::apply(&*native, Backdrop::Mica, is_dark);
        }
    });
}
