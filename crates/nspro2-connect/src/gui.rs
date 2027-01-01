//! Game bridge controls, controller diagnostics and offline simulation.
use crate::app::live::{Connection, Mode, State};
use nspro2_core::controller::{Config, Snapshot};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};
#[macro_use]
mod i18n;
use i18n::{Language, Locale};
mod messages;
use messages::Msg as Notice;
mod editor;
use editor::output;
#[cfg(feature = "playback")]
mod audio;
mod background;
mod battery;
#[cfg(feature = "offline-bundle")]
pub(crate) mod files;
mod instance;
mod log;
mod notices;
mod pad;
mod persistence;
#[cfg(not(feature = "offline-bundle"))]
mod picker;
mod pixel;
mod power;
mod preferences;
mod storage;
#[cfg(test)]
mod tests;
mod tray;

use eframe::egui::{self, Align2, Color32, FontId, Key, Rect, RichText, Ui, Vec2, pos2, vec2};
use nspro2_core::controller::{Layout, SOURCES, xbox_stick};

// Headless tests inspect layout and events without a renderer to upload textures.
#[cfg(test)]
fn test_frame(
    ctx: &egui::Context,
    input: egui::RawInput,
    draw: impl FnMut(&mut Ui),
) -> egui::FullOutput {
    let mut output = ctx.run_ui(input, draw);
    output.textures_delta.clear();
    output
}

const HEIGHT: f32 = 34.;
// Leave room between adjacent controller panel actions.
const ACTION_GAP: f32 = 24.;
const BG: Color32 = Color32::from_rgb(0x18, 0x14, 0x25);
const PANEL: Color32 = Color32::from_rgb(0x26, 0x2B, 0x44);
const BUTTON: Color32 = Color32::from_rgb(0x3A, 0x44, 0x66);
const PRIMARY: Color32 = Color32::from_rgb(0xFE, 0xAE, 0x34);
const TEXT: Color32 = Color32::from_rgb(0xEA, 0xD4, 0xAA);
const CYAN: Color32 = Color32::from_rgb(0x2C, 0xE8, 0xF5);
const SUCCESS: Color32 = Color32::from_rgb(0x63, 0xC7, 0x4D);
const ERROR: Color32 = Color32::from_rgb(0xF6, 0x75, 0x7A);
const MUTED: Color32 = Color32::from_rgb(0xBD, 0xAF, 0xA1);
const HOVER: Color32 = Color32::from_rgb(0x48, 0x51, 0x76);
const SELECTED: Color32 = Color32::from_rgb(0x20, 0x55, 0x65);

fn primary_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(BG)).fill(PRIMARY)
}

fn guidance(notice: Notice, lang: Language) -> &'static str {
    #[cfg(feature = "offline-bundle")]
    match notice {
        Notice::MissingDll => return files::Msg::Guide.text(lang),
        Notice::InvalidSdk | Notice::DriverError => {
            return files::Msg::CheckFiles.text(lang);
        }
        _ => {}
    }
    notice.text(lang)
}

// Accept only fieldless categories. Diagnostics can contain private paths or device IDs.
fn error_summary(notice: Notice, mode: Mode) -> String {
    format!(
        "NSPro2 Connect {} ({}-{}, playback={})\nMode: {mode:?}\nError: {notice:?}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        cfg!(feature = "playback")
    )
}

fn report_button(ui: &mut Ui, lang: Language, notice: Notice, mode: Mode) {
    if ui.button(Notice::CopySummary.text(lang)).clicked() {
        ui.ctx().copy_text(error_summary(notice, mode));
    }
}

#[test]
fn summary_contains_only_build_and_error_categories() {
    assert_eq!(
        error_summary(Notice::ConnectionError, Mode::Input),
        format!(
            "NSPro2 Connect {} (windows-x86_64, playback={})\nMode: Input\nError: ConnectionError",
            env!("CARGO_PKG_VERSION"),
            cfg!(feature = "playback")
        )
    );
}

fn show_driver_hint(mode: Mode, notice: Notice, reason: &str) -> bool {
    mode == Mode::Game
        && notice == Notice::ConnectionError
        && reason.lines().next() != Some(crate::app::INPUT_TIMEOUT_MESSAGE)
}

