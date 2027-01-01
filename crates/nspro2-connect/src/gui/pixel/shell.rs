//! Cached nearest-neighbour sprites for the controller shell and analog sticks.
use super::{BG, BUTTON, CYAN, INK, LIGHT, MID, PANEL, SHADOW};
use eframe::egui::{
    Color32, ColorImage, Id, Painter, Pos2, Rect, TextureHandle, TextureOptions, pos2, vec2,
};

fn paint(p: &Painter, name: &'static str, rect: Rect, build: impl FnOnce() -> ColorImage) {
    let id = Id::unique(name);
    let texture = p
        .ctx()
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let texture = p.ctx().load_texture(name, build(), TextureOptions::NEAREST);
            p.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    p.image(
        texture.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
}

pub(in crate::gui) fn shell(p: &Painter, origin: Pos2, scale: f32) {
    paint(
        p,
        "pixel_shell",
        Rect::from_min_size(origin - vec2(300., 0.) * scale, vec2(600., 432.) * scale),
        sprite,
    );
}

pub(in crate::gui) fn stick(
    p: &Painter,
    center: Pos2,
    cap: Pos2,
    scale: f32,
    highlight: bool,
    active: bool,
) {
    let square = |at, size: f32| Rect::from_center_size(at, vec2(size, size) * scale);
    let socket = if highlight {
        "stick_focus"
    } else {
        "stick_socket"
    };
    let knob = if active { "stick_moving" } else { "stick_cap" };
    // The socket and thumb cap share a pixel grid but move independently.
    paint(p, socket, square(center, 33. * STICK_PIXEL), || {
        stick_sprite(false, highlight)
    });
    paint(p, knob, square(cap, 23. * STICK_PIXEL), || {
        stick_sprite(true, active)
    });
}

const STICK_PIXEL: f32 = 3.05;

// Half-widths from the equator to the top of each stepped ring.
fn in_ring(x: i32, y: i32, widths: &[i32]) -> bool {
    widths
        .get(y.unsigned_abs() as usize)
        .is_some_and(|&w| x.abs() <= w)
}

fn socket_color(x: i32, y: i32, lit: bool) -> Color32 {
    const OUTER: &[i32] = &[
        16, 16, 16, 16, 15, 15, 15, 14, 14, 13, 12, 12, 11, 10, 8, 6, 4,
    ];
    const RIM: &[i32] = &[15, 15, 15, 15, 14, 14, 13, 13, 12, 11, 10, 9, 8, 6, 4];
    const WALL: &[i32] = &[14, 14, 14, 14, 13, 13, 12, 12, 11, 10, 9, 8, 6, 4];
    const WELL: &[i32] = &[12, 12, 12, 12, 11, 11, 10, 10, 9, 8, 7, 5, 3];
    let light = -x - 2 * y;
    if !in_ring(x, y, OUTER) {
        Color32::TRANSPARENT
    } else if !in_ring(x, y + 1, RIM) {
        SHADOW
    } else if !in_ring(x, y + 1, WALL) {
        if lit {
            CYAN
        } else if light > 10 {
            Color32::from_rgb(154, 161, 203)
        } else {
            MID
        }
    } else if in_ring(x, y, WELL) {
        SHADOW
    } else if y > 8 {
        BUTTON
    } else if light > 23 {
        Color32::from_rgb(91, 96, 145)
    } else if light > 5 {
        BUTTON
    } else if light > -16 {
        PANEL
    } else {
        Color32::from_rgb(32, 34, 65)
    }
}

fn cap_color(x: i32, y: i32, active: bool) -> Color32 {
    // The face sits one pixel above its base. Keep the reflection on
    // the upper-left bevel so the thumb surface reads as a flat disc.
    let face_y = y + 1;
    if !in_ring(x, y, &[11, 11, 11, 11, 10, 10, 9, 8, 7, 6, 5, 3]) {
        return Color32::TRANSPARENT;
    }
    if !in_ring(x, face_y, &[10, 10, 10, 10, 9, 9, 8, 8, 7, 5, 3]) {
        return if face_y == 11 && x.abs() <= 4 {
            PANEL
        } else {
            SHADOW
        };
    }
    let light = -x - 2 * face_y;
    if !in_ring(x, face_y, &[9, 9, 9, 9, 8, 8, 7, 6, 5, 3]) {
        return if active {
            CYAN
        } else if light > 9 {
            Color32::from_rgb(170, 180, 219)
        } else {
            Color32::from_rgb(112, 124, 170)
        };
    }
    if active && x * x + face_y * face_y <= 4 {
        return CYAN;
    }
    if !in_ring(x, face_y, &[8, 8, 8, 8, 7, 6, 5, 4, 3]) && light < 0 {
        return BG;
    }
    let glint = (x + 7).pow(2) + (face_y + 7).pow(2);
    match glint {
        0..=4 => INK,
        5..=12 => LIGHT,
        13..=25 => MID,
        26..=50 => Color32::from_rgb(64, 71, 116),
        51..=85 => Color32::from_rgb(52, 59, 101),
        _ if face_y < 1 => Color32::from_rgb(46, 52, 92),
        _ if face_y < 5 => Color32::from_rgb(40, 45, 81),
        _ => Color32::from_rgb(31, 33, 65),
    }
}

fn stick_sprite(cap: bool, lit: bool) -> ColorImage {
    let radius = if cap { 11 } else { 16 };
    let mut image = ColorImage::filled([2 * radius + 1; 2], Color32::TRANSPARENT);
    let color = if cap { cap_color } else { socket_color };
    for y in 0..image.height() {
        for x in 0..image.width() {
            image[(x, y)] = color(x as i32 - radius as i32, y as i32 - radius as i32, lit);
        }
    }
    image
}

#[test]
fn stick_feedback_keeps_the_same_outline_and_marks_both_parts() {
    for cap in [false, true] {
        let idle = stick_sprite(cap, false);
        let active = stick_sprite(cap, true);
        assert_eq!(idle.resolution(), active.resolution());
        assert!(!idle.pixels().contains(&CYAN));
        assert!(active.pixels().contains(&CYAN));
        assert!(
            idle.pixels()
                .iter()
                .zip(active.pixels())
                .all(|(a, b)| a.a() == b.a())
        );
        let center = idle.width() / 2;
        assert_eq!(active[(center, center)] == CYAN, cap);
    }
}

// Rasterize one continuous silhouette before shading. Shared tangents at
// the shoulder, heel and inner grip keep the pixel steps evenly spaced.
fn inside(x: i32, y: i32) -> bool {
    use eframe::egui::epaint::CubicBezierShape;
    static SPANS: std::sync::LazyLock<[(i32, i32); 144]> = std::sync::LazyLock::new(|| {
        let mut spans = [(0, -1); 144];
        // Each curve runs from top to bottom, crossing each scanline once.
        let mut trace = |inner: bool, points: [(f32, f32); 4]| {
            let curve = CubicBezierShape::from_points_stroke(
                points.map(|(x, y)| pos2(x, y)),
                false,
                Color32::TRANSPARENT,
                eframe::egui::Stroke::NONE,
            );
            for (row, span) in spans.iter_mut().enumerate() {
                let y = row as f32 + 0.5;
                if !(points[0].1..points[3].1).contains(&y) {
                    continue;
                }
                let (mut lo, mut hi) = (0., 1.);
                for _ in 0..14 {
                    let mid = (lo + hi) * 0.5;
                    if curve.sample(mid).y < y {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let edge = curve.sample(hi).x.round() as i32;
                if inner {
                    span.0 = edge;
                } else {
                    span.1 = edge - 1;
                }
            }
        };
        trace(false, [(0., 17.), (57., 17.), (78., 22.), (84., 40.)]);
        trace(false, [(84., 40.), (90., 58.), (98., 94.), (98., 114.)]);
        trace(false, [(98., 114.), (98., 128.), (89., 138.), (76., 138.)]);
        trace(true, [(39., 99.), (49., 99.), (53., 107.), (60., 124.)]);
        trace(true, [(60., 124.), (63.5, 132.5), (67., 138.), (76., 138.)]);
        spans
    });
    SPANS
        .get(y as usize)
        .is_some_and(|&(inner, outer)| (inner..=outer).contains(&x.abs()))
}

pub(super) fn rim(x: i32) -> i32 {
    static HEIGHT: std::sync::LazyLock<[i32; 100]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|i| (17..137).find(|&y| inside(i as i32, y)).unwrap_or(137))
    });
    HEIGHT[x as usize]
}

