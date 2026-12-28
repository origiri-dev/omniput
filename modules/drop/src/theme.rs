//! System theme resolution and `origiri` token application for `omniput-drop`.

use omniput_surface::theme::ResolvedTheme;
pub use omniput_surface::theme::resolve_system;
use slint::ComponentHandle;

use crate::Tokens;
use crate::zone::Motion;

pub fn apply_to_window<C: ComponentHandle>(window: &C, theme: &ResolvedTheme)
where
    for<'a> Tokens<'a>: slint::Global<'a, C>,
{
    omniput_surface::push_tokens!(window.global::<Tokens>(), theme);
}

/// The theme's durations of what the backends have to wait for. They match the
/// animations in `drop.slint`.
pub fn motion(theme: &ResolvedTheme) -> Motion {
    let ms = |ms: i32| std::time::Duration::from_millis(ms.max(0) as u64);
    Motion {
        exit: ms(theme.animation.short_ms),
        flight: ms(theme.animation.long_ms),
    }
}
