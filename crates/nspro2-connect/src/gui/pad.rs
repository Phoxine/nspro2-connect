//! Front view and detached rear paddles, in a 600 × 430 design space.
use eframe::egui::{
    Align2, Color32, CursorIcon, FontId, Key, Painter, Pos2, Rect, Sense, StrokeKind, Ui, Vec2,
    epaint::CubicBezierShape, vec2,
};

use super::{BG as DARK, CYAN, PANEL, TEXT as INK, pixel};
const SEAM: Color32 = Color32::from_rgb(0x72, 0x76, 0x90);

struct Pad {
    pixel: bool,
    simulate: bool,
    paint: Painter,
    origin: Pos2,
    scale: f32,
}

impl Pad {
    fn point(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }

    fn rim(&self, side: f32) -> CubicBezierShape {
        CubicBezierShape::from_points_stroke(
            [(0., 55.), (135., 55.), (226., 62.), (246., 121.)]
                .map(|(x, y)| self.point(side * x, y)),
            false,
            Color32::TRANSPARENT,
            (4. * self.scale, INK),
        )
    }

    fn shell(&self) {
        for side in [-1.0, 1.0] {
            let curve = |points: [(f32, f32); 4], width: f32, color| {
                self.paint.add(CubicBezierShape::from_points_stroke(
                    points.map(|(x, y)| self.point(side * x, y)),
                    false,
                    Color32::TRANSPARENT,
                    (width * self.scale, color),
                ));
            };
            curve(
                [(246., 121.), (267., 192.), (293., 315.), (286., 370.)],
                4.,
                INK,
            );
            curve(
                [(286., 370.), (279., 429.), (210., 440.), (187., 391.)],
                4.,
                INK,
            );
            curve(
                [(187., 391.), (166., 345.), (155., 303.), (126., 302.)],
                4.,
                INK,
            );
            curve(
                [(126., 302.), (83., 301.), (40., 303.), (0., 303.)],
                4.,
                INK,
            );
            curve(
                [(0., 68.), (156., 68.), (211., 78.), (245., 123.)],
                1.6,
                SEAM,
            );
            curve(
                [(257., 171.), (252., 198.), (187., 254.), (151., 316.)],
                2.,
                SEAM,
            );
        }
    }

    fn shoulder(&self, side: f32, fill: Color32, outline: Color32) {
        // Join the upper lip to the shell at both ends. The inner edge follows
        // the shell curve, so the filled band needs a strip of triangles.
        let mut mesh = eframe::egui::Mesh::default();
        let rim = self.rim(side);
        let curve = CubicBezierShape::from_points_stroke(
            [
                self.point(side * 125., 39.),
                self.point(side * 169., 39.),
                self.point(side * 213., 49.),
                rim.sample(0.8),
            ],
            false,
            Color32::TRANSPARENT,
            (2.5 * self.scale, outline),
        );
        for i in 0..=24 {
            let t = i as f32 / 24.;
            mesh.colored_vertex(curve.sample(t), fill);
            mesh.colored_vertex(rim.sample(0.3 + 0.5 * t), fill);
            if i > 0 {
                let n = 2 * i;
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n, n - 1, n + 1);
            }
        }
        self.paint.add(mesh);
        self.paint.line_segment(
            [rim.sample(0.3), curve.sample(0.)],
            (2.5 * self.scale, outline),
        );
        self.paint.add(curve);
        self.paint.add(rim);
    }

    fn stick(&self, ui: &mut Ui, index: usize, center: Pos2, value: &mut Vec2) {
        let s = self.scale;
        let area = Rect::from_center_size(center, Vec2::splat(84. * s));
        // Pointer-only sticks should not take a Tab stop before the buttons.
        let sense = Sense::drag() - Sense::focusable_noninteractive();
        let drag = self.simulate.then(|| {
            ui.interact(area, ui.scope_id().with(("stick", index)), sense)
                .on_hover_cursor(CursorIcon::Grab)
        });
        if let Some(drag) = &drag
            && drag.is_pointer_button_down_on()
            && let Some(pos) = drag.interact_pointer_pos()
        {
            let offset = (pos - center) / (42. * s);
            *value = vec2(offset.x, -offset.y) / offset.length().max(1.);
        }
        let active = *value != Vec2::ZERO;
        let rim = if active || drag.is_some_and(|d| d.hovered()) {
            CYAN
        } else {
            SEAM
        };
        let cap = center + vec2(value.x, -value.y) * (20. * s);
        if self.pixel {
            pixel::stick(&self.paint, center, cap, s, rim == CYAN, active);
            return;
        }
        self.paint.circle_stroke(center, 43. * s, (2. * s, rim));
        self.paint.circle_stroke(center, 34. * s, (1.5 * s, SEAM));
        self.paint.circle(
            cap,
            24. * s,
            DARK,
            (2.5 * s, if active { CYAN } else { INK }),
        );
        if active {
            self.paint.circle_filled(cap, 5. * s, CYAN);
        }
    }
}

