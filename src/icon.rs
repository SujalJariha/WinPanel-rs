use std::path::PathBuf;

use eframe::egui;
use image::imageops::FilterType;

use crate::clipboard::app_data_dir;

fn custom_icon_path() -> PathBuf {
    app_data_dir().join("icon.png")
}

fn hicolor_icon_path() -> Option<PathBuf> {
    let dir = dirs::data_local_dir()?.join("icons/hicolor/128x128/apps");
    let _ = std::fs::create_dir_all(&dir);
    Some(dir.join("winpanel-rs.png"))
}

pub fn load_or_generate_rgba() -> image::RgbaImage {
    let img = if let Ok(loaded) = image::open(custom_icon_path()) {
        let rgba = loaded.to_rgba8();
        if rgba.dimensions() == (128, 128) {
            rgba
        } else {
            image::imageops::resize(&rgba, 128, 128, FilterType::Lanczos3)
        }
    } else {
        generate_default_icon(128)
    };

    if let Some(dest) = hicolor_icon_path() {
        let _ = img.save(dest);
    }

    img
}

pub fn window_icon(img: &image::RgbaImage) -> egui::IconData {
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.as_raw().clone(),
        width,
        height,
    }
}

pub fn tray_icons(img: &image::RgbaImage) -> Vec<ksni::Icon> {
    [64_u32, 32_u32]
        .into_iter()
        .map(|size| {
            let resized = image::imageops::resize(img, size, size, FilterType::Lanczos3);
            // StatusNotifierItem expects network-byte-order ARGB32 ([A, R, G, B]).
            let mut data = Vec::with_capacity((size * size * 4) as usize);
            for px in resized.pixels() {
                data.push(px[3]);
                data.push(px[0]);
                data.push(px[1]);
                data.push(px[2]);
            }
            ksni::Icon {
                width: size as i32,
                height: size as i32,
                data,
            }
        })
        .collect()
}

fn sdf_rounded_rect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let dx = (px - cx).abs() - (hw - r);
    let dy = (py - cy).abs() - (hh - r);
    let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    let inside = dx.max(dy).min(0.0);
    outside + inside - r
}

fn blend_over(dst: [f32; 4], src: [f32; 4]) -> [f32; 4] {
    let sa = src[3];
    let da = dst[3];
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-6 {
        return [0.0; 4];
    }
    [
        (src[0] * sa + dst[0] * da * (1.0 - sa)) / out_a,
        (src[1] * sa + dst[1] * da * (1.0 - sa)) / out_a,
        (src[2] * sa + dst[2] * da * (1.0 - sa)) / out_a,
        out_a,
    ]
}

fn generate_default_icon(size: u32) -> image::RgbaImage {
    let s = size as f32;
    let mut img = image::RgbaImage::new(size, size);

    for y in 0..size {
        for x in 0..size {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let mut col = [0.0_f32; 4];

            // 1. Rounded blue-to-violet gradient badge
            let bg_d = sdf_rounded_rect(px, py, s * 0.5, s * 0.5, s * 0.45, s * 0.45, s * 0.22);
            let bg_a = (0.5 - bg_d).clamp(0.0, 1.0);
            if bg_a > 0.0 {
                let t = ((px + py) / (2.0 * s)).clamp(0.0, 1.0);
                let r = 0.23 + t * (0.55 - 0.23);
                let g = 0.51 + t * (0.32 - 0.51);
                let b = 0.96 + t * (0.95 - 0.96);
                col = blend_over(col, [r, g, b, bg_a]);
            }

            // 2. White clipboard sheet
            let board_d =
                sdf_rounded_rect(px, py, s * 0.5, s * 0.54, s * 0.24, s * 0.27, s * 0.06);
            let board_a = (0.5 - board_d).clamp(0.0, 1.0);
            if board_a > 0.0 {
                col = blend_over(col, [0.97, 0.98, 1.0, board_a]);
            }

            // 3. Top clipboard clasp
            let clip_d =
                sdf_rounded_rect(px, py, s * 0.5, s * 0.27, s * 0.12, s * 0.055, s * 0.03);
            let clip_a = (0.5 - clip_d).clamp(0.0, 1.0);
            if clip_a > 0.0 {
                col = blend_over(col, [0.80, 0.88, 1.0, clip_a]);
            }

            // 4. Two subtle lines on the clipboard
            let line1_d =
                sdf_rounded_rect(px, py, s * 0.48, s * 0.49, s * 0.14, s * 0.024, s * 0.015);
            let line2_d =
                sdf_rounded_rect(px, py, s * 0.44, s * 0.60, s * 0.10, s * 0.024, s * 0.015);
            let lines_a = (0.5 - line1_d.min(line2_d)).clamp(0.0, 1.0);
            if lines_a > 0.0 {
                col = blend_over(col, [0.36, 0.45, 0.72, lines_a * 0.85]);
            }

            // 5. Warm gold emoji/accent dot in bottom-right corner
            let dx = px - s * 0.73;
            let dy = py - s * 0.74;
            let dot_d = (dx * dx + dy * dy).sqrt() - s * 0.145;
            let dot_a = (0.5 - dot_d).clamp(0.0, 1.0);
            if dot_a > 0.0 {
                col = blend_over(col, [0.99, 0.77, 0.19, dot_a]);
            }

            // Tiny smile inside the gold badge
            let eye_l = ((px - s * 0.685).powi(2) + (py - s * 0.715).powi(2)).sqrt() - s * 0.02;
            let eye_r = ((px - s * 0.775).powi(2) + (py - s * 0.715).powi(2)).sqrt() - s * 0.02;
            let eye_a = (0.5 - eye_l.min(eye_r)).clamp(0.0, 1.0);
            if eye_a > 0.0 {
                col = blend_over(col, [0.22, 0.16, 0.06, eye_a]);
            }

            let mouth_r = ((px - s * 0.73).powi(2) + (py - s * 0.745).powi(2)).sqrt();
            if py > s * 0.755 {
                let arc_d = (mouth_r - s * 0.06).abs() - s * 0.014;
                let arc_a = (0.5 - arc_d).clamp(0.0, 1.0);
                if arc_a > 0.0 {
                    col = blend_over(col, [0.22, 0.16, 0.06, arc_a]);
                }
            }

            img.put_pixel(
                x,
                y,
                image::Rgba([
                    (col[0] * 255.0).round() as u8,
                    (col[1] * 255.0).round() as u8,
                    (col[2] * 255.0).round() as u8,
                    (col[3] * 255.0).round() as u8,
                ]),
            );
        }
    }

    img
}