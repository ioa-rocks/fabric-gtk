use gtk::prelude::*;
use gtk::{DrawingArea, cairo::Context};
use std::f64::consts::TAU;

fn node(c: &Context, x: f64, y: f64, radius: f64) {
    c.arc(x, y, radius, 0., TAU);
    let _ = c.fill();
}

pub fn mark() -> DrawingArea {
    let a = DrawingArea::builder()
        .content_width(28)
        .content_height(28)
        .build();
    a.set_draw_func(|_, c, _, _| {
        c.set_source_rgb(0.05, 0.62, 0.53);
        c.set_line_width(3.);
        c.move_to(5., 21.);
        c.line_to(13., 6.);
        c.line_to(22., 21.);
        c.close_path();
        let _ = c.stroke();
        for (x, y) in [(5., 21.), (13., 6.), (22., 21.)] {
            node(c, x, y, 4.6);
        }
    });
    a
}

pub fn constellation() -> DrawingArea {
    let a = DrawingArea::new();
    a.set_can_target(false);
    a.set_draw_func(|_, c, w, h| {
        c.translate(w as f64 - 148., h as f64 / 2.);
        let points = [
            (0., 0.),
            (-97., -22.),
            (-58., 50.),
            (37., -56.),
            (86., 25.),
            (140., -39.),
            (53., 98.),
            (-143., 86.),
            (-60., -108.),
            (182., 86.),
        ];
        for (i, j) in [
            (0, 1),
            (0, 2),
            (0, 3),
            (0, 4),
            (0, 6),
            (1, 2),
            (1, 7),
            (1, 8),
            (2, 6),
            (2, 7),
            (3, 4),
            (3, 5),
            (3, 8),
            (4, 5),
            (4, 6),
            (4, 9),
            (5, 9),
            (6, 9),
        ] {
            c.set_source_rgba(0.67, 1., 0.92, 0.32);
            c.set_line_width(1.1);
            c.move_to(points[i].0, points[i].1);
            c.line_to(points[j].0, points[j].1);
            let _ = c.stroke();
        }
        for (i, (x, y)) in points.into_iter().enumerate() {
            let r = if i == 0 { 6. } else { 3.5 };
            c.set_source_rgba(0.59, 1., 0.88, 0.14);
            node(c, x, y, r * 2.5);
            c.set_source_rgb(0.63, 1., 0.9);
            node(c, x, y, r);
        }
    });
    a
}
