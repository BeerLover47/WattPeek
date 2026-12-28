use super::TrayGlyph;

/// Renders a crisp 24x24 anti-aliased monochrome white symbolic icon in RGBA bytes.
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
#[cfg(any(target_os = "windows", test))]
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
#[cfg(any(target_os = "windows", test))]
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

/// Area-integration downscaler in premultiplied RGBA so 64x64 icons stay razor sharp
/// at exact Windows tray DPI sizes (16, 20, 24, 32 px).
#[cfg(any(target_os = "windows", test))]
pub(super) fn resize_rgba_area(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
) -> Vec<u8> {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return Vec::new();
    }
    let dst_w = dst_w.min(256);
    let dst_h = dst_h.min(256);
    let Some(expected_src) = (src_w as usize)
        .checked_mul(src_h as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return Vec::new();
    };
    if src.len() != expected_src {
        return Vec::new();
    }
    if src_w == dst_w && src_h == dst_h {
        return src.to_vec();
    }

    let Some(out_len) = (dst_w as usize)
        .checked_mul(dst_h as usize)
        .and_then(|n| n.checked_mul(4))
    else {
        return Vec::new();
    };
    let mut out = vec![0u8; out_len];
    let scale_x = src_w as f32 / dst_w as f32;
    let scale_y = src_h as f32 / dst_h as f32;

    for dy in 0..dst_h {
        let sy0 = dy as f32 * scale_y;
        let sy1 = (dy + 1) as f32 * scale_y;
        let iy0 = (sy0.floor() as u32).min(src_h);
        let iy1 = (sy1.ceil() as u32).min(src_h);

        for dx in 0..dst_w {
            let sx0 = dx as f32 * scale_x;
            let sx1 = (dx + 1) as f32 * scale_x;
            let ix0 = (sx0.floor() as u32).min(src_w);
            let ix1 = (sx1.ceil() as u32).min(src_w);

            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;
            let mut acc_a = 0.0_f32;
            let mut weight_sum = 0.0_f32;

            for sy in iy0..iy1 {
                let wy = (sy1.min((sy + 1) as f32) - sy0.max(sy as f32)).max(0.0);
                for sx in ix0..ix1 {
                    let wx = (sx1.min((sx + 1) as f32) - sx0.max(sx as f32)).max(0.0);
                    let w = wx * wy;
                    if w <= 0.0 {
                        continue;
                    }
                    let idx = ((sy as usize) * (src_w as usize) + (sx as usize)) * 4;
                    let a = src[idx + 3] as f32 / 255.0;
                    acc_r += (src[idx] as f32) * a * w;
                    acc_g += (src[idx + 1] as f32) * a * w;
                    acc_b += (src[idx + 2] as f32) * a * w;
                    acc_a += a * w;
                    weight_sum += w;
                }
            }

            let out_idx = ((dy as usize) * (dst_w as usize) + (dx as usize)) * 4;
            if weight_sum > 0.0 && acc_a > 1e-6 {
                let avg_a = (acc_a / weight_sum).clamp(0.0, 1.0);
                out[out_idx] = (acc_r / acc_a).round().clamp(0.0, 255.0) as u8;
                out[out_idx + 1] = (acc_g / acc_a).round().clamp(0.0, 255.0) as u8;
                out[out_idx + 2] = (acc_b / acc_a).round().clamp(0.0, 255.0) as u8;
                out[out_idx + 3] = (avg_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

#[cfg(target_os = "windows")]
pub(super) fn render_tray_logo_sized(
    rgba: &[u8],
    w: u32,
    h: u32,
    target_size: u32,
) -> (Vec<u8>, u32, u32) {
    let target = target_size.clamp(1, 256);
    if w == target && h == target {
        return (rgba.to_vec(), w, h);
    }
    let resized = resize_rgba_area(rgba, w, h, target, target);
    if resized.is_empty() {
        (rgba.to_vec(), w, h)
    } else {
        (resized, target, target)
    }
}

#[cfg(test)]
mod tests {
    use super::resize_rgba_area;

    #[test]
    fn resize_rgba_area_downscales_cleanly_and_preserves_colors() {
        let mut solid = Vec::with_capacity(64 * 64 * 4);
        for _ in 0..(64 * 64) {
            solid.extend_from_slice(&[20, 184, 166, 255]);
        }
        for target in [20u32, 16u32, 24u32] {
            let out = resize_rgba_area(&solid, 64, 64, target, target);
            assert_eq!(out.len(), (target * target * 4) as usize);
            for px in out.as_chunks::<4>().0 {
                assert_eq!(*px, [20, 184, 166, 255]);
            }
        }

        let clear = vec![0u8; 64 * 64 * 4];
        let out_clear = resize_rgba_area(&clear, 64, 64, 20, 20);
        assert_eq!(out_clear.len(), 20 * 20 * 4);
        assert!(out_clear.iter().all(|&b| b == 0));

        assert!(resize_rgba_area(&solid, 64, 64, 0, 20).is_empty());
        assert!(resize_rgba_area(&[0u8; 8], 64, 64, 20, 20).is_empty());
    }

    #[test]
    fn resize_rgba_area_premultiplies_without_dark_or_bright_halo() {
        let mut src = vec![0u8; 4 * 4 * 4];
        for y in 0..4 {
            for x in 0..4 {
                let idx = (y * 4 + x) * 4;
                if x < 2 {
                    src[idx..idx + 4].copy_from_slice(&[240, 0, 0, 255]);
                } else {
                    src[idx..idx + 4].copy_from_slice(&[255, 255, 255, 0]);
                }
            }
        }
        let out = resize_rgba_area(&src, 4, 4, 1, 1);
        assert_eq!(out, vec![240, 0, 0, 128]);
    }
}
