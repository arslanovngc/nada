//! The custom EQ drawn as a smooth curve over a log frequency axis.

use adw::prelude::*;
use nada_protocol::EqBand;
use std::cell::RefCell;
use std::rc::Rc;

const ACCENT: (f64, f64, f64) = (0x9d as f64 / 255.0, 0x8c as f64 / 255.0, 1.0);
const F_MIN: f64 = 20.0;
const F_MAX: f64 = 20_000.0;
const DB_RANGE: f64 = 6.0;

#[derive(Clone)]
pub struct EqCurve {
    pub area: gtk::DrawingArea,
    bands: Rc<RefCell<Vec<EqBand>>>,
}

impl EqCurve {
    pub fn new() -> Self {
        let area = gtk::DrawingArea::builder().content_height(110).hexpand(true).build();
        let bands: Rc<RefCell<Vec<EqBand>>> = Rc::default();
        let b = bands.clone();
        area.set_draw_func(move |_, cr, w, h| draw(cr, w as f64, h as f64, &b.borrow()));
        Self { area, bands }
    }

    pub fn set(&self, bands: &[EqBand]) {
        *self.bands.borrow_mut() = bands.to_vec();
        self.area.queue_draw();
    }
}

fn draw(cr: &gtk::cairo::Context, w: f64, h: f64, bands: &[EqBand]) {
    let pad = 8.0;
    let x_of = |f: f64| pad + (f / F_MIN).ln() / (F_MAX / F_MIN).ln() * (w - 2.0 * pad);
    let y_of = |db: f64| h / 2.0 - (db.clamp(-DB_RANGE, DB_RANGE) / DB_RANGE) * (h / 2.0 - pad);

    // Grid: 0 dB line and +/-6 dB guides.
    cr.set_line_width(1.0);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
    for db in [-DB_RANGE, DB_RANGE] {
        cr.move_to(pad, y_of(db));
        cr.line_to(w - pad, y_of(db));
    }
    let _ = cr.stroke();
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.22);
    cr.set_dash(&[3.0, 4.0], 0.0);
    cr.move_to(pad, y_of(0.0));
    cr.line_to(w - pad, y_of(0.0));
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);

    if bands.is_empty() {
        return;
    }

    // Shelves out to the edges, then a Catmull-Rom spline through the bands.
    let mut pts: Vec<(f64, f64)> = vec![(x_of(F_MIN), y_of(bands[0].gain_db as f64))];
    pts.extend(bands.iter().map(|b| (x_of(b.freq_hz as f64), y_of(b.gain_db as f64))));
    pts.push((x_of(F_MAX), y_of(bands[bands.len() - 1].gain_db as f64)));

    let path = |cr: &gtk::cairo::Context| {
        cr.move_to(pts[0].0, pts[0].1);
        for i in 0..pts.len() - 1 {
            let p0 = pts[i.saturating_sub(1)];
            let (p1, p2) = (pts[i], pts[i + 1]);
            let p3 = pts[(i + 2).min(pts.len() - 1)];
            let c1 = (p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0);
            let c2 = (p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0);
            cr.curve_to(c1.0, c1.1, c2.0, c2.1, p2.0, p2.1);
        }
    };

    // Soft fill towards the 0 dB line.
    path(cr);
    cr.line_to(pts[pts.len() - 1].0, y_of(0.0));
    cr.line_to(pts[0].0, y_of(0.0));
    cr.close_path();
    let grad = gtk::cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
    grad.add_color_stop_rgba(0.0, ACCENT.0, ACCENT.1, ACCENT.2, 0.35);
    grad.add_color_stop_rgba(0.5, ACCENT.0, ACCENT.1, ACCENT.2, 0.08);
    grad.add_color_stop_rgba(1.0, ACCENT.0, ACCENT.1, ACCENT.2, 0.35);
    let _ = cr.set_source(&grad);
    let _ = cr.fill();

    // The curve.
    path(cr);
    cr.set_source_rgb(ACCENT.0, ACCENT.1, ACCENT.2);
    cr.set_line_width(2.5);
    cr.set_line_cap(gtk::cairo::LineCap::Round);
    let _ = cr.stroke();

    // Band handles.
    for b in bands {
        let (x, y) = (x_of(b.freq_hz as f64), y_of(b.gain_db as f64));
        cr.arc(x, y, 5.0, 0.0, std::f64::consts::TAU);
        cr.set_source_rgb(1.0, 1.0, 1.0);
        let _ = cr.fill_preserve();
        cr.set_source_rgb(ACCENT.0, ACCENT.1, ACCENT.2);
        cr.set_line_width(2.0);
        let _ = cr.stroke();
    }
}
