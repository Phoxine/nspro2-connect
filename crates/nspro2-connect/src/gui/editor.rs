use super::*;
mod messages;
pub(super) use messages::Msg;
use nspro2_core::controller::{CAPTURE, KEYS, Mapping, XBOX};

pub(super) const CATEGORIES: [(Msg, &[usize]); 5] = [
    (Msg::Basic, &[1, 0, 3, 2, 6, 14]),
    (Msg::Dpad, &[11, 8, 10, 9]),
    (Msg::Shoulders, &[12, 4, 13, 5]),
    (Msg::Sticks, &[15, 7]),
    (Msg::Extras, &[16, 17, 18, 19, 20]),
];

fn target_text(mapping: Mapping, lang: Language) -> String {
    match mapping {
        Mapping::Xbox(key) => format!("Xbox {key}"),
        Mapping::Key(key) => format!("{} {key}", Msg::Keyboard.text(lang)),
        Mapping::Tap(key) => format!("{} {key}{}", Msg::Tap.text(lang), Msg::Once.text(lang)),
        Mapping::Off => Msg::Off.text(lang).into(),
    }
}

pub(super) fn output(config: &Config, i: usize, lang: Language) -> String {
    if config.custom(i).is_none() && config.mapping(i) == Mapping::Off {
        Msg::Unassigned.text(lang).into()
    } else {
        target_text(config.mapping(i), lang)
    }
}

impl Preview {
    pub(super) fn back(&mut self) {
        if self.draft != self.active {
            self.confirm_back = true;
        } else {
            self.settings = false;
        }
    }

    pub(super) fn discard(&mut self) {
        self.draft = self.active.clone();
        self.confirm_back = false;
    }

    pub(super) fn apply(&mut self, leave: bool) {
        self.confirm_back = false;
        match self.connection.apply(self.draft.clone()) {
            Ok(()) => {
                self.leave_after_apply = leave;
                self.finish_apply();
            }
            Err(error) => {
                self.persistence.record(log::Event::Apply);
                self.error = Some((Notice::MappingError, error));
            }
        }
    }

