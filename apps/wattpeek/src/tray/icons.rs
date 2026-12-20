use super::TrayGlyph;

/// Renders a crisp 24x24 anti-aliased monochrome white symbolic icon in RGBA bytes.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(super) fn render_symbolic_rgba(glyph: TrayGlyph) -> Vec<u8> {
    const N: usize = 24;
    let mut alpha = [0.0_f32; N * N];

    fn paint_ring(alpha: &mut [f32; N * N], cx: f32, cy: f32, r: f32, half_w: f32) {
        for y in 0..N {
            for x in 0..N {
                let d =
                    (((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() - r).abs() - half_w;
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

fn load_raiju_base_rgba() -> (Vec<u8>, u32, u32) {
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon_64.png"))
    {
        return (icon.rgba, icon.width, icon.height);
    }
    (render_symbolic_rgba(TrayGlyph::Battery), 24, 24)
}

/// Renders the transparent-background Raiju silhouette for the tray icon and HUD header.
/// When `light_surface` is `true`, deepens the emerald/cyan gradient slightly for crisp
/// contrast against light taskbars and light HUD themes while keeping the white eye bright.
pub(crate) fn render_app_logo_rgba(light_surface: bool) -> (Vec<u8>, u32, u32) {
    let (mut rgba, w, h) = load_raiju_base_rgba();
    if light_surface {
        for px in rgba.as_chunks_mut::<4>().0 {
            let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
            if a == 0 {
                continue;
            }
            let max_gb = g.max(b);
            if max_gb > r.saturating_add(18) && max_gb > 50 {
                px[0] = (r as f32 * 0.72).round().clamp(0.0, 255.0) as u8;
                px[1] = (g as f32 * 0.80).round().clamp(0.0, 255.0) as u8;
                px[2] = (b as f32 * 0.84).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    (rgba, w, h)
}

/// Renders a crimson-red alert variant of the transparent Raiju silhouette for the Windows tray
/// when any active device drops to or below the low-battery threshold.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(super) fn render_app_logo_low_rgba(light_surface: bool) -> (Vec<u8>, u32, u32) {
    let (mut rgba, w, h) = load_raiju_base_rgba();
    for px in rgba.as_chunks_mut::<4>().0 {
        let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
        if a == 0 {
            continue;
        }
        let max_gb = g.max(b);
        if max_gb > r.saturating_add(18) && max_gb > 50 {
            let v = max_gb as f32 / 255.0;
            if light_surface {
                px[0] = (220.0 * v.powf(0.78)).clamp(0.0, 255.0) as u8;
                px[1] = (34.0 * v).clamp(0.0, 255.0) as u8;
                px[2] = (58.0 * v).clamp(0.0, 255.0) as u8;
            } else {
                px[0] = (248.0 * v.powf(0.75)).clamp(0.0, 255.0) as u8;
                px[1] = (52.0 * v).clamp(0.0, 255.0) as u8;
                px[2] = (82.0 * v).clamp(0.0, 255.0) as u8;
            }
        }
    }
    (rgba, w, h)
}

/// Renders a vivid electric green charging variant of the transparent Raiju silhouette for the
/// Windows tray when any active device is charging (and none are low-battery).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(super) fn render_app_logo_charging_rgba(light_surface: bool) -> (Vec<u8>, u32, u32) {
    let (mut rgba, w, h) = load_raiju_base_rgba();
    for px in rgba.as_chunks_mut::<4>().0 {
        let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
        if a == 0 {
            continue;
        }
        let max_gb = g.max(b);
        if max_gb > r.saturating_add(18) && max_gb > 50 {
            let v = max_gb as f32 / 255.0;
            if light_surface {
                px[0] = (16.0 * v).clamp(0.0, 255.0) as u8;
                px[1] = (188.0 * v.powf(0.78)).clamp(0.0, 255.0) as u8;
                px[2] = (82.0 * v).clamp(0.0, 255.0) as u8;
            } else {
                px[0] = (56.0 * v).clamp(0.0, 255.0) as u8;
                px[1] = (250.0 * v.powf(0.72)).clamp(0.0, 255.0) as u8;
                px[2] = (92.0 * v).clamp(0.0, 255.0) as u8;
            }
        }
    }
    (rgba, w, h)
}
