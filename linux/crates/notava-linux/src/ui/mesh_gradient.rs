use gtk4::glib;
use gtk4::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Four luminous RGB colors matching Android Notava's `MeshPalette` / `ArtworkPalette.kt`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshPalette {
    pub colors: [(f64, f64, f64); 4],
}

impl Default for MeshPalette {
    fn default() -> Self {
        // FallbackColors from mobile MeshGradient.kt: #3A1C71, #D76D77, #2B5876, #FFAF7B
        Self {
            colors: [
                (
                    0x3A as f64 / 255.0,
                    0x1C as f64 / 255.0,
                    0x71 as f64 / 255.0,
                ),
                (
                    0xD7 as f64 / 255.0,
                    0x6D as f64 / 255.0,
                    0x77 as f64 / 255.0,
                ),
                (
                    0x2B as f64 / 255.0,
                    0x58 as f64 / 255.0,
                    0x76 as f64 / 255.0,
                ),
                (
                    0xFF as f64 / 255.0,
                    0xAF as f64 / 255.0,
                    0x7B as f64 / 255.0,
                ),
            ],
        }
    }
}

impl MeshPalette {
    /// Extracts 4 vivid quadrant colors from encoded image bytes (JPEG/PNG/WebP).
    pub fn from_image_bytes(bytes: &[u8]) -> Self {
        let Ok(img) = image::load_from_memory(bytes) else {
            return Self::default();
        };
        let small = img.resize_exact(24, 24, image::imageops::FilterType::Triangle);
        let rgba = small.to_rgba8();
        let mut sums = [(0.0f64, 0.0f64, 0.0f64, 0.0f64); 4];
        for (x, y, px) in rgba.enumerate_pixels() {
            let quad = (if x >= 12 { 1 } else { 0 }) + (if y >= 12 { 2 } else { 0 });
            let r = px[0] as f64 / 255.0;
            let g = px[1] as f64 / 255.0;
            let b = px[2] as f64 / 255.0;
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            let sat = if max > 0.01 { (max - min) / max } else { 0.0 };
            // Weight more vibrant pixels higher so the gradient feels luminous like Apple Music
            let w = 0.25 + sat * 1.75;
            sums[quad].0 += r * w;
            sums[quad].1 += g * w;
            sums[quad].2 += b * w;
            sums[quad].3 += w;
        }
        let mut colors = [(0.0, 0.0, 0.0); 4];
        for i in 0..4 {
            if sums[i].3 > 0.01 {
                let r = (sums[i].0 / sums[i].3).clamp(0.08, 0.92);
                let g = (sums[i].1 / sums[i].3).clamp(0.08, 0.92);
                let b = (sums[i].2 / sums[i].3).clamp(0.08, 0.92);
                // Slightly deepen extreme bright colors for white text readability
                let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                let scale = if lum > 0.62 { 0.62 / lum } else { 1.0 };
                colors[i] = (r * scale, g * scale, b * scale);
            } else {
                colors[i] = Self::default().colors[i];
            }
        }
        Self { colors }
    }
}

/// Animated 4-blob radial mesh gradient widget matching Android Notava's `MeshGradientBackground`.
/// Smoothly crossfades colors & gently drifts on track change, then settles to 0% idle CPU.
#[derive(Clone)]
pub struct MeshGradientWidget {
    pub widget: gtk4::DrawingArea,
    from_palette: Rc<RefCell<MeshPalette>>,
    to_palette: Rc<RefCell<MeshPalette>>,
    progress: Rc<Cell<f64>>,
    phase: Rc<Cell<f64>>,
    reduce_anim: Rc<Cell<bool>>,
    tick_active: Rc<Cell<bool>>,
}

impl MeshGradientWidget {
    pub fn new(initial: MeshPalette) -> Self {
        let area = gtk4::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);

        let from_palette = Rc::new(RefCell::new(initial));
        let to_palette = Rc::new(RefCell::new(initial));
        let progress = Rc::new(Cell::new(1.0_f64));
        let phase = Rc::new(Cell::new(0.0_f64));
        let reduce_anim = Rc::new(Cell::new(false));
        let tick_active = Rc::new(Cell::new(false));