#[test]
fn input_timeout_omits_game_driver_hint_even_with_an_apply_failure() {
    let hint = |reason| show_driver_hint(Mode::Game, Notice::ConnectionError, reason);
    assert!(!hint("Input timed out"));
    assert!(!hint("Input timed out\nApply interrupted"));
    assert!(hint("Virtual controller creation failed"));
    assert!(!show_driver_hint(
        Mode::Input,
        Notice::ConnectionError,
        "BLE"
    ));
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum LoopState {
    #[default]
    Starting,
    Visible,
    Hidden,
    Closing,
}

pub fn run() -> eframe::Result {
    let Some(owner) = instance::acquire().map_err(|e| eframe::Error::AppCreation(Box::new(e)))?
    else {
        return Ok(());
    };
    tray::detach_private_console();
    let _power = power::Registration::new().map_err(|e| eframe::Error::AppCreation(Box::new(e)))?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../../../resources/icons/window.png"
                ))
                .expect("embedded window icon"),
            )
            .with_inner_size([1080., 760.])
            .with_min_inner_size([740., 560.]),
        ..Default::default()
    };
    use eframe::EframePumpStatus;
    use winit::event_loop::{ControlFlow, EventLoop};
    let mut events = EventLoop::<eframe::UserEvent>::with_user_event().build()?;
    let state = Rc::new(Cell::new(LoopState::Starting));
    let mut startup_error = None;
    let mut app = eframe::create_native(
        "NSPro2 Connect",
        options,
        Box::new(|cc| {
            let wake = tray::GuiWake::new(cc);
            let app = Preview {
                #[cfg(feature = "offline-bundle")]
                dll: files::sdk_path(),
                #[cfg(feature = "offline-bundle")]
                inventory: files::Inventory::start(&cc.egui_ctx),
                connection: Connection::with_power(power::GATE.clone()),
                instance: Some(owner.listen(wake.clone()).inspect_err(|err| {
                    startup_error = Some(err.to_string());
                })?),
                tray: tray::Tray::new(wake.clone()),
                wake,
                loop_state: state.clone(),
                persistence: persistence::Persistence::start(&cc.egui_ctx),
                ..Default::default()
            };
            setup(&cc.egui_ctx);
            app.locale.install(&cc.egui_ctx);
            state.set(LoopState::Visible);
            Ok(Box::new(app))
        }),
        &events,
    );
    loop {
        match app.pump_eframe_app(&mut events, None) {
            // A suppressed redraw can otherwise leave eframe polling forever.
            // Native messages and the session timer still wake a waiting loop.
            EframePumpStatus::Continue(ControlFlow::Poll) if state.get() == LoopState::Hidden => {
                events.set_control_flow(ControlFlow::Wait);
            }
            EframePumpStatus::Continue(_) => {}
            EframePumpStatus::Exit(0) if state.get() == LoopState::Closing => return Ok(()),
            // The pump does not expose eframe's internal error on a zero exit.
            EframePumpStatus::Exit(0) => {
                drop(app);
                let reason = startup_error.unwrap_or_else(|| match state.get() {
                    LoopState::Starting => "Window or renderer initialization failed".into(),
                    _ => "GUI event loop exited unexpectedly".into(),
                });
                return Err(eframe::Error::AppCreation(reason.into()));
            }
            EframePumpStatus::Exit(code) => {
                return Err(winit::error::EventLoopError::ExitFailure(code).into());
            }
        }
    }
}

fn setup(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals(egui::Visuals::dark());
    ctx.global_style_mut(|style| {
        let visuals = &mut style.visuals;
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        visuals.window_stroke.color = BUTTON;
        visuals.extreme_bg_color = PANEL;
        visuals.faint_bg_color = PANEL;
        visuals.override_text_color = Some(TEXT);
        visuals.weak_text_color = Some(MUTED);
        visuals.warn_fg_color = PRIMARY;
        visuals.error_fg_color = ERROR;
        visuals.hyperlink_color = CYAN;
        visuals.selection.bg_fill = SELECTED;
        visuals.selection.stroke.color = CYAN;
        visuals.disabled_alpha = 0.5;
        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_fill = BUTTON;
        widgets.noninteractive.bg_stroke.color = BUTTON;
        widgets.noninteractive.fg_stroke.color = TEXT;
        for (widget, fill, outline) in [
            (&mut widgets.inactive, BUTTON, BUTTON),
            (&mut widgets.hovered, HOVER, TEXT),
            (&mut widgets.active, SELECTED, CYAN),
            (&mut widgets.open, SELECTED, CYAN),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
            widget.bg_stroke.color = outline;
            widget.fg_stroke.color = TEXT;
            widget.corner_radius = 5.into();
        }
        for key in [egui::TextStyle::Body, egui::TextStyle::Button] {
            style.text_styles.insert(key, FontId::proportional(15.));
        }
        style.spacing.button_padding = vec2(10., 6.);
        style.spacing.item_spacing = vec2(8., 8.);
        style.spacing.interact_size.y = HEIGHT;
    });
    pixel::typography(ctx, pixel::enabled(ctx));
}