    pub(super) fn finish_apply(&mut self) {
        if let Some(result) = self.connection.take_applied() {
            match result {
                Ok(config) => {
                    self.active = config;
                    self.save_mapping();
                    if self.leave_after_apply {
                        self.settings = false;
                    }
                }
                Err(error) => {
                    self.persistence.record(log::Event::Apply);
                    self.session_error(Notice::MappingError, error);
                }
            }
            self.leave_after_apply = false;
        }
    }

    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let lang = self.locale.language();
        if self.confirm_reset {
            let popup = egui::Modal::new(egui::Id::unique("reset")).show(ctx, |ui| {
                ui.set_width(410.);
                ui.heading(Msg::Reset.text(lang));
                ui.label(Msg::ConfirmReset.text(lang));
                ui.horizontal(|ui| {
                    if ui.button(Msg::Cancel.text(lang)).clicked() {
                        self.confirm_reset = false;
                    }
                    if ui.add(primary_button(Msg::Reset.text(lang))).clicked() {
                        self.draft.reset();
                        self.settings = true;
                        self.confirm_reset = false;
                    }
                });
            });
            if popup.should_close() {
                self.confirm_reset = false;
            }
        } else if self.confirm_back {
            let popup = egui::Modal::new(egui::Id::unique("leave")).show(ctx, |ui| {
                ui.set_width(410.);
                ui.heading(Msg::Changes.text(lang));
                ui.horizontal(|ui| {
                    if ui.button(Msg::KeepEditing.text(lang)).clicked() {
                        self.confirm_back = false;
                    }
                    if ui.button(Msg::Discard.text(lang)).clicked() {
                        self.discard();
                        self.settings = false;
                    }
                    if ui
                        .add_enabled(
                            self.connection.can_apply(),
                            primary_button(Msg::Apply.text(lang)).min_size(vec2(92., HEIGHT)),
                        )
                        .clicked()
                    {
                        self.apply(true);
                    }
                });
            });
            if popup.should_close() {
                self.confirm_back = false;
            }
        }
    }

    pub(super) fn settings(&mut self, ui: &mut Ui, body: Rect) {
        let lang = self.locale.language();
        let applying = self.connection.applying();
        if applying {
            ui.disable();
        }
        let escape = !applying
            && !self.confirm_reset
            && !self.confirm_back
            && self.error.is_none()
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.input(|i| i.key_pressed(Key::Escape));
        if ui
            .put(
                Rect::from_min_size(body.min, vec2(154., 40.)),
                egui::Button::new(RichText::new(Msg::Back.text(lang)).size(15.)),
            )
            .clicked()
            || escape
        {
            self.back();
        }
        let tray_rect = Rect::from_min_size(body.right_top() - vec2(300., 0.), vec2(300., 40.));
        if ui
            .put(
                tray_rect,
                egui::Checkbox::new(&mut self.close_to_tray, Notice::CloseToTray.text(lang)),
            )
            .changed()
        {
            self.save_close_to_tray();
        }
        label(
            ui,
            Rect::from_min_max(body.min + vec2(180., 0.), tray_rect.left_bottom()),
            Align2::LEFT_CENTER,
            Notice::Settings.text(lang),
            18.,
            TEXT,
        );
        for (i, (name, _)) in CATEGORIES.iter().enumerate() {
            let r = Rect::from_min_size(body.min + vec2(0., 58. + i as f32 * 50.), vec2(154., 46.));
            if ui
                .put(
                    r,
                    egui::Button::new(RichText::new(name.text(lang)).size(15.))
                        .selected(i == self.category),
                )
                .clicked()
            {
                self.category = i;
            }
        }
        let right = Rect::from_min_max(body.min + vec2(172., 48.), body.max - vec2(0., 62.));
        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(Msg::Layout.text(lang)).size(15.));
                for (layout, text) in [
                    (Layout::Position, Msg::Position.text(lang)),
                    (Layout::Name, Msg::Name.text(lang)),
                ] {
                    ui.selectable_value(
                        &mut self.draft.layout,
                        layout,
                        RichText::new(text).size(15.),
                    );
                }
            });
            ui.spacing_mut().item_spacing.y = 4.;
            let (header, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 26.), egui::Sense::hover());
            for (rect, title) in columns(header).into_iter().zip([
                Msg::Physical.text(lang),
                Msg::Target.text(lang),
                Msg::Action.text(lang),
            ]) {
                label(ui, rect, Align2::CENTER_CENTER, title, 15., MUTED);
            }
            egui::ScrollArea::vertical()
                .id_salt(self.category)
                .show(ui, |ui| {
                    for &i in CATEGORIES[self.category].1 {
                        let (row, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 46.),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(row, 4, PANEL);
                        self.mapping_row(ui, row, i);
                    }
                });
        });
        let footer = Rect::from_min_max(pos2(body.left(), body.bottom() - 48.), body.max);
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(footer)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                if ui.button(Msg::Reset.text(lang)).clicked() {
                    self.confirm_reset = true;
                }
                let changed = self.active != self.draft;
                if applying {
                    ui.label(Msg::Applying.text(lang));
                } else if changed {
                    ui.colored_label(CYAN, Msg::Changes.text(lang));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            changed && self.connection.can_apply(),
                            primary_button(Msg::Apply.text(lang)).min_size(vec2(92., HEIGHT)),
                        )
                        .clicked()
                    {
                        self.apply(false);
                    }
                    if ui
                        .add_enabled(
                            changed && !self.connection.applying(),
                            egui::Button::new(Msg::Cancel.text(lang)).min_size(vec2(92., HEIGHT)),
                        )
                        .clicked()
                    {
                        self.discard();
                    }
                });
            },
        );
    }

    fn mapping_row(&mut self, ui: &mut Ui, row: Rect, i: usize) {
        let lang = self.locale.language();
        let [source, target, action] = columns(row);
        let original = self.draft.custom(i);
        let mut choice = original;
        let selected = selection(&self.draft, i, lang);
        let color = if original.is_some() { CYAN } else { TEXT };
        label(ui, source, Align2::CENTER_CENTER, SOURCES[i], 15., color);
        if original.is_some() {
            ui.painter()
                .circle_filled(source.left_center() + vec2(6., 0.), 3., CYAN);
            if ui
                .place(action, egui::Button::new(Msg::Restore.text(lang)))
                .clicked()
            {
                choice = None;
            }
        }
        let button = ui
            .place(
                target,
                egui::Button::new(RichText::new(format!("{selected}   ▼")).color(color)).truncate(),
            )
            .on_hover_text(selected);
        if button.clicked() {
            self.search.clear();
        }
        egui::Popup::from_toggle_button_response(&button)
            .id(ui.scope_id().with(("mapping", i)))
            .align(if target.center().y > ui.ctx().content_rect().center().y {
                egui::RectAlign::TOP_START
            } else {
                egui::RectAlign::BOTTOM_START
            })
            .width(target.width())
            .layout(egui::Layout::top_down(egui::Align::Min))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text(Msg::Search.text(lang))
                        .desired_width(f32::INFINITY),
                );
                if button.clicked() {
                    search.request_focus();
                }
                let mut list = egui::ScrollArea::vertical().max_height(188.);
                if search.changed() || button.clicked() {
                    list = list.vertical_scroll_offset(0.);
                }
                list.show(ui, |ui| {
                    let mut last = None;
                    for (group, mapping, text) in options(&self.draft, i, &self.search, lang) {
                        if last != Some(group) {
                            ui.colored_label(MUTED, group);
                            last = Some(group);
                        }
                        if ui.selectable_value(&mut choice, mapping, text).clicked() {
                            ui.close();
                        }
                    }
                    if last.is_none() {
                        ui.label(Msg::NoMatches.text(lang));
                    }
                });
            });
        if choice != original
            && let Err(error) = self.draft.assign(i, choice)
        {
            self.error = Some((Notice::MappingError, error));
        }
    }
}

