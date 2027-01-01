//! Each row is English, Traditional Chinese, Simplified Chinese, Japanese, Korean.
use super::Language;

pub(in crate::gui) fn translated(row: [&'static str; 5], lang: Language) -> &'static str {
    let index = match lang {
        Language::English => 0,
        Language::Traditional => 1,
        Language::Simplified => 2,
        Language::Japanese => 3,
        Language::Korean => 4,
    };
    if row[index].is_empty() {
        row[0]
    } else {
        row[index]
    }
}

macro_rules! messages {
    ($($(#[$attr:meta])* $id:ident => [$($text:literal),+ $(,)?]),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(in crate::gui) enum Msg { $($(#[$attr])* $id),+ }

        impl Msg {
            pub(in crate::gui) fn text(self, lang: crate::gui::i18n::Language) -> &'static str {
                let row = match self { $( $(#[$attr])* Self::$id => [$($text),+]),+ };
                crate::gui::i18n::catalog::translated(row, lang)
            }
        }

        #[test]
        fn complete_translations() {
            crate::gui::i18n::catalog::check(&[$( $(#[$attr])* [$($text),+]),+]);
        }
    };
}

#[test]
fn missing_translation_uses_english() {
    assert_eq!(
        translated(["Close", "", "", "", ""], Language::Japanese),
        "Close"
    );
}

#[cfg(test)]
pub(in crate::gui) fn check(rows: &[[&'static str; 5]]) {
    use super::{LanguagePreference, Locale};
    use Language::*;
    use eframe::egui;
    let ctx = egui::Context::default();
    let mut locale = Locale::default();
    for (i, lang) in [English, Traditional, Simplified, Japanese, Korean]
        .into_iter()
        .enumerate()
    {
        locale.preference = LanguagePreference::Manual(lang);
        locale.install(&ctx);
        let _ = crate::gui::test_frame(&ctx, Default::default(), |ui| {
            let ctx = ui.ctx();
            ctx.fonts_mut(|fonts| {
                for row in rows {
                    assert!(!row[i].trim().is_empty());
                    if locale.language() == lang {
                        assert!(
                            fonts.has_glyphs(&egui::FontId::proportional(15.), row[i]),
                            "{}",
                            row[i]
                        );
                    }
                }
            })
        });
    }
}