pub(super) fn show(
    ui: &mut Ui,
    rect: Rect,
    pressed: &mut [bool; 21],
    sticks: &mut [Vec2; 2],
    simulate: bool,
) {
    let s = (rect.width() / 600.).min(rect.height() / 430.);
    if s <= 0. {
        return;
    }
    let pad = Pad {
        pixel: pixel::enabled(ui.ctx()),
        simulate,
        paint: ui.painter_at(rect),
        origin: rect.center() - vec2(0., 215. * s),
        scale: s,
    };
    if pad.pixel {
        pixel::shell(&pad.paint, pad.origin, s);
    } else {
        pad.shell();
    }
    pad.stick(ui, 0, pad.point(-162., 158.), &mut sticks[0]);
    // Keep the pixel skin's lower controls on one baseline, including hit tests.
    let lower = if pad.pixel { 227. } else { 241. };
    let c_size = if pad.pixel { 34. } else { 27. };
    pad.stick(ui, 1, pad.point(83., lower), &mut sticks[1]);

    // Physical button order matches controller::SOURCES. L3/R3 have separate
    // hit regions so dragging a stick never sends a click.
    let buttons = [
        ("B", 162., 202., 38., 38.),
        ("A", 206., 158., 38., 38.),
        ("Y", 118., 158., 38., 38.),
        ("X", 162., 114., 38., 38.),
        ("R", 166., 54., 64., 28.),
        ("ZR", 192., 19., 64., 28.),
        ("+", 70., 111., 28., 28.),
        ("R3", 154., 244., 38., 23.),
        ("▼", -83., lower + 28., 26., 26.),
        ("▶", -55., lower, 26., 26.),
        ("◀", -111., lower, 26., 26.),
        ("▲", -83., lower - 28., 26., 26.),
        ("L", -166., 54., 64., 28.),
        ("ZL", -192., 19., 64., 28.),
        ("−", -70., 111., 28., 28.),
        ("L3", -162., 226., 38., 23.),
        ("●", -39., 157., 24., 24.),
        ("", 39., 157., 26., 26.),
        ("GL", -85., 342., 72., 31.),
        ("GR", 85., 342., 72., 31.),
        ("C", 0., lower + 28., c_size, c_size),
    ];
    let p = &pad.paint;
    for (index, (label, x, y, w, h)) in buttons.into_iter().enumerate() {
        let center = pad.point(x, y);
        let area = Rect::from_center_size(center, vec2(w, h) * s);
        let highlighted = if simulate {
            let id = ui.scope_id().with(("pad_button", index));
            let mut response = ui.interact(area, id, Sense::click_and_drag());
            if matches!(index, 4 | 12) {
                // Follow the shoulder ends without adding extra Tab stops.
                let sense = Sense::click_and_drag() - Sense::focusable_noninteractive();
                for (start, end, top, bottom) in [
                    (110., 134., 40., 60.),
                    (198., 214., 54., 79.),
                    (214., 226., 68., 91.),
                ] {
                    let strip = Rect::from_two_pos(
                        pad.point(x.signum() * start, top),
                        pad.point(x.signum() * end, bottom),
                    );
                    response = response.union(ui.interact(strip, id.with(start as u32), sense));
                }
            }
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            // egui reports a keyboard click for one frame even when the key stays down.
            let focused = response.has_focus();
            let held = focused && ui.input(|i| i.key_down(Key::Space) || i.key_down(Key::Enter));
            pressed[index] |= held || response.is_pointer_button_down_on() || response.clicked();
            if response.clicked() {
                ui.ctx().request_repaint();
            }
            response.hovered() || focused
        } else {
            false
        };
        let (fill, outline, text) = if pressed[index] {
            (CYAN, CYAN, DARK)
        } else if highlighted {
            (PANEL, CYAN, CYAN)
        } else {
            (DARK, INK, INK)
        };
        if pad.pixel {
            pixel::key(p, area, index, label, s, (fill, outline, text));
            continue;
        }
        let stroke = (2. * s, outline);
        if matches!(index, 4 | 12) {
            pad.shoulder(x.signum(), fill, outline);
        } else if matches!(index, 0..=3 | 6 | 14 | 17 | 20) {
            p.circle(center, w * s / 2., fill, stroke);
        } else {
            let radius = if matches!(index, 8..=11 | 16) {
                4.
            } else {
                10.
            };
            p.rect(area, (radius * s) as u8, fill, stroke, StrokeKind::Middle);
        }
        if index == 17 {
            let house = [
                (-8., 0.),
                (0., -7.),
                (8., 0.),
                (5., 0.),
                (5., 6.),
                (-5., 6.),
                (-5., 0.),
                (-8., 0.),
            ];
            p.line(
                house.map(|(dx, dy)| center + vec2(dx, dy) * s).to_vec(),
                (1.7 * s, text),
            );
        } else {
            let size = match index {
                0..=3 | 6 | 14 => 21.,
                7..=11 | 15 => 13.,
                _ => 16.,
            };
            p.text(
                center,
                Align2::CENTER_CENTER,
                label,
                FontId::proportional((size * s).max(11.)),
                text,
            );
        }
    }
}
