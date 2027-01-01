//! Windows display language and GUI preferences.
#[macro_use]
pub(super) mod catalog;
use eframe::egui;
use std::{path::PathBuf, sync::OnceLock};
use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Language {
    Traditional,
    Simplified,
    Japanese,
    Korean,
    English,
}

impl Language {
    fn from_tag(tag: &str) -> Self {
        let tag = tag.to_ascii_lowercase();
        let mut parts = tag.split('-');
        match parts.next() {
            Some("zh") => match parts.next() {
                Some("hant" | "tw" | "hk" | "mo") => Self::Traditional,
                Some("hans" | "cn" | "sg") => Self::Simplified,
                _ => Self::English,
            },
            Some("ja") => Self::Japanese,
            Some("ko") => Self::Korean,
            _ => Self::English,
        }
    }
}

fn display_language() -> Option<String> {
    let mut count = 0;
    let mut len = 0;
    // SAFETY: the null buffer and zero input length request the required
    // number of UTF-16 units. Both output pointers are writable.
    if unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            std::ptr::null_mut(),
            &mut len,
        )
    } == 0
        || len == 0
    {
        return None;
    }
    let mut tags = vec![0; len as usize];
    // SAFETY: tags owns len writable units for this synchronous call. If
    // preferences changed and the buffer is now too small, discard it.
    if unsafe {
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, tags.as_mut_ptr(), &mut len)
    } == 0
        || count == 0
    {
        return None;
    }
    let end = tags.iter().position(|&c| c == 0)?;
    String::from_utf16(&tags[..end]).ok()
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum LanguagePreference {
    #[default]
    System,
    Manual(Language),
}

impl LanguagePreference {
    fn resolve(self, system: Language) -> Language {
        match self {
            Self::System => system,
            Self::Manual(language) => language,
        }
    }
}

// All four native names appear together on the language page. Share the font bytes
// across language switches and put the active face first for shared Han glyphs.
struct Face {
    language: Language,
    name: &'static str,
    bytes: Vec<u8>,
}

fn windows_fonts() -> PathBuf {
    PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into())).join("Fonts")
}

fn font_definitions(ordered: impl IntoIterator<Item = &'static Face>) -> egui::FontDefinitions {
    static SYMBOLS: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    let symbols = SYMBOLS.get_or_init(|| std::fs::read(windows_fonts().join("seguisym.ttf")).ok());
    let mut fonts = egui::FontDefinitions::default();
    // Keep symbols available even when no East Asian language pack is installed.
    let faces = ordered
        .into_iter()
        .map(|face| (face.name, &face.bytes))
        .chain(symbols.as_ref().map(|bytes| ("Segoe UI Symbol", bytes)));
    for (name, bytes) in faces {
        let data = egui::FontData::from_static(bytes);
        fonts.font_data.insert(name.into(), data.into());
        for family in fonts.families.values_mut() {
            family.push(name.into());
        }
    }
    fonts
}

fn faces() -> &'static [Face] {
    static FACES: OnceLock<Vec<Face>> = OnceLock::new();
    FACES.get_or_init(|| {
        let dir = windows_fonts();
        [
            (
                Language::Traditional,
                "繁體中文",
                ["msjh.ttc", "mingliu.ttc"],
            ),
            (Language::Simplified, "简体中文", ["msyh.ttc", "simsun.ttc"]),
            (
                Language::Japanese,
                "日本語",
                ["YuGothM.ttc", "msgothic.ttc"],
            ),
            (Language::Korean, "한국어", ["malgun.ttf", "gulim.ttc"]),
        ]
        .into_iter()
        .filter_map(|(language, name, files)| {
            let bytes = files
                .iter()
                .find_map(|file| std::fs::read(dir.join(file)).ok())?;
            Some(Face {
                language,
                name,
                bytes,
            })
        })
        .collect()
    })
}

fn name(language: Language) -> Option<&'static str> {
    if language == Language::English {
        Some("English")
    } else {
        faces()
            .iter()
            .find(|face| face.language == language)
            .map(|face| face.name)
    }
}

pub(super) struct Locale {
    system: Language,
    pub(super) preference: LanguagePreference,
}

impl Default for Locale {
    fn default() -> Self {
        Self {
            system: Language::from_tag(&display_language().unwrap_or_default()),
            preference: LanguagePreference::System,
        }
    }
}

impl Locale {
    pub(super) fn language(&self) -> Language {
        let requested = self.preference.resolve(self.system);
        if name(requested).is_some() {
            requested
        } else {
            Language::English
        }
    }