fn columns(row: Rect) -> [Rect; 3] {
    let center = row.center().y;
    let col = |x, w| Rect::from_center_size(pos2(x, center), vec2(w, HEIGHT));
    [
        col(row.left() + 56., 96.),
        col(row.center().x + 6., row.width() - 212.),
        col(row.right() - 50., 84.),
    ]
}

fn default_choice(config: &Config, i: usize, lang: Language) -> String {
    let mut defaults = Config::default();
    defaults.layout = config.layout;
    Msg::Follow
        .text(lang)
        .replace("{}", &output(&defaults, i, lang))
}

fn selection(config: &Config, i: usize, lang: Language) -> String {
    config
        .custom(i)
        .map(|target| target_text(target, lang))
        .unwrap_or_else(|| default_choice(config, i, lang))
}

fn options(
    config: &Config,
    i: usize,
    search: &str,
    lang: Language,
) -> Vec<(&'static str, Option<Mapping>, String)> {
    let query = search.trim().to_lowercase();
    let mut rows = Vec::new();
    let mut add = |group: &'static str, mapping: Option<Mapping>| {
        let text = mapping
            .map(|target| target_text(target, lang))
            .unwrap_or_else(|| default_choice(config, i, lang));
        if query.is_empty() || format!("{group} {text}").to_lowercase().contains(&query) {
            rows.push((group, mapping, text));
        }
    };
    add(Msg::Default.text(lang), None);
    add(Msg::Off.text(lang), Some(Mapping::Off));
    for key in XBOX {
        add("Xbox", Some(Mapping::Xbox(key)));
    }
    for key in KEYS {
        add(Msg::Keyboard.text(lang), Some(Mapping::Key(key)));
    }
    if i == CAPTURE {
        for key in KEYS {
            add(Msg::Shortcut.text(lang), Some(Mapping::Tap(key)));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use Language::Traditional;
    #[test]
    fn matches_groups_and_keys_and_limits_taps_to_capture() {
        let c = Config::default();
        assert_eq!(options(&c, 1, " 鍵盤 ", Traditional).len(), KEYS.len());
        assert_eq!(
            options(&c, 1, "f12", Traditional)[0].1,
            Some(Mapping::Key("F12"))
        );
        let mut groups = options(&c, CAPTURE, "", Traditional)
            .into_iter()
            .map(|r| r.0)
            .collect::<Vec<_>>();
        groups.dedup();
        assert_eq!(groups, ["預設", "停用", "Xbox", "鍵盤", "截圖快捷鍵"]);
        assert!(options(&c, 1, "截圖", Traditional).is_empty());
        assert_eq!(
            options(&c, CAPTURE, "截圖快捷鍵", Traditional).len(),
            KEYS.len()
        );
    }

    #[test]
    fn explicit_same_target_stays_distinct_until_restored() {
        let mut c = Config::default();
        assert_eq!(selection(&c, 1, Traditional), "跟隨預設（Xbox B）");
        c.assign(1, Some(c.mapping(1))).unwrap();
        assert_eq!(selection(&c, 1, Traditional), "Xbox B");
        c.layout = Layout::Name;
        assert_eq!(selection(&c, 1, Traditional), "Xbox B");
        c.assign(1, None).unwrap();
        assert_eq!(selection(&c, 1, Traditional), "跟隨預設（Xbox A）");
    }
}
