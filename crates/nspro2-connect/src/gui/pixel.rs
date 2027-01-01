//! Presentation only. Both skins share the same widgets and input handling.
use super::{BG, BUTTON, CYAN, HOVER, Language, Notice, PANEL, PRIMARY, SELECTED, TEXT, egui};
use egui::{Color32, Context, Id, Mesh, Painter, Pos2, Rect, Shape, Ui, pos2, vec2};

pub(super) mod glyph;
mod shell;
pub(super) use shell::{shell, stick};

const INK: Color32 = Color32::from_rgb(249, 227, 172);
pub(super) const CREAM: Color32 = Color32::from_rgb(255, 241, 186);
pub(super) const BACKDROP: Color32 = Color32::from_rgb(22, 11, 38);
const SURFACE: Color32 = Color32::from_rgb(40, 45, 81);
const FACE: Color32 = Color32::from_rgb(54, 61, 102);
const AMBER: Color32 = Color32::from_rgb(255, 170, 43);

const SHADOW: Color32 = Color32::from_rgb(7, 2, 18);
const LIGHT: Color32 = Color32::from_rgb(136, 146, 194);
const MID: Color32 = Color32::from_rgb(82, 95, 141);

pub(super) fn enabled(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp(Id::unique("pixel_theme")).unwrap_or(true))
}

pub(super) fn typography(ctx: &Context, pixel: bool) {
    use egui::epaint::FontColorTransferFunction;
    ctx.global_style_mut(|style| {
        let v = &mut style.visuals;
        v.override_text_color = Some(if pixel { CREAM } else { TEXT });
        v.text_options.color_transfer_function = if pixel {
            FontColorTransferFunction::Gamma(0.26)
        } else {
            FontColorTransferFunction::DARK_MODE_DEFAULT
        };
    });
}

pub(super) fn toggle(ui: &mut Ui, lang: Language) {
    let mut checked = enabled(ui.ctx());
    if ui
        .checkbox(&mut checked, "8-bit")
        .on_hover_text(Notice::PixelTheme.text(lang))
        .changed()
    {
        ui.ctx()
            .data_mut(|d| d.insert_temp(Id::unique("pixel_theme"), checked));
        typography(ui.ctx(), checked);
        ui.ctx().request_repaint();
    }
}

// Decorate just the flat palette surfaces after layout. Leave text, focus rings,
// clipping, interaction, and the order of popup and modal layers to egui.
pub(super) fn finish(ctx: &Context) {
    if !enabled(ctx) {
        return;
    }
    let layers = ctx.memory(|m| m.layer_ids().collect::<Vec<_>>());
    ctx.graphics_mut(|graphics| {
        for layer in layers {
            let Some(list) = graphics.get_mut(layer) else {
                continue;
            };
            for i in 0..list.next_idx().0 {
                list.mutate_shape(egui::layers::ShapeIdx(i), |item| {
                    let Shape::Rect(surface) = &mut item.shape else {
                        return;
                    };
                    let r = surface.rect;
                    let fill = surface.fill;
                    let palette = [PANEL, BUTTON, HOVER, SELECTED, PRIMARY];
                    let Some(base_color) = palette
                        .into_iter()
                        .find(|color| *color == fill || color.gamma_multiply(0.5) == fill)
                    else {
                        return;
                    };
                    if r.width() < 10. || r.height() < 6. || surface.brush.is_some() {
                        return;
                    }
                    let stroke = surface.stroke;
                    let accent = match stroke.color {
                        CYAN if stroke.width > 0. => Some(CYAN),
                        TEXT if stroke.width > 0. && base_color == PRIMARY => Some(CREAM),
                        _ => None,
                    };
                    item.shape = Shape::mesh(frame(r, base_color, fill, accent));
                });
            }
        }
    });
}