// The grips catch a broad strip of light near the shoulder, breaking into
// staggered clusters as the surface curves away from the light.
fn grip(x: i32, y: i32) -> Color32 {
    const DARK: Color32 = Color32::from_rgb(14, 12, 37);
    const BASE: Color32 = Color32::from_rgb(34, 35, 70);
    const SOFT: Color32 = Color32::from_rgb(46, 51, 92);
    const GLOSS: Color32 = Color32::from_rgb(104, 111, 165);
    let checker = (x / 2 + y / 2) % 2 == 0;
    let shade = if checker { 11 } else { 6 };
    if !inside(x - shade, y) || !inside(x, y + shade) {
        return DARK;
    }
    let ridge = 86 + (y - 72) / 4;
    if y < 86 || (y < 93 && checker) {
        return match ridge - x {
            ..=-2 => PANEL,
            -1..=3 => GLOSS,
            4..=6 => BUTTON,
            7..=11 => SOFT,
            _ => BASE,
        };
    }
    let distance = (x - 88).pow(2) * 4 + (y - 102).pow(2);
    match (checker, distance) {
        (true, 0..=180) => Color32::from_rgb(89, 97, 150),
        (true, 181..=360) => MID,
        (true, 361..=530) => BUTTON,
        (true, 531..=780) | (false, 0..=120) => SOFT,
        _ => BASE,
    }
}

