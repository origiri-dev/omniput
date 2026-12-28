//! System theme resolution helpers shared by surface modules and Slint apps.

use origiri_theme::{
    Accent, BorderWidth, Coloring, Environment, Look, MaterialChoice, MaterialLook,
    MaterialSupport, Platform, WindowMaterial,
};
pub use origiri_theme::{ResolvedTheme, Rgba, SystemAppearance, ThemeSettings};
use slint::Color;

/// Converts an `origiri-theme` [`Rgba`] value to a [`slint::Color`].
pub fn to_slint_color(rgba: Rgba) -> Color {
    Color::from_argb_u8(rgba.a, rgba.r, rgba.g, rgba.b)
}

/// What omniput shows for the system appearance `system`: the palette the
/// desktop publishes, else one made from the system's accent color, else
/// Origiri's own light or dark. Without borders.
fn system_theme_settings(system: &SystemAppearance, backdrop: bool) -> ThemeSettings {
    let look = match (system.desktop_palette, system.accent) {
        (Some(_), _) => Look::System,
        (None, Some(seed)) => Look::Fixed(Coloring::Material(MaterialLook {
            seed,
            color_scheme: system.color_scheme,
            ..MaterialLook::default()
        })),
        (None, None) => Look::default(),
    };
    ThemeSettings {
        look,
        accent: Accent::System,
        border_width: Some(BorderWidth::Disabled),
        window_material: if backdrop {
            MaterialChoice::Use(WindowMaterial::Mica)
        } else {
            MaterialChoice::None
        },
        ..ThemeSettings::default()
    }
}

/// Resolves the system appearance `system` into a [`ResolvedTheme`].
///
/// Pass `backdrop = true` for native windows showing a system backdrop (such as
/// Windows 11 Mica) so `window-background` resolves transparently.
pub fn resolve(system: &SystemAppearance, backdrop: bool) -> ResolvedTheme {
    let environment = Environment {
        platform: Platform::current(),
        system: *system,
        materials: if backdrop {
            MaterialSupport::ALL
        } else {
            MaterialSupport::NONE
        },
    };
    origiri_theme::resolve(&system_theme_settings(system, backdrop), &environment)
}

/// Resolves the system's current appearance, without system backdrop transparency.
pub fn resolve_system() -> ResolvedTheme {
    resolve(&origiri_theme::system::detect(), false)
}

/// Pushes a [`ResolvedTheme`] onto an app's generated `Tokens` global, which
/// exists only inside the app's own Slint compile.
#[macro_export]
macro_rules! push_tokens {
    ($tokens:expr, $theme:expr) => {{
        let (tokens, theme) = (&$tokens, $theme);
        origiri::push_color_tokens!(tokens, theme.presented(), $crate::theme::to_slint_color);
        origiri::push_scalar_tokens!(tokens, theme);
    }};
}

#[cfg(test)]
mod tests {
    use origiri_theme::ColorScheme;
    use origiri_theme::palette::RgbColor;

    use super::*;

    #[test]
    fn the_system_s_colors_are_shown_without_borders() {
        for color_scheme in [ColorScheme::Light, ColorScheme::Dark] {
            let plain = SystemAppearance {
                color_scheme,
                ..SystemAppearance::default()
            };
            let accented = SystemAppearance {
                accent: Some(RgbColor::new(0x10, 0xb9, 0x81)),
                ..plain
            };
            for system in [plain, accented] {
                let theme = resolve(&system, false);
                assert_eq!(theme.color_scheme, color_scheme);
                assert_eq!(theme.shape.border_width_px, 0.0);
                assert_eq!(theme.presented().window_background.a, 0xff);
                assert_eq!(resolve(&system, true).presented().window_background.a, 0);
            }
            assert_ne!(
                resolve(&plain, false).colors.accent,
                resolve(&accented, false).colors.accent
            );
        }
    }
}