        let fp = from_palette.clone();
        let tp = to_palette.clone();
        let pr = progress.clone();
        let ph = phase.clone();
        area.set_draw_func(move |_w, cr, width, height| {
            let w = width as f64;
            let h = height as f64;
            let t: f64 = pr.get().clamp(0.0, 1.0);
            let p: f64 = ph.get();
            let a = fp.borrow();
            let b = tp.borrow();
            let lerp = |x: f64, y: f64| x + (y - x) * t;
            let c: [(f64, f64, f64); 4] = std::array::from_fn(|i| {
                (
                    lerp(a.colors[i].0, b.colors[i].0),
                    lerp(a.colors[i].1, b.colors[i].1),
                    lerp(a.colors[i].2, b.colors[i].2),
                )
            });

            // Dimmed base fill
            cr.set_source_rgb(c[0].0 * 0.24, c[0].1 * 0.24, c[0].2 * 0.24);
            let _ = cr.paint();

            // 4 drifting luminous radial blobs
            let centers = [
                (w * (0.24 + 0.10 * p.sin()), h * (0.25 + 0.08 * p.cos())),
                (
                    w * (0.76 + 0.09 * (p * 1.3 + 1.4).cos()),
                    h * (0.28 + 0.09 * (p * 0.8 + 0.5).sin()),
                ),
                (
                    w * (0.28 + 0.11 * (p * 0.9 + 2.7).cos()),
                    h * (0.74 + 0.08 * (p * 1.1 + 1.9).sin()),
                ),
                (
                    w * (0.74 + 0.08 * (p * 1.2 + 4.0).sin()),
                    h * (0.72 + 0.10 * (p * 0.7 + 3.2).cos()),
                ),
            ];
            let radius = w.max(h) * 0.72;
            for (i, (cx, cy)) in centers.iter().enumerate() {
                let grad = gtk4::cairo::RadialGradient::new(*cx, *cy, 0.0, *cx, *cy, radius);
                grad.add_color_stop_rgba(0.0, c[i].0, c[i].1, c[i].2, 0.78);
                grad.add_color_stop_rgba(0.55, c[i].0 * 0.8, c[i].1 * 0.8, c[i].2 * 0.8, 0.34);
                grad.add_color_stop_rgba(1.0, c[i].0 * 0.3, c[i].1 * 0.3, c[i].2 * 0.3, 0.0);
                let _ = cr.set_source(&grad);
                let _ = cr.paint();
            }

            // Subtle dark vignette for crisp white text contrast
            let vig = gtk4::cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
            vig.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.18);
            vig.add_color_stop_rgba(0.5, 0.0, 0.0, 0.0, 0.24);
            vig.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 0.50);
            let _ = cr.set_source(&vig);
            let _ = cr.paint();
        });

        Self {
            widget: area,
            from_palette,
            to_palette,
            progress,
            phase,
            reduce_anim,
            tick_active,
        }
    }

    pub fn set_reduce_animations(&self, reduce: bool) {
        self.reduce_anim.set(reduce);
        if reduce {
            self.progress.set(1.0);
            self.widget.queue_draw();
        }
    }

    pub fn set_palette(&self, next: MeshPalette) {
        if *self.to_palette.borrow() == next {
            return;
        }
        if self.reduce_anim.get() {
            *self.from_palette.borrow_mut() = next;
            *self.to_palette.borrow_mut() = next;
            self.progress.set(1.0);
            self.widget.queue_draw();
            return;
        }
        // Snapshot current interpolated palette as new origin
        let t = self.progress.get().clamp(0.0, 1.0);
        let cur = {
            let a = self.from_palette.borrow();
            let b = self.to_palette.borrow();
            MeshPalette {
                colors: std::array::from_fn(|i| {
                    (
                        a.colors[i].0 + (b.colors[i].0 - a.colors[i].0) * t,
                        a.colors[i].1 + (b.colors[i].1 - a.colors[i].1) * t,
                        a.colors[i].2 + (b.colors[i].2 - a.colors[i].2) * t,
                    )
                }),
            }
        };
        *self.from_palette.borrow_mut() = cur;
        *self.to_palette.borrow_mut() = next;
        self.progress.set(0.0);

        if self.tick_active.get() {
            return;
        }
        self.tick_active.set(true);
        let start_us = glib::monotonic_time();
        let start_phase = self.phase.get();
        let pr = self.progress.clone();
        let ph = self.phase.clone();
        let active = self.tick_active.clone();
        let duration_us = 1_400_000.0;
        self.widget.add_tick_callback(move |w, _| {
            let elapsed = (glib::monotonic_time() - start_us) as f64;
            let raw = (elapsed / duration_us).clamp(0.0, 1.0);
            // Smooth cubic ease-out
            let eased = 1.0 - (1.0 - raw).powi(3);
            pr.set(eased);
            ph.set(start_phase + eased * 1.15);
            w.queue_draw();
            if raw >= 1.0 {
                active.set(false);
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }
}