#[derive(Default)]
struct Preview {
    loop_state: Rc<Cell<LoopState>>,
    wake: tray::GuiWake,
    instance: Option<instance::Listener>,
    tray: Option<tray::Tray>,
    close_to_tray: bool,
    hidden: bool,
    focus_on_restore: bool,
    suspended: bool,
    exiting: bool,
    persistence: persistence::Persistence,
    locale: Locale,
    search: String,
    connection: Connection,
    #[cfg(feature = "playback")]
    audio: audio::Controls,
    rumble_disabled: bool,
    mode: Mode,
    dll: String,
    #[cfg(feature = "offline-bundle")]
    files: Option<files::Dialog>,
    #[cfg(not(feature = "offline-bundle"))]
    standard_tab: Option<preferences::Tab>,
    #[cfg(not(feature = "offline-bundle"))]
    open_folder_failed: bool,
    #[cfg(feature = "offline-bundle")]
    inventory: files::Inventory,
    error: Option<(Notice, String)>,
    next_poll: Option<Instant>,
    connected_at: Option<Instant>,
    active: Config,
    draft: Config,
    confirm_back: bool,
    leave_after_apply: bool,
    settings: bool,
    category: usize,
    confirm_reset: bool,
}

fn label(ui: &Ui, rect: Rect, align: Align2, text: &str, size: f32, color: Color32) {
    let at = align.pos_in_rect(&rect);
    let color = if pixel::enabled(ui.ctx()) && matches!(color, TEXT | MUTED) {
        pixel::CREAM
    } else {
        color
    };
    ui.painter()
        .with_clip_rect(rect)
        .text(at, align, text, FontId::proportional(size), color);
}

fn schedule_poll(ctx: &egui::Context, remaining: Duration) {
    ctx.request_repaint_after(remaining);
}

fn preview_input(ui: &Ui) -> ([bool; 21], [Vec2; 2]) {
    let widget_focused = ui.memory(|m| m.focused().is_some());
    ui.input(|input| keyboard(input, widget_focused))
}

fn keyboard(input: &egui::InputState, widget_focused: bool) -> ([bool; 21], [Vec2; 2]) {
    use Key::*;
    let mut buttons = [false; 21];
    for (key, i) in [
        (B, 0),
        (A, 1),
        (Y, 2),
        (X, 3),
        (R, 4),
        (E, 5),
        (Enter, 6),
        (ArrowDown, 8),
        (ArrowRight, 9),
        (ArrowLeft, 10),
        (ArrowUp, 11),
        (L, 12),
        (Q, 13),
        (Backspace, 14),
        (Space, 16),
        (C, 20),
    ] {
        // egui uses these keys to activate the focused widget.
        if widget_focused && matches!(key, Space | Enter) {
            continue;
        }
        buttons[i] = input.focused && input.key_down(key);
    }
    (buttons, [Vec2::ZERO; 2])
}

impl eframe::App for Preview {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.wake.revoke();
        match self.connection.shutdown() {
            Err(_) => self.persistence.record(log::Event::Cleanup),
            Ok(State::Failed(_)) => self.persistence.record(log::Event::Connection),
            Ok(State::VerificationFailed { .. }) => self.persistence.record(log::Event::Driver),
            _ => {}
        }
        self.finish_apply();
        #[cfg(feature = "offline-bundle")]
        self.finish_cleanup();
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let polling = self.needs_background_timer();
        if self.take_restore_focus(ctx) {
            tray::activate(frame);
        }
        self.advance(ctx);
        let enabled = self.needs_background_timer();
        if polling != enabled && !tray::background_timer(frame, enabled) {
            self.suspended = true;
            self.restore(ctx);
        }
        self.loop_state.set(if self.exiting {
            LoopState::Closing
        } else if self.hidden {
            LoopState::Hidden
        } else {
            LoopState::Visible
        });
    }
}

impl Preview {
    fn needs_background_timer(&self) -> bool {
        self.hidden && (self.connection.busy() || self.persistence.pending())
    }

    // A lost acknowledgement and the final connection error can arrive in
    // either order. Keep both diagnostics and the most useful recovery action.
    fn session_error(&mut self, notice: Notice, reason: String) {
        self.error = Some(match self.error.take() {
            Some((old, detail))
                if old == Notice::MappingError || notice == Notice::MappingError =>
            {
                let action = if old == Notice::CleanupError || notice == Notice::CleanupError {
                    Notice::CleanupError
                } else {
                    Notice::MappingError
                };
                let details = if detail == reason {
                    detail
                } else {
                    format!("{detail}\n{reason}")
                };
                (action, details)
            }
            _ => (notice, reason),
        });
    }

