//! Direct premultiplied BGRA8 software renderer and hit-testing for pinned reference images.
//!
//! Produces `[B, G, R, A]` premultiplied pixel buffers compatible with both
//! Wayland `wl_shm::Format::Argb8888` (on little-endian) and Win32
//! `UpdateLayeredWindow` (`AC_SRC_ALPHA`).

use glam::Vec2;
use image::RgbaImage;
use image::imageops::FilterType;
use origiri_handles::{Edge, edge_at};
use origiri_theme::{HandleTokens, Rgba};

use crate::chrome::{CHROME_BTN_SIZE, chrome_assets};

/// How far into the image its border and its corners are taken.
const RESIZE_EDGE_PX: i32 = 8;
const RESIZE_CORNER_PX: i32 = 12;
/// Transparent outer padding around each rendered pin surface so the 4 corner
/// handles can be centered exactly on the 4 image corners without clipping.
pub const HANDLE_PAD: i32 = 6;
const BTN_SIZE: i32 = CHROME_BTN_SIZE as i32;
const BTN_GAP: i32 = 4;
const BTN_MARGIN: i32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeButton {
    OpacityDown,
    OpacityUp,
    Lock,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitZone {
    Button(ChromeButton),
    Resize(Edge),
    Body,
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Rect {
    /// With `by` more on every side.
    fn grown(self, by: i32) -> Self {
        Self {
            x: self.x - by,
            y: self.y - by,
            w: self.w + by * 2,
            h: self.h + by * 2,
        }
    }

    fn contains(self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

fn chrome_buttons(width: u32, height: u32, locked: bool) -> Vec<(ChromeButton, Rect)> {
    let w = width as i32;
    let h = height as i32;
    if w < BTN_SIZE + BTN_MARGIN * 2 || h < BTN_SIZE + BTN_MARGIN * 2 {
        return Vec::new();
    }
    let y = BTN_MARGIN;
    if locked {
        let x = w - BTN_MARGIN - BTN_SIZE;
        return vec![(
            ChromeButton::Lock,
            Rect {
                x,
                y,
                w: BTN_SIZE,
                h: BTN_SIZE,
            },
        )];
    }

    // Unlocked & hovered: [Opacity-] [Opacity+] [Lock] [Close] from right to left.
    let order = [
        ChromeButton::Close,
        ChromeButton::Lock,
        ChromeButton::OpacityUp,
        ChromeButton::OpacityDown,
    ];
    let mut out = Vec::with_capacity(order.len());
    let mut right = w - BTN_MARGIN;
    for btn in order {
        let x = right - BTN_SIZE;
        if x < BTN_MARGIN {
            break;
        }
        out.push((
            btn,
            Rect {
                x,
                y,
                w: BTN_SIZE,
                h: BTN_SIZE,
            },
        ));
        right = x - BTN_GAP;
    }
    out
}

/// Hit-tests image-relative coordinates `(lx, ly)` inside a pin of size `(width, height)`.
///
/// Coordinates may extend into `[-HANDLE_PAD, width + HANDLE_PAD)` so clicking
/// directly on the centered corner handles triggers diagonal resize.
pub fn hit_test_pin(
    lx: i32,
    ly: i32,
    width: u32,
    height: u32,
    hovered: bool,
    locked: bool,
) -> HitZone {
    if hovered {
        for (btn, rect) in chrome_buttons(width, height, locked) {
            if rect.contains(lx, ly) {
                return HitZone::Button(btn);
            }
        }
    }
    if locked {
        return HitZone::Body;
    }

    // The border reaches out to where the corner handles do.
    let reach = |inside: i32| (HANDLE_PAD + inside) as f32;
    let at = Vec2::new((lx + HANDLE_PAD) as f32, (ly + HANDLE_PAD) as f32);
    let (surf_w, surf_h) = padded_surface_size(width, height);
    let size = Vec2::new(surf_w as f32, surf_h as f32);
    match edge_at(at, size, reach(RESIZE_EDGE_PX), reach(RESIZE_CORNER_PX)) {
        Some(edge) => HitZone::Resize(edge),
        None => HitZone::Body,
    }
}

/// Returns the total rendered surface dimensions `(surface_w, surface_h)`
/// including the transparent [`HANDLE_PAD`] margin on all four sides.
pub const fn padded_surface_size(pin_w: u32, pin_h: u32) -> (u32, u32) {
    let pad = (HANDLE_PAD as u32) * 2;
    (pin_w + pad, pin_h + pad)
}

/// Renders a pinned image into a sharp-cornered premultiplied BGRA8 buffer of
/// size `(dst_w + HANDLE_PAD * 2) * (dst_h + HANDLE_PAD * 2) * 4`.
///
/// The image sits at `(HANDLE_PAD, HANDLE_PAD)` and the 4 corner handles
/// are centered directly on the 4 image corners.
pub fn render_pin_bgra(
    src: &RgbaImage,
    dst_w: u32,
    dst_h: u32,
    opacity: f32,
    hovered: bool,
    locked: bool,
    interacting: bool,
) -> Vec<u8> {
    let w = dst_w.max(1);
    let h = dst_h.max(1);
    let pad = HANDLE_PAD as u32;
    let (surf_w, surf_h) = padded_surface_size(w, h);

    let filter = if interacting {
        FilterType::Triangle
    } else {
        FilterType::CatmullRom
    };
    let resized = if src.width() == w && src.height() == h {
        std::borrow::Cow::Borrowed(src)
    } else {
        std::borrow::Cow::Owned(image::imageops::resize(src, w, h, filter))
    };

    let mut buf = vec![0u8; (surf_w as usize) * (surf_h as usize) * 4];
    let alpha_scale = opacity.clamp(0.05, 1.0);

    for y in 0..h {
        let sy = (y + pad) as usize;
        for x in 0..w {
            let px = resized.get_pixel(x, y);
            let a = (px[3] as f32 / 255.0) * alpha_scale;
            let r = (px[0] as f32 * a).round().clamp(0.0, 255.0) as u8;
            let g = (px[1] as f32 * a).round().clamp(0.0, 255.0) as u8;
            let b = (px[2] as f32 * a).round().clamp(0.0, 255.0) as u8;
            let a_u8 = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            let idx = (sy * (surf_w as usize) + (x + pad) as usize) * 4;
            buf[idx] = b;
            buf[idx + 1] = g;
            buf[idx + 2] = r;
            buf[idx + 3] = a_u8;
        }
    }

    if hovered || interacting {
        let assets = chrome_assets();
        if !locked {
            draw_handles(&mut buf, surf_w, surf_h, w, h, &assets.handles);
        }
        for (btn, rect) in chrome_buttons(w, h, locked) {
            let sprite = assets.sprite(btn, locked);
            let shifted = Rect {
                x: rect.x + HANDLE_PAD,
                y: rect.y + HANDLE_PAD,
                w: rect.w,
                h: rect.h,
            };
            blit_premultiplied_bgra(&mut buf, surf_w, surf_h, shifted, sprite);
        }
    }

    buf
}

fn blend_straight_pixel_bgra(buf: &mut [u8], w: u32, h: u32, x: i32, y: i32, src_bgra: [u8; 4]) {
    if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
        return;
    }
    let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
    let sa = src_bgra[3] as f32 / 255.0;
    let inv = 1.0 - sa;
    let sb = src_bgra[0] as f32 * sa;
    let sg = src_bgra[1] as f32 * sa;
    let sr = src_bgra[2] as f32 * sa;

    let db = buf[idx] as f32;
    let dg = buf[idx + 1] as f32;
    let dr = buf[idx + 2] as f32;
    let da = buf[idx + 3] as f32;

    buf[idx] = (sb + db * inv).round().clamp(0.0, 255.0) as u8;
    buf[idx + 1] = (sg + dg * inv).round().clamp(0.0, 255.0) as u8;
    buf[idx + 2] = (sr + dr * inv).round().clamp(0.0, 255.0) as u8;
    buf[idx + 3] = (sa * 255.0 + da * inv).round().clamp(0.0, 255.0) as u8;
}

fn blit_premultiplied_bgra(dst: &mut [u8], dst_w: u32, dst_h: u32, rect: Rect, src: &[u8]) {
    let src_w = rect.w.max(0) as u32;
    let src_h = rect.h.max(0) as u32;
    for sy in 0..src_h {
        let dy = rect.y + sy as i32;
        if dy < 0 || dy >= dst_h as i32 {
            continue;
        }
        for sx in 0..src_w {
            let dx = rect.x + sx as i32;
            if dx < 0 || dx >= dst_w as i32 {
                continue;
            }
            let s_idx = ((sy as usize) * (src_w as usize) + (sx as usize)) * 4;
            let sa_u8 = src[s_idx + 3];
            if sa_u8 == 0 {
                continue;
            }
            let d_idx = ((dy as usize) * (dst_w as usize) + (dx as usize)) * 4;
            let inv = 1.0 - (sa_u8 as f32 / 255.0);
            dst[d_idx] = (src[s_idx] as f32 + dst[d_idx] as f32 * inv)
                .round()
                .clamp(0.0, 255.0) as u8;
            dst[d_idx + 1] = (src[s_idx + 1] as f32 + dst[d_idx + 1] as f32 * inv)
                .round()
                .clamp(0.0, 255.0) as u8;
            dst[d_idx + 2] = (src[s_idx + 2] as f32 + dst[d_idx + 2] as f32 * inv)
                .round()
                .clamp(0.0, 255.0) as u8;
            dst[d_idx + 3] = (sa_u8 as f32 + dst[d_idx + 3] as f32 * inv)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
    }
}

/// The theme's box around the image, and a handle on each of its corners.
fn draw_handles(buf: &mut [u8], surf_w: u32, surf_h: u32, w: u32, h: u32, look: &HandleTokens) {
    let bgra = |c: Rgba| [c.b, c.g, c.r, c.a];
    let px = |width: f32| (width.round() as i32).max(1);
    let mut fill = |rect: Rect, but: Option<Rect>, color: Rgba| {
        for y in rect.y..rect.y + rect.h {
            for x in rect.x..rect.x + rect.w {
                if !but.is_some_and(|but| but.contains(x, y)) {
                    blend_straight_pixel_bgra(buf, surf_w, surf_h, x, y, bgra(color));
                }
            }
        }
    };
    let image = Rect {
        x: HANDLE_PAD,
        y: HANDLE_PAD,
        w: w as i32,
        h: h as i32,
    };
    let line = image.grown(px(look.line_width_px));
    fill(line.grown(px(look.edge_width_px)), Some(line), look.edge);
    fill(line, Some(image), look.line);

    let size = px(look.size_px).min(image.w / 2).min(image.h / 2);
    for (x, y) in [(0, 0), (image.w, 0), (0, image.h), (image.w, image.h)] {
        let handle = Rect {
            x: image.x + x - size / 2,
            y: image.y + y - size / 2,
            w: size,
            h: size,
        };
        fill(handle, None, look.line);
        fill(
            handle.grown(-px(look.handle_line_width_px)),
            None,
            look.fill,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test_prioritizes_buttons_and_respects_lock() {
        // Unlocked hovered: top-right button zone hits Close button.
        assert_eq!(
            hit_test_pin(278, 18, 300, 200, true, false),
            HitZone::Button(ChromeButton::Close)
        );
        // Unlocked hovered: centered bottom-right dot (even slightly outside image) hits resize.
        assert_eq!(
            hit_test_pin(302, 202, 300, 200, true, false),
            HitZone::Resize(Edge::BottomRight)
        );
        // Locked hovered: top-right button zone hits Lock button; edges do NOT resize.
        assert_eq!(
            hit_test_pin(278, 18, 300, 200, true, true),
            HitZone::Button(ChromeButton::Lock)
        );
        assert_eq!(hit_test_pin(296, 196, 300, 200, true, true), HitZone::Body);
    }

    #[test]
    fn the_handles_lie_on_the_corners_within_the_padding() {
        let (w, h) = (100u32, 80u32);
        let (sw, sh) = padded_surface_size(w, h);
        let rgba = |r, g, b, a| Rgba { r, g, b, a };
        let look = HandleTokens {
            fill: rgba(255, 255, 255, 255),
            line: rgba(200, 0, 0, 255),
            edge: rgba(0, 0, 255, 255),
            ..omniput_surface::theme::resolve(&Default::default(), false).handles()
        };
        // They are not cut off.
        assert!(look.size_px / 2.0 <= HANDLE_PAD as f32);
        let mut buf = vec![0u8; (sw * sh * 4) as usize];
        draw_handles(&mut buf, sw, sh, w, h, &look);
        let at = |x: i32, y: i32| {
            let i = ((y + HANDLE_PAD) * sw as i32 + x + HANDLE_PAD) as usize * 4;
            [buf[i + 2], buf[i + 1], buf[i], buf[i + 3]]
        };
        for (x, y) in [(0, 0), (99, 0), (0, 79), (99, 79)] {
            assert_eq!(at(x, y), [255, 255, 255, 255], "{x} {y}");
        }
        // Halfway along the sides: the line, the edge, and the image as it is.
        for (line, edge, image) in [
            ((50, -1), (50, -2), (50, 0)),
            ((50, 80), (50, 81), (50, 79)),
            ((-1, 40), (-2, 40), (0, 40)),
            ((100, 40), (101, 40), (99, 40)),
        ] {
            assert_eq!(at(line.0, line.1), [200, 0, 0, 255]);
            assert_eq!(at(edge.0, edge.1), [0, 0, 255, 255]);
            assert_eq!(at(image.0, image.1), [0; 4]);
        }
    }

    #[test]
    fn render_pin_bgra_outputs_sharp_corners_and_expected_alpha() {
        let img = RgbaImage::from_pixel(32, 32, image::Rgba([200, 100, 50, 255]));
        let buf = render_pin_bgra(&img, 100, 80, 0.5, false, false, false);
        let (sw, sh) = padded_surface_size(100, 80);
        assert_eq!(buf.len(), (sw * sh * 4) as usize);
        // Outer padding pixel (0, 0) is fully transparent when not hovered.
        assert_eq!(buf[3], 0);
        // Image top-left corner pixel (HANDLE_PAD, HANDLE_PAD) is sharp & opaque (scaled by 0.5).
        let corner = ((HANDLE_PAD as usize) * (sw as usize) + (HANDLE_PAD as usize)) * 4;
        assert!((120..=135).contains(&buf[corner + 3]));
        // Image center pixel should also have ~50% premultiplied alpha.
        let center = ((40 + HANDLE_PAD as usize) * (sw as usize) + (50 + HANDLE_PAD as usize)) * 4;
        assert!((120..=135).contains(&buf[center + 3]));
    }
}
