use super::{Language, Ui, egui};
use egui::{Color32, FontId, Vec2, epaint::Galley, scroll_area::ScrollBarVisibility};
use std::sync::{Arc, LazyLock};

#[cfg(feature = "offline-bundle")]
pub(super) const EMBEDDED: &str = crate::offline::NOTICES;
#[cfg(not(feature = "offline-bundle"))]
pub(super) const EMBEDDED: &str = include_str!(concat!(env!("OUT_DIR"), "/standard-notices.txt"));

messages! {
    Project => ["NSPro2 Connect","NSPro2 Connect","NSPro2 Connect","NSPro2 Connect","NSPro2 Connect"],
    Dependencies => ["Dependencies","第三方相依套件","第三方依赖项","サードパーティ依存関係","타사 종속성"],
    Rust => ["Rust standard library","Rust 標準函式庫","Rust 标准库","Rust 標準ライブラリ","Rust 표준 라이브러리"],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Section {
    Project,
    Dependencies,
    Rust,
}

impl Section {
    fn title(self, lang: Language) -> &'static str {
        match self {
            Self::Project => Msg::Project,
            Self::Dependencies => Msg::Dependencies,
            Self::Rust => Msg::Rust,
        }
        .text(lang)
    }
}

fn section_starts(lines: &[&str]) -> Vec<(Section, usize)> {
    let mut starts = vec![(Section::Project, 0)];
    let rust = lines.iter().position(|line| {
        *line == "===== Rust standard library (upstream HTML notices as plain text) ====="
    });
    let dependencies = lines[..rust.unwrap_or(lines.len())]
        .iter()
        .position(|line| {
            *line == "===== Third-party notices ====="
            // The private notice begins its inventory with the first package heading.
            || (line.starts_with("===== ") && line.ends_with(" | evidence reviewed: yes ====="))
        });
    if let Some(start) = dependencies {
        if start == 0 {
            starts.clear();
        }
        starts.push((Section::Dependencies, start));
    }
    if let Some(start) = rust {
        if start == 0 {
            starts.clear();
        }
        starts.push((Section::Rust, start));
    }
    starts
}

pub(super) fn show(ui: &mut Ui, lang: Language) {
    static DISPLAY: LazyLock<String> = LazyLock::new(|| notice_text(EMBEDDED));
    static LINES: LazyLock<Vec<&str>> = LazyLock::new(|| DISPLAY.lines().collect());
    static SECTIONS: LazyLock<Vec<(Section, usize)>> = LazyLock::new(|| section_starts(&LINES));

    let id = ui.make_persistent_id("notice-section");
    let mut active = ui.ctx().data(|data| data.get_temp(id)).unwrap_or(0);
    if SECTIONS.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            for (index, (section, _)) in SECTIONS.iter().enumerate() {
                ui.selectable_value(&mut active, index, section.title(lang));
            }
        });
        ui.separator();
        ui.ctx().data_mut(|data| data.insert_temp(id, active));
    }
    let (section, start) = SECTIONS[active];
    let end = SECTIONS
        .get(active + 1)
        .map_or(LINES.len(), |(_, start)| *start);
    show_lines(ui, lang, section, &LINES[start..end]);
}