// Nested stepped silhouettes keep the drop shadow and inset rim aligned
// with the original widget, including its disabled opacity.
fn frame(r: Rect, base: Color32, fill: Color32, accent: Option<Color32>) -> Mesh {
    let mut mesh = Mesh::default();
    let tint = |color: Color32| color.gamma_multiply(fill.a() as f32 / 255.);
    let dark = tint(SHADOW);
    let fill = tint(match base {
        PANEL => SURFACE,
        BUTTON => FACE,
        PRIMARY => AMBER,
        _ => base,
    });
    let (w, h) = (r.width(), r.height());
    if h < 12. && w > 50. {
        mesh.add_colored_rect(r, dark);
        for n in 0..10 {
            let start = r.min + vec2(n as f32 * w / 10., 0.);
            mesh.add_colored_rect(
                Rect::from_min_size(start, vec2(w / 10. - 2., h - 1.)),
                tint(MID),
            );
        }
        return mesh;
    }
    let (light, shade) = if base == PRIMARY {
        (
            Color32::from_rgb(255, 227, 133),
            Color32::from_rgb(191, 97, 29),
        )
    } else if base == SELECTED {
        (CYAN, PANEL)
    } else if base == PANEL {
        (MID, BG)
    } else {
        (LIGHT, PANEL)
    };
    let mut bevel = |rect: Rect, step: f32, color| {
        let step = step.min(rect.height() / 4.).min(rect.width() / 4.);
        for (cut, top, bottom) in [
            (2. * step, 0., step),
            (step, step, 2. * step),
            (0., 2. * step, rect.height() - 2. * step),
            (step, rect.height() - 2. * step, rect.height() - step),
            (2. * step, rect.height() - step, rect.height()),
        ] {
            let band = Rect::from_min_max(
                rect.min + vec2(cut, top),
                pos2(rect.right() - cut, rect.top() + bottom),
            );
            if band.is_positive() {
                mesh.add_colored_rect(band, color);
            }
        }
    };
    if h < 20. || w < 24. {
        bevel(r, 1., dark);
        bevel(r.shrink(1.5), 1., tint(accent.unwrap_or(light)));
        bevel(r.shrink(3.), 1., fill);
    } else {
        bevel(r.translate(vec2(0., 3.)), 2., dark);
        bevel(r, 2., dark);
        let face = r.shrink(1.5);
        bevel(face, 2., tint(accent.unwrap_or(shade)));
        bevel(
            face.translate(vec2(0., -1.5)).shrink2(vec2(0., 1.5)),
            2.,
            tint(accent.unwrap_or(light)),
        );
        bevel(face.shrink2(vec2(2., 3.)), 1.5, fill);
    }
    mesh
}

// Each row is a solid span. Integer device coordinates keep the edges crisp
// even at fractional Windows display scales.
fn tile(p: &Painter, mesh: &mut Mesh, rect: Rect, round: bool, color: Color32) {
    let rows: usize = if round { 19 } else { 9 };
    let size = rect.size();
    use egui::emath::GuiRounding;
    let snap = |point: Pos2| point.round_to_pixels(p.pixels_per_point());
    for y in 0..rows {
        let depth = y.min(rows - 1 - y);
        let indent = if round {
            [6., 4., 3., 2., 1., 1., 0., 0., 0., 0.][depth] * size.x / 19.
        } else {
            [2., 1., 0., 0., 0.][depth] * size.y.min(size.x) / 9.
        };
        let at = |row| rect.top() + size.y * row as f32 / rows as f32;
        let span = Rect::from_min_max(
            snap(pos2(rect.left() + indent, at(y))),
            snap(pos2(rect.right() - indent, at(y + 1))),
        );
        if span.is_positive() {
            mesh.add_colored_rect(span, color);
        }
    }
}

