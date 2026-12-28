//! Offscreen `origiri` icon button rasterizer and `origiri-theme` accent resolver.
//!
//! Renders the 5 compact `RefChromeButton` variants once via Slint's
//! `MinimalSoftwareWindow` using real `origiri` `Icon` (`TablerIcons`) and
//! `Tokens`, caching premultiplied BGRA8 sprites for zero-cost compositing.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::OnceLock;

use omniput_surface::slint_sw::{MultiWindowPlatform, premultiplied_rgba_to_bgra};
use omniput_surface::theme::resolve_system;
use origiri_theme::HandleTokens;
use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor};
use slint::{ComponentHandle, PhysicalSize};

use crate::render::ChromeButton;
use crate::{RefChromeButton, Tokens};

pub const CHROME_BTN_SIZE: u32 = 24;

/// Cached `origiri` button sprites (24x24 premultiplied BGRA8) and the look of the handles.
pub struct ChromeAssets {
    pub handles: HandleTokens,
    pub opacity_down: Vec<u8>,
    pub opacity_up: Vec<u8>,
    pub lock_unlocked: Vec<u8>,
    pub lock_locked: Vec<u8>,
    pub close: Vec<u8>,
}

impl ChromeAssets {
    pub fn sprite(&self, btn: ChromeButton, locked: bool) -> &[u8] {
        match btn {
            ChromeButton::OpacityDown => &self.opacity_down,
            ChromeButton::OpacityUp => &self.opacity_up,
            ChromeButton::Lock if locked => &self.lock_locked,
            ChromeButton::Lock => &self.lock_unlocked,
            ChromeButton::Close => &self.close,
        }
    }
}

static CHROME_ASSETS: OnceLock<ChromeAssets> = OnceLock::new();

pub fn chrome_assets() -> &'static ChromeAssets {
    CHROME_ASSETS.get_or_init(render_chrome_assets)
}

fn render_variant(
    component: &RefChromeButton,
    sw_win: &Rc<MinimalSoftwareWindow>,
    kind: i32,
    active_accent: bool,
    destructive: bool,
) -> Vec<u8> {
    component.set_kind(kind);
    component.set_active_accent(active_accent);
    component.set_destructive(destructive);
    sw_win.set_size(PhysicalSize::new(CHROME_BTN_SIZE, CHROME_BTN_SIZE));
    slint::platform::update_timers_and_animations();

    let mut pixels =
        vec![PremultipliedRgbaColor::default(); (CHROME_BTN_SIZE * CHROME_BTN_SIZE) as usize];
    sw_win.draw_if_needed(|renderer| {
        renderer.render(&mut pixels, CHROME_BTN_SIZE as usize);
    });

    let mut bgra = vec![0u8; pixels.len() * 4];
    premultiplied_rgba_to_bgra(&pixels, &mut bgra);
    bgra
}

fn render_chrome_assets() -> ChromeAssets {
    let theme = resolve_system();
    let handles = theme.handles();

    let windows: Rc<RefCell<VecDeque<Rc<MinimalSoftwareWindow>>>> =
        Rc::new(RefCell::new(VecDeque::new()));
    let _ = slint::platform::set_platform(Box::new(MultiWindowPlatform::new(Rc::clone(&windows))));

    let Ok(component) = RefChromeButton::new() else {
        let empty = vec![0u8; (CHROME_BTN_SIZE * CHROME_BTN_SIZE * 4) as usize];
        return ChromeAssets {
            handles,
            opacity_down: empty.clone(),
            opacity_up: empty.clone(),
            lock_unlocked: empty.clone(),
            lock_locked: empty.clone(),
            close: empty,
        };
    };
    omniput_surface::push_tokens!(component.global::<Tokens>(), &theme);
    let _ = component.show();

    let Some(sw_win) = windows.borrow_mut().pop_front() else {
        let empty = vec![0u8; (CHROME_BTN_SIZE * CHROME_BTN_SIZE * 4) as usize];
        return ChromeAssets {
            handles,
            opacity_down: empty.clone(),
            opacity_up: empty.clone(),
            lock_unlocked: empty.clone(),
            lock_locked: empty.clone(),
            close: empty,
        };
    };

    ChromeAssets {
        handles,
        opacity_down: render_variant(&component, &sw_win, 0, false, false),
        opacity_up: render_variant(&component, &sw_win, 1, false, false),
        lock_unlocked: render_variant(&component, &sw_win, 2, false, false),
        lock_locked: render_variant(&component, &sw_win, 3, true, false),
        close: render_variant(&component, &sw_win, 4, false, true),
    }
}
