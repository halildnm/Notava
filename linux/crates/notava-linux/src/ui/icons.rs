use gtk4::cairo::{Context, Format, ImageSurface, LineCap, LineJoin};
use gtk4::gdk;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::fs::File;

/// All 33 custom SF-Symbols-inspired symbolic icons rendered via Cairo directly to
/// `.symbolic.png` (32×32, black RGB with alpha mask). GTK4 natively loads and
/// CSS-recolors `.symbolic.png` via built-in `libpng`, guaranteeing crisp icons even on
/// minimal Linux distros without `librsvg2-common` / a `gdk-pixbuf` SVG loader.
pub const ICON_NAMES: &[&str] = &[
    "notava-home-symbolic",
    "notava-explore-symbolic",
    "notava-search-symbolic",
    "notava-library-symbolic",
    "notava-replay-symbolic",
    "notava-ai-symbolic",
    "notava-eq-symbolic",
    "notava-jam-symbolic",
    "notava-settings-symbolic",
    "notava-heart-symbolic",
    "notava-heart-filled-symbolic",
    "notava-download-symbolic",
    "notava-check-symbolic",
    "notava-lyrics-symbolic",
    "notava-queue-symbolic",
    "notava-related-symbolic",
    "notava-play-symbolic",
    "notava-pause-symbolic",
    "notava-next-symbolic",
    "notava-prev-symbolic",
    "notava-shuffle-symbolic",
    "notava-repeat-symbolic",
    "notava-repeat-one-symbolic",
    "notava-volume-symbolic",
    "notava-mini-symbolic",
    "notava-close-symbolic",
    "notava-expand-symbolic",
    "notava-down-symbolic",
    "notava-plus-symbolic",
    "notava-account-symbolic",
    "notava-back-symbolic",
    "notava-sidebar-symbolic",
    "notava-trash-symbolic",
];

fn rounded_rect(cr: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
    cr.arc(x + r, y + r, r, PI, 3.0 * FRAC_PI_2);
    cr.close_path();
}

fn heart_path(cr: &Context, scale: f64) {
    let ox = 8.0;
    let oy = 8.0;
    let p = |x: f64, y: f64| (ox + (x - ox) * scale, oy + (y - oy) * scale);
    let (x0, y0) = p(8.0, 13.5);
    let (c1x, c1y) = p(2.4, 9.8);
    let (c2x, c2y) = p(2.4, 6.8);
    let (ltx, lty) = p(2.4, 6.3);
    let (la1x, la1y) = p(2.4, 4.1);
    let (la2x, la2y) = p(4.1, 3.0);
    let (lx, ly) = p(5.6, 3.0);
    let (lc1x, lc1y) = p(6.7, 3.0);
    let (lc2x, lc2y) = p(7.6, 3.7);
    let (mx, my) = p(8.0, 4.6);
    let (rc1x, rc1y) = p(8.4, 3.7);
    let (rc2x, rc2y) = p(9.3, 3.0);
    let (rx, ry) = p(10.4, 3.0);
    let (ra1x, ra1y) = p(11.9, 3.0);
    let (ra2x, ra2y) = p(13.6, 4.1);
    let (rtx, rty) = p(13.6, 6.3);
    let (c3x, c3y) = p(13.6, 6.8);
    let (c4x, c4y) = p(13.6, 9.8);

    cr.new_path();
    cr.move_to(x0, y0);
    cr.curve_to(c1x, c1y, c2x, c2y, ltx, lty);
    cr.curve_to(la1x, la1y, la2x, la2y, lx, ly);
    cr.curve_to(lc1x, lc1y, lc2x, lc2y, mx, my);
    cr.curve_to(rc1x, rc1y, rc2x, rc2y, rx, ry);
    cr.curve_to(ra1x, ra1y, ra2x, ra2y, rtx, rty);
    cr.curve_to(c3x, c3y, c4x, c4y, x0, y0);
    cr.close_path();
}

fn draw_repeat_arrows(cr: &Context) {
    // Top bar & right turn
    cr.move_to(11.4, 2.5);
    cr.line_to(13.5, 4.5);
    cr.line_to(11.4, 6.5);
    let _ = cr.stroke();
    cr.move_to(2.5, 8.0);
    cr.line_to(2.5, 6.2);
    cr.arc(4.2, 6.2, 1.7, PI, 3.0 * FRAC_PI_2);
    cr.line_to(13.2, 4.5);
    let _ = cr.stroke();

    // Bottom bar & left turn
    cr.move_to(4.6, 13.5);
    cr.line_to(2.5, 11.5);
    cr.line_to(4.6, 9.5);
    let _ = cr.stroke();
    cr.move_to(13.5, 8.0);
    cr.line_to(13.5, 9.8);
    cr.arc(11.8, 9.8, 1.7, 0.0, FRAC_PI_2);
    cr.line_to(2.8, 11.5);
    let _ = cr.stroke();
}

