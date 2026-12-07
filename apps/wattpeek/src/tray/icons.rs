use super::{TrayGlyph, TrayVisual};
use battmon_core::ChargingState;

const DIGIT_5X7: [[u8; 7]; 10] = [
    [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110], // 0
    [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110], // 1
    [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111], // 2
    [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110], // 3
    [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010], // 4
    [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110], // 5
    [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110], // 6
    [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000], // 7
    [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110], // 8
    [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110], // 9
];

const DIGIT_4X7_100: [[u8; 7]; 2] = [
    [0b0110, 0b1010, 0b0010, 0b0010, 0b0010, 0b0010, 0b1111], // 1 (narrow)
    [0b0110, 0b1001, 0b1001, 0b1001, 0b1001, 0b1001, 0b0110], // 0 (narrow)
];

/// Renders a high-contrast 32x32 battery percentage badge in RGBA for dark/light taskbars.
pub(super) fn render_tray_badge_rgba(percent: u8, charging: ChargingState) -> Vec<u8> {
    const N: usize = 32;
    let mut rgba = vec![0u8; N * N * 4];

    let set_px = |buf: &mut [u8], x: usize, y: usize, col: [u8; 4]| {
        if x < N && y < N {
            let idx = (y * N + x) * 4;
            buf[idx..idx + 4].copy_from_slice(&col);
        }
    };

    let cx = 15.5_f32;
    let cy = 15.5_f32;
    let half = 14.5_f32;
    let radius = 6.0_f32;
    for y in 0..N {
        for x in 0..N {
            let dx = (x as f32 - cx).abs() - (half - radius);
            let dy = (y as f32 - cy).abs() - (half - radius);
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius;
            if dist <= 0.4 {
                let is_border = dist > -1.0;
                let col = if is_border {
                    [62, 70, 94, 245]
                } else {
                    [20, 23, 32, 242]
                };
                set_px(&mut rgba, x, y, col);
            }
        }
    }

    let bar_col = if charging == ChargingState::Charging {
        [59, 130, 246, 255]
    } else if percent <= 25 {
        [239, 68, 68, 255]
    } else if percent <= 50 {
        [245, 158, 11, 255]
    } else {
        [34, 197, 94, 255]
    };
    let fill_w = ((24.0 * (percent.min(100) as f32 / 100.0)).round() as usize).clamp(2, 24);
    for y in 25..28 {
        for x in 4..28 {
            let col = if x - 4 < fill_w {
                bar_col
            } else {
                [48, 54, 70, 255]
            };
            set_px(&mut rgba, x, y, col);
        }
    }

    let text_col = [246, 248, 252, 255];
    let pct = percent.min(100);
    if pct == 100 {
        let glyphs = [DIGIT_4X7_100[0], DIGIT_4X7_100[1], DIGIT_4X7_100[1]];
        for (gi, glyph) in glyphs.iter().enumerate() {
            let ox = 3 + gi * 9;
            for (row, &bits) in glyph.iter().enumerate() {
                for col in 0..4 {
                    if (bits >> (3 - col)) & 1 == 1 {
                        for sy in 0..2 {
                            for sx in 0..2 {
                                set_px(&mut rgba, ox + col * 2 + sx, 6 + row * 2 + sy, text_col);
                            }
                        }
                    }
                }
            }
        }
    } else {
        let digits: Vec<usize> = if pct >= 10 {
            vec![(pct / 10) as usize, (pct % 10) as usize]
        } else {
            vec![pct as usize]
        };
        let total_w = digits.len() * 10 + (digits.len() - 1) * 2;
        let start_x = (N - total_w) / 2;
        for (di, &d) in digits.iter().enumerate() {
            let ox = start_x + di * 12;
            for (row, &bits) in DIGIT_5X7[d].iter().enumerate() {
                for col in 0..5 {
                    if (bits >> (4 - col)) & 1 == 1 {
                        for sy in 0..2 {
                            for sx in 0..2 {
                                set_px(&mut rgba, ox + col * 2 + sx, 6 + row * 2 + sy, text_col);
                            }
                        }
                    }
                }
            }
        }
    }

    rgba
}

/// Renders a crisp 24x24 anti-aliased monochrome white symbolic icon in RGBA bytes.
#[cfg_attr(target_os = "windows", allow(dead_code))]
pub(super) fn render_symbolic_rgba(glyph: TrayGlyph) -> Vec<u8> {
    const N: usize = 24;
    let mut alpha = [0.0_f32; N * N];

    fn paint_ring(alpha: &mut [f32; N * N], cx: f32, cy: f32, r: f32, half_w: f32) {
        for y in 0..N {
            for x in 0..N {
                let d = (((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() - r).abs()
                    - half_w;
                let cov = (0.75 - d).clamp(0.0, 1.0);
                let idx = y * N + x;
                alpha[idx] = alpha[idx].max(cov);
            }
        }
    }

    fn paint_disc(alpha: &mut [f32; N * N], cx: f32, cy: f32, r: f32) {
        for y in 0..N {
            for x in 0..N {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() - r;
                let cov = (0.75 - d).clamp(0.0, 1.0);
                let idx = y * N + x;
                alpha[idx] = alpha[idx].max(cov);
            }
        }
    }

    fn paint_seg(alpha: &mut [f32; N * N], x0: f32, y0: f32, x1: f32, y1: f32, half_w: f32) {
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len2 = vx * vx + vy * vy;
        for y in 0..N {
            for x in 0..N {
                let px = x as f32;
                let py = y as f32;
                let t = if len2 > 1e-6 {
                    (((px - x0) * vx + (py - y0) * vy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dx = px - (x0 + t * vx);
                let dy = py - (y0 + t * vy);
                let d = (dx * dx + dy * dy).sqrt() - half_w;
                let cov = (0.75 - d).clamp(0.0, 1.0);
                let idx = y * N + x;
                alpha[idx] = alpha[idx].max(cov);
            }
        }
    }

    match glyph {
        TrayGlyph::Headphones => {
            let steps = 24;
            for i in 0..steps {
                let a0 = std::f32::consts::PI + (i as f32 / steps as f32) * std::f32::consts::PI;
                let a1 =
                    std::f32::consts::PI + ((i + 1) as f32 / steps as f32) * std::f32::consts::PI;
                paint_seg(
                    &mut alpha,
                    11.5 + 7.2 * a0.cos(),
                    11.8 + 7.2 * a0.sin(),
                    11.5 + 7.2 * a1.cos(),
                    11.8 + 7.2 * a1.sin(),
                    1.05,
                );
            }
            paint_seg(&mut alpha, 4.4, 12.2, 4.4, 17.5, 1.65);
            paint_seg(&mut alpha, 18.6, 12.2, 18.6, 17.5, 1.65);
        }
        TrayGlyph::Earbuds => {
            paint_ring(&mut alpha, 7.4, 8.2, 2.7, 0.9);
            paint_disc(&mut alpha, 4.6, 7.9, 1.45);
            paint_seg(&mut alpha, 7.8, 10.9, 8.3, 18.6, 1.0);
            paint_ring(&mut alpha, 16.6, 8.2, 2.7, 0.9);
            paint_disc(&mut alpha, 19.4, 7.9, 1.45);
            paint_seg(&mut alpha, 16.2, 10.9, 15.7, 18.6, 1.0);
        }
        TrayGlyph::Mouse => {
            paint_seg(&mut alpha, 7.5, 7.5, 7.5, 16.5, 1.0);
            paint_seg(&mut alpha, 15.5, 7.5, 15.5, 16.5, 1.0);
            paint_seg(&mut alpha, 7.5, 7.5, 11.5, 4.2, 1.0);
            paint_seg(&mut alpha, 15.5, 7.5, 11.5, 4.2, 1.0);
            paint_seg(&mut alpha, 7.5, 16.5, 11.5, 19.5, 1.0);
            paint_seg(&mut alpha, 15.5, 16.5, 11.5, 19.5, 1.0);
            paint_seg(&mut alpha, 11.5, 7.0, 11.5, 10.5, 0.95);
        }
        TrayGlyph::Keyboard => {
            paint_seg(&mut alpha, 3.5, 7.0, 19.5, 7.0, 0.95);
            paint_seg(&mut alpha, 3.5, 16.5, 19.5, 16.5, 0.95);
            paint_seg(&mut alpha, 3.5, 7.0, 3.5, 16.5, 0.95);
            paint_seg(&mut alpha, 19.5, 7.0, 19.5, 16.5, 0.95);
            for kx in [7.0, 11.5, 16.0] {
                paint_disc(&mut alpha, kx, 10.5, 1.0);
            }
            paint_seg(&mut alpha, 7.5, 13.8, 15.5, 13.8, 0.95);
        }
        TrayGlyph::Gamepad => {
            paint_seg(&mut alpha, 4.0, 8.5, 19.0, 8.5, 1.0);
            paint_seg(&mut alpha, 4.0, 15.5, 19.0, 15.5, 1.0);
            paint_seg(&mut alpha, 4.0, 8.5, 3.2, 15.5, 1.0);
            paint_seg(&mut alpha, 19.0, 8.5, 19.8, 15.5, 1.0);
            paint_seg(&mut alpha, 6.8, 12.0, 9.8, 12.0, 0.9);
            paint_seg(&mut alpha, 8.3, 10.5, 8.3, 13.5, 0.9);
            paint_disc(&mut alpha, 15.0, 11.0, 1.0);
            paint_disc(&mut alpha, 16.8, 13.0, 1.0);
        }
        TrayGlyph::Battery => {
            paint_seg(&mut alpha, 9.5, 4.0, 13.5, 4.0, 1.0);
            paint_seg(&mut alpha, 7.0, 6.0, 16.0, 6.0, 1.0);
            paint_seg(&mut alpha, 7.0, 19.5, 16.0, 19.5, 1.0);
            paint_seg(&mut alpha, 7.0, 6.0, 7.0, 19.5, 1.0);
            paint_seg(&mut alpha, 16.0, 6.0, 16.0, 19.5, 1.0);
            paint_seg(&mut alpha, 9.8, 10.0, 13.2, 10.0, 1.3);
            paint_seg(&mut alpha, 9.8, 13.5, 13.2, 13.5, 1.3);
            paint_seg(&mut alpha, 9.8, 16.8, 13.2, 16.8, 1.3);
        }
    }

    let mut rgba = Vec::with_capacity(N * N * 4);
    for a in alpha {
        let byte_a = (a * 245.0).round() as u8;
        rgba.extend_from_slice(&[242, 244, 248, byte_a]);
    }
    rgba
}

pub(super) fn render_app_logo_rgba() -> (Vec<u8>, u32, u32) {
    if let Ok(icon) =
        eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon_64.png"))
    {
        return (icon.rgba, icon.width, icon.height);
    }
    (render_symbolic_rgba(TrayGlyph::Battery), 24, 24)
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(super) fn render_tray_visual(visual: TrayVisual) -> (Vec<u8>, u32, u32) {
    match visual {
        TrayVisual::AppLogo => render_app_logo_rgba(),
        TrayVisual::Glyph(glyph) => (render_symbolic_rgba(glyph), 24, 24),
        TrayVisual::Badge { percent, charging } => {
            (render_tray_badge_rgba(percent, charging), 32, 32)
        }
    }
}