fn show_lines(ui: &mut Ui, lang: Language, section: Section, lines: &[&str]) {
    // Reserve a permanent gutter so a scrollbar appearing cannot change the wrapping.
    let scroll = &mut ui.spacing_mut().scroll;
    scroll.floating = false;
    scroll.floating_allocated_width = scroll.allocated_width();
    scroll.floating = true;
    // A restored offset can exceed the previous frame's scroll bounds during reflow.
    scroll.kinetic.rubber_band = false;
    let gutter = scroll.allocated_width();
    let pixels_per_point = ui.ctx().pixels_per_point();
    let outer = ui.available_rect_before_wrap();
    let width = (((outer.width() - gutter) * pixels_per_point).floor() / pixels_per_point).max(1.);
    let id = ui.make_persistent_id("notice-layout");
    let bookmark = id.with(section);
    let (previous, saved) = ui.ctx().data(|data| {
        let previous = data
            .get_temp::<View>(id)
            .filter(|view| view.section == section);
        let saved = data.get_temp::<Position>(bookmark);
        (previous, saved)
    });
    let (layout, reflow) = ui.fonts_mut(|fonts| {
        if let Some(view) = &previous
            && view.layout.width == width
            && view.layout.pixels_per_point == pixels_per_point
            && view.layout.lang == lang
            && &view.layout.fonts == fonts.definitions()
        {
            return (Arc::clone(&view.layout), false);
        }
        (
            Arc::new(Layout::measure(fonts, width, pixels_per_point, lang, lines)),
            true,
        )
    });

    let mut area = egui::ScrollArea::vertical()
        .id_salt(("notices", section))
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
        .auto_shrink([false, false]);
    let max_offset = (layout.height() - outer.height()).max(0.);
    let restored = saved
        .filter(|_| {
            reflow
                || previous
                    .as_ref()
                    .is_some_and(|view| view.max_offset != max_offset)
        })
        .map(|position| layout.offset(position, max_offset));
    if let Some(offset) = restored {
        area = area.vertical_scroll_offset(offset);
    }
    let output = area.show_viewport(ui, |ui, viewport| {
        ui.set_min_size(Vec2::new(width, layout.height()));
        let origin = ui.min_rect().min;
        ui.shrink_clip_rect(egui::Rect::from_min_max(
            egui::pos2(outer.left(), outer.top()),
            egui::pos2(outer.left() + width, outer.bottom()),
        ));
        let first = layout
            .line_tops
            .partition_point(|&y| y <= viewport.min.y)
            .saturating_sub(1);
        let last = layout
            .line_tops
            .partition_point(|&y| y < viewport.max.y)
            .min(lines.len());
        for line in first..last {
            let galley = ui.fonts_mut(|fonts| wrap(fonts, lines[line], width));
            let pos = origin + Vec2::new(0., layout.line_tops[line]);
            ui.new_child(
                egui::UiBuilder::new()
                    .scope_id(bookmark.with(line))
                    .max_rect(egui::Rect::from_min_size(pos, galley.size()))
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            )
            .add(egui::Label::new(galley));
        }
    });

    let offset = output.state.clamped_offset().y;
    let unchanged = restored
        .or_else(|| previous.as_ref().map(|view| view.offset))
        .is_some_and(|expected| (offset - expected).abs() < 0.01);
    let position = saved
        .filter(|_| unchanged)
        .unwrap_or_else(|| layout.position(offset, max_offset));
    ui.ctx().data_mut(|data| {
        data.insert_temp(bookmark, position);
        data.insert_temp(
            id,
            View {
                section,
                layout,
                offset,
                max_offset,
            },
        );
    });
}
#[derive(Clone)]
struct View {
    layout: Arc<Layout>,
    section: Section,
    offset: f32,
    max_offset: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Position {
    Text {
        line: usize,
        character: usize,
        fraction: f32,
    },
    End,
}

struct Row {
    line: usize,
    character: usize,
    top: f32,
}

struct Layout {
    width: f32,
    pixels_per_point: f32,
    lang: Language,
    fonts: egui::FontDefinitions,
    line_tops: Vec<f32>,
    rows: Vec<Row>,
}

impl Layout {
    fn measure(
        fonts: &mut egui::epaint::text::FontsView<'_>,
        width: f32,
        pixels_per_point: f32,
        lang: Language,
        lines: &[&str],
    ) -> Self {
        let mut line_tops = Vec::with_capacity(lines.len() + 1);
        let mut rows = Vec::new();
        let mut top = 0.;
        let min_height = fonts.row_height(&notice_font());
        for (line, text) in lines.iter().enumerate() {
            line_tops.push(top);
            let galley = wrap(fonts, text, width);
            let mut character = 0;
            if galley.rows.is_empty() {
                rows.push(Row {
                    line,
                    character,
                    top,
                });
            }
            for row in &galley.rows {
                rows.push(Row {
                    line,
                    character,
                    top: top + row.pos.y,
                });
                character += row.glyphs.len();
            }
            top += galley.size().y.max(min_height);
        }
        line_tops.push(top);
        Self {
            width,
            pixels_per_point,
            lang,
            fonts: fonts.definitions().clone(),
            line_tops,
            rows,
        }
    }

    fn height(&self) -> f32 {
        *self.line_tops.last().unwrap()
    }

    fn next_top(&self, index: usize) -> f32 {
        self.rows
            .get(index + 1)
            .map_or(self.height(), |row| row.top)
    }

    fn position(&self, offset: f32, max_offset: f32) -> Position {
        if max_offset > 0. && offset >= max_offset {
            return Position::End;
        }
        let index = self
            .rows
            .partition_point(|row| row.top <= offset)
            .saturating_sub(1);
        if let Some(row) = self.rows.get(index) {
            return Position::Text {
                line: row.line,
                character: row.character,
                fraction: (offset - row.top) / (self.next_top(index) - row.top),
            };
        }
        Position::Text {
            line: 0,
            character: 0,
            fraction: 0.,
        }
    }