    pub(super) fn install(&self, ctx: &egui::Context) {
        let mut ordered: Vec<_> = faces().iter().collect();
        ordered.sort_by_key(|face| face.language != self.language());
        ctx.set_fonts(font_definitions(ordered));
    }

    pub(super) fn radios(&mut self, ui: &mut egui::Ui, follow_system: &str) {
        use LanguagePreference::{Manual, System};
        let before = self.language();
        ui.radio_value(&mut self.preference, System, follow_system);
        for (language, fallback) in [
            (Language::Traditional, "Chinese (TW)"),
            (Language::Simplified, "Chinese (CN)"),
            (Language::Japanese, "Japanese"),
            (Language::Korean, "Korean"),
            (Language::English, "English"),
        ] {
            let native = name(language);
            ui.add_enabled_ui(native.is_some(), |ui| {
                ui.radio_value(
                    &mut self.preference,
                    Manual(language),
                    native.unwrap_or(fallback),
                );
            });
        }
        if before != self.language() {
            self.install(ui.ctx());
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Language::*;

    #[test]
    fn matches_display_tags_with_script_before_region() {
        for (tag, expected) in [
            ("zh-TW", Traditional),
            ("zh-HK", Traditional),
            ("zh-MO", Traditional),
            ("zh-Hant", Traditional),
            ("ZH-hAnT-cn", Traditional),
            ("zh-CN", Simplified),
            ("zh-SG", Simplified),
            ("zh-Hans", Simplified),
            ("zh-Hans-TW", Simplified),
            ("ja-JP", Japanese),
            ("ko", Korean),
            ("en-GB", English),
            ("fr-FR", English),
            ("zh", English),
            ("", English),
        ] {
            assert_eq!(Language::from_tag(tag), expected, "{tag}");
        }
    }

    #[test]
    fn manual_choice_overrides_system_until_reset() {
        assert_eq!(LanguagePreference::default().resolve(Korean), Korean);
        assert_eq!(LanguagePreference::Manual(English).resolve(Korean), English);
        assert_eq!(LanguagePreference::System.resolve(Korean), Korean);
    }

    #[test]
    fn pad_symbols_render_without_language_packs() {
        let ctx = egui::Context::default();
        ctx.set_fonts(font_definitions([]));
        let _ = crate::gui::test_frame(&ctx, Default::default(), |ui| {
            ui.fonts_mut(|fonts| {
                for ch in "▼▶◀▲−●".chars() {
                    assert!(
                        fonts.has_glyph(&egui::FontId::proportional(13.), ch),
                        "{ch}"
                    );
                }
            });
        });
    }
    #[test]
    fn cjk_and_latin_glyphs_align() {
        for (language, sample) in [
            (Japanese, "A語ト"),
            (Traditional, "A語中"),
            (Simplified, "A语中"),
            (Korean, "A한글"),
        ] {
            if name(language).is_none() {
                continue;
            }
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let ctx = egui::Context::default();
                ctx.set_pixels_per_point(scale);
                Locale {
                    system: language,
                    preference: LanguagePreference::System,
                }
                .install(&ctx);
                let _ = crate::gui::test_frame(&ctx, Default::default(), |ui| {
                    let ctx = ui.ctx();
                    ctx.fonts_mut(|fonts| {
                        let galley = fonts.layout_no_wrap(
                            sample.into(),
                            egui::FontId::proportional(15.),
                            egui::Color32::WHITE,
                        );
                        let row = &galley.rows[0];
                        let center = |index: usize| {
                            let i = row.glyphs[index].first_vertex as usize;
                            let vertices = &row.visuals.mesh.vertices;
                            (vertices[i].pos.y + vertices[i + 2].pos.y) / 2.
                        };
                        for index in [1, 2] {
                            let delta = (center(0) - center(index)).abs();
                            assert!(
                                delta <= 1.5,
                                "{language:?} glyph {} at {scale}x differs by {delta} pt",
                                row.glyphs[index].chr
                            );
                        }
                    });
                });
            }
        }
    }

    #[test]
    fn available_menu_names_render_with_installed_fonts() {
        let ctx = egui::Context::default();
        let mut locale = Locale::default();
        for language in [Traditional, Simplified, Japanese, Korean, English] {
            locale.preference = LanguagePreference::Manual(language);
            let Some(native) = name(language) else {
                assert_eq!(locale.language(), English);
                continue;
            };
            assert_eq!(locale.language(), language);
            locale.install(&ctx);
            let _ = crate::gui::test_frame(&ctx, Default::default(), |ui| {
                let ctx = ui.ctx();
                ctx.fonts_mut(|fonts| {
                    assert!(fonts.has_glyphs(&egui::FontId::proportional(15.), native));
                });
            });
        }
    }
}
