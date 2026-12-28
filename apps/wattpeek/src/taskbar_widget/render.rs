use super::layout::{
    classify_layout, compute_widget_pos, fit_visible_count, max_widget_span, LayoutMode,
    TaskbarGeometry, TaskbarOrientation,
};
use super::{format_item_percent, wide_null, WidgetItem};
use ab_glyph::{Font, PxScale, ScaleFont};
use battmon_core::{ChargingState, DeviceCategory, TaskbarPosition, TaskbarStyle};
use std::f32::consts::TAU;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, GdiFlush, GetDC,
    GetTextExtentPoint32W, ReleaseDC, SelectObject, SetBkColor, SetBkMode, SetTextColor, TextOutW,
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    BLENDFUNCTION, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, FF_SWISS,
    FW_NORMAL, FW_SEMIBOLD, HFONT, OPAQUE, OUT_DEFAULT_PRECIS,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SetWindowPos, UpdateLayeredWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSENDCHANGING,
    SWP_SHOWWINDOW, ULW_ALPHA,
};

pub(super) struct RenderParams<'a> {
    pub items: &'a [WidgetItem],
    pub overflow_count: usize,
    pub geom: &'a TaskbarGeometry,
    pub style: TaskbarStyle,
    pub light_theme: bool,
    pub hovered: bool,
    pub pressed: bool,
    pub repositioning: bool,
    pub low_threshold: u8,
    pub pos: TaskbarPosition,
    pub custom_ratio: Option<f32>,
}

// ---- Anti-aliased SDF canvas & primitives (premultiplied BGRA) ----

pub(crate) struct Canvas<'a> {
    pub pixels: &'a mut [u8],
    pub width: usize,
    pub height: usize,
}

impl Canvas<'_> {
    pub(crate) fn blend(&mut self, x: i32, y: i32, fg: [u8; 3], cov: f32) {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height || cov <= 0.001 {
            return;
        }
        let sa = (cov.clamp(0.0, 1.0) * 255.0).round() as u32;
        if sa == 0 {
            return;
        }
        let idx = (y as usize * self.width + x as usize) * 4;
        let inv = 255 - sa;

        let sr = (fg[0] as u32 * sa + 127) / 255;
        let sg = (fg[1] as u32 * sa + 127) / 255;
        let sb = (fg[2] as u32 * sa + 127) / 255;

        let db = self.pixels[idx] as u32;
        let dg = self.pixels[idx + 1] as u32;
        let dr = self.pixels[idx + 2] as u32;
        let da = self.pixels[idx + 3] as u32;

        self.pixels[idx] = (sb + (db * inv + 127) / 255).min(255) as u8;
        self.pixels[idx + 1] = (sg + (dg * inv + 127) / 255).min(255) as u8;
        self.pixels[idx + 2] = (sr + (dr * inv + 127) / 255).min(255) as u8;
        self.pixels[idx + 3] = (sa + (da * inv + 127) / 255).min(255) as u8;
    }
}

