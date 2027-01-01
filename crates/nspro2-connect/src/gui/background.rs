//! Route shell commands through the same GUI-owned session as the toolbar.
use super::{
    Mode, Notice, Preview, State, egui,
    tray::{Action, State as Badge, Tray},
};
use egui::ViewportCommand as Window;

fn status(state: &State) -> (Badge, Notice) {
    match state {
        State::Idle => (Badge::Offline, Notice::Idle),
        State::Verifying => (Badge::Connecting, Notice::Verify),
        State::Searching => (Badge::Connecting, Notice::Searching),
        State::Connecting => (Badge::Connecting, Notice::Connecting),
        State::Creating => (Badge::Connecting, Notice::Creating),
        State::Connected(_) => (Badge::Connected, Notice::Connected),
        State::Cleaning => (Badge::Connecting, Notice::Cleaning),
        State::Failed(_) | State::VerificationFailed { .. } => (Badge::Failed, Notice::Failed),
    }
}

impl Preview {
    #[cfg(feature = "playback")]
    fn tray_audio(&self) -> Option<super::tray::AudioItem> {
        use crate::app::live::AudioState;
        if self.mode != Mode::Game {
            return None;
        }
        let connected = self.connection.busy();
        let checked = self.audio.enabled();
        let available = !connected
            || (matches!(self.connection.state(), State::Connected(_))
                && match self.connection.audio_state() {
                    AudioState::Waiting
                    | AudioState::Playing
                    | AudioState::Starting
                    | AudioState::Retrying => checked,
                    AudioState::Stopped => !checked,
                    AudioState::Off | AudioState::Failed(_) => false,
                });
        Some(super::tray::AudioItem {
            generation: self.connection.generation(),
            label: super::audio::tray_label(self.locale.language()),
            checked,
            connected,
            available: available && self.can_toggle(),
        })
    }

    pub(super) fn can_toggle(&self) -> bool {
        #[cfg(feature = "offline-bundle")]
        if self
            .files
            .as_ref()
            .is_some_and(super::files::Dialog::running)
        {
            return false;
        }
        self.mode != Mode::Simulation
            && !self.loading()
            && !self.cleaning()
            && !self.connection.blocked()
            && !self.connection.applying()
            && !self.confirm_reset
    }

    pub(super) fn restore(&mut self, ctx: &egui::Context) {
        self.hidden = false;
        ctx.send_viewport_cmd(Window::Visible(true));
        ctx.send_viewport_cmd(Window::Minimized(false));
        // eframe applies the visibility commands at the end of the frame.
        self.focus_on_restore = true;
        ctx.request_repaint();
    }

    pub(super) fn take_restore_focus(&mut self, ctx: &egui::Context) -> bool {
        // A layout retry is still part of the frame that queued Visible.
        ctx.current_pass_index() == 0
            && std::mem::take(&mut self.focus_on_restore)
            && !ctx.input(|i| i.viewport().close_requested())
    }

    fn handle_action(&mut self, ctx: &egui::Context, action: Action) {
        match action {
            Action::Exit => {
                self.exiting = true;
                ctx.send_viewport_cmd(Window::Close);
                if self.hidden {
                    // eframe delivers the close request on the next frame.
                    self.wake.signal();
                }
            }
            Action::Open => self.restore(ctx),
            #[cfg(feature = "playback")]
            Action::Audio { enabled, .. } => {
                // Ignore a stale menu command after a stop, failure or disconnect.
                if self.tray_audio().and_then(|item| item.action()) == Some(action) {
                    self.audio.set_enabled(&self.connection, enabled);
                    ctx.request_repaint();
                }
            }
            Action::Recovered => self.suspended = false,
            Action::Unavailable | Action::Suspended => {
                self.suspended = true;
                if action == Action::Unavailable {
                    self.tray = None;
                }
                if self.hidden {
                    self.restore(ctx);
                }
            }
            Action::Connect(generation) | Action::Disconnect(generation) => {
                // The session may have changed since the native menu opened.
                let connecting = matches!(action, Action::Connect(_));
                if generation != self.connection.generation()
                    || !self.can_toggle()
                    || self.connection.busy() == connecting
                {
                    return;
                }
                if connecting {
                    if matches!(
                        self.error,
                        Some((Notice::MappingError | Notice::CleanupError, _))
                    ) {
                        self.restore(ctx);
                        return;
                    }
                    if self.mode == Mode::Game && self.dll.trim().is_empty() {
                        self.error = Some((Notice::MissingDll, String::new()));
                        self.restore(ctx);
                        return;
                    }
                    self.error = None;
                }
                self.toggle_connection();
                if self.hidden && connecting && self.error.is_some() {
                    self.restore(ctx);
                }
                ctx.request_repaint();
            }
        }
    }

