use super::{Ui, egui};
use std::sync::LazyLock;

#[cfg(feature = "offline-bundle")]
pub(super) const EMBEDDED: &str = crate::offline::NOTICES;
#[cfg(not(feature = "offline-bundle"))]
pub(super) const EMBEDDED: &str = include_str!(concat!(env!("OUT_DIR"), "/standard-notices.txt"));

pub(super) fn show(ui: &mut Ui) {
    static DISPLAY: LazyLock<String> = LazyLock::new(|| notice_text(EMBEDDED));
    static LINES: LazyLock<Vec<&str>> = LazyLock::new(|| notice_lines(&DISPLAY));

    // Lay out only the visible rows of the multi-MB notice.
    egui::ScrollArea::both()
        .id_salt("notices")
        .auto_shrink([false, false])
        .show_rows(ui, 19., LINES.len(), |ui, range| {
            for &line in &LINES[range] {
                ui.add_sized(
                    [ui.available_width().max(620.), 19.],
                    egui::Label::new(egui::RichText::new(line).monospace().size(13.))
                        .extend()
                        .halign(egui::Align::Min),
                );
            }
        });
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

fn notice_lines(text: &str) -> Vec<&str> {
    let mut rows = Vec::new();
    for mut line in text.lines() {
        // Keep UTF-8 intact and bound the width even for unbroken URLs.
        while line.len() > 72 {
            let end = line.floor_char_boundary(72);
            let split = line[..end]
                .rfind(' ')
                .map(|i| i + 1)
                .filter(|&i| i >= 36)
                .unwrap_or(end);
            let (head, rest) = line.split_at(split);
            rows.push(head);
            line = rest;
        }
        rows.push(line);
    }
    rows
}

#[test]
fn notice_rows_keep_utf8_and_empty_lines() {
    let long = format!("{}授權", "a".repeat(71));
    let input = format!("first\r\n\r\n{long}\nlast");
    let rows = notice_lines(&input);
    assert_eq!(&rows[..2], ["first", ""]);
    assert_eq!(rows[2..4].concat(), long);
    assert_eq!(rows.last(), Some(&"last"));
    assert!(rows.iter().all(|row| row.len() <= 72));
}