pub(crate) fn sd_segment(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let vx = x1 - x0;
    let vy = y1 - y0;
    let len2 = vx * vx + vy * vy;
    let t = if len2 > 1e-6 {
        (((px - x0) * vx + (py - y0) * vy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = px - (x0 + t * vx);
    let dy = py - (y0 + t * vy);
    (dx * dx + dy * dy).sqrt()
}

pub(crate) fn sd_rounded_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// Evaluates anti-aliased coverage [0..1] for a device category glyph at normalized 24x24 coordinates.
pub(super) fn eval_category_glyph(cat: DeviceCategory, px: f32, py: f32, aa: f32) -> f32 {
    // Keep strokes at least ~1.05 physical pixels thick even inside tiny 11px ring icons.
    let min_hw = 0.54 * aa;
    let edge = (aa * 0.72).max(0.55);
    let stroke = |d: f32, half_w: f32| -> f32 {
        let hw = half_w.max(min_hw);
        ((hw + edge * 0.5 - d) / edge).clamp(0.0, 1.0)
    };
    let fill = |d: f32| -> f32 { ((edge * 0.5 - d) / edge).clamp(0.0, 1.0) };

    let mut cov = 0.0_f32;
    match cat {
        DeviceCategory::Headphones => {
            let dx = px - 12.0;
            let dy = py - 12.2;
            let dist_arc = if dy <= 0.5 {
                ((dx * dx + dy * dy).sqrt() - 7.2).abs()
            } else {
                let dl = ((px - 4.8).powi(2) + (py - 12.2).powi(2)).sqrt();
                let dr = ((px - 19.2).powi(2) + (py - 12.2).powi(2)).sqrt();
                dl.min(dr)
            };
            cov = cov.max(stroke(dist_arc, 0.95));
            let d_left = sd_rounded_box(px, py, 5.2, 15.6, 1.9, 3.6, 1.5);
            let d_right = sd_rounded_box(px, py, 18.8, 15.6, 1.9, 3.6, 1.5);
            cov = cov.max(fill(d_left)).max(fill(d_right));
        }
        DeviceCategory::Earbuds => {
            let dl_head = ((px - 7.5).powi(2) + (py - 8.2).powi(2)).sqrt() - 2.6;
            let dl_tip = ((px - 4.8).powi(2) + (py - 8.0).powi(2)).sqrt() - 1.3;
            let dl_stem = sd_segment(px, py, 7.9, 10.6, 8.5, 18.8);
            cov = cov
                .max(stroke(dl_head.abs(), 0.9))
                .max(fill(dl_tip))
                .max(stroke(dl_stem, 0.95));
            let dr_head = ((px - 16.5).powi(2) + (py - 8.2).powi(2)).sqrt() - 2.6;
            let dr_tip = ((px - 19.2).powi(2) + (py - 8.0).powi(2)).sqrt() - 1.3;
            let dr_stem = sd_segment(px, py, 16.1, 10.6, 15.5, 18.8);
            cov = cov
                .max(stroke(dr_head.abs(), 0.9))
                .max(fill(dr_tip))
                .max(stroke(dr_stem, 0.95));
        }
        DeviceCategory::Mouse => {
            let body = sd_rounded_box(px, py, 12.0, 12.2, 5.2, 8.0, 4.8).abs();
            cov = cov.max(stroke(body, 0.95));
            let wheel = sd_segment(px, py, 12.0, 7.2, 12.0, 10.6);
            cov = cov.max(stroke(wheel, 0.95));
        }
        DeviceCategory::Keyboard => {
            let body = sd_rounded_box(px, py, 12.0, 12.0, 8.6, 5.4, 1.8).abs();
            cov = cov.max(stroke(body, 0.9));
            for kx in [7.2_f32, 10.4, 13.6, 16.8] {
                let dot = ((px - kx).powi(2) + (py - 10.2).powi(2)).sqrt() - 0.9;
                cov = cov.max(fill(dot));
            }
            let space = sd_segment(px, py, 8.2, 14.0, 15.8, 14.0);
            cov = cov.max(stroke(space, 0.85));
        }
        DeviceCategory::Gamepad => {
            let body = sd_rounded_box(px, py, 12.0, 12.0, 8.4, 5.0, 3.2).abs();
            cov = cov.max(stroke(body, 0.95));
            let dh = sd_segment(px, py, 6.4, 12.0, 9.8, 12.0);
            let dv = sd_segment(px, py, 8.1, 10.3, 8.1, 13.7);
            cov = cov.max(stroke(dh, 0.85)).max(stroke(dv, 0.85));
            let b1 = ((px - 15.2).powi(2) + (py - 10.8).powi(2)).sqrt() - 0.95;
            let b2 = ((px - 17.0).powi(2) + (py - 13.0).powi(2)).sqrt() - 0.95;
            cov = cov.max(fill(b1)).max(fill(b2));
        }
        DeviceCategory::Stylus => {
            let shaft = sd_segment(px, py, 6.5, 17.5, 17.8, 6.2);
            cov = cov.max(stroke(shaft, 1.25));
            let tip = sd_segment(px, py, 4.8, 19.2, 6.5, 17.5);
            cov = cov.max(stroke(tip, 0.75));
        }
        DeviceCategory::Other => {
            let body = sd_rounded_box(px, py, 11.2, 12.0, 7.0, 4.6, 1.5).abs();
            cov = cov.max(stroke(body, 0.95));
            let cap = sd_rounded_box(px, py, 19.6, 12.0, 1.0, 2.0, 0.6);
            cov = cov.max(fill(cap));
            let bar = sd_rounded_box(px, py, 10.2, 12.0, 3.8, 2.2, 0.6);
            cov = cov.max(fill(bar));
        }
    }
    cov
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ItemPalette {
    pub icon_fg: [u8; 3],
    pub icon_alpha: f32,
    pub text_fg: [u8; 3],
    pub bar_fg: [u8; 3],
    pub bolt_fg: [u8; 3],
}

pub(crate) fn resolve_item_palette(
    percent: u8,
    charging: ChargingState,
    light_theme: bool,
    low_threshold: u8,
) -> ItemPalette {
    let base_fg = if light_theme {
        [24u8, 28, 36]
    } else {
        [244u8, 247, 252]
    };
    let muted_icon_alpha = if light_theme { 0.72 } else { 0.76 };
    let green = if light_theme {
        [12u8, 136, 90]
    } else {
        [52u8, 211, 153]
    };
    let teal = if light_theme {
        [10u8, 128, 118]
    } else {
        [45u8, 212, 191]
    };
    let red = if light_theme {
        [220u8, 38, 38]
    } else {
        [248u8, 113, 113]
    };

    if charging == ChargingState::Charging {
        return ItemPalette {
            icon_fg: base_fg,
            icon_alpha: 0.86,
            text_fg: green,
            bar_fg: green,
            bolt_fg: green,
        };
    }

    if percent <= low_threshold {
        return ItemPalette {
            icon_fg: red,
            icon_alpha: 0.95,
            text_fg: red,
            bar_fg: red,
            bolt_fg: green,
        };
    }

    ItemPalette {
        icon_fg: base_fg,
        icon_alpha: muted_icon_alpha,
        text_fg: teal,
        bar_fg: teal,
        bolt_fg: green,
    }
}

pub(crate) fn draw_category_icon(
    canvas: &mut Canvas<'_>,
    origin: (i32, i32),
    icon_size: i32,
    cat: DeviceCategory,
    fg: [u8; 3],
    alpha: f32,
) {
    let size_f = icon_size.max(8) as f32;
    let aa = (24.0 / size_f).max(0.8);
    for iy in 0..icon_size {
        for ix in 0..icon_size {
            let px = (ix as f32 + 0.5) * (24.0 / size_f);
            let py = (iy as f32 + 0.5) * (24.0 / size_f);
            let cov = eval_category_glyph(cat, px, py, aa) * alpha;
            if cov > 0.001 {
                canvas.blend(origin.0 + ix, origin.1 + iy, fg, cov);
            }
        }
    }
}

/// Draws a device category glyph subpixel-centered at exact `(cx, cy)` so icons inside
/// circular rings never drift off-center due to even/odd integer pixel parity.
pub(super) fn draw_category_icon_centered(
    canvas: &mut Canvas<'_>,
    cx: f32,
    cy: f32,
    icon_size: f32,
    cat: DeviceCategory,
    fg: [u8; 3],
    alpha: f32,
) {
    let size_f = icon_size.clamp(6.0, 256.0);
    let half = size_f * 0.5;
    let inv = 24.0 / size_f;
    let aa = inv.max(0.8);
    let x_min = (cx - half - 1.0).floor() as i32;
    let x_max = (cx + half + 1.0).ceil() as i32;
    let y_min = (cy - half - 1.0).floor() as i32;
    let y_max = (cy + half + 1.0).ceil() as i32;

    for y in y_min..=y_max {
        let py = ((y as f32 + 0.5) - (cy - half)) * inv;
        if !(-1.5..=25.5).contains(&py) {
            continue;
        }
        for x in x_min..=x_max {
            let px = ((x as f32 + 0.5) - (cx - half)) * inv;
            if !(-1.5..=25.5).contains(&px) {
                continue;
            }
            let cov = eval_category_glyph(cat, px, py, aa) * alpha;
            if cov > 0.001 {
                canvas.blend(x, y, fg, cov);
            }
        }
    }
}

fn draw_hover_backdrop(canvas: &mut Canvas<'_>, light_theme: bool, pressed: bool, scale: f32) {
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let inset = (1.0 * scale).max(1.0);
    let cx = w * 0.5;
    let cy = h * 0.5;
    let hx = (w * 0.5 - inset).max(2.0);
    let hy = (h * 0.5 - inset).max(2.0);
    let r = (5.0 * scale).min(hx).min(hy);
    let (fg, fill_alpha, border_alpha) = if light_theme {
        ([0u8, 0, 0], if pressed { 0.09 } else { 0.055 }, 0.08)
    } else {
        ([255u8, 255, 255], if pressed { 0.12 } else { 0.075 }, 0.10)
    };

    for y in 0..canvas.height {
        for x in 0..canvas.width {
            let d = sd_rounded_box(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hx, hy, r);
            let fill_cov = (0.5 - d).clamp(0.0, 1.0);
            let border_cov = (1.0 - (d + 0.5).abs()).clamp(0.0, 1.0);
            let cov = (fill_cov * fill_alpha).max(border_cov * border_alpha);
            if cov > 0.001 {
                canvas.blend(x as i32, y as i32, fg, cov);
            }
        }
    }
}

pub(super) fn draw_reposition_outline(
    canvas: &mut Canvas<'_>,
    light_theme: bool,
    pressed: bool,
    scale: f32,
) {
    let w = canvas.width as f32;
    let h = canvas.height as f32;
    let inset = (1.25 * scale).max(1.25);
    let cx = w * 0.5;
    let cy = h * 0.5;
    let hx = (w * 0.5 - inset).max(2.0);
    let hy = (h * 0.5 - inset).max(2.0);
    let r = (5.0 * scale).min(hx).min(hy);
    let half_stroke = (0.65 * scale).max(0.65);
    let fg = if light_theme {
        [10u8, 128, 118]
    } else {
        [45u8, 212, 191]
    };
    let fill_alpha = if pressed { 0.16 } else { 0.10 };
    let border_alpha = 0.90;

    for y in 0..canvas.height {
        for x in 0..canvas.width {
            let d = sd_rounded_box(x as f32 + 0.5, y as f32 + 0.5, cx, cy, hx, hy, r);
            let fill_cov = (0.5 - d).clamp(0.0, 1.0);
            let border_cov = (half_stroke + 0.5 - d.abs()).clamp(0.0, 1.0);
            let cov = (fill_cov * fill_alpha).max(border_cov * border_alpha);
            if cov > 0.001 {
                canvas.blend(x as i32, y as i32, fg, cov);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_battery_bar(
    canvas: &mut Canvas<'_>,
    x0: i32,
    y0: i32,
    width: i32,
    height: i32,
    percent: u8,
    track_fg: [u8; 3],
    track_alpha: f32,
    fill_fg: [u8; 3],
) {
    if width <= 2 || height <= 0 {
        return;
    }
    let wf = width as f32;
    let hf = height as f32;
    let r = hf * 0.5;
    let cy = y0 as f32 + hf * 0.5;
    let track_cx = x0 as f32 + wf * 0.5;
    let track_hx = wf * 0.5;
    let fill_w = if percent == 0 {
        0.0
    } else {
        (wf * (percent.min(100) as f32 / 100.0)).max(hf)
    };
    let fill_cx = x0 as f32 + fill_w * 0.5;
    let fill_hx = fill_w * 0.5;

    for dy in -1..=height {
        let py = y0 as f32 + dy as f32 + 0.5;
        for dx in -1..=width {
            let px = x0 as f32 + dx as f32 + 0.5;
            let td = sd_rounded_box(px, py, track_cx, cy, track_hx, r, r);
            let track_cov = (0.5 - td).clamp(0.0, 1.0) * track_alpha;
            if track_cov > 0.001 {
                canvas.blend(x0 + dx, y0 + dy, track_fg, track_cov);
            }
            if fill_w > 0.0 {
                let fd = sd_rounded_box(px, py, fill_cx, cy, fill_hx, r, r);
                let fill_cov = (0.5 - fd).clamp(0.0, 1.0) * 0.92;
                if fill_cov > 0.001 {
                    canvas.blend(x0 + dx, y0 + dy, fill_fg, fill_cov);
                }
            }
        }
    }
}

/// Renders an anti-aliased circular progress ring starting at 12 o'clock sweeping clockwise
/// with smooth analytical round endcaps.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_mini_ring(
    canvas: &mut Canvas<'_>,
    cx: f32,
    cy: f32,
    radius: f32,
    stroke_w: f32,
    percent: u8,
    track_fg: [u8; 3],
    track_alpha: f32,
    arc_fg: [u8; 3],
) {
    let stroke_snapped = (stroke_w * 2.0).round().max(4.0) * 0.5;
    let half_w = stroke_snapped * 0.5;
    let pad = radius + half_w + 2.0;
    let x_min = (cx - pad).floor() as i32;
    let x_max = (cx + pad).ceil() as i32;
    let y_min = (cy - pad).floor() as i32;
    let y_max = (cy + pad).ceil() as i32;

    let pct = percent.min(100);
    let sweep = (pct as f32 / 100.0) * TAU;
    let p0x = cx;
    let p0y = cy - radius;
    let p1x = cx + radius * sweep.sin();
    let p1y = cy - radius * sweep.cos();

    for y in y_min..=y_max {
        let py = y as f32 + 0.5;
        let dy = py - cy;
        for x in x_min..=x_max {
            let px = x as f32 + 0.5;
            let dx = px - cx;
            let dist = dx.hypot(dy);
            let d_ring = (dist - radius).abs() - half_w;

            let track_cov = ((0.4 - d_ring) / 0.8).clamp(0.0, 1.0) * track_alpha;
            if track_cov > 0.001 {
                canvas.blend(x, y, track_fg, track_cov);
            }

            if pct >= 100 {
                let arc_cov = ((0.4 - d_ring) / 0.8).clamp(0.0, 1.0) * 0.98;
                if arc_cov > 0.001 {
                    canvas.blend(x, y, arc_fg, arc_cov);
                }
            } else if pct > 0 {
                let mut theta = dx.atan2(-dy);
                if theta < 0.0 {
                    theta += TAU;
                }
                let d_center = if theta <= sweep {
                    (dist - radius).abs()
                } else {
                    let d0 = (px - p0x).hypot(py - p0y);
                    let d1 = (px - p1x).hypot(py - p1y);
                    d0.min(d1)
                };
                let d_arc = d_center - half_w;
                let arc_cov = ((0.4 - d_arc) / 0.8).clamp(0.0, 1.0) * 0.98;
                if arc_cov > 0.001 {
                    canvas.blend(x, y, arc_fg, arc_cov);
                }
            }
        }
    }
}

pub(crate) fn draw_vertical_divider(
    canvas: &mut Canvas<'_>,
    x: i32,
    y0: i32,
    height: i32,
    fg: [u8; 3],
    alpha: f32,
) {
    for dy in 0..height {
        canvas.blend(x, y0 + dy, fg, alpha);
    }
}

pub(crate) fn draw_horizontal_divider(
    canvas: &mut Canvas<'_>,
    x0: i32,
    y: i32,
    width: i32,
    fg: [u8; 3],
    alpha: f32,
) {
    for dx in 0..width {
        canvas.blend(x0 + dx, y, fg, alpha);
    }
}

pub(crate) fn draw_charging_bolt(
    canvas: &mut Canvas<'_>,
    origin: (i32, i32),
    size: (i32, i32),
    fg: [u8; 3],
) {
    let (bolt_w, bolt_h) = size;
    let wf = bolt_w.max(6) as f32;
    let hf = bolt_h.max(10) as f32;
    let aa = (12.0 / wf).max(0.9);
    for iy in 0..bolt_h {
        for ix in 0..bolt_w {
            let px = (ix as f32 + 0.5) * (12.0 / wf);
            let py = (iy as f32 + 0.5) * (18.0 / hf);
            let s1 = sd_segment(px, py, 7.6, 2.0, 3.2, 9.2);
            let s2 = sd_segment(px, py, 3.2, 9.2, 7.8, 9.2);
            let s3 = sd_segment(px, py, 7.8, 9.2, 4.4, 16.0);
            let d = s1.min(s2).min(s3);
            let cov = ((1.05 + aa * 0.5 - d) / aa).clamp(0.0, 1.0);
            if cov > 0.001 {
                canvas.blend(origin.0 + ix, origin.1 + iy, fg, cov);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextWeight {
    Regular,
    SemiBold,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TextStyle {
    pub px: f32,
    pub weight: TextWeight,
}

static GOLOS_REGULAR: OnceLock<Option<ab_glyph::FontRef<'static>>> = OnceLock::new();
static GOLOS_SEMIBOLD: OnceLock<Option<ab_glyph::FontRef<'static>>> = OnceLock::new();

fn golos_font(weight: TextWeight) -> Option<&'static ab_glyph::FontRef<'static>> {
    match weight {
        TextWeight::Regular => GOLOS_REGULAR
            .get_or_init(|| {
                ab_glyph::FontRef::try_from_slice(include_bytes!(
                    "../../assets/GolosText-Regular.ttf"
                ))
                .ok()
            })
            .as_ref(),
        TextWeight::SemiBold => GOLOS_SEMIBOLD
            .get_or_init(|| {
                ab_glyph::FontRef::try_from_slice(include_bytes!(
                    "../../assets/GolosText-SemiBold.ttf"
                ))
                .ok()
            })
            .as_ref(),
    }
}

fn safe_em_px(em_px: f32) -> f32 {
    if em_px.is_finite() { em_px } else { 12.0 }.clamp(6.0, 256.0)
}

fn ab_px_scale(font: &ab_glyph::FontRef<'_>, em_px: f32) -> PxScale {
    let em = font.units_per_em().unwrap_or(1000.0).max(1.0);
    PxScale::from(safe_em_px(em_px) * (font.height_unscaled() / em))
}

fn can_use_ab_glyph(font: &ab_glyph::FontRef<'_>, text: &str) -> bool {
    text.chars()
        .take(256)
        .all(|ch| matches!(ch, ' ' | '\u{00A0}') || font.glyph_id(ch).0 != 0)
}

unsafe fn create_fallback_gdi_font(style: TextStyle) -> HFONT {
    let face = wide_null("Segoe UI");
    let weight = match style.weight {
        TextWeight::Regular => FW_NORMAL as i32,
        TextWeight::SemiBold => FW_SEMIBOLD as i32,
    };
    CreateFontW(
        -(safe_em_px(style.px).round() as i32),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        ANTIALIASED_QUALITY as u32,
        (DEFAULT_PITCH | FF_SWISS) as u32,
        face.as_ptr(),
    )
}

fn encode_utf16_capped(text: &str, max_units: usize) -> Vec<u16> {
    let mut out = Vec::new();
    let mut buf = [0u16; 2];
    for ch in text.chars() {
        let encoded = ch.encode_utf16(&mut buf);
        if out.len().saturating_add(encoded.len()) > max_units {
            break;
        }
        out.extend_from_slice(encoded);
    }
    out
}

pub(crate) unsafe fn measure_text(mem_dc: *mut c_void, style: TextStyle, text: &str) -> (i32, i32) {
    if let Some(font) = golos_font(style.weight) {
        if can_use_ab_glyph(font, text) {
            let px_scale = ab_px_scale(font, style.px);
            let scaled = font.as_scaled(px_scale);
            let mut caret_x = 0.0_f32;
            let mut max_x = 0.0_f32;
            let mut prev: Option<ab_glyph::GlyphId> = None;
            for ch in text.chars().take(256) {
                let id = font.glyph_id(ch);
                if let Some(p) = prev {
                    caret_x += scaled.kern(p, id);
                }
                let glyph = id.with_scale_and_position(px_scale, ab_glyph::point(caret_x, 0.0));
                if let Some(outlined) = font.outline_glyph(glyph) {
                    max_x = max_x.max(outlined.px_bounds().max.x);
                }
                caret_x += scaled.h_advance(id);
                max_x = max_x.max(caret_x);
                prev = Some(id);
            }
            let h = (scaled.ascent() - scaled.descent())
                .ceil()
                .clamp(1.0, 256.0) as i32;
            let w = max_x.ceil().clamp(0.0, 2048.0) as i32;
            return (w, h);
        }
    }

    if mem_dc.is_null() {
        return (0, 0);
    }
    let hfont = create_fallback_gdi_font(style);
    if hfont.is_null() {
        return (0, 0);
    }
    let old_font = SelectObject(mem_dc, hfont);
    let utf16 = encode_utf16_capped(text, 256);
    let len = i32::try_from(utf16.len()).unwrap_or(0);
    let mut sz = SIZE { cx: 0, cy: 0 };
    if len > 0 {
        GetTextExtentPoint32W(mem_dc, utf16.as_ptr(), len, &mut sz);
    }
    SelectObject(mem_dc, old_font);
    DeleteObject(hfont);
    (sz.cx.clamp(0, 2048), sz.cy.clamp(0, 256))
}

pub(crate) fn overflow_badge_fg(light_theme: bool) -> [u8; 3] {
    if light_theme {
        [96, 108, 128]
    } else {
        [156, 166, 184]
    }
}

pub(crate) unsafe fn measure_item_texts(
    mem_dc: *mut c_void,
    style: TextStyle,
    items: &[WidgetItem],
) -> Vec<(String, i32, i32)> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let text = format_item_percent(item.percent);
        let (w, h) = measure_text(mem_dc, style, &text);
        out.push((text, w.clamp(0, 512), h.clamp(0, 256)));
    }
    out
}

pub(crate) unsafe fn draw_text(
    canvas: &mut Canvas<'_>,
    screen_dc: *mut c_void,
    style: TextStyle,
    text: &str,
    origin: (i32, i32),
    size: (i32, i32),
    fg: [u8; 3],
) {
    if text.is_empty() {
        return;
    }
    if let Some(font) = golos_font(style.weight) {
        if can_use_ab_glyph(font, text) {
            let px_scale = ab_px_scale(font, style.px);
            let scaled = font.as_scaled(px_scale);
            let cap_h = font
                .outline_glyph(font.glyph_id('H').with_scale(px_scale))
                .map(|g| -g.px_bounds().min.y)
                .unwrap_or(scaled.ascent() * 0.72);
            let baseline_y = (origin.1 as f32 + (size.1 as f32 + cap_h) * 0.5).round();
            let luma = 0.299 * fg[0] as f32 + 0.587 * fg[1] as f32 + 0.114 * fg[2] as f32;
            let t = ((luma - 96.0) / 64.0).clamp(0.0, 1.0);
            let gamma = 0.95 + t * (0.58 - 0.95);

            let mut caret_x = origin.0 as f32;
            let mut prev: Option<ab_glyph::GlyphId> = None;
            for ch in text.chars().take(256) {
                let id = font.glyph_id(ch);
                if let Some(p) = prev {
                    caret_x += scaled.kern(p, id);
                }
                let glyph =
                    id.with_scale_and_position(px_scale, ab_glyph::point(caret_x, baseline_y));
                if let Some(outlined) = font.outline_glyph(glyph) {
                    let bb = outlined.px_bounds();
                    let gx0 = bb.min.x.floor() as i32;
                    let gy0 = bb.min.y.floor() as i32;
                    outlined.draw(|dx, dy, v| {
                        if v > 0.004 {
                            if let (Ok(ix), Ok(iy)) = (i32::try_from(dx), i32::try_from(dy)) {
                                let cov = v.clamp(0.0, 1.0).powf(gamma);
                                canvas.blend(
                                    gx0.saturating_add(ix),
                                    gy0.saturating_add(iy),
                                    fg,
                                    cov,
                                );
                            }
                        }
                    });
                }
                caret_x += scaled.h_advance(id);
                prev = Some(id);
            }
            return;
        }
    }

    if screen_dc.is_null() {
        return;
    }
    let tmp_w = size.0.saturating_add(4).max(1);
    let tmp_h = size.1.saturating_add(4).max(1);
    if tmp_w <= 0 || tmp_h <= 0 || tmp_w > 2048 || tmp_h > 512 {
        return;
    }
    let Some(byte_len) = (tmp_w as usize)
        .checked_mul(tmp_h as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return;
    };
    let hfont = create_fallback_gdi_font(style);
    if hfont.is_null() {
        return;
    }
    let tmp_dc = CreateCompatibleDC(screen_dc);
    if tmp_dc.is_null() {
        DeleteObject(hfont);
        return;
    }

    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = tmp_w;
    bmi.bmiHeader.biHeight = -tmp_h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut bits: *mut c_void = null_mut();
    let hbm = CreateDIBSection(tmp_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if hbm.is_null() || bits.is_null() {
        DeleteDC(tmp_dc);
        DeleteObject(hfont);
        return;
    }

    let old_bm = SelectObject(tmp_dc, hbm);
    let old_font = SelectObject(tmp_dc, hfont);
    SetBkMode(tmp_dc, OPAQUE as i32);
    SetBkColor(tmp_dc, 0x0000_0000);
    SetTextColor(tmp_dc, 0x00FF_FFFF);

    let utf16 = encode_utf16_capped(text, 256);
    let len = i32::try_from(utf16.len()).unwrap_or(0);
    if len > 0 {
        TextOutW(tmp_dc, 0, 0, utf16.as_ptr(), len);
    }
    GdiFlush();

    let src = std::slice::from_raw_parts(bits.cast::<u8>(), byte_len);
    for ty in 0..tmp_h {
        for tx in 0..tmp_w {
            let sidx = (ty as usize * tmp_w as usize + tx as usize) * 4;
            let b = src[sidx] as f32;
            let g = src[sidx + 1] as f32;
            let r = src[sidx + 2] as f32;
            let cov = (r + g + b) / (3.0 * 255.0);
            if cov > 0.004 {
                canvas.blend(
                    origin.0.saturating_add(tx),
                    origin.1.saturating_add(ty),
                    fg,
                    cov.clamp(0.0, 1.0),
                );
            }
        }
    }

    SelectObject(tmp_dc, old_font);
    SelectObject(tmp_dc, old_bm);
    DeleteObject(hbm);
    DeleteObject(hfont);
    DeleteDC(tmp_dc);
}

struct ThemeColors {
    track_fg: [u8; 3],
    track_alpha: f32,
    ring_track_alpha: f32,
    divider_alpha: f32,
}

impl ThemeColors {
    fn from_light(light_theme: bool) -> Self {
        Self {
            track_fg: if light_theme {
                [0u8, 0, 0]
            } else {
                [255u8, 255, 255]
            },
            track_alpha: if light_theme { 0.13 } else { 0.15 },
            ring_track_alpha: if light_theme { 0.14 } else { 0.16 },
            divider_alpha: if light_theme { 0.11 } else { 0.10 },
        }
    }
}

struct HorizontalSpec {
    font_px: i32,
    icon_size: i32,
    ring_diam: i32,
    ring_stroke: f32,
    gap: i32,
    bolt_w: i32,
    bolt_h: i32,
    bolt_gap: i32,
    item_gap: i32,
    pad_x: i32,
    bar_h: i32,
    bar_gap: i32,
    bar_bottom: i32,
    row_gap: i32,
    divider_h: i32,
    compact_two_line: bool,
    target_h: i32,
}

fn horizontal_spec(
    style: TaskbarStyle,
    mode: LayoutMode,
    logical_h: f32,
    s: f32,
) -> HorizontalSpec {
    let small = mode == LayoutMode::HorizontalSmall;
    match style {
        TaskbarStyle::MicroBar => HorizontalSpec {
            font_px: ((if small { 11.5 } else { 12.5 }) * s).round() as i32,
            icon_size: ((if small { 13.0 } else { 15.0 }) * s).round() as i32,
            ring_diam: 0,
            ring_stroke: 0.0,
            gap: ((if small { 4.0 } else { 5.0 }) * s).round() as i32,
            bolt_w: ((if small { 7.0 } else { 8.0 }) * s).round() as i32,
            bolt_h: ((if small { 10.0 } else { 11.0 }) * s).round() as i32,
            bolt_gap: (2.0 * s).round() as i32,
            item_gap: ((if small { 12.0 } else { 15.0 }) * s).round() as i32,
            pad_x: ((if small { 8.0 } else { 10.0 }) * s).round() as i32,
            bar_h: ((if small { 2.0 } else { 2.2 }) * s).round().max(2.0) as i32,
            bar_gap: ((if small { 2.0 } else { 3.0 }) * s).round() as i32,
            bar_bottom: ((if small { 2.0 } else { 4.0 }) * s).round() as i32,
            row_gap: 0,
            divider_h: ((if small { 11.0 } else { 13.0 }) * s).round() as i32,
            compact_two_line: false,
            target_h: ((if small { 30.0 } else { 36.0 }) * s).round() as i32,
        },
        TaskbarStyle::MiniRing => {
            let rd_logical = if !small {
                22.0
            } else if logical_h >= 34.0 {
                20.0
            } else {
                18.0
            };
            let ring_diam = (rd_logical * s).round() as i32;
            HorizontalSpec {
                font_px: ((if small { 11.5 } else { 12.5 }) * s).round() as i32,
                icon_size: (ring_diam as f32 * if small { 0.50 } else { 0.52 }).round() as i32,
                ring_diam,
                ring_stroke: (if small { 1.9 } else { 2.1 }) * s,
                gap: ((if small { 4.0 } else { 5.0 }) * s).round() as i32,
                bolt_w: ((if small { 7.0 } else { 8.0 }) * s).round() as i32,
                bolt_h: ((if small { 10.0 } else { 11.0 }) * s).round() as i32,
                bolt_gap: (2.0 * s).round() as i32,
                item_gap: ((if small { 11.0 } else { 14.0 }) * s).round() as i32,
                pad_x: ((if small { 7.0 } else { 9.0 }) * s).round() as i32,
                bar_h: 0,
                bar_gap: 0,
                bar_bottom: 0,
                row_gap: 0,
                divider_h: ((if small { 12.0 } else { 14.0 }) * s).round() as i32,
                compact_two_line: false,
                target_h: ((if small { 30.0 } else { 36.0 }) * s).round() as i32,
            }
        }
        TaskbarStyle::Compact => {
            if small && logical_h < 36.0 {
                // Auto-fallback to tight single-line so text never shrinks into an unreadable smudge.
                HorizontalSpec {
                    font_px: (11.5 * s).round() as i32,
                    icon_size: (13.0 * s).round() as i32,
                    ring_diam: 0,
                    ring_stroke: 0.0,
                    gap: (4.0 * s).round() as i32,
                    bolt_w: (7.0 * s).round() as i32,
                    bolt_h: (10.0 * s).round() as i32,
                    bolt_gap: (2.0 * s).round() as i32,
                    item_gap: (10.0 * s).round() as i32,
                    pad_x: (7.0 * s).round() as i32,
                    bar_h: 0,
                    bar_gap: 0,
                    bar_bottom: 0,
                    row_gap: 0,
                    divider_h: (11.0 * s).round() as i32,
                    compact_two_line: false,
                    target_h: (28.0 * s).round() as i32,
                }
            } else {
                HorizontalSpec {
                    font_px: ((if small { 10.5 } else { 11.5 }) * s).round() as i32,
                    icon_size: ((if small { 11.0 } else { 13.0 }) * s).round() as i32,
                    ring_diam: 0,
                    ring_stroke: 0.0,
                    gap: (2.0 * s).round() as i32,
                    bolt_w: ((if small { 5.5 } else { 6.0 }) * s).round() as i32,
                    bolt_h: ((if small { 8.0 } else { 9.0 }) * s).round() as i32,
                    bolt_gap: (2.0 * s).round() as i32,
                    item_gap: ((if small { 10.0 } else { 12.0 }) * s).round() as i32,
                    pad_x: ((if small { 7.0 } else { 8.0 }) * s).round() as i32,
                    bar_h: 0,
                    bar_gap: 0,
                    bar_bottom: 0,
                    row_gap: ((if small { 1.0 } else { 2.0 }) * s).round() as i32,
                    divider_h: ((if small { 13.0 } else { 16.0 }) * s).round() as i32,
                    compact_two_line: true,
                    target_h: ((if small { 32.0 } else { 36.0 }) * s).round() as i32,
                }
            }
        }
        TaskbarStyle::Minimal => HorizontalSpec {
            font_px: ((if small { 11.5 } else { 12.5 }) * s).round() as i32,
            icon_size: ((if small { 13.0 } else { 15.0 }) * s).round() as i32,
            ring_diam: 0,
            ring_stroke: 0.0,
            gap: ((if small { 4.0 } else { 5.0 }) * s).round() as i32,
            bolt_w: ((if small { 7.0 } else { 8.0 }) * s).round() as i32,
            bolt_h: ((if small { 10.0 } else { 11.0 }) * s).round() as i32,
            bolt_gap: (2.0 * s).round() as i32,
            item_gap: ((if small { 12.0 } else { 15.0 }) * s).round() as i32,
            pad_x: ((if small { 8.0 } else { 10.0 }) * s).round() as i32,
            bar_h: 0,
            bar_gap: 0,
            bar_bottom: 0,
            row_gap: 0,
            divider_h: ((if small { 11.0 } else { 13.0 }) * s).round() as i32,
            compact_two_line: false,
            target_h: ((if small { 28.0 } else { 34.0 }) * s).round() as i32,
        },
    }
}

unsafe fn render_horizontal(
    params: &RenderParams<'_>,
    mode: LayoutMode,
    screen_dc: *mut c_void,
    mem_dc: *mut c_void,
) -> Option<(i32, i32, Vec<u8>)> {
    let s = params.geom.scale();
    let tray_h = params.geom.tray_height().max(20);
    let spec = horizontal_spec(params.style, mode, params.geom.logical_thickness(), s);
    let pct_style = TextStyle {
        px: spec.font_px as f32,
        weight: TextWeight::SemiBold,
    };
    let badge_style = TextStyle {
        px: spec.font_px as f32,
        weight: TextWeight::Regular,
    };
    let texts = measure_item_texts(mem_dc, pct_style, params.items);

    let min_compact_slot = (28.0 * s).round() as i32;
    let mut slot_widths: Vec<i32> = Vec::with_capacity(params.items.len());
    let mut max_text_h = spec.icon_size;

    for (item, (_, tw, th)) in params.items.iter().zip(texts.iter()) {
        max_text_h = max_text_h.max(*th);
        let charging = item.charging == ChargingState::Charging;
        let slot_w = if spec.compact_two_line {
            let top_w = spec.icon_size
                + if charging {
                    spec.bolt_gap + spec.bolt_w
                } else {
                    0
                };
            top_w.max(*tw).max(min_compact_slot)
        } else if params.style == TaskbarStyle::MiniRing {
            spec.ring_diam
                + spec.gap
                + *tw
                + if charging {
                    spec.bolt_gap + spec.bolt_w
                } else {
                    0
                }
        } else {
            spec.icon_size
                + spec.gap
                + *tw
                + if charging {
                    spec.bolt_gap + spec.bolt_w
                } else {
                    0
                }
        };
        slot_widths.push(slot_w);
    }

    let est_badge_text = format!(
        "+{}",
        params.overflow_count.saturating_add(params.items.len())
    );
    let (est_badge_w, _) = measure_text(mem_dc, badge_style, &est_badge_text);
    let (shown_count, final_overflow) = fit_visible_count(
        &slot_widths,
        spec.item_gap,
        spec.pad_x.saturating_mul(2),
        max_widget_span(params.geom),
        params.overflow_count,
        est_badge_w,
    );
    if shown_count == 0 {
        return None;
    }

    let badge = if final_overflow > 0 {
        let label = format!("+{final_overflow}");
        let (bw, bh) = measure_text(mem_dc, badge_style, &label);
        max_text_h = max_text_h.max(bh);
        Some((label, bw, bh))
    } else {
        None
    };

    let mut total_w = spec.pad_x.saturating_mul(2);
    for (idx, &slot_w) in slot_widths[..shown_count].iter().enumerate() {
        total_w = total_w.saturating_add(slot_w);
        if idx + 1 < shown_count {
            total_w = total_w.saturating_add(spec.item_gap);
        }
    }
    if let Some((_, badge_tw, _)) = &badge {
        total_w = total_w
            .saturating_add(spec.item_gap)
            .saturating_add(*badge_tw);
    }

    let content_h = match params.style {
        TaskbarStyle::MicroBar => {
            max_text_h + spec.bar_gap + spec.bar_h + spec.bar_bottom + (4.0 * s) as i32
        }
        TaskbarStyle::MiniRing => spec.ring_diam.max(max_text_h) + (6.0 * s) as i32,
        TaskbarStyle::Compact if spec.compact_two_line => {
            spec.icon_size + spec.row_gap + max_text_h + (6.0 * s) as i32
        }
        TaskbarStyle::Compact | TaskbarStyle::Minimal => max_text_h + (6.0 * s) as i32,
    };

    let max_h = (tray_h - 4).max((22.0 * s) as i32);
    let widget_w = total_w.clamp(36, 4096);
    let widget_h = if mode == LayoutMode::HorizontalSmall {
        spec.target_h
            .max(content_h)
            .clamp((22.0 * s) as i32, (34.0 * s) as i32)
            .min(max_h)
    } else {
        spec.target_h.max(content_h).min(max_h)
    }
    .clamp(16, 4096);

    let byte_len = (widget_w as usize)
        .checked_mul(widget_h as usize)
        .and_then(|n| n.checked_mul(4))?;
    let mut pixels = vec![0u8; byte_len];
    for px in pixels.as_chunks_mut::<4>().0 {
        *px = [0, 0, 0, 1];
    }

    {
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width: widget_w as usize,
            height: widget_h as usize,
        };
        let colors = ThemeColors::from_light(params.light_theme);

        if params.repositioning {
            draw_reposition_outline(&mut canvas, params.light_theme, params.pressed, s);
        } else if params.hovered || params.pressed {
            draw_hover_backdrop(&mut canvas, params.light_theme, params.pressed, s);
        }

        let divider_y = (widget_h - spec.divider_h) / 2;
        let mut cur_x = spec.pad_x;

        for (idx, ((item, (text, tw, th)), slot_w)) in params.items[..shown_count]
            .iter()
            .zip(texts[..shown_count].iter())
            .zip(slot_widths[..shown_count].iter())
            .enumerate()
        {
            let pct = item.percent.unwrap_or(0).min(100);
            let palette =
                resolve_item_palette(pct, item.charging, params.light_theme, params.low_threshold);
            let charging = item.charging == ChargingState::Charging;
            let item_x0 = cur_x;

            match params.style {
                TaskbarStyle::MicroBar => {
                    let bar_y = widget_h - spec.bar_bottom - spec.bar_h;
                    let row_area_h = (bar_y - spec.bar_gap).max(max_text_h);
                    let y_nudge = (1.0 * s).round() as i32;

                    let icon_y = (row_area_h - spec.icon_size) / 2 + y_nudge;
                    draw_category_icon(
                        &mut canvas,
                        (cur_x, icon_y),
                        spec.icon_size,
                        item.category,
                        palette.icon_fg,
                        palette.icon_alpha,
                    );
                    let mut x = cur_x + spec.icon_size + spec.gap;

                    let text_y = (row_area_h - *th) / 2 + y_nudge;
                    draw_text(
                        &mut canvas,
                        screen_dc,
                        pct_style,
                        text,
                        (x, text_y),
                        (*tw, *th),
                        palette.text_fg,
                    );
                    x += *tw;

                    if charging {
                        x += spec.bolt_gap;
                        let bolt_y = (row_area_h - spec.bolt_h) / 2 + y_nudge;
                        draw_charging_bolt(
                            &mut canvas,
                            (x, bolt_y),
                            (spec.bolt_w, spec.bolt_h),
                            palette.bolt_fg,
                        );
                    }

                    draw_battery_bar(
                        &mut canvas,
                        item_x0,
                        bar_y,
                        *slot_w,
                        spec.bar_h,
                        pct,
                        colors.track_fg,
                        colors.track_alpha,
                        palette.bar_fg,
                    );
                }
                TaskbarStyle::MiniRing => {
                    let ring_y = (widget_h - spec.ring_diam) / 2;
                    let cx = cur_x as f32 + spec.ring_diam as f32 * 0.5;
                    let cy = ring_y as f32 + spec.ring_diam as f32 * 0.5;
                    let radius =
                        (spec.ring_diam as f32 * 0.5 - spec.ring_stroke * 0.5 - 0.5).max(3.0);

                    draw_mini_ring(
                        &mut canvas,
                        cx,
                        cy,
                        radius,
                        spec.ring_stroke,
                        pct,
                        colors.track_fg,
                        colors.ring_track_alpha,
                        palette.bar_fg,
                    );

                    draw_category_icon_centered(
                        &mut canvas,
                        cx,
                        cy,
                        spec.icon_size as f32,
                        item.category,
                        palette.icon_fg,
                        palette.icon_alpha,
                    );

                    let mut x = cur_x + spec.ring_diam + spec.gap;
                    let text_y = (widget_h - *th) / 2;
                    draw_text(
                        &mut canvas,
                        screen_dc,
                        pct_style,
                        text,
                        (x, text_y),
                        (*tw, *th),
                        palette.text_fg,
                    );
                    x += *tw;

                    if charging {
                        x += spec.bolt_gap;
                        let bolt_y = (widget_h - spec.bolt_h) / 2;
                        draw_charging_bolt(
                            &mut canvas,
                            (x, bolt_y),
                            (spec.bolt_w, spec.bolt_h),
                            palette.bolt_fg,
                        );
                    }
                }
                TaskbarStyle::Compact if spec.compact_two_line => {
                    let block_h = spec.icon_size + spec.row_gap + *th;
                    let top_y = (widget_h - block_h) / 2;
                    let top_w = spec.icon_size
                        + if charging {
                            spec.bolt_gap + spec.bolt_w
                        } else {
                            0
                        };
                    let top_x = cur_x + (*slot_w - top_w) / 2;
                    draw_category_icon(
                        &mut canvas,
                        (top_x, top_y),
                        spec.icon_size,
                        item.category,
                        palette.icon_fg,
                        palette.icon_alpha,
                    );
                    if charging {
                        let bx = top_x + spec.icon_size + spec.bolt_gap;
                        let by = top_y + (spec.icon_size - spec.bolt_h) / 2;
                        draw_charging_bolt(
                            &mut canvas,
                            (bx, by),
                            (spec.bolt_w, spec.bolt_h),
                            palette.bolt_fg,
                        );
                    }
                    let text_x = cur_x + (*slot_w - *tw) / 2;
                    let text_y = top_y + spec.icon_size + spec.row_gap;
                    draw_text(
                        &mut canvas,
                        screen_dc,
                        pct_style,
                        text,
                        (text_x, text_y),
                        (*tw, *th),
                        palette.text_fg,
                    );
                }
                TaskbarStyle::Compact | TaskbarStyle::Minimal => {
                    let icon_y = (widget_h - spec.icon_size) / 2;
                    draw_category_icon(
                        &mut canvas,
                        (cur_x, icon_y),
                        spec.icon_size,
                        item.category,
                        palette.icon_fg,
                        palette.icon_alpha,
                    );
                    let mut x = cur_x + spec.icon_size + spec.gap;
                    let text_y = (widget_h - *th) / 2;
                    draw_text(
                        &mut canvas,
                        screen_dc,
                        pct_style,
                        text,
                        (x, text_y),
                        (*tw, *th),
                        palette.text_fg,
                    );
                    x += *tw;
                    if charging {
                        x += spec.bolt_gap;
                        let bolt_y = (widget_h - spec.bolt_h) / 2;
                        draw_charging_bolt(
                            &mut canvas,
                            (x, bolt_y),
                            (spec.bolt_w, spec.bolt_h),
                            palette.bolt_fg,
                        );
                    }
                }
            }

            cur_x += *slot_w;
            if idx + 1 < shown_count || badge.is_some() {
                let div_x = cur_x + spec.item_gap / 2;
                draw_vertical_divider(
                    &mut canvas,
                    div_x,
                    divider_y,
                    spec.divider_h,
                    colors.track_fg,
                    colors.divider_alpha,
                );
                cur_x += spec.item_gap;
            }
        }

        if let Some((badge_text, badge_tw, badge_th)) = &badge {
            let badge_y = (widget_h - *badge_th) / 2;
            draw_text(
                &mut canvas,
                screen_dc,
                badge_style,
                badge_text,
                (cur_x, badge_y),
                (*badge_tw, *badge_th),
                overflow_badge_fg(params.light_theme),
            );
        }
    }

    Some((widget_w, widget_h, pixels))
}

unsafe fn render_vertical(
    params: &RenderParams<'_>,
    mode: LayoutMode,
    screen_dc: *mut c_void,
    mem_dc: *mut c_void,
) -> Option<(i32, i32, Vec<u8>)> {
    let s = params.geom.scale();
    let tray_w = params.geom.tray_width();
    let tray_h = params.geom.tray_height();
    let logical_w = params.geom.logical_thickness();
    let narrow = mode == LayoutMode::VerticalNarrow;

    let widget_w = if narrow {
        (tray_w - (4.0 * s).round() as i32).max((32.0 * s).round() as i32)
    } else {
        (tray_w - (6.0 * s).round() as i32)
            .clamp((50.0 * s).round() as i32, (78.0 * s).round() as i32)
    };

    let font_px = if narrow
        || (params.style == TaskbarStyle::MiniRing && widget_w < (64.0 * s).round() as i32)
    {
        (11.0 * s).round() as i32
    } else {
        (11.5 * s).round() as i32
    };
    let pct_style = TextStyle {
        px: font_px as f32,
        weight: TextWeight::SemiBold,
    };
    let badge_style = TextStyle {
        px: font_px as f32,
        weight: TextWeight::Regular,
    };
    let texts = measure_item_texts(mem_dc, pct_style, params.items);
    let max_tw = texts.iter().map(|(_, tw, _)| *tw).max().unwrap_or(24);
    let max_th = texts.iter().map(|(_, _, th)| *th).max().unwrap_or(13);

    let bolt_w = (6.0 * s).round() as i32;
    let bolt_h = (9.0 * s).round() as i32;
    let bolt_gap = (2.0 * s).round() as i32;
    let gap_x = (3.0 * s).round() as i32;
    let row_gap = (2.0 * s).round() as i32;
    let bar_h = (2.0 * s).round().max(2.0) as i32;
    let bar_gap = (3.0 * s).round() as i32;
    let pad_y = ((if narrow { 7.0 } else { 8.0 }) * s).round() as i32;
    let item_gap = ((if narrow { 9.0 } else { 10.0 }) * s).round() as i32;

    // Determine whether MiniRing fits side-by-side on VerticalStandard or stacks vertically.
    let ring_diam = if narrow {
        ((if logical_w < 44.0 { 18.0 } else { 20.0 }) * s).round() as i32
    } else if widget_w >= (64.0 * s).round() as i32 {
        (20.0 * s).round() as i32
    } else {
        (18.0 * s).round() as i32
    };
    let ring_stroke = (1.9 * s).max(1.6);
    let ring_inner_icon = (ring_diam as f32 * 0.50).round() as i32;
    let ring_side_by_side =
        !narrow && (ring_diam + gap_x + max_tw + (8.0 * s).round() as i32 <= widget_w);

    let icon_size =
        if narrow && matches!(params.style, TaskbarStyle::Compact | TaskbarStyle::Minimal) {
            (12.5 * s).round() as i32
        } else {
            (13.0 * s).round() as i32
        };

    let stacked_layout = narrow
        || params.style == TaskbarStyle::Compact
        || (params.style == TaskbarStyle::MiniRing && !ring_side_by_side);

    let slot_h = match params.style {
        TaskbarStyle::MicroBar => {
            if stacked_layout {
                icon_size + row_gap + max_th + bar_gap + bar_h
            } else {
                icon_size.max(max_th) + bar_gap + bar_h
            }
        }
        TaskbarStyle::MiniRing => {
            if ring_side_by_side {
                ring_diam.max(max_th)
            } else {
                ring_diam + row_gap + max_th
            }
        }
        TaskbarStyle::Compact => icon_size + row_gap + max_th,
        TaskbarStyle::Minimal => {
            if stacked_layout {
                icon_size + row_gap + max_th
            } else {
                icon_size.max(max_th)
            }
        }
    };

    let slot_heights = vec![slot_h; params.items.len()];
    let (shown_count, final_overflow) = fit_visible_count(
        &slot_heights,
        item_gap,
        pad_y.saturating_mul(2),
        max_widget_span(params.geom),
        params.overflow_count,
        max_th,
    );
    if shown_count == 0 {
        return None;
    }

    let badge = if final_overflow > 0 {
        let label = format!("+{final_overflow}");
        let (bw, bh) = measure_text(mem_dc, badge_style, &label);
        Some((label, bw, bh))
    } else {
        None
    };

    let count = shown_count as i32;
    let mut raw_h = pad_y
        .saturating_mul(2)
        .saturating_add(count.saturating_mul(slot_h))
        .saturating_add((count - 1).max(0).saturating_mul(item_gap));
    if let Some((_, _, badge_th)) = &badge {
        raw_h = raw_h.saturating_add(item_gap).saturating_add(*badge_th);
    }
    let widget_w = widget_w.clamp(24, 4096);
    let widget_h = raw_h.min(tray_h.saturating_sub(8).max(32)).clamp(32, 4096);

    let byte_len = (widget_w as usize)
        .checked_mul(widget_h as usize)
        .and_then(|n| n.checked_mul(4))?;
    let mut pixels = vec![0u8; byte_len];
    for px in pixels.as_chunks_mut::<4>().0 {
        *px = [0, 0, 0, 1];
    }

    {
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width: widget_w as usize,
            height: widget_h as usize,
        };
        let colors = ThemeColors::from_light(params.light_theme);

        if params.repositioning {
            draw_reposition_outline(&mut canvas, params.light_theme, params.pressed, s);
        } else if params.hovered || params.pressed {
            draw_hover_backdrop(&mut canvas, params.light_theme, params.pressed, s);
        }

        let div_pad = ((if narrow { 5.0 } else { 7.0 }) * s).round() as i32;
        let div_w = (widget_w - div_pad * 2).max(8);
        let mut cur_y = pad_y;

        for (idx, (item, (text, tw, th))) in params.items[..shown_count]
            .iter()
            .zip(texts[..shown_count].iter())
            .enumerate()
        {
            let pct = item.percent.unwrap_or(0).min(100);
            let palette =
                resolve_item_palette(pct, item.charging, params.light_theme, params.low_threshold);
            let charging = item.charging == ChargingState::Charging;
            let show_stacked_bolt = charging && (!narrow || logical_w >= 46.0);

            match params.style {
                TaskbarStyle::MicroBar => {
                    if stacked_layout {
                        let top_w = icon_size
                            + if show_stacked_bolt {
                                bolt_gap + bolt_w
                            } else {
                                0
                            };
                        let top_x = (widget_w - top_w) / 2;
                        draw_category_icon(
                            &mut canvas,
                            (top_x, cur_y),
                            icon_size,
                            item.category,
                            palette.icon_fg,
                            palette.icon_alpha,
                        );
                        if show_stacked_bolt {
                            let bx = top_x + icon_size + bolt_gap;
                            let by = cur_y + (icon_size - bolt_h) / 2;
                            draw_charging_bolt(
                                &mut canvas,
                                (bx, by),
                                (bolt_w, bolt_h),
                                palette.bolt_fg,
                            );
                        }
                        let text_x = (widget_w - *tw) / 2;
                        let text_y = cur_y + icon_size + row_gap;
                        draw_text(
                            &mut canvas,
                            screen_dc,
                            pct_style,
                            text,
                            (text_x, text_y),
                            (*tw, *th),
                            palette.text_fg,
                        );
                        let bar_pad = (4.0 * s).round() as i32;
                        let bar_w = (widget_w - bar_pad * 2).max(12);
                        let bar_y = text_y + max_th + bar_gap;
                        draw_battery_bar(
                            &mut canvas,
                            bar_pad,
                            bar_y,
                            bar_w,
                            bar_h,
                            pct,
                            colors.track_fg,
                            colors.track_alpha,
                            palette.bar_fg,
                        );
                    } else {
                        let base_row_w = icon_size + gap_x + *tw;
                        let fit_bolt = charging
                            && (base_row_w + bolt_gap + bolt_w <= widget_w - (6.0 * s) as i32);
                        let row_w = base_row_w + if fit_bolt { bolt_gap + bolt_w } else { 0 };
                        let row_h = icon_size.max(max_th);
                        let mut x = (widget_w - row_w) / 2;

                        draw_category_icon(
                            &mut canvas,
                            (x, cur_y + (row_h - icon_size) / 2),
                            icon_size,
                            item.category,
                            palette.icon_fg,
                            palette.icon_alpha,
                        );
                        x += icon_size + gap_x;
                        draw_text(
                            &mut canvas,
                            screen_dc,
                            pct_style,
                            text,
                            (x, cur_y + (row_h - *th) / 2),
                            (*tw, *th),
                            palette.text_fg,
                        );
                        if fit_bolt {
                            x += *tw + bolt_gap;
                            draw_charging_bolt(
                                &mut canvas,
                                (x, cur_y + (row_h - bolt_h) / 2),
                                (bolt_w, bolt_h),
                                palette.bolt_fg,
                            );
                        }
                        let bar_pad = (6.0 * s).round() as i32;
                        let bar_w = (widget_w - bar_pad * 2).max(16);
                        let bar_y = cur_y + row_h + bar_gap;
                        draw_battery_bar(
                            &mut canvas,
                            bar_pad,
                            bar_y,
                            bar_w,
                            bar_h,
                            pct,
                            colors.track_fg,
                            colors.track_alpha,
                            palette.bar_fg,
                        );
                    }
                }
                TaskbarStyle::MiniRing => {
                    if ring_side_by_side {
                        let base_row_w = ring_diam + gap_x + *tw;
                        let fit_bolt = charging
                            && (base_row_w + bolt_gap + bolt_w <= widget_w - (4.0 * s) as i32);
                        let row_w = base_row_w + if fit_bolt { bolt_gap + bolt_w } else { 0 };
                        let row_h = ring_diam.max(max_th);
                        let mut x = (widget_w - row_w) / 2;
                        let ry = cur_y + (row_h - ring_diam) / 2;
                        let cx = x as f32 + ring_diam as f32 * 0.5;
                        let cy = ry as f32 + ring_diam as f32 * 0.5;
                        let radius = (ring_diam as f32 * 0.5 - ring_stroke * 0.5 - 0.5).max(3.0);

                        draw_mini_ring(
                            &mut canvas,
                            cx,
                            cy,
                            radius,
                            ring_stroke,
                            pct,
                            colors.track_fg,
                            colors.ring_track_alpha,
                            palette.bar_fg,
                        );
                        draw_category_icon_centered(
                            &mut canvas,
                            cx,
                            cy,
                            ring_inner_icon as f32,
                            item.category,
                            palette.icon_fg,
                            palette.icon_alpha,
                        );
                        x += ring_diam + gap_x;
                        draw_text(
                            &mut canvas,
                            screen_dc,
                            pct_style,
                            text,
                            (x, cur_y + (row_h - *th) / 2),
                            (*tw, *th),
                            palette.text_fg,
                        );
                        if fit_bolt {
                            x += *tw + bolt_gap;
                            draw_charging_bolt(
                                &mut canvas,
                                (x, cur_y + (row_h - bolt_h) / 2),
                                (bolt_w, bolt_h),
                                palette.bolt_fg,
                            );
                        }
                    } else {
                        let rx = (widget_w - ring_diam) / 2;
                        let cx = rx as f32 + ring_diam as f32 * 0.5;
                        let cy = cur_y as f32 + ring_diam as f32 * 0.5;
                        let radius = (ring_diam as f32 * 0.5 - ring_stroke * 0.5 - 0.5).max(3.0);

                        draw_mini_ring(
                            &mut canvas,
                            cx,
                            cy,
                            radius,
                            ring_stroke,
                            pct,
                            colors.track_fg,
                            colors.ring_track_alpha,
                            palette.bar_fg,
                        );
                        draw_category_icon_centered(
                            &mut canvas,
                            cx,
                            cy,
                            ring_inner_icon as f32,
                            item.category,
                            palette.icon_fg,
                            palette.icon_alpha,
                        );
                        let text_x = (widget_w - *tw) / 2;
                        let text_y = cur_y + ring_diam + row_gap;
                        draw_text(
                            &mut canvas,
                            screen_dc,
                            pct_style,
                            text,
                            (text_x, text_y),
                            (*tw, *th),
                            palette.text_fg,
                        );
                    }
                }
                TaskbarStyle::Compact => {
                    let omit_bolt_charging = charging && !show_stacked_bolt;
                    let (icon_fg, icon_alpha) = if omit_bolt_charging {
                        (palette.bolt_fg, 0.94)
                    } else {
                        (palette.icon_fg, palette.icon_alpha)
                    };
                    let top_w = icon_size
                        + if show_stacked_bolt {
                            bolt_gap + bolt_w
                        } else {
                            0
                        };
                    let top_x = (widget_w - top_w) / 2;
                    draw_category_icon(
                        &mut canvas,
                        (top_x, cur_y),
                        icon_size,
                        item.category,
                        icon_fg,
                        icon_alpha,
                    );
                    if show_stacked_bolt {
                        let bx = top_x + icon_size + bolt_gap;
                        let by = cur_y + (icon_size - bolt_h) / 2;
                        draw_charging_bolt(
                            &mut canvas,
                            (bx, by),
                            (bolt_w, bolt_h),
                            palette.bolt_fg,
                        );
                    }
                    let text_x = (widget_w - *tw) / 2;
                    let text_y = cur_y + icon_size + row_gap;
                    draw_text(
                        &mut canvas,
                        screen_dc,
                        pct_style,
                        text,
                        (text_x, text_y),
                        (*tw, *th),
                        palette.text_fg,
                    );
                }
                TaskbarStyle::Minimal => {
                    if stacked_layout {
                        let omit_bolt_charging = charging && !show_stacked_bolt;
                        let (icon_fg, icon_alpha) = if omit_bolt_charging {
                            (palette.bolt_fg, 0.94)
                        } else {
                            (palette.icon_fg, palette.icon_alpha)
                        };
                        let top_w = icon_size
                            + if show_stacked_bolt {
                                bolt_gap + bolt_w
                            } else {
                                0
                            };
                        let top_x = (widget_w - top_w) / 2;
                        draw_category_icon(
                            &mut canvas,
                            (top_x, cur_y),
                            icon_size,
                            item.category,
                            icon_fg,
                            icon_alpha,
                        );
                        if show_stacked_bolt {
                            let bx = top_x + icon_size + bolt_gap;
                            let by = cur_y + (icon_size - bolt_h) / 2;
                            draw_charging_bolt(
                                &mut canvas,
                                (bx, by),
                                (bolt_w, bolt_h),
                                palette.bolt_fg,
                            );
                        }
                        let text_x = (widget_w - *tw) / 2;
                        let text_y = cur_y + icon_size + row_gap;
                        draw_text(
                            &mut canvas,
                            screen_dc,
                            pct_style,
                            text,
                            (text_x, text_y),
                            (*tw, *th),
                            palette.text_fg,
                        );
                    } else {
                        let base_row_w = icon_size + gap_x + *tw;
                        let fit_bolt = charging
                            && (base_row_w + bolt_gap + bolt_w <= widget_w - (6.0 * s) as i32);
                        let (icon_fg, icon_alpha) = if charging && !fit_bolt {
                            (palette.bolt_fg, 0.94)
                        } else {
                            (palette.icon_fg, palette.icon_alpha)
                        };
                        let row_w = base_row_w + if fit_bolt { bolt_gap + bolt_w } else { 0 };
                        let row_h = icon_size.max(max_th);
                        let mut x = (widget_w - row_w) / 2;

                        draw_category_icon(
                            &mut canvas,
                            (x, cur_y + (row_h - icon_size) / 2),
                            icon_size,
                            item.category,
                            icon_fg,
                            icon_alpha,
                        );
                        x += icon_size + gap_x;
                        draw_text(
                            &mut canvas,
                            screen_dc,
                            pct_style,
                            text,
                            (x, cur_y + (row_h - *th) / 2),
                            (*tw, *th),
                            palette.text_fg,
                        );
                        if fit_bolt {
                            x += *tw + bolt_gap;
                            draw_charging_bolt(
                                &mut canvas,
                                (x, cur_y + (row_h - bolt_h) / 2),
                                (bolt_w, bolt_h),
                                palette.bolt_fg,
                            );
                        }
                    }
                }
            }

            cur_y += slot_h;
            if idx + 1 < shown_count || badge.is_some() {
                let div_y = cur_y + item_gap / 2;
                draw_horizontal_divider(
                    &mut canvas,
                    div_pad,
                    div_y,
                    div_w,
                    colors.track_fg,
                    colors.divider_alpha,
                );
                cur_y += item_gap;
            }
        }

        if let Some((badge_text, badge_tw, badge_th)) = &badge {
            let badge_x = (widget_w - *badge_tw) / 2;
            draw_text(
                &mut canvas,
                screen_dc,
                badge_style,
                badge_text,
                (badge_x, cur_y),
                (*badge_tw, *badge_th),
                overflow_badge_fg(params.light_theme),
            );
        }
    }

    Some((widget_w, widget_h, pixels))
}

/// Copies a premultiplied BGRA buffer into a 32-bit DIB section and presents it via
/// `UpdateLayeredWindow` + `SetWindowPos`, restoring and releasing the temporary bitmap cleanly.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn present_layered_bitmap(
    hwnd: HWND,
    mem_dc: *mut c_void,
    width: i32,
    height: i32,
    x: i32,
    y: i32,
    src_pixels: &[u8],
) -> Option<(i32, i32, i32, i32)> {
    present_layered_bitmap_opts(hwnd, mem_dc, width, height, x, y, src_pixels, false, true)
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn present_layered_bitmap_opts(
    hwnd: HWND,
    mem_dc: *mut c_void,
    width: i32,
    height: i32,
    x: i32,
    y: i32,
    src_pixels: &[u8],
    activate: bool,
    show_topmost: bool,
) -> Option<(i32, i32, i32, i32)> {
    let byte_len = if width > 0 && height > 0 && width <= 4096 && height <= 4096 {
        (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
    } else {
        None
    }?;
    if src_pixels.len() != byte_len {
        return None;
    }

    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = width;
    bmi.bmiHeader.biHeight = -height;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;

    let mut bits: *mut c_void = null_mut();
    let hbm = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if hbm.is_null() || bits.is_null() {
        return None;
    }

    let old_bm = SelectObject(mem_dc, hbm);
    let dst = std::slice::from_raw_parts_mut(bits.cast::<u8>(), byte_len);
    dst.copy_from_slice(src_pixels);

    let pt_dst = POINT { x, y };
    let pt_src = POINT { x: 0, y: 0 };
    let sz = SIZE {
        cx: width,
        cy: height,
    };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };

    let ok = UpdateLayeredWindow(
        hwnd,
        null_mut(),
        &pt_dst,
        &sz,
        mem_dc,
        &pt_src,
        0,
        &blend,
        ULW_ALPHA,
    ) != 0;
    if ok && show_topmost {
        let mut flags = SWP_SHOWWINDOW | SWP_NOSENDCHANGING;
        if !activate {
            flags |= SWP_NOACTIVATE;
        }
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, flags);
    }

    SelectObject(mem_dc, old_bm);
    DeleteObject(hbm);

    if ok {
        Some((x, y, width, height))
    } else {
        None
    }
}

pub(super) fn render_and_present(
    hwnd: HWND,
    params: &RenderParams<'_>,
) -> Option<(i32, i32, i32, i32)> {
    let mode = classify_layout(params.geom);

    unsafe {
        let screen_dc = GetDC(null_mut());
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            if !screen_dc.is_null() {
                ReleaseDC(null_mut(), screen_dc);
            }
            return None;
        }

        let rendered = match params.geom.orientation {
            TaskbarOrientation::Horizontal => render_horizontal(params, mode, screen_dc, mem_dc),
            TaskbarOrientation::Vertical => render_vertical(params, mode, screen_dc, mem_dc),
        };

        let result = rendered.and_then(|(widget_w, widget_h, src_pixels)| {
            let (x, y) = compute_widget_pos(
                params.geom,
                widget_w,
                widget_h,
                params.pos,
                params.custom_ratio,
            );
            present_layered_bitmap(hwnd, mem_dc, widget_w, widget_h, x, y, &src_pixels)
        });

        DeleteDC(mem_dc);
        if !screen_dc.is_null() {
            ReleaseDC(null_mut(), screen_dc);
        }

        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_semantic_item_palettes_for_normal_charging_and_low() {
        let normal = resolve_item_palette(80, ChargingState::Discharging, false, 25);
        assert!(normal.icon_alpha < 0.85);
        assert_eq!(normal.text_fg, [45, 212, 191]);
        assert_eq!(normal.bar_fg, [45, 212, 191]);

        let normal_light = resolve_item_palette(80, ChargingState::Discharging, true, 25);
        assert_eq!(normal_light.text_fg, [10, 128, 118]);
        assert_eq!(normal_light.bar_fg, [10, 128, 118]);

        let charging = resolve_item_palette(15, ChargingState::Charging, false, 25);
        assert_eq!(charging.text_fg, [52, 211, 153]);
        assert_eq!(charging.bar_fg, [52, 211, 153]);
        assert_eq!(charging.bolt_fg, [52, 211, 153]);

        let charging_light = resolve_item_palette(15, ChargingState::Charging, true, 25);
        assert_eq!(charging_light.text_fg, [12, 136, 90]);

        let low = resolve_item_palette(20, ChargingState::Discharging, false, 25);
        assert_eq!(low.text_fg, [248, 113, 113]);
        assert_eq!(low.icon_fg, [248, 113, 113]);
        assert_eq!(low.bar_fg, [248, 113, 113]);

        let low_light = resolve_item_palette(20, ChargingState::Discharging, true, 25);
        assert_eq!(low_light.text_fg, [220, 38, 38]);
    }

    #[test]
    fn all_category_glyphs_produce_visible_pixels() {
        for cat in [
            DeviceCategory::Headphones,
            DeviceCategory::Earbuds,
            DeviceCategory::Mouse,
            DeviceCategory::Keyboard,
            DeviceCategory::Gamepad,
            DeviceCategory::Stylus,
            DeviceCategory::Other,
        ] {
            let mut max_cov = 0.0_f32;
            for y in 0..24 {
                for x in 0..24 {
                    max_cov = max_cov.max(eval_category_glyph(
                        cat,
                        x as f32 + 0.5,
                        y as f32 + 0.5,
                        1.0,
                    ));
                }
            }
            assert!(max_cov > 0.8, "glyph {cat:?} should have visible strokes");
        }
    }

    #[test]
    fn draw_mini_ring_respects_percent_arc_and_symmetry() {
        let count_colored = |percent: u8| -> (usize, usize) {
            let mut pixels = vec![0u8; 32 * 32 * 4];
            let mut canvas = Canvas {
                pixels: &mut pixels,
                width: 32,
                height: 32,
            };
            // Pure white track (r==g==b) vs bright red arc (r >> b) for clean separation.
            draw_mini_ring(
                &mut canvas,
                16.0,
                16.0,
                10.0,
                2.4,
                percent,
                [255, 255, 255],
                0.15,
                [240, 40, 40],
            );
            let mut left = 0;
            let mut right = 0;
            for y in 0..32 {
                for x in 0..32 {
                    let i = (y * 32 + x) * 4;
                    let (b, r, a) = (pixels[i], pixels[i + 2], pixels[i + 3]);
                    if a > 120 && r > b.saturating_add(80) {
                        if x < 16 {
                            left += 1;
                        } else {
                            right += 1;
                        }
                    }
                }
            }
            (left, right)
        };

        // 0% draws track only, zero active arc pixels.
        assert_eq!(count_colored(0), (0, 0));

        // 50% sweeps clockwise 12 -> 6 o'clock (predominantly right half).
        let (l50, r50) = count_colored(50);
        assert!(
            r50 > 20,
            "expected visible right-half arc at 50%, got {r50}"
        );
        assert!(
            r50 > l50 * 4,
            "50% clockwise arc should be heavily right-biased, got left={l50} right={r50}"
        );

        // 100% draws a full symmetric ring.
        let (l100, r100) = count_colored(100);
        assert!(l100 > 20 && r100 > 20);
        assert_eq!(l100, r100);
    }

    #[test]
    fn draw_battery_bar_and_horizontal_divider_paint_expected_pixels() {
        let mut pixels = vec![0u8; 40 * 16 * 4];
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width: 40,
            height: 16,
        };
        draw_battery_bar(
            &mut canvas,
            4,
            4,
            32,
            2,
            50,
            [255, 255, 255],
            0.15,
            [45, 212, 191],
        );
        draw_horizontal_divider(&mut canvas, 6, 12, 28, [255, 255, 255], 0.2);

        // Left half of bar should have vivid teal fill, far right should only have subtle track.
        let left_idx = (5 * 40 + 8) * 4;
        let right_idx = (5 * 40 + 32) * 4;
        assert!(
            pixels[left_idx + 1] > 120,
            "expected teal green in filled half"
        );
        assert!(pixels[right_idx + 3] > 0 && pixels[right_idx + 3] < 80);

        // Horizontal divider at y=12 should be visible across x=6..34 and empty outside.
        assert!(pixels[(12 * 40 + 10) * 4 + 3] > 0);
        assert_eq!(pixels[(12 * 40 + 2) * 4 + 3], 0);
    }

    #[test]
    fn draw_reposition_outline_highlights_border_over_subtle_fill() {
        let mut pixels = vec![0u8; 64 * 32 * 4];
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width: 64,
            height: 32,
        };
        draw_reposition_outline(&mut canvas, false, false, 1.0);

        let border_alpha = pixels[(64 + 32) * 4 + 3];
        let center_alpha = pixels[(16 * 64 + 32) * 4 + 3];
        assert!(
            border_alpha > 180,
            "expected crisp accent border alpha > 180, got {border_alpha}"
        );
        assert!(
            center_alpha > 10 && center_alpha < 60,
            "expected subtle interior tint alpha, got {center_alpha}"
        );
    }

    #[test]
    fn draw_category_icon_centered_is_horizontally_symmetric_inside_ring() {
        for cat in [DeviceCategory::Mouse, DeviceCategory::Headphones] {
            let mut pixels = vec![0u8; 32 * 32 * 4];
            let mut canvas = Canvas {
                pixels: &mut pixels,
                width: 32,
                height: 32,
            };
            // Odd icon_size (11.0) inside an even 22px ring centered at 16.0 must have zero L/R drift.
            draw_category_icon_centered(&mut canvas, 16.0, 16.0, 11.0, cat, [255, 255, 255], 1.0);
            let mut left_sum: u64 = 0;
            let mut right_sum: u64 = 0;
            for y in 0..32 {
                for x in 0..16 {
                    left_sum += pixels[(y * 32 + x) * 4 + 3] as u64;
                }
                for x in 16..32 {
                    right_sum += pixels[(y * 32 + x) * 4 + 3] as u64;
                }
            }
            assert!(left_sum > 1000, "expected visible glyph pixels for {cat:?}");
            assert_eq!(
                left_sum, right_sum,
                "centered {cat:?} icon should be horizontally symmetric around cx=16.0"
            );
            let max_alpha = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|px| px[3])
                .max()
                .unwrap_or(0);
            assert!(
                max_alpha > 220,
                "expected crisp high-contrast strokes at 11px for {cat:?}, got max_alpha={max_alpha}"
            );
        }
    }

    #[test]
    fn ab_glyph_renders_cyrillic_and_percentages_cleanly() {
        for (label, weight) in [
            ("Выход", TextWeight::Regular),
            ("Скрыть", TextWeight::Regular),
            ("50%", TextWeight::SemiBold),
        ] {
            let style = TextStyle { px: 13.5, weight };
            let (w, h) = unsafe { measure_text(null_mut(), style, label) };
            assert!(
                w > 12 && h > 10,
                "expected non-zero size for {label:?}, got {w}x{h}"
            );
            let cw = (w + 8) as usize;
            let ch = (h + 8) as usize;
            let mut pixels = vec![0u8; cw * ch * 4];
            let mut canvas = Canvas {
                pixels: &mut pixels,
                width: cw,
                height: ch,
            };
            unsafe {
                draw_text(
                    &mut canvas,
                    null_mut(),
                    style,
                    label,
                    (4, 4),
                    (w, h),
                    [244, 247, 252],
                );
            }
            let max_alpha = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|px| px[3])
                .max()
                .unwrap_or(0);
            assert!(
                max_alpha > 220,
                "expected crisp glyphs for {label:?}, got max_alpha={max_alpha}"
            );
        }

        // Empty and very long strings must never panic or overflow.
        let style = TextStyle {
            px: 12.0,
            weight: TextWeight::Regular,
        };
        let (ew, eh) = unsafe { measure_text(null_mut(), style, "") };
        assert_eq!(ew, 0);
        assert!(eh > 0);
        let long = "Я".repeat(400);
        let mut pixels = vec![0u8; 64 * 32 * 4];
        let mut canvas = Canvas {
            pixels: &mut pixels,
            width: 64,
            height: 32,
        };
        unsafe {
            draw_text(
                &mut canvas,
                null_mut(),
                style,
                &long,
                (0, 0),
                (64, 32),
                [244, 247, 252],
            );
            draw_text(
                &mut canvas,
                null_mut(),
                style,
                "",
                (0, 0),
                (0, 0),
                [244, 247, 252],
            );
        }

        // Guard against NaN px and control whitespace falling into .notdef.
        assert_eq!(safe_em_px(f32::NAN), 12.0);
        assert_eq!(safe_em_px(1.0), 6.0);
        assert_eq!(safe_em_px(999.0), 256.0);
        if let Some(font) = golos_font(TextWeight::Regular) {
            assert!(!can_use_ab_glyph(font, "a\tb"));
            assert!(can_use_ab_glyph(font, "a b\u{00A0}c"));
        }
    }
}