    pub(super) fn background(&mut self, ctx: &egui::Context, new_error: bool) {
        if self.exiting {
            return;
        }
        let (close, minimized) = ctx.input(|i| {
            (
                i.viewport().close_requested(),
                i.viewport().minimized == Some(true),
            )
        });
        if self.tray.is_some()
            && !self.suspended
            && (if close {
                self.close_to_tray
            } else {
                minimized && !self.hidden && !self.focus_on_restore
            })
        {
            if close {
                ctx.send_viewport_cmd(Window::CancelClose);
            }
            self.hidden = true;
            ctx.send_viewport_cmd(Window::Visible(false));
        } else if close {
            self.exiting = true;
            return;
        }
        while let Some(action) = self.tray.as_ref().and_then(Tray::try_recv) {
            self.handle_action(ctx, action);
            if self.exiting {
                return;
            }
        }
        if self
            .instance
            .as_ref()
            .is_some_and(|listener| listener.take_open())
            || (self.hidden && new_error)
        {
            self.restore(ctx);
        }
        let enabled = self.can_toggle();
        let busy = self.connection.busy();
        #[cfg(feature = "playback")]
        let audio = self.tray_audio();
        if let Some(tray) = &mut self.tray {
            let lang = self.locale.language();
            let (badge, notice) = status(self.connection.state());
            let mut tooltip = format!("NSPro2 Connect — {}", notice.text(lang));
            if let Some(reading) = super::battery::Reading::from_state(self.connection.state()) {
                tooltip.push_str(" · ");
                tooltip.push_str(&reading.text(lang));
            }
            tray.update(
                self.connection.generation(),
                badge,
                [
                    tooltip,
                    Notice::OpenWindow.text(lang).into(),
                    Notice::Connect.text(lang).into(),
                    Notice::Disconnect.text(lang).into(),
                    Notice::Exit.text(lang).into(),
                ],
                enabled && !busy,
                enabled && busy,
                #[cfg(feature = "playback")]
                audio,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::live::Connection;

    #[test]
    #[cfg(feature = "playback")]
    fn tray_audio_matches_game_preference_and_ignores_stale_actions() {
        let ctx = egui::Context::default();
        let mut app = Preview::default();
        let disable = app.tray_audio().unwrap().action().unwrap();
        assert_eq!(
            disable,
            Action::Audio {
                generation: 0,
                enabled: false,
                connected: false
            }
        );
        app.handle_action(&ctx, disable);
        app.handle_action(&ctx, disable);
        assert!(!app.audio.enabled());
        let enable = app.tray_audio().unwrap().action().unwrap();
        app.mode = Mode::Input;
        assert!(app.tray_audio().is_none());
        app.handle_action(&ctx, enable);
        assert!(!app.audio.enabled());
        app.mode = Mode::Game;
        app.handle_action(&ctx, enable);
        assert!(app.audio.enabled());
        let (connection, _updates) = Connection::game_fixture();
        app.connection = connection;
        app.handle_action(&ctx, disable);
        assert!(app.audio.enabled());
        let worker = app
            .connection
            .prepare_audio(app.audio.request(Mode::Game))
            .unwrap();
        worker
            .state
            .send_replace(crate::app::live::AudioState::Playing);
        let stale = Action::Audio {
            generation: 0,
            enabled: false,
            connected: true,
        };
        app.handle_action(&ctx, stale);
        assert!(!*worker.stop.borrow());
        assert!(app.audio.enabled());
        let stop = app.tray_audio().unwrap().action().unwrap();
        app.handle_action(&ctx, stop);
        assert!(*worker.stop.borrow());
        assert!(app.tray_audio().unwrap().action().is_none());
        worker
            .state
            .send_replace(crate::app::live::AudioState::Stopped);
        let resume = app.tray_audio().unwrap().action().unwrap();
        app.handle_action(&ctx, resume);
        assert!(!*worker.stop.borrow());
        assert!(app.audio.enabled());
    }

    #[test]
    fn hidden_idle_resume_rejects_old_menu_and_accepts_fresh_connect() {
        let ctx = egui::Context::default();
        let gate = crate::app::live::PowerGate::default();
        let mut app = Preview {
            hidden: true,
            connection: Connection::with_power(gate.clone()),
            ..Default::default()
        };
        let old = Action::Connect(app.connection.generation());
        assert!(!app.needs_background_timer());
        gate.suspend();
        gate.resume();
        app.advance(&ctx);
        app.handle_action(&ctx, old);
        assert!(app.error.is_none());
        app.handle_action(&ctx, Action::Connect(app.connection.generation()));
        assert_eq!(app.error.as_ref().unwrap().0, Notice::MissingDll);
    }

    #[test]
    fn stale_actions_never_reverse_a_session_transition() {
        let ctx = egui::Context::default();
        let mut app = Preview::default();
        app.handle_action(&ctx, Action::Disconnect(0));
        assert!(!app.connection.busy());
        app.connection.reset_for_mode_change();
        app.handle_action(&ctx, Action::Connect(0));
        assert!(app.error.is_none());
        app.handle_action(&ctx, Action::Connect(1));
        assert_eq!(app.error.as_ref().unwrap().0, Notice::MissingDll);
        app.mode = Mode::Simulation;
        assert!(!app.can_toggle());
        app.mode = Mode::Game;
        let (connection, _updates) = Connection::game_fixture();
        app.connection = connection;
        app.handle_action(&ctx, Action::Connect(0));
        assert_eq!(status(app.connection.state()).0, Badge::Connected);
        app.handle_action(&ctx, Action::Disconnect(0));
        assert_eq!(status(app.connection.state()).0, Badge::Connected);
        app.handle_action(&ctx, Action::Disconnect(1));
        assert!(!app.can_toggle());
        assert_eq!(status(app.connection.state()).1, Notice::Cleaning);
    }

    #[test]
    fn open_defers_focus_until_after_showing_the_window() {
        let ctx = egui::Context::default();
        let mut app = Preview {
            hidden: true,
            ..Default::default()
        };
        let mut passes = 0;
        let _ = crate::gui::test_frame(&ctx, Default::default(), |ui| {
            let ctx = ui.ctx();
            assert!(!app.take_restore_focus(ctx));
            if passes == 0 {
                app.handle_action(ctx, Action::Open);
                ctx.request_discard("layout after restore");
            }
            passes += 1;
        });
        assert_eq!(passes, 2);
        assert!(!app.hidden);
        let _ = crate::gui::test_frame(&ctx, Default::default(), |ui| {
            let ctx = ui.ctx();
            assert!(app.take_restore_focus(ctx));
            assert!(!app.take_restore_focus(ctx));
        });
    }

    #[test]
    fn retry_preserves_mapping_warning() {
        let ctx = egui::Context::default();
        let mut app = Preview {
            hidden: true,
            error: Some((Notice::MappingError, "pending".into())),
            ..Default::default()
        };
        app.handle_action(&ctx, Action::Connect(0));
        assert!(!app.hidden);
        assert_eq!(app.error.unwrap().0, Notice::MappingError);
    }

    #[test]
    fn shell_loss_restores_and_exit_ignores_preference() {
        let ctx = egui::Context::default();
        let mut app = Preview {
            hidden: true,
            close_to_tray: true,
            ..Default::default()
        };
        app.handle_action(&ctx, Action::Suspended);
        assert!(app.suspended && !app.hidden);
        app.handle_action(&ctx, Action::Recovered);
        assert!(!app.suspended);
        app.hidden = true;
        app.handle_action(&ctx, Action::Unavailable);
        assert!(!app.hidden);
        app.handle_action(&ctx, Action::Exit);
        assert!(app.exiting);
    }
}