fn shell_color(x: i32, y: i32) -> Color32 {
    const EDGE: Color32 = Color32::from_rgb(108, 118, 176);
    const DARK: Color32 = Color32::from_rgb(14, 12, 37);
    if !inside(x, y) {
        return if inside(x, y - 2) {
            SHADOW
        } else {
            Color32::TRANSPARENT
        };
    }
    let top = |n| !inside(x, y - n);
    let outer = |n| !inside(x + n, y);
    let underside = |n| !inside(x - n, y) || !inside(x, y + n);
    if top(2) || outer(2) || underside(2) {
        return INK;
    }
    // Thin dark line under the ivory outline separates the reflective rim.
    if underside(4) || outer(4) || top(4) {
        return DARK;
    }
    let seam = x + (y - 60) * 4 / 5;
    if y >= 60 && seam >= 83 {
        return match seam {
            83..=84 => DARK,
            85 => BUTTON,
            _ => grip(x, y),
        };
    }
    if top(5) || outer(5) {
        return if y < 36 { LIGHT } else { EDGE };
    }
    if top(7) || outer(7) {
        return if y < 34 { EDGE } else { MID };
    }
    if top(9) || outer(10) || (x < 10 && y < 28) {
        return if y < 34 { MID } else { BUTTON };
    }
    if y > 90 {
        Color32::from_rgb(30, 31, 61)
    } else if y > 65 {
        Color32::from_rgb(33, 34, 67)
    } else {
        Color32::from_rgb(36, 38, 73)
    }
}

fn sprite() -> ColorImage {
    let mut image = ColorImage::filled([200, 144], Color32::TRANSPARENT);
    for y in 17..144 {
        for x in 0..100 {
            let tone = shell_color(x, y);
            for col in [99 - x, 100 + x] {
                image[(col as usize, y as usize)] = tone;
            }
        }
    }
    image
}

#[test]
fn grip_curves_join_without_gaps_or_reversals() {
    let mut last = (0, 0);
    for y in 17..138 {
        let mut row = (0..100).filter(|&x| inside(x, y));
        let inner = row.next().expect("missing grip row");
        let outer = row.next_back().unwrap_or(inner);
        assert!(inner >= last.0 && inner <= last.1, "inner edge at {y}");
        if y <= 114 {
            assert!(outer >= last.1, "upper shell at {y}");
        } else {
            assert!(outer <= last.1, "rounded tip at {y}");
        }
        last = (inner, outer);
    }
}