    fn offset(&self, position: Position, max_offset: f32) -> f32 {
        let Position::Text {
            line,
            character,
            fraction,
        } = position
        else {
            return max_offset;
        };
        let index = self
            .rows
            .partition_point(|row| (row.line, row.character) <= (line, character));
        let index = index.saturating_sub(1);
        self.rows.get(index).map_or(0., |row| {
            (row.top + fraction * (self.next_top(index) - row.top)).clamp(0., max_offset)
        })
    }
}

fn notice_font() -> FontId {
    FontId::monospace(13.)
}

fn wrap(fonts: &mut egui::epaint::text::FontsView<'_>, line: &str, width: f32) -> Arc<Galley> {
    fonts.layout(line.to_owned(), notice_font(), Color32::PLACEHOLDER, width)
}

// Only the pinned Rust appendix is HTML. Keep plain-text licenses (including
// angle brackets) and the packaged notice bytes intact.
fn notice_text(raw: &str) -> String {
    let Some((prefix, html)) = raw.split_once("<!DOCTYPE html>") else {
        return raw.to_owned();
    };
    let Some((body, suffix)) = html
        .split_once("<body>")
        .and_then(|(_, rest)| rest.split_once("</html>"))
    else {
        return raw.to_owned();
    };
    let mut text = prefix.to_owned();
    let mut pre = false;
    for line in body.lines() {
        match line.trim() {
            "<pre>" => {
                pre = true;
                continue;
            }
            "</pre>" => {
                pre = false;
                text.push('\n');
                continue;
            }
            _ => {}
        }
        if pre {
            text.push_str(line);
        } else {
            let mut rest = line.trim();
            let mut visible = String::new();
            let mut link = None;
            while let Some((before, tag)) = rest.split_once('<') {
                visible.push_str(before);
                let Some((tag, after)) = tag.split_once('>') else {
                    break;
                };
                if let Some(url) = tag
                    .strip_prefix("a href=\"")
                    .and_then(|s| s.strip_suffix('"'))
                {
                    link = Some(url);
                } else if tag == "/a"
                    && let Some(url) = link.take()
                    && !url.starts_with('#')
                    && url != before
                {
                    visible.push_str(&format!(" ({url})"));
                }
                rest = after;
            }
            visible.push_str(rest);
            let visible = visible.trim().trim_start_matches("📦 ");
            if visible.is_empty() {
                continue;
            }
            if line.trim_start().starts_with("<h") {
                text.push('\n');
            }
            text.push_str(visible);
        }
        text.push('\n');
    }
    let appendix = text.split_off(prefix.len());
    text.push_str(
        &appendix
            .replace("&#34;", "\"")
            .replace("&#39;", "'")
            .replace("&#60;", "<")
            .replace("&#62;", ">"),
    );
    text.push_str(suffix);
    text
}

#[cfg(feature = "offline-bundle")]
#[test]
fn bundled_notices_preserve_license_text_and_links() {
    let text = notice_text(EMBEDDED);
    assert!(text.starts_with(EMBEDDED.split_once("<!DOCTYPE html>").unwrap().0));
    assert!(
        text.contains("Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0)")
    );
    assert!(text.contains("aho-corasick-1.1.4"));
    for marker in [
        "<html>",
        "<pre>",
        "<summary>",
        "<a href=",
        "&#34;",
        "&#39;",
        "&#60;",
        "&#62;",
        "📦",
        "�",
    ] {
        assert!(!text.contains(marker), "{marker}");
    }
}

#[test]
fn notice_keeps_plain_text_and_formats_the_rust_appendix() {
    let notice = "Contact <license@example.org>\n<!DOCTYPE html>\n<html><body>\n\
                  <h2>Rust notices</h2>\n\
                  <a href=\"https://example.org/license\">License</a>\n\
                  <pre>\nCopyright &#60;example&#62;\n</pre>\n</body></html>\n";
    let rendered = notice_text(notice);
    assert!(rendered.starts_with("Contact <license@example.org>\n"));
    assert!(rendered.contains("License (https://example.org/license)"));
    assert!(rendered.contains("Copyright <example>"));
    assert!(!rendered.contains("<h2>"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::test_frame;

    #[test]
    fn finds_the_standard_and_private_sections_without_skipping_any_lines() {
        let rust = "===== Rust standard library (upstream HTML notices as plain text) =====";
        for dependencies in [
            "===== Third-party notices =====",
            "===== crate v1.0.0 | MIT | evidence reviewed: yes =====",
        ] {
            let lines = [
                "NSPro2 Connect",
                "",
                dependencies,
                "License",
                rust,
                "Rust notice",
            ];
            assert_eq!(
                section_starts(&lines),
                [
                    (Section::Project, 0),
                    (Section::Dependencies, 2),
                    (Section::Rust, 4),
                ]
            );
        }
        assert_eq!(
            section_starts(&["Unsectioned notice"]),
            [(Section::Project, 0)]
        );
    }

    #[test]
    fn wraps_words_and_long_tokens_preserving_original_characters() {
        let ctx = egui::Context::default();
        test_frame(&ctx, Default::default(), |ui| {
            ui.fonts_mut(|fonts| {
                let line = "    first second third fourth";
                let narrow = wrap(fonts, line, 105.);
                assert_eq!(narrow.rows[0].text(), "    first ");
                assert_eq!(wrap(fonts, line, 400.).rows.len(), 1);
                for text in [
                    format!("https://example.org/{}", "abcdef1234567890".repeat(12)),
                    "說明授權ありがと한국어".repeat(14),
                ] {
                    let galley = wrap(fonts, &text, 105.);
                    assert!(galley.rows.len() > 2);
                    assert_eq!(
                        galley.rows.iter().map(|row| row.text()).collect::<String>(),
                        text
                    );
                    assert!(galley.rows.iter().all(|row| row.size.x <= 106.));
                }
                let layout =
                    Layout::measure(fonts, 105., 1., Language::English, &[line, "", "last"]);
                assert!(layout.line_tops[1] < layout.line_tops[2]);
                let Position::Text {
                    line, character, ..
                } = layout.position(layout.line_tops[1], layout.height())
                else {
                    panic!()
                };
                assert_eq!((line, character), (1, 0));
            });
        });
    }

    #[test]
    fn scrollbar_reflows_at_each_scale_and_keeps_the_document_position() {
        let ctx = egui::Context::default();
        let line = format!("    https://example.org/{}", "abc012".repeat(76));
        let mut lines = vec![line.as_str(); 200];
        lines.push("Last line of notices");
        let frame = |width, scale, section, events| {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, 560.),
                )),
                events,
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let mut view = None;
            let output = test_frame(&ctx, input, |ui| {
                let mut content = ui.max_rect();
                content.min.x += 254.;
                ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
                    let id = ui.make_persistent_id("notice-layout");
                    show_lines(ui, Language::English, section, &lines);
                    view = ui.ctx().data(|data| {
                        Some((
                            data.get_temp::<View>(id)?,
                            data.get_temp::<Position>(id.with(section))?,
                        ))
                    });
                });
            });
            (view.unwrap(), output)
        };
        let wheel = |y| {
            vec![
                egui::Event::PointerMoved(egui::pos2(320., 100.)),
                egui::Event::MouseWheel {
                    source: egui::MouseWheelSource::Wheel,
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(0., y),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        let page = Section::Dependencies;
        let ((first, _), _) = frame(740., 1., page, vec![]);
        let ((same, _), _) = frame(740., 1., page, vec![]);
        assert!(Arc::ptr_eq(&first.layout, &same.layout));
        frame(740., 1., page, wheel(-268.));
        for _ in 0..40 {
            frame(740., 1., page, vec![]);
        }
        let ((scrolled, original), _) = frame(740., 1., page, vec![]);
        assert!(scrolled.offset > 0.);
        let ((other, _), _) = frame(740., 1., Section::Rust, vec![]);
        assert_eq!(other.offset, 0.);
        assert!(!Arc::ptr_eq(&scrolled.layout, &other.layout));
        let ((returned, position), _) = frame(740., 1., page, vec![]);
        assert_eq!(position, original);
        assert_eq!(returned.offset, scrolled.offset);
        for (width, scale) in [(1080., 1.), (740., 1.25), (1080., 1.5), (740., 2.)] {
            let ((view, position), _) = frame(width, scale, page, vec![]);
            assert_eq!(view.layout.pixels_per_point, scale);
            assert_eq!(position, original);
            assert!((view.offset - view.layout.offset(original, view.max_offset)).abs() < 0.01);
        }
        frame(740., 2., page, wheel(-100000.));
        for _ in 0..40 {
            frame(740., 2., page, vec![]);
        }
        for (width, dpi) in [(1080., 1.25), (740., 1.), (740., 1.), (1080., 2.)] {
            let ((at_end, position), output) = frame(width, dpi, page, vec![]);
            assert_eq!(position, Position::End);
            assert_eq!(at_end.offset, at_end.max_offset);
            assert!(output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == "Last line of notices")
            }));
        }
    }
}
