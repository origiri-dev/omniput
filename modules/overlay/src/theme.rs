//! System theme detection and token application via `omniput-surface`.

use omniput_surface::theme::ResolvedTheme;
pub use omniput_surface::theme::resolve_system;
use slint::ComponentHandle;

use crate::Tokens;

pub fn apply_to_window<C: ComponentHandle>(window: &C, theme: &ResolvedTheme)
where
    for<'a> Tokens<'a>: slint::Global<'a, C>,
{
    omniput_surface::push_tokens!(window.global::<Tokens>(), theme);
}