fn render_icon_surface(name: &str) -> Option<ImageSurface> {
    if !ICON_NAMES.contains(&name) {
        return None;
    }
    let surface = ImageSurface::create(Format::ARgb32, 32, 32).ok()?;
    let cr = Context::new(&surface).ok()?;
    cr.scale(2.0, 2.0);
    cr.set_source_rgba(0.0, 0.0, 0.0, 1.0);
    cr.set_line_cap(LineCap::Round);
    cr.set_line_join(LineJoin::Round);
    cr.set_line_width(1.5);

    match name {
        "notava-home-symbolic" => {
            cr.move_to(2.0, 7.2);
            cr.line_to(8.0, 2.0);
            cr.line_to(14.0, 7.2);
            cr.line_to(14.0, 13.0);
            cr.arc(13.0, 13.0, 1.0, 0.0, FRAC_PI_2);
            cr.line_to(3.0, 14.0);
            cr.arc(3.0, 13.0, 1.0, FRAC_PI_2, PI);
            cr.close_path();
            let _ = cr.stroke();
            cr.move_to(6.0, 14.0);
            cr.line_to(6.0, 9.6);
            cr.line_to(10.0, 9.6);
            cr.line_to(10.0, 14.0);
            let _ = cr.stroke();
        }
        "notava-explore-symbolic" => {
            for (x, y) in [(2.0, 2.0), (9.0, 2.0), (2.0, 9.0), (9.0, 9.0)] {
                rounded_rect(&cr, x, y, 5.0, 5.0, 1.2);
                let _ = cr.stroke();
            }
        }
        "notava-search-symbolic" => {
            cr.arc(7.0, 7.0, 4.5, 0.0, TAU);
            let _ = cr.stroke();
            cr.set_line_width(1.65);
            cr.move_to(10.4, 10.4);
            cr.line_to(14.0, 14.0);
            let _ = cr.stroke();
        }
        "notava-library-symbolic" => {
            cr.move_to(2.5, 3.3);
            cr.line_to(2.5, 11.4);
            cr.move_to(5.6, 3.3);
            cr.line_to(5.6, 11.4);
            cr.move_to(8.6, 3.3);
            cr.line_to(13.5, 11.4);
            let _ = cr.stroke();
            cr.move_to(2.0, 13.6);
            cr.line_to(14.0, 13.6);
            let _ = cr.stroke();
        }
        "notava-replay-symbolic" => {
            cr.set_line_width(1.9);
            cr.move_to(3.0, 13.2);
            cr.line_to(3.0, 8.2);
            cr.move_to(8.0, 13.2);
            cr.line_to(8.0, 5.0);
            cr.move_to(13.0, 13.2);
            cr.line_to(13.0, 2.6);
            let _ = cr.stroke();
        }
        "notava-ai-symbolic" => {
            cr.move_to(8.0, 1.3);
            cr.line_to(9.5, 5.5);
            cr.line_to(13.7, 7.0);
            cr.line_to(9.5, 8.5);
            cr.line_to(8.0, 12.7);
            cr.line_to(6.5, 8.5);
            cr.line_to(2.3, 7.0);
            cr.line_to(6.5, 5.5);
            cr.close_path();
            let _ = cr.fill();
            cr.arc(12.6, 12.4, 1.25, 0.0, TAU);
            let _ = cr.fill();
        }
        "notava-eq-symbolic" => {
            cr.set_line_width(1.35);
            for (x, cy) in [(3.0, 6.0), (8.0, 10.2), (13.0, 5.2)] {
                cr.move_to(x, 2.6);
                cr.line_to(x, 13.4);
                let _ = cr.stroke();
                cr.arc(x, cy, 1.75, 0.0, TAU);
                let _ = cr.fill();
            }
        }
        "notava-jam-symbolic" => {
            cr.set_line_width(1.4);
            cr.arc(5.5, 5.3, 2.15, 0.0, TAU);
            let _ = cr.stroke();
            cr.arc(11.1, 6.0, 1.75, 0.0, TAU);
            let _ = cr.stroke();
            cr.new_path();
            cr.move_to(2.0, 13.2);
            cr.curve_to(2.0, 10.8, 3.6, 9.6, 5.5, 9.6);
            cr.curve_to(7.4, 9.6, 9.0, 10.8, 9.0, 13.2);
            let _ = cr.stroke();
            cr.new_path();
            cr.move_to(9.6, 12.9);
            cr.curve_to(9.9, 11.2, 10.8, 10.3, 12.1, 10.3);
            cr.curve_to(13.4, 10.3, 14.2, 11.2, 14.4, 12.9);
            let _ = cr.stroke();
        }
        "notava-settings-symbolic" => {
            cr.set_line_width(1.45);
            cr.arc(8.0, 8.0, 2.5, 0.0, TAU);
            let _ = cr.stroke();
            for i in 0..8 {
                let ang = (i as f64) * (PI / 4.0);
                cr.move_to(8.0 + ang.cos() * 4.5, 8.0 + ang.sin() * 4.5);
                cr.line_to(8.0 + ang.cos() * 6.3, 8.0 + ang.sin() * 6.3);
            }
            let _ = cr.stroke();
        }
        "notava-heart-symbolic" => {
            cr.set_line_width(1.5);
            heart_path(&cr, 0.96);
            let _ = cr.stroke();
        }
        "notava-heart-filled-symbolic" => {
            heart_path(&cr, 1.0);
            let _ = cr.fill();
        }
        "notava-download-symbolic" => {
            cr.move_to(8.0, 2.4);
            cr.line_to(8.0, 10.2);
            let _ = cr.stroke();
            cr.move_to(5.0, 7.4);
            cr.line_to(8.0, 10.4);
            cr.line_to(11.0, 7.4);
            let _ = cr.stroke();
            cr.move_to(2.8, 13.3);
            cr.line_to(13.2, 13.3);
            let _ = cr.stroke();
        }
        "notava-check-symbolic" => {
            cr.set_line_width(1.75);
            cr.move_to(2.8, 8.5);
            cr.line_to(6.2, 11.9);
            cr.line_to(13.2, 4.6);
            let _ = cr.stroke();
        }
        "notava-lyrics-symbolic" => {
            cr.set_line_width(1.4);
            rounded_rect(&cr, 2.0, 2.4, 12.0, 9.4, 2.2);
            let _ = cr.stroke();
            cr.move_to(5.0, 5.9);
            cr.line_to(11.0, 5.9);
            cr.move_to(5.0, 8.7);
            cr.line_to(9.2, 8.7);
            let _ = cr.stroke();
            cr.new_path();
            cr.move_to(5.6, 11.7);
            cr.line_to(4.2, 14.0);
            cr.line_to(7.5, 11.7);
            cr.close_path();
            let _ = cr.fill();
        }
        "notava-queue-symbolic" => {
            cr.set_line_width(1.65);
            cr.move_to(2.5, 4.0);
            cr.line_to(13.5, 4.0);
            cr.move_to(2.5, 8.0);
            cr.line_to(13.5, 8.0);
            cr.move_to(2.5, 12.0);
            cr.line_to(9.6, 12.0);
            let _ = cr.stroke();
        }
        "notava-related-symbolic" => {
            cr.arc(8.0, 8.0, 2.0, 0.0, TAU);
            let _ = cr.fill();
            cr.set_line_width(1.4);
            cr.new_sub_path();
            cr.arc(8.0, 8.0, 4.6, PI * 0.72, PI * 1.28);
            let _ = cr.stroke();
            cr.new_sub_path();
            cr.arc(8.0, 8.0, 4.6, -PI * 0.28, PI * 0.28);
            let _ = cr.stroke();
        }
        "notava-play-symbolic" => {
            cr.move_to(4.4, 2.8);
            cr.line_to(12.8, 8.0);
            cr.line_to(4.4, 13.2);
            cr.close_path();
            let _ = cr.fill_preserve();
            cr.set_line_width(1.2);
            let _ = cr.stroke();
        }
        "notava-pause-symbolic" => {
            rounded_rect(&cr, 3.4, 2.5, 3.3, 11.0, 1.0);
            let _ = cr.fill();
            rounded_rect(&cr, 9.3, 2.5, 3.3, 11.0, 1.0);
            let _ = cr.fill();
        }
        "notava-next-symbolic" => {
            cr.move_to(2.6, 3.2);
            cr.line_to(10.0, 8.0);
            cr.line_to(2.6, 12.8);
            cr.close_path();
            let _ = cr.fill_preserve();
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            rounded_rect(&cr, 11.3, 2.9, 2.1, 10.2, 0.8);
            let _ = cr.fill();
        }
        "notava-prev-symbolic" => {
            cr.move_to(13.4, 3.2);
            cr.line_to(6.0, 8.0);
            cr.line_to(13.4, 12.8);
            cr.close_path();
            let _ = cr.fill_preserve();
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            rounded_rect(&cr, 2.6, 2.9, 2.1, 10.2, 0.8);
            let _ = cr.fill();
        }
        "notava-shuffle-symbolic" => {
            cr.set_line_width(1.45);
            cr.move_to(2.0, 4.5);
            cr.line_to(4.6, 4.5);
            cr.line_to(11.3, 11.5);
            cr.line_to(13.8, 11.5);
            let _ = cr.stroke();
            cr.move_to(2.0, 11.5);
            cr.line_to(4.6, 11.5);
            cr.line_to(6.8, 9.2);
            let _ = cr.stroke();
            cr.move_to(9.2, 6.8);
            cr.line_to(11.3, 4.5);
            cr.line_to(13.8, 4.5);
            let _ = cr.stroke();
            cr.move_to(12.1, 2.8);
            cr.line_to(14.0, 4.5);
            cr.line_to(12.1, 6.2);
            let _ = cr.stroke();
            cr.move_to(12.1, 9.8);
            cr.line_to(14.0, 11.5);
            cr.line_to(12.1, 13.2);
            let _ = cr.stroke();
        }
        "notava-repeat-symbolic" => {
            cr.set_line_width(1.45);
            draw_repeat_arrows(&cr);
        }
        "notava-repeat-one-symbolic" => {
            cr.set_line_width(1.45);
            draw_repeat_arrows(&cr);
            // Tiny centered "1"
            cr.set_line_width(1.3);
            cr.move_to(7.2, 7.1);
            cr.line_to(8.2, 6.2);
            cr.line_to(8.2, 9.9);
            let _ = cr.stroke();
        }
        "notava-volume-symbolic" => {
            rounded_rect(&cr, 1.8, 6.0, 3.0, 4.0, 0.7);
            let _ = cr.fill();
            cr.new_path();
            cr.move_to(4.1, 6.0);
            cr.line_to(8.3, 3.0);
            cr.line_to(8.3, 13.0);
            cr.line_to(4.1, 10.0);
            cr.close_path();
            let _ = cr.fill();
            cr.set_line_width(1.4);
            cr.new_sub_path();
            cr.arc(8.5, 8.0, 2.9, -0.78, 0.78);
            let _ = cr.stroke();
            cr.new_sub_path();
            cr.arc(8.5, 8.0, 5.2, -0.72, 0.72);
            let _ = cr.stroke();
        }
        "notava-mini-symbolic" => {
            cr.set_line_width(1.4);
            rounded_rect(&cr, 2.0, 3.0, 12.0, 10.0, 1.8);
            let _ = cr.stroke();
            rounded_rect(&cr, 7.4, 7.4, 5.0, 3.9, 0.8);
            let _ = cr.fill();
        }
        "notava-close-symbolic" => {
            cr.set_line_width(1.65);
            cr.move_to(4.0, 4.0);
            cr.line_to(12.0, 12.0);
            cr.move_to(12.0, 4.0);
            cr.line_to(4.0, 12.0);
            let _ = cr.stroke();
        }
        "notava-expand-symbolic" => {
            cr.set_line_width(1.65);
            cr.move_to(3.0, 10.2);
            cr.line_to(8.0, 5.2);
            cr.line_to(13.0, 10.2);
            let _ = cr.stroke();
        }
        "notava-down-symbolic" => {
            cr.set_line_width(1.65);
            cr.move_to(3.0, 5.8);
            cr.line_to(8.0, 10.8);
            cr.line_to(13.0, 5.8);
            let _ = cr.stroke();
        }
        "notava-plus-symbolic" => {
            cr.set_line_width(1.65);
            cr.move_to(8.0, 2.8);
            cr.line_to(8.0, 13.2);
            cr.move_to(2.8, 8.0);
            cr.line_to(13.2, 8.0);
            let _ = cr.stroke();
        }
        "notava-account-symbolic" => {
            cr.set_line_width(1.4);
            cr.arc(8.0, 5.3, 2.6, 0.0, TAU);
            let _ = cr.stroke();
            cr.new_path();
            cr.move_to(2.8, 13.6);
            cr.curve_to(3.5, 10.9, 5.6, 9.6, 8.0, 9.6);
            cr.curve_to(10.4, 9.6, 12.5, 10.9, 13.2, 13.6);
            let _ = cr.stroke();
        }
        "notava-back-symbolic" => {
            cr.set_line_width(1.7);
            cr.move_to(10.2, 3.0);
            cr.line_to(5.0, 8.0);
            cr.line_to(10.2, 13.0);
            let _ = cr.stroke();
        }
        "notava-sidebar-symbolic" => {
            cr.set_line_width(1.4);
            rounded_rect(&cr, 2.0, 2.5, 12.0, 11.0, 1.8);
            let _ = cr.stroke();
            cr.move_to(6.0, 2.5);
            cr.line_to(6.0, 13.5);
            let _ = cr.stroke();
        }
        "notava-trash-symbolic" => {
            cr.set_line_width(1.4);
            cr.move_to(2.8, 4.5);
            cr.line_to(13.2, 4.5);
            cr.move_to(6.0, 4.5);
            cr.line_to(6.0, 2.9);
            cr.line_to(10.0, 2.9);
            cr.line_to(10.0, 4.5);
            let _ = cr.stroke();
            cr.move_to(4.4, 4.5);
            cr.line_to(5.1, 13.0);
            cr.arc(6.1, 12.9, 1.0, PI, FRAC_PI_2);
            cr.line_to(9.9, 13.9);
            cr.arc(9.9, 12.9, 1.0, FRAC_PI_2, 0.0);
            cr.line_to(11.6, 4.5);
            let _ = cr.stroke();
        }
        _ => return None,
    }

    drop(cr);
    Some(surface)
}