    fn cleaning(&self) -> bool {
        self.connection.busy()
            && matches!(
                self.connection.state(),
                State::Idle | State::Failed(_) | State::VerificationFailed { .. } | State::Cleaning
            )
    }
    fn toggle_connection(&mut self) {
        self.connected_at = None;
        self.next_poll = None;
        if self.connection.busy() {
            self.connection.cancel();
        } else {
            #[cfg(feature = "playback")]
            if let Some((gain, enabled)) = self.audio.request(self.mode) {
                self.connection.arm_audio(
                    gain,
                    enabled,
                    self.persistence.audio_deadline_reporter(),
                );
            }
            self.connection.connect(
                self.mode,
                self.dll.trim().into(),
                self.active.clone(),
                !self.rumble_disabled,
            );
            if let State::Failed(reason) = self.connection.state() {
                self.persistence.record(log::Event::Connection);
                self.error = Some((Notice::ConnectionError, reason.clone()));
            }
        }
    }
    fn poll_connection(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if self.connection.busy() && self.next_poll.is_none_or(|t| now >= t) {
            self.connection.poll();
            if !self.connection.busy() {
                match self.connection.state() {
                    State::VerificationFailed { kind, reason } => {
                        self.persistence.record(log::Event::Driver);
                        let notice = Notice::verification(*kind);
                        self.error = Some((notice, reason.clone()));
                    }
                    State::Failed(reason) => {
                        self.persistence.record(if self.connection.blocked() {
                            log::Event::Cleanup
                        } else {
                            log::Event::Connection
                        });
                        let notice = if self.connection.blocked() {
                            Notice::CleanupError
                        } else {
                            Notice::ConnectionError
                        };
                        self.session_error(notice, reason.clone());
                    }
                    _ => {}
                }
            }
            self.next_poll = Some(now + Duration::from_nanos(16_666_667));
        }
        self.finish_apply();

        if !self.hidden
            && self.connection.busy()
            && let Some(next) = self.next_poll
        {
            schedule_poll(ctx, next.saturating_duration_since(Instant::now()));
        }
    }
    fn advance(&mut self, ctx: &egui::Context) {
        #[cfg(feature = "offline-bundle")]
        self.inventory.poll();
        if self.connection.observe_suspend() {
            self.persistence.record(log::Event::Suspend);
            self.connected_at = None;
            self.next_poll = None;
        }
        let previous = self.error.as_ref().map(|e| e.0);
        let storage_failed = self.storage_failed();
        self.poll_storage(ctx);
        self.poll_connection(ctx);
        #[cfg(feature = "playback")]
        let (audio_state, suspend_deadline) = self.connection.poll_audio();
        #[cfg(feature = "playback")]
        if suspend_deadline {
            self.persistence.record(log::Event::SuspendBleDeadline);
        }
        #[cfg(feature = "playback")]
        let new_audio_failure = self.audio.observe_failure(audio_state);
        #[cfg(feature = "playback")]
        if new_audio_failure && let crate::app::live::AudioState::Failed(reason) = audio_state {
            self.persistence.record(log::Event::AudioFailure(reason));
        }
        let new_error = (!storage_failed && self.storage_failed())
            || (self.error.is_some() && previous != self.error.as_ref().map(|e| e.0));
        #[cfg(feature = "playback")]
        let new_error = new_error || new_audio_failure;
        self.background(ctx, new_error);
    }

