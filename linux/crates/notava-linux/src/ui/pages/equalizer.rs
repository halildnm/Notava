use crate::app::UiCommand;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use notava_core::{strings, Lang};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const BAND_LABELS: [&str; 7] = ["60Hz", "170Hz", "310Hz", "600Hz", "1kHz", "3kHz", "6kHz"];
const PRESETS: &[(&str, [f64; 7])] = &[
    ("Flat", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Bass Boost", [6.0, 4.5, 2.0, 0.0, 0.0, 0.0, 0.0]),
    ("Vocal", [-1.5, 0.0, 2.5, 4.0, 3.5, 1.5, 0.0]),
    ("Acoustic", [2.5, 1.5, 0.0, 1.0, 2.0, 2.5, 1.5]),
    ("Electronic", [5.0, 3.5, 0.0, -1.5, 0.5, 3.0, 4.5]),
    ("Rock", [4.0, 2.0, -1.0, -1.5, 0.5, 3.0, 4.0]),
    ("Treble", [-1.0, -0.5, 0.0, 1.0, 2.5, 4.5, 6.0]),
    ("Late Night", [3.0, 1.5, 0.5, 0.0, -1.0, -2.0, -3.0]),
];

fn tone_pad_to_bands(x: f64, y: f64, focused: bool) -> [f64; 7] {
    // x: -1 (Bass/Left) .. +1 (Treble/Right)
    // y: -1 (Warm/Bottom) .. +1 (Bright/Top)
    let spread = if focused { 1.45 } else { 0.85 };
    std::array::from_fn(|i| {
        let pos = (i as f64 / 3.0) - 1.0; // -1.0 .. +1.0
        let tilt = pos * x * 5.0 * spread;
        let bright = (pos * 0.55 + 0.45) * y * 4.5;
        let warm = (0.55 - pos * 0.55) * (-y) * 3.0;
        (tilt + bright + warm).clamp(-12.0, 12.0)
    })
}

#[derive(Clone)]
pub struct EqualizerPage {
    pub root: gtk4::ScrolledWindow,
    heading: gtk4::Label,
    enable_row: adw::SwitchRow,
    loudnorm_row: adw::SwitchRow,
    dyn_btn: gtk4::Button,
    man_btn: gtk4::Button,
    broad_btn: gtk4::Button,
    focused_btn: gtk4::Button,
    reset_btn: gtk4::Button,
    bal_lbl: gtk4::Label,
    spd_lbl: gtk4::Label,
    sleep_lbl: gtk4::Label,
    sleep_badge: gtk4::Label,
    sleep_buttons: Vec<(i64, gtk4::Button)>,
    sleep_selected_mins: Rc<Cell<i64>>,
    speed_scale: gtk4::Scale,
    bands_state: Rc<RefCell<[f64; 7]>>,
    sliders: Rc<RefCell<Vec<gtk4::Scale>>>,
    enabled_state: Rc<Cell<bool>>,
    balance_state: Rc<Cell<f64>>,
    loudnorm_state: Rc<Cell<bool>>,
}

impl EqualizerPage {
    pub fn new(cmd_tx: async_channel::Sender<UiCommand>, lang: Lang) -> Self {
        let s = strings(lang);
        let root = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .build();
        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 18);
        outer.set_margin_start(28);
        outer.set_margin_end(28);
        outer.set_margin_top(18);
        outer.set_margin_bottom(32);

        let heading = gtk4::Label::new(Some(s.eq_title));
        heading.add_css_class("notava-display-title");
        heading.set_halign(gtk4::Align::Start);
        outer.append(&heading);

        let enabled_state = Rc::new(Cell::new(false));
        let bands_state = Rc::new(RefCell::new([0.0f64; 7]));
        let balance_state = Rc::new(Cell::new(0.0f64));
        let loudnorm_state = Rc::new(Cell::new(false));
        let focused_state = Rc::new(Cell::new(false));
        let puck_xy = Rc::new(Cell::new((0.0f64, 0.0f64)));
        let sliders: Rc<RefCell<Vec<gtk4::Scale>>> = Rc::new(RefCell::new(Vec::new()));
        let suppress_slider = Rc::new(Cell::new(false));

        let emit_eq = {
            let tx = cmd_tx.clone();
            let en = enabled_state.clone();
            let bd = bands_state.clone();
            let bl = balance_state.clone();
            let ln = loudnorm_state.clone();
            Rc::new(move || {
                let _ = tx.send_blocking(UiCommand::SetEqualizer {
                    enabled: en.get(),
                    bands_db: *bd.borrow(),
                    balance: bl.get(),
                    loudness_norm: ln.get(),
                });
            })
        };

        // Master enable switch card
        let master_group = adw::PreferencesGroup::new();
        let enable_row = adw::SwitchRow::builder()
            .title(s.eq_enable)
            .use_markup(false)
            .active(false)
            .build();
        {
            let en = enabled_state.clone();
            let emit = emit_eq.clone();
            enable_row.connect_active_notify(move |r| {
                en.set(r.is_active());
                emit();
            });
        }
        master_group.add(&enable_row);

        let loudnorm_row = adw::SwitchRow::builder()
            .title(s.eq_loudness)
            .use_markup(false)
            .active(false)
            .build();
        {
            let ln = loudnorm_state.clone();
            let emit = emit_eq.clone();
            loudnorm_row.connect_active_notify(move |r| {
                ln.set(r.is_active());
                emit();
            });
        }
        master_group.add(&loudnorm_row);
        outer.append(&master_group);

        // Mode switcher: Dynamic 2D Pad vs Manual 7-Band
        let mode_bar = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let dyn_btn = gtk4::Button::with_label(s.eq_dynamic);
        dyn_btn.add_css_class("notava-chip");
        dyn_btn.add_css_class("notava-chip-active");
        let man_btn = gtk4::Button::with_label(s.eq_manual);
        man_btn.add_css_class("notava-chip");
        mode_bar.append(&dyn_btn);
        mode_bar.append(&man_btn);
        outer.append(&mode_bar);

        let mode_stack = gtk4::Stack::new();
        mode_stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
        mode_stack.set_transition_duration(150);

        // --- Dynamic 2D Tone Pad ---
        let dyn_card = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        dyn_card.add_css_class("notava-surface-card");
        let pad = gtk4::DrawingArea::new();
        pad.set_size_request(340, 220);
        pad.set_hexpand(true);
        pad.set_overflow(gtk4::Overflow::Hidden);
        let pxy = puck_xy.clone();
        pad.set_draw_func(move |_w, cr, width, height| {
            let w = width as f64;
            let h = height as f64;
            let r = 12.0;
            cr.new_sub_path();
            cr.arc(w - r, r, r, -std::f64::consts::FRAC_PI_2, 0.0);
            cr.arc(w - r, h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
            cr.arc(
                r,
                h - r,
                r,
                std::f64::consts::FRAC_PI_2,
                std::f64::consts::PI,
            );
            cr.arc(
                r,
                r,
                r,
                std::f64::consts::PI,
                3.0 * std::f64::consts::FRAC_PI_2,
            );
            cr.close_path();
            cr.clip();
            // Subtle dark rounded pad background
            cr.set_source_rgba(0.08, 0.08, 0.10, 0.92);
            let _ = cr.paint();

            // Dot grid matching Android Notava EqualizerScreen
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.16);
            let cols = 13;
            let rows = 9;
            for i in 1..cols {
                for j in 1..rows {
                    let gx = w * (i as f64 / cols as f64);
                    let gy = h * (j as f64 / rows as f64);
                    cr.arc(gx, gy, 1.4, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                }
            }

            // Center crosshairs
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.20);
            cr.set_line_width(1.0);
            cr.move_to(w * 0.5, 16.0);
            cr.line_to(w * 0.5, h - 16.0);
            let _ = cr.stroke();
            cr.move_to(16.0, h * 0.5);
            cr.line_to(w - 16.0, h * 0.5);
            let _ = cr.stroke();

            // Axis labels
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.55);
            cr.set_font_size(11.0);
            cr.move_to(12.0, h * 0.5 - 6.0);
            let _ = cr.show_text("BASS");
            cr.move_to(w - 58.0, h * 0.5 - 6.0);
            let _ = cr.show_text("TREBLE");
            cr.move_to(w * 0.5 + 8.0, 20.0);
            let _ = cr.show_text("BRIGHT");
            cr.move_to(w * 0.5 + 8.0, h - 10.0);
            let _ = cr.show_text("WARM");

            // Glowing #FA2D48 draggable puck
            let (nx, ny) = pxy.get();
            let px = ((nx + 1.0) * 0.5) * (w - 40.0) + 20.0;
            let py = ((1.0 - ny) * 0.5) * (h - 40.0) + 20.0;
            let glow = gtk4::cairo::RadialGradient::new(px, py, 2.0, px, py, 44.0);
            glow.add_color_stop_rgba(0.0, 0.98, 0.18, 0.28, 0.55);
            glow.add_color_stop_rgba(1.0, 0.98, 0.18, 0.28, 0.0);
            let _ = cr.set_source(&glow);
            cr.arc(px, py, 44.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();

            cr.set_source_rgb(0.98, 0.18, 0.28);
            cr.arc(px, py, 12.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.arc(px, py, 5.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        });

        let update_from_pad = {
            let pxy = puck_xy.clone();
            let pad_c = pad.clone();
            let foc = focused_state.clone();
            let bd = bands_state.clone();
            let sl = sliders.clone();
            let sup = suppress_slider.clone();
            let en = enabled_state.clone();
            let erow = enable_row.clone();
            let emit = emit_eq.clone();
            Rc::new(move |x: f64, y: f64| {
                let w = pad_c.width().max(1) as f64;
                let h = pad_c.height().max(1) as f64;
                let nx = ((x / w) * 2.0 - 1.0).clamp(-1.0, 1.0);
                let ny = (1.0 - (y / h) * 2.0).clamp(-1.0, 1.0);
                pxy.set((nx, ny));
                pad_c.queue_draw();
                let next_bands = tone_pad_to_bands(nx, ny, foc.get());
                *bd.borrow_mut() = next_bands;
                sup.set(true);
                for (scale, val) in sl.borrow().iter().zip(next_bands.iter()) {
                    scale.set_value(*val);
                }
                sup.set(false);
                if !en.get() {
                    en.set(true);
                    erow.set_active(true);
                }
                emit();
            })
        };

        let click = gtk4::GestureClick::new();
        {
            let upd = update_from_pad.clone();
            click.connect_pressed(move |_, _, x, y| upd(x, y));
        }
        pad.add_controller(click);
        let drag = gtk4::GestureDrag::new();
        {
            let start_xy = Rc::new(Cell::new((0.0, 0.0)));
            let sxy = start_xy.clone();
            drag.connect_drag_begin(move |_, x, y| sxy.set((x, y)));
            let sxy = start_xy.clone();
            let upd = update_from_pad.clone();
            drag.connect_drag_update(move |_, ox, oy| {
                let (sx, sy) = sxy.get();
                upd(sx + ox, sy + oy);
            });
        }
        pad.add_controller(drag);
        dyn_card.append(&pad);

        let pad_opts = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let broad_btn = gtk4::Button::with_label(s.eq_broad);
        broad_btn.add_css_class("notava-chip");
        broad_btn.add_css_class("notava-chip-active");
        let focused_btn = gtk4::Button::with_label(s.eq_focused);
        focused_btn.add_css_class("notava-chip");
        {
            let foc = focused_state.clone();
            let bb = broad_btn.clone();
            let fb = focused_btn.clone();
            broad_btn.connect_clicked(move |_| {
                foc.set(false);
                bb.add_css_class("notava-chip-active");
                fb.remove_css_class("notava-chip-active");
            });
            let foc = focused_state.clone();
            let bb = broad_btn.clone();
            let fb = focused_btn.clone();
            focused_btn.connect_clicked(move |_| {
                foc.set(true);
                fb.add_css_class("notava-chip-active");
                bb.remove_css_class("notava-chip-active");
            });
        }
        let reset_btn = gtk4::Button::with_label(s.eq_reset);
        reset_btn.add_css_class("flat");
        {
            let pxy = puck_xy.clone();
            let pad_c = pad.clone();
            let bd = bands_state.clone();
            let sl = sliders.clone();
            let sup = suppress_slider.clone();
            let emit = emit_eq.clone();
            reset_btn.connect_clicked(move |_| {
                pxy.set((0.0, 0.0));
                pad_c.queue_draw();
                *bd.borrow_mut() = [0.0; 7];
                sup.set(true);
                for sc in sl.borrow().iter() {
                    sc.set_value(0.0);
                }
                sup.set(false);
                emit();
            });
        }
        let sp = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        sp.set_hexpand(true);
        pad_opts.append(&broad_btn);
        pad_opts.append(&focused_btn);
        pad_opts.append(&sp);
        pad_opts.append(&reset_btn);
        dyn_card.append(&pad_opts);

        // Balance slider
        let bal_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        let bal_lbl = gtk4::Label::new(Some(s.eq_balance));
        bal_lbl.add_css_class("notava-card-sub");
        let bal_scale = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, -1.0, 1.0, 0.05);
        bal_scale.set_value(0.0);
        bal_scale.set_hexpand(true);
        bal_scale.set_draw_value(false);
        {
            let bl = balance_state.clone();
            let emit = emit_eq.clone();
            bal_scale.connect_value_changed(move |sc| {
                bl.set(sc.value());
                emit();
            });
        }
        bal_row.append(&bal_lbl);
        bal_row.append(&bal_scale);
        dyn_card.append(&bal_row);
        mode_stack.add_named(&dyn_card, Some("dynamic"));

        // --- Manual 7-Band EQ ---
        let man_card = gtk4::Box::new(gtk4::Orientation::Vertical, 14);
        man_card.add_css_class("notava-surface-card");
        let bands_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 16);
        bands_row.set_halign(gtk4::Align::Center);
        for (idx, lbl_text) in BAND_LABELS.iter().enumerate() {
            let col = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
            col.set_halign(gtk4::Align::Center);
            let db_lbl = gtk4::Label::new(Some("0 dB"));
            db_lbl.add_css_class("notava-time-label");
            let sc = gtk4::Scale::with_range(gtk4::Orientation::Vertical, -12.0, 12.0, 0.5);
            sc.set_inverted(true);
            sc.set_draw_value(false);
            sc.set_size_request(32, 168);
            sc.set_value(0.0);
            {
                let bd = bands_state.clone();
                let sup = suppress_slider.clone();
                let emit = emit_eq.clone();
                let dl = db_lbl.clone();
                sc.connect_value_changed(move |s| {
                    let v = s.value();
                    dl.set_text(&format!("{v:+.1}"));
                    if !sup.get() {
                        bd.borrow_mut()[idx] = v;
                        emit();
                    }
                });
            }
            let freq_lbl = gtk4::Label::new(Some(lbl_text));
            freq_lbl.add_css_class("notava-card-sub");
            col.append(&db_lbl);
            col.append(&sc);
            col.append(&freq_lbl);
            bands_row.append(&col);
            sliders.borrow_mut().push(sc);
        }
        man_card.append(&bands_row);

        let presets_flow = gtk4::FlowBox::new();
        presets_flow.set_selection_mode(gtk4::SelectionMode::None);
        presets_flow.set_column_spacing(8);
        presets_flow.set_row_spacing(8);
        for &(pname, vals) in PRESETS {
            let pb = gtk4::Button::with_label(pname);
            pb.add_css_class("notava-chip");
            let bd = bands_state.clone();
            let sl = sliders.clone();
            let sup = suppress_slider.clone();
            let en = enabled_state.clone();
            let erow = enable_row.clone();
            let emit = emit_eq.clone();
            pb.connect_clicked(move |_| {
                *bd.borrow_mut() = vals;
                sup.set(true);
                for (sc, v) in sl.borrow().iter().zip(vals.iter()) {
                    sc.set_value(*v);
                }
                sup.set(false);
                if pname != "Flat" && !en.get() {
                    en.set(true);
                    erow.set_active(true);
                }
                emit();
            });
            presets_flow.insert(&pb, -1);
        }
        man_card.append(&presets_flow);
        mode_stack.add_named(&man_card, Some("manual"));
        mode_stack.set_visible_child_name("dynamic");

        {
            let ms = mode_stack.clone();
            let db = dyn_btn.clone();
            let mb = man_btn.clone();
            dyn_btn.connect_clicked(move |_| {
                ms.set_visible_child_name("dynamic");
                db.add_css_class("notava-chip-active");
                mb.remove_css_class("notava-chip-active");
            });
            let ms = mode_stack.clone();
            let db = dyn_btn.clone();
            let mb = man_btn.clone();
            man_btn.connect_clicked(move |_| {
                ms.set_visible_child_name("manual");
                mb.add_css_class("notava-chip-active");
                db.remove_css_class("notava-chip-active");
            });
        }
        outer.append(&mode_stack);

        // Speed & Sleep Timer card
        let extras = gtk4::Box::new(gtk4::Orientation::Vertical, 12);
        extras.add_css_class("notava-surface-card");
        let spd_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        let spd_lbl = gtk4::Label::new(Some(s.eq_speed));
        spd_lbl.add_css_class("notava-card-title");
        let spd_val = gtk4::Label::new(Some("1.00×"));
        spd_val.add_css_class("notava-time-label");
        let speed_scale = gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.5, 2.0, 0.05);
        speed_scale.set_value(1.0);
        speed_scale.set_hexpand(true);
        speed_scale.set_draw_value(false);
        {
            let tx = cmd_tx.clone();
            let sv = spd_val.clone();
            speed_scale.connect_value_changed(move |sc| {
                let v = sc.value();
                sv.set_text(&format!("{v:.2}×"));
                let _ = tx.send_blocking(UiCommand::SetSpeed(v));
            });
        }
        spd_row.append(&spd_lbl);
        spd_row.append(&speed_scale);
        spd_row.append(&spd_val);
        extras.append(&spd_row);

        let sleep_hdr = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let sleep_lbl = gtk4::Label::new(Some(s.eq_sleep_timer));
        sleep_lbl.add_css_class("notava-card-title");
        let sleep_badge = gtk4::Label::new(Some(s.eq_sleep_off));
        sleep_badge.add_css_class("notava-card-sub");
        sleep_hdr.append(&sleep_lbl);
        sleep_hdr.append(&sleep_badge);
        extras.append(&sleep_hdr);

        let sleep_selected_mins = Rc::new(Cell::new(0i64));
        let mut sleep_buttons = Vec::new();
        let sleep_btns = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        for (mins, lbl) in [
            (0i64, sleep_label_for(0, lang)),
            (15, sleep_label_for(15, lang)),
            (30, sleep_label_for(30, lang)),
            (45, sleep_label_for(45, lang)),
            (60, sleep_label_for(60, lang)),
            (-1, sleep_label_for(-1, lang)),
        ] {
            let b = gtk4::Button::with_label(&lbl);
            b.add_css_class("notava-chip");
            let tx = cmd_tx.clone();
            let sb = sleep_badge.clone();
            let sel = sleep_selected_mins.clone();
            let bc = b.clone();
            b.connect_clicked(move |_| {
                sel.set(mins);
                sb.set_text(&bc.label().unwrap_or_default());
                let _ = tx.send_blocking(UiCommand::SetSleepTimer(mins));
            });
            sleep_btns.append(&b);
            sleep_buttons.push((mins, b));
        }
        extras.append(&sleep_btns);
        outer.append(&extras);

        root.set_child(Some(&outer));

        Self {
            root,
            heading,
            enable_row,
            loudnorm_row,
            dyn_btn,
            man_btn,
            broad_btn,
            focused_btn,
            reset_btn,
            bal_lbl,
            spd_lbl,
            sleep_lbl,
            sleep_badge,
            sleep_buttons,
            sleep_selected_mins,
            speed_scale,
            bands_state,
            sliders,
            enabled_state,
            balance_state,
            loudnorm_state,
        }
    }

    pub fn update_lang(&self, lang: Lang) {
        let s = strings(lang);
        self.heading.set_text(s.eq_title);
        self.enable_row.set_title(s.eq_enable);
        self.loudnorm_row.set_title(s.eq_loudness);
        self.dyn_btn.set_label(s.eq_dynamic);
        self.man_btn.set_label(s.eq_manual);
        self.broad_btn.set_label(s.eq_broad);
        self.focused_btn.set_label(s.eq_focused);
        self.reset_btn.set_label(s.eq_reset);
        self.bal_lbl.set_text(s.eq_balance);
        self.spd_lbl.set_text(s.eq_speed);
        self.sleep_lbl.set_text(s.eq_sleep_timer);
        for (mins, btn) in &self.sleep_buttons {
            btn.set_label(&sleep_label_for(*mins, lang));
        }
        self.sleep_badge
            .set_text(&sleep_label_for(self.sleep_selected_mins.get(), lang));
        let _ = (
            &self.speed_scale,
            &self.bands_state,
            &self.sliders,
            &self.enabled_state,
            &self.balance_state,
            &self.loudnorm_state,
        );
    }
}

fn sleep_label_for(mins: i64, lang: Lang) -> String {
    let s = strings(lang);
    match mins {
        0 => s.eq_sleep_off.to_string(),
        -1 => s.eq_sleep_end_track.to_string(),
        n if lang == Lang::Tr => format!("{n} dk"),
        n => format!("{n}m"),
    }
}