fn encode_surface_png(mut surface: ImageSurface) -> Option<Vec<u8>> {
    use std::io::Cursor;
    surface.flush();
    let w = surface.width() as u32;
    let h = surface.height() as u32;
    let stride = surface.stride() as usize;
    let data = surface.data().ok()?;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as usize {
        let row = &data[y * stride..];
        for x in 0..w as usize {
            let off = x * 4;
            let px = u32::from_ne_bytes([row[off], row[off + 1], row[off + 2], row[off + 3]]);
            let a = ((px >> 24) & 0xff) as u8;
            rgba.extend_from_slice(&[0, 0, 0, a]);
        }
    }
    let img = image::RgbaImage::from_raw(w, h, rgba)?;
    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
        .ok()?;
    Some(buf)
}

/// Generates all 33 `.symbolic.png` icons via Cairo into a temp hicolor icon theme dir
/// and registers it with GTK4's `IconTheme`.
pub fn install_icon_theme_dir(display: &gdk::Display) {
    let base = std::env::temp_dir().join("notava-icons-v3");
    let actions = base.join("hicolor/32x32/actions");
    if std::fs::create_dir_all(&actions).is_ok() {
        let index_theme = "[Icon Theme]\nName=Hicolor\nDirectories=32x32/actions\n\n[32x32/actions]\nSize=32\nMinSize=8\nMaxSize=512\nContext=Actions\nType=Scalable\n";
        let _ = std::fs::write(base.join("hicolor/index.theme"), index_theme.as_bytes());
        for &name in ICON_NAMES {
            if let Some(bytes) = render_icon_surface(name).and_then(encode_surface_png) {
                let path = actions.join(format!("{name}.symbolic.png"));
                if let Ok(mut file) = File::create(path) {
                    use std::io::Write;
                    let _ = file.write_all(&bytes);
                }
            }
        }
        let theme = gtk4::IconTheme::for_display(display);
        theme.add_search_path(&base);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_symbolic_icons_render_to_nonempty_png() {
        assert_eq!(ICON_NAMES.len(), 33);
        for &name in ICON_NAMES {
            let surface = render_icon_surface(name).expect("icon should render");
            let buf = encode_surface_png(surface).expect("png encoding should succeed");
            assert!(
                buf.len() > 80,
                "{name} PNG unexpectedly small: {}",
                buf.len()
            );
            assert_eq!(&buf[..8], b"\x89PNG\r\n\x1a\n", "{name} missing PNG header");
        }
    }
}