// Follow the shell's pixel grid. The shell itself supplies the lower outline.
fn shoulder(mesh: &mut Mesh, center: Pos2, side: f32, scale: f32, fill: Color32, outline: Color32) {
    let point =
        |x: i32, y: i32| center + vec2(side * (x * 3 - 166) as f32, (y * 3 - 54) as f32) * scale;
    let height = |x| -> i32 {
        match x {
            36 => 15,
            37 => 14,
            38 => 13,
            39..=56 => 12,
            57..=60 => 13,
            61..=63 => 14,
            64..=66 => 15,
            67..=68 => 16,
            69..=70 => 17,
            71 => 18,
            72 => 19,
            73 => 20,
            74 => 22,
            _ => 24,
        }
    };
    for x in 36..76 {
        let top = height(x);
        let bottom = shell::rim(x);
        let edge = top.max(height(x - 1)).max(height(x + 1)) + 1;
        let mut band = |a, b, color| {
            if a < b {
                mesh.add_colored_rect(Rect::from_two_pos(point(x, a), point(x + 1, b)), color);
            }
        };
        band(top, bottom, outline);
        if x == 36 || x == 75 || fill == CYAN {
            continue;
        }
        band(edge, bottom, fill);
        if x >= 59 {
            band(
                edge,
                (edge + 1).min(bottom),
                if x <= 68 { LIGHT } else { MID },
            );
            band(edge + 1, (edge + 3).min(bottom), BUTTON);
        }
        band(bottom - 1, bottom, SHADOW);
    }
}

pub(super) fn key(
    p: &Painter,
    area: Rect,
    index: usize,
    label: &str,
    scale: f32,
    colors: (Color32, Color32, Color32),
) {
    let (fill, outline, text) = colors;
    let fill = if fill == BG { BACKDROP } else { fill };
    let cream = |color| if color == TEXT { INK } else { color };
    let (outline, text) = (cream(outline), cream(text));
    let round = matches!(index, 0..=3 | 6 | 14 | 17 | 20);
    let mut mesh = Mesh::default();
    let down = fill == CYAN;
    let offset = if down { 0. } else { 4. * scale };
    if index == nspro2_core::controller::CAPTURE {
        // The Capture key has a square bezel and a separate solid dot.
        mesh.add_colored_rect(area.expand(3. * scale).translate(vec2(0., offset)), SHADOW);
        mesh.add_colored_rect(area.expand(scale), outline);
        mesh.add_colored_rect(area.shrink(2.5 * scale), fill);
        tile(p, &mut mesh, area.shrink(6. * scale), true, text);
        p.add(mesh);
        return;
    } else if matches!(index, 8..=11) {
        if index == 8 {
            let center = area.center() - vec2(0., 28.) * scale;
            for (extra, color) in [(3., SHADOW), (0., INK), (-3., BG)] {
                for size in [vec2(86., 30.), vec2(30., 86.)] {
                    mesh.add_colored_rect(
                        Rect::from_center_size(center, size * scale).expand(extra * scale),
                        color,
                    );
                }
            }
        }
        if outline == CYAN {
            mesh.add_colored_rect(area, outline);
            mesh.add_colored_rect(area.shrink(2.5 * scale), fill);
        }
    } else if matches!(index, 4 | 12) {
        shoulder(
            &mut mesh,
            area.center(),
            if index == 4 { 1. } else { -1. },
            scale,
            fill,
            outline,
        );
    } else {
        tile(
            p,
            &mut mesh,
            area.expand(3. * scale).translate(vec2(0., offset)),
            round,
            SHADOW,
        );
        tile(p, &mut mesh, area.expand(scale), round, outline);
        tile(p, &mut mesh, area.shrink(2.5 * scale), round, fill);
    }
    p.add(mesh);
    let height = match index {
        0..=3 => 21.,
        4 | 7 | 12 | 15 => 13.,
        8..=11 => 18.,
        6 | 14 => 18.,
        _ => 16.,
    };
    let center = if matches!(index, 4 | 12) {
        area.center() - vec2(0., 4. * scale)
    } else {
        area.center()
    };
    glyph::draw(p, center, label, height * scale, text);
}