    fn show(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        if self.hidden || self.exiting {
            return;
        }
        if self.loading() {
            self.storage_dialog(root);
            pixel::finish(ctx);
            return;
        }
        let pixel = pixel::enabled(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(if pixel { pixel::BACKDROP } else { BG }))
            .show(root, |ui| {
                let rect = ui.max_rect();
                if pixel && !self.settings && rect.width() >= 1000. {
                    for key in [egui::TextStyle::Body, egui::TextStyle::Button] {
                        ui.style_mut()
                            .text_styles
                            .insert(key, FontId::proportional(16.));
                    }
                }
                let header = Rect::from_min_size(rect.min, vec2(rect.width(), 52.));
                ui.painter().rect_filled(header, 0, PANEL);
                let inner = header.shrink2(vec2(24., 0.));
                let mut controls = inner;
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .id_salt("preferences_toolbar")
                        .max_rect(inner)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        self.preferences_toggle(ui);
                        pixel::toggle(ui, self.locale.language());
                        #[cfg(feature = "offline-bundle")]
                        if !self.preferences_open() && !self.settings && self.mode == Mode::Game {
                            self.driver_warning(ui);
                        }
                        controls.min.x = ui.next_widget_position().x;
                    },
                );
                let wide = rect.width() >= 960.;
                if !self.preferences_open()
                    && !self.settings
                    && (wide || self.mode == Mode::Input)
                    && let Some(reading) = battery::Reading::from_state(self.connection.state())
                {
                    if wide {
                        // Reserve space for the localized stick-centering prompt.
                        controls.min.x = controls
                            .left()
                            .max((inner.center().x - 70.).min(inner.right() - 590.));
                    }
                    controls.min.x = reading.show(ui, controls, self.locale.language(), !wide);
                }
                if self.preferences_open() {
                    self.preferences(
                        ui,
                        controls,
                        Rect::from_min_max(
                            pos2(inner.left(), header.bottom() + 16.),
                            rect.max - vec2(24., 16.),
                        ),
                    );
                    return;
                }
                self.controls(ui, controls);
                let mut body = Rect::from_min_max(
                    pos2(rect.left() + 24., header.bottom() + 10.),
                    rect.max - vec2(24., 16.),
                );
                if self.mode == Mode::Game && !self.settings {
                    self.game_options(ui, &mut body, wide);
                }
                if self.settings {
                    self.settings(ui, body);
                } else {
                    self.test_page(ui, body);
                }
            });
        let lang = self.locale.language();
        if let Some((notice, error)) = &self.error {
            let mut manage = false;
            let popup = egui::Modal::new(egui::Id::unique("error")).show(ctx, |ui| {
                ui.set_max_width(480.);
                #[cfg(feature = "offline-bundle")]
                if matches!(notice, Notice::MissingDll | Notice::MissingDriver) {
                    ui.heading(files::Msg::Setup.text(lang));
                } else {
                    ui.heading(RichText::new(Notice::Failure.text(lang)).color(ERROR));
                }
                #[cfg(not(feature = "offline-bundle"))]
                ui.heading(RichText::new(Notice::Failure.text(lang)).color(ERROR));
                ui.label(guidance(*notice, lang));
                if show_driver_hint(self.mode, *notice, error) {
                    ui.label(guidance(Notice::DriverError, lang));
                }
                if *notice == Notice::DriverVersion {
                    ui.label(error);
                } else {
                    ui.collapsing(Notice::Details.text(lang), |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(160.)
                            .show(ui, |ui| {
                                ui.label(error);
                            });
                    });
                }
                #[cfg(feature = "offline-bundle")]
                if matches!(
                    notice,
                    Notice::MissingDll
                        | Notice::InvalidSdk
                        | Notice::MissingDriver
                        | Notice::Device
                        | Notice::Denied
                        | Notice::DriverVersion
                ) && !self.maintenance_running()
                {
                    manage = ui.button(files::Msg::Manage.text(lang)).clicked();
                }
                #[cfg(not(feature = "offline-bundle"))]
                if matches!(
                    notice,
                    Notice::MissingDll
                        | Notice::InvalidSdk
                        | Notice::MissingDriver
                        | Notice::Denied
                        | Notice::Device
                        | Notice::DriverVersion
                ) {
                    manage = ui
                        .button(preferences::StandardNotice::DriverSetup.text(lang))
                        .clicked();
                }
                ui.horizontal(|ui| {
                    report_button(ui, lang, *notice, self.mode);
                    ui.button(Notice::Close.text(lang)).clicked()
                })
                .inner
            });
            if popup.inner || popup.should_close() {
                self.error = None;
            }
            if manage {
                self.error = None;
                #[cfg(feature = "offline-bundle")]
                self.open_maintenance(ctx, true);
                #[cfg(not(feature = "offline-bundle"))]
                self.open_standard(preferences::Tab::Driver);
                ctx.request_repaint();
            }
        } else if self.storage_failed() {
            self.storage_dialog(root);
        } else if !self.preferences_open() {
            self.dialogs(ctx);
        }
        pixel::finish(ctx);
    }

    #[cfg(not(feature = "offline-bundle"))]
    fn locked(&self) -> bool {
        self.mode == Mode::Game && self.connection.busy()
    }

    #[cfg(not(feature = "offline-bundle"))]
    fn path_field(&mut self, ui: &mut Ui, lang: Language) -> bool {
        let width = ui.available_width() - (84. + ui.spacing().item_spacing.x);
        let id = ui.make_persistent_id("dll");
        let font = egui::TextStyle::Body.resolve(ui.style());
        let ink = ui.visuals().text_color();
        // Keep the filename visible until editing needs cursor scrolling.
        let tail = (!ui.memory(|m| m.has_focus(id)) && !self.dll.is_empty())
            .then(|| ui.painter().layout_no_wrap(self.dll.clone(), font, ink))
            .filter(|line| line.size().x > width - 16.);
        let response = ui.add_sized(
            [width, HEIGHT],
            egui::TextEdit::singleline(&mut self.dll)
                .id(id)
                .text_color(if tail.is_some() {
                    Color32::TRANSPARENT
                } else {
                    ink
                })
                .margin(egui::Margin::symmetric(8, 0))
                .align(egui::Align2::LEFT_CENTER)
                .hint_text(preferences::StandardNotice::Path.text(lang)),
        );
        if let Some(line) = tail {
            let clip = response.rect.shrink2(vec2(8., 0.));
            let pos = clip.right_center() - vec2(line.size().x, line.size().y / 2.);
            // The native editor hit-tests from the start until it has focus.
            if response.gained_focus()
                && let Some(pointer) = response.interact_pointer_pos()
                && let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), id)
            {
                let cursor = line.cursor_from_pos(pointer - pos);
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(cursor)));
                state.store(ui.ctx(), id);
            }
            ui.painter().with_clip_rect(clip).galley(pos, line, ink);
        }
        let changed = response.changed();
        if !self.dll.is_empty() {
            response
                .on_hover_text(&self.dll)
                .on_disabled_hover_text(&self.dll);
        }
        changed
    }

    fn game_options(&mut self, ui: &mut Ui, body: &mut Rect, wide: bool) {
        #[cfg(feature = "playback")]
        let lang = self.locale.language();

        let row = Rect::from_min_size(body.min, vec2(body.width(), HEIGHT));
        let _rumble = self.rumble_switch(ui, row, true);
        body.min.y += 44.;
        #[cfg(feature = "playback")]
        {
            let mut audio = row;
            audio.max.x = _rumble.left() - ui.spacing().item_spacing.x;
            match self.audio.layout(&self.connection) {
                audio::Layout::Options(status) => {
                    if self.audio.show_options(
                        ui,
                        audio,
                        lang,
                        &self.connection,
                        status,
                        row.right(),
                    ) {
                        body.min.y += 44.;
                    }
                    if self.audio.failed() {
                        audio::Controls::show_status(ui, body, lang, audio::Msg::Failed);
                        return;
                    }
                }
                audio::Layout::Resume => {
                    self.audio.show_resume(ui, audio, lang, &self.connection);
                }
                audio::Layout::Status(label) => {
                    audio::Controls::show_status(ui, body, lang, label);
                    return;
                }
            }
        }
        let padding = (row.top() + 104. - body.top()).max(0.);
        if wide && body.height() > padding + 530. {
            body.min.y += padding;
        }
    }

    #[cfg(not(feature = "offline-bundle"))]
    fn driver_path(&mut self, ui: &mut Ui, lang: Language) {
        let changed = ui
            .add_enabled_ui(!self.locked(), |ui| {
                ui.horizontal(|ui| {
                    let mut changed = self.path_field(ui, lang);
                    if ui
                        .add_sized(
                            [84., HEIGHT],
                            egui::Button::new(preferences::StandardNotice::Browse.text(lang)),
                        )
                        .clicked()
                    {
                        match picker::browse() {
                            Ok(Some(path)) => {
                                changed |= self.dll != path;
                                self.dll = path;
                            }
                            Ok(None) => {}
                            Err(error) => self.error = Some((Notice::PickerError, error)),
                        }
                    }
                    changed
                })
                .inner
            })
            .inner;
        if changed {
            self.save_sdk_path();
        }
    }
    fn controls(&mut self, ui: &mut Ui, inner: Rect) {
        let lang = self.locale.language();
        let now = Instant::now();

        let (status, color, action) = match self.connection.state() {
            State::Verifying => (
                Notice::Verify.text(lang),
                PRIMARY,
                Notice::Cancel.text(lang),
            ),
            State::Creating => (
                Notice::Creating.text(lang),
                PRIMARY,
                Notice::Cancel.text(lang),
            ),
            State::Cleaning => (
                Notice::Cleaning.text(lang),
                PRIMARY,
                Notice::Wait.text(lang),
            ),
            State::Searching if self.mode != Mode::Game => (
                Notice::Searching.text(lang),
                PRIMARY,
                Notice::Cancel.text(lang),
            ),
            State::Searching | State::Connecting => (
                Notice::Connecting.text(lang),
                PRIMARY,
                Notice::Cancel.text(lang),
            ),
            State::Connected(_) => {
                let since = self.connected_at.get_or_insert(now);
                let status = if now.duration_since(*since) < Duration::from_secs(1) {
                    Notice::Center.text(lang)
                } else {
                    Notice::Connected.text(lang)
                };
                (status, SUCCESS, Notice::Disconnect.text(lang))
            }
            State::Failed(_) | State::VerificationFailed { .. } => {
                (Notice::Failed.text(lang), ERROR, Notice::Retry.text(lang))
            }
            State::Idle => (Notice::Idle.text(lang), MUTED, Notice::Connect.text(lang)),
        };
        let cleaning = self.cleaning();
        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt(action)
                .max_rect(Rect::from_center_size(
                    inner.center(),
                    vec2(inner.width(), HEIGHT),
                ))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
            |ui| {
                if self.mode != Mode::Simulation
                    && ui
                        .add_enabled(
                            self.can_toggle(),
                            if cleaning {
                                egui::Button::new(Notice::Cleaning.text(lang))
                            } else if self.connection.busy() {
                                egui::Button::new(action)
                            } else {
                                primary_button(action)
                            },
                        )
                        .clicked()
                {
                    self.toggle_connection();
                    ui.ctx().request_repaint();
                }
                let modes = [
                    (Mode::Game, Notice::Game.text(lang)),
                    (Mode::Input, Notice::Input.text(lang)),
                    (Mode::Simulation, Notice::Simulation.text(lang)),
                ];
                let mut selected = self.mode;
                let can_switch = !self.connection.busy() && !self.connection.blocked();
                ui.add_enabled_ui(can_switch, |ui| {
                    egui::ComboBox::from_id_salt("mode")
                        .selected_text(modes.iter().find(|m| m.0 == selected).unwrap().1)
                        .show_ui(ui, |ui| {
                            for (mode, label) in modes {
                                ui.selectable_value(&mut selected, mode, label);
                            }
                        });
                });
                if can_switch && selected != self.mode {
                    self.mode = selected;
                    self.connection.reset_for_mode_change();
                    ui.ctx().request_repaint();
                }
                let status_text = format!("●  {status}");
                let mut size = 15.;
                if self.mode == Mode::Input && status == Notice::Center.text(lang) {
                    let width = ui
                        .painter()
                        .layout_no_wrap(status_text.clone(), FontId::proportional(size), color)
                        .size()
                        .x;
                    size = (size * (ui.available_width() - 6.) / width).clamp(12., 15.);
                }
                ui.add(
                    egui::Label::new(RichText::new(status_text).color(color).size(size)).truncate(),
                )
                .on_hover_text(status);
            },
        );
    }

    fn draw_input(&self, ui: &mut Ui, area: Rect) -> Snapshot {
        let simulate =
            self.mode == Mode::Simulation && !self.connection.busy() && !self.confirm_reset;
        if let State::Connected(snapshot) = self.connection.state() {
            let axis = |v: i16| f32::from(v) / if v < 0 { 32768. } else { 32767. };
            let mut sticks = snapshot.sticks.map(|(x, y)| vec2(axis(x), axis(y)));
            let mut pressed = snapshot.pressed;
            pad::show(ui, area, &mut pressed, &mut sticks, false);
            return *snapshot;
        }
        let (mut pressed, mut sticks) = if simulate {
            preview_input(ui)
        } else {
            Default::default()
        };
        pad::show(ui, area, &mut pressed, &mut sticks, simulate);
        Snapshot {
            power: None,
            pressed,
            sticks: sticks.map(|s| xbox_stick(s.x, s.y)),
        }
    }

    fn rumble_switch(&mut self, ui: &mut Ui, status_row: Rect, game: bool) -> Rect {
        let lang = self.locale.language();
        let mut enabled = game && !self.rumble_disabled;

        let checkbox = egui::Checkbox::new(&mut enabled, Notice::GameRumble.text(lang));
        let response = if game {
            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(status_row)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
                |ui| ui.add(checkbox),
            )
            .inner
        } else {
            let mut area = status_row;
            area.min.x = area.right() - 148.;
            ui.add_enabled_ui(false, |ui| ui.put(area, checkbox)).inner
        };
        if response.changed() {
            self.set_rumble(enabled);
        }
        response.rect
    }

    fn test_page(&mut self, ui: &mut Ui, body: Rect) {
        let lang = self.locale.language();
        let row = |y, h| Rect::from_min_size(pos2(body.left(), y), vec2(body.width(), h));
        let connected = matches!(self.connection.state(), State::Connected(_));
        let xbox = if connected {
            Notice::Connected.text(lang)
        } else {
            Notice::Idle.text(lang)
        };
        let game = self.mode == Mode::Game;
        let mut status_row = row(body.top(), HEIGHT);
        if !game {
            self.rumble_switch(ui, status_row, false);
        }
        let enabled = game && !self.rumble_disabled;
        let testing = enabled && connected && self.connection.testing_rumble();
        let (rumble, color) = if game && connected {
            match self.connection.rumble() {
                Some(false) => (Notice::Unavailable.text(lang), PRIMARY),
                _ if !enabled => (Notice::Off.text(lang), TEXT),
                Some(true) => (Notice::Ready.text(lang), TEXT),
                None => (Notice::Starting.text(lang), TEXT),
            }
        } else {
            (Notice::Off.text(lang), TEXT)
        };
        let compact = body.height() < 560.;
        if game
            && body.width() < 912.
            && let Some(reading) = battery::Reading::from_state(self.connection.state())
        {
            status_row.min.x = reading.show(ui, status_row, lang, false);
        }
        if game {
            let summary = format!(
                "{}  {xbox}  ·  {}  {rumble}",
                Notice::Virtual.text(lang),
                Notice::Rumble.text(lang)
            );
            // Leave room for the battery and the longest rumble warning at
            // minimum width, including localized fonts and display scaling.
            let width = ui
                .painter()
                .layout_no_wrap(summary.clone(), FontId::proportional(15.), color)
                .size()
                .x;
            let size = (15. * (status_row.width() - 6.) / width).clamp(12., 15.);
            label(ui, status_row, Align2::CENTER_CENTER, &summary, size, color);
        }
        let pixel = pixel::enabled(ui.ctx());
        let top = if pixel && !compact {
            HEIGHT - 3.
        } else {
            HEIGHT + 4.
        };
        let bottom = body.bottom();
        let metrics = if compact { 38. } else { 94. };
        let buttons_y = bottom - metrics - if pixel && !compact { 39. } else { 28. };
        let status = row(buttons_y - 59., 34.);
        let area = row(body.top() + top, status.top() - body.top() - top);
        let Snapshot {
            pressed, sticks, ..
        } = self.draw_input(ui, area);
        let active = pressed
            .iter()
            .enumerate()
            .filter(|(_, on)| **on)
            .map(|(i, _)| format!("{} → {}", SOURCES[i], output(&self.active, i, lang)))
            .collect::<Vec<_>>();

        if active.is_empty() {
            let hint;
            label(
                ui,
                status,
                Align2::CENTER_CENTER,
                if self.mode == Mode::Simulation {
                    Notice::SimHint.text(lang)
                } else if self.mode == Mode::Input {
                    Notice::InputHint.text(lang)
                } else {
                    hint = format!(
                        "Capture → {}  /  {}",
                        output(&self.active, nspro2_core::controller::CAPTURE, lang),
                        Notice::GameHint.text(lang)
                    );
                    &hint
                },
                15.,
                MUTED,
            );
        } else {
            let text = active.join("     ·     ");
            label(ui, status, Align2::CENTER_CENTER, &text, 18., CYAN);
            ui.interact(status, ui.scope_id().with("outputs"), egui::Sense::hover())
                .on_hover_text(text);
        }

        let width = (body.width() / 3. - 10.).min(172.);
        let action = |side: f32| {
            Rect::from_center_size(
                pos2(
                    body.center().x + side * (width + ACTION_GAP) / 2.,
                    buttons_y,
                ),
                vec2(width, HEIGHT),
            )
        };
        let available = enabled && connected && !testing && self.connection.rumble() == Some(true);
        ui.add_enabled_ui(available, |ui| {
            let test = if testing {
                Notice::Testing
            } else {
                Notice::Test
            };
            if ui
                .put(action(-1.), egui::Button::new(test.text(lang)))
                .clicked()
                && self.connection.test_rumble()
            {
                ui.ctx().request_repaint();
            }
        });
        if ui
            .put(action(1.), primary_button(Notice::Settings.text(lang)))
            .clicked()
        {
            self.settings = true;
        }
        let w = (body.width() - 16.) / 2.;
        for side in 0..2 {
            let trigger = pressed[[13, 5][side]];
            let (sx, sy) = sticks[side];
            let x = body.left() + side as f32 * (w + 16.);
            for (j, (name, value, on)) in [
                (
                    if compact {
                        ["ZL", "ZR"][side]
                    } else {
                        [Notice::Zl.text(lang), Notice::Zr.text(lang)][side]
                    },
                    if trigger { "255" } else { "0" }.to_owned(),
                    trigger,
                ),
                (
                    [Notice::Left.text(lang), Notice::Right.text(lang)][side],
                    if pixel {
                        format!("X:{sx} Y:{sy}")
                    } else {
                        format!("X: {sx}  Y: {sy}")
                    },
                    (sx, sy) != (0, 0),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let r = if compact {
                    let split = 72.;
                    let (offset, width) = if j == 0 {
                        (0., split)
                    } else {
                        (split + 6., w - split - 6.)
                    };
                    Rect::from_min_size(pos2(x + offset, bottom - metrics), vec2(width, metrics))
                } else {
                    Rect::from_min_size(pos2(x, bottom - metrics + j as f32 * 50.), vec2(w, 44.))
                };
                ui.painter().rect_filled(r, 4, PANEL);
                let r = r.shrink2(vec2(if compact { 7. } else { 16. }, 0.));
                label(ui, r, Align2::LEFT_CENTER, name, 15., TEXT);
                let color = if on {
                    CYAN
                } else if pixel {
                    pixel::CREAM
                } else {
                    MUTED
                };
                if pixel {
                    let height = if compact { 10. } else { 13. };
                    let center =
                        r.right_center() - vec2(pixel::glyph::width(&value, height) / 2., 0.);
                    pixel::glyph::draw(&ui.painter_at(r), center, &value, height, color);
                } else {
                    label(ui, r, Align2::RIGHT_CENTER, &value, 15., color);
                }
            }
        }
    }
}
