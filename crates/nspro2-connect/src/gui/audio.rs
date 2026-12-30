//! Game audio defaults on at launch. Changes last until the GUI exits.
use super::Mode;
use super::{Connection, HEIGHT, Language, Rect, Ui, egui, vec2};
use crate::app::live::AudioState;

messages! {
    HeadphoneAudio => ["Headphone audio","耳機音訊","耳机音频","ヘッドホン音声","헤드폰 오디오"],
    Share => ["Send audio to headphones","聲音傳至耳機","声音传至耳机","ヘッドホンに音声を送る","헤드폰으로 소리 전송"],
    Prepare => ["Keep headphones off your ears at first. Plugging in starts or resumes audio. After Stop, select Resume to play again.","開始時先別戴上耳機。插入或重新插入即自動播放。手動停播後，按「恢復播放」即可繼續。","开始时先别戴上耳机。插入或重新插入即自动播放。手动停止后，点击“恢复播放”即可继续。","最初は耳から外してください。差し込むたびに自動再生します。停止後は「再生を再開」を押してください。","처음에는 헤드폰을 벗어 두세요. 꽂을 때마다 자동으로 재생됩니다. 중지 후에는 ‘재생 재개’를 누르세요."],
    Waiting => ["Plug in headset","等待插入耳機","等待插入耳机","イヤホン待ち","헤드폰 연결 대기 중"],
    Starting => ["Starting audio","音訊啟動中","正在启动音频","音声を開始中","오디오 시작 중"],
    Retrying => ["Headphone audio interrupted. Retrying automatically.","耳機音訊中斷，正在自動重試。","耳机音频中断，正在自动重试。","ヘッドホンの音声が途切れました。自動で再試行しています。","헤드폰 오디오가 끊겼습니다. 자동으로 다시 시도하는 중입니다."],
    Playing => ["Sending all Windows default output","正在傳送 Windows 預設輸出的所有聲音","正在传送 Windows 默认输出的所有声音","Windows の既定出力の全音声を送信中","Windows 기본 출력의 모든 소리 전송 중"],
    Stop => ["Stop","停播","停止播放","停止","중지"],
    Stopped => ["Audio stopped","已停播","已停止播放","音声を停止しました","오디오가 중지되었습니다"],
    Resume => ["Resume","恢復播放","恢复播放","再生を再開","재생 재개"],
    Failed => ["Audio failed. Check headphones and Windows output, then reconnect with audio enabled.","音訊失敗。請檢查耳機和 Windows 輸出，再勾選音訊並重新連線。","音频失败。请检查耳机和 Windows 输出，再勾选音频并重新连接。","音声エラー。ヘッドホンと Windows 出力を確認し、音声を有効にして再接続してください。","오디오 오류입니다. 헤드폰과 Windows 출력을 확인하고 오디오를 켠 후 다시 연결하세요."],
    Gain => ["Gain","增益","增益","ゲイン","게인"],
    Off => ["Headphone audio off","耳機音訊已關閉","耳机音频已关闭","ヘッドホン音声オフ","헤드폰 오디오 꺼짐"],
}

pub(super) fn tray_label(lang: Language) -> &'static str {
    Msg::HeadphoneAudio.text(lang)
}

pub(super) enum Layout {
    Options(Option<Msg>),
    Resume,
    Status(Msg),
}

pub(super) struct Controls {
    enabled: bool,
    gain: u8,
    failed: bool,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            enabled: true,
            gain: 5,
            failed: false,
        }
    }
}

impl Controls {
    pub(super) fn request(&self, mode: Mode) -> Option<(u8, bool)> {
        (mode == Mode::Game).then_some((self.gain, self.enabled))
    }

    pub(super) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(super) fn set_enabled(&mut self, connection: &Connection, enabled: bool) {
        self.enabled = enabled;
        if connection.busy() {
            if enabled {
                connection.resume_audio();
            } else {
                connection.stop_audio();
            }
        }
    }

    pub(super) fn observe_failure(&mut self, state: AudioState) -> bool {
        let failed = matches!(state, AudioState::Failed(_));
        let changed = failed && !self.failed;
        if changed {
            self.enabled = false;
        }
        self.failed = failed;
        changed
    }

    pub(super) fn layout(&self, connection: &Connection) -> Layout {
        if !connection.busy() {
            return Layout::Options(None);
        }
        match (connection.audio_state(), self.enabled) {
            (AudioState::Starting, true) => Layout::Options(Some(Msg::Starting)),
            (AudioState::Retrying, true) => Layout::Options(Some(Msg::Retrying)),
            (AudioState::Waiting, true) => Layout::Options(Some(Msg::Waiting)),
            (AudioState::Playing, true) => Layout::Options(None),
            (AudioState::Stopped, false) => Layout::Resume,
            (AudioState::Failed(_), _) => Layout::Status(Msg::Failed),
            (AudioState::Waiting, false) => Layout::Status(Msg::Waiting),
            (AudioState::Playing, false) => Layout::Status(Msg::Playing),
            (AudioState::Stopped, true) => Layout::Status(Msg::Stopped),
            _ => Layout::Options(Some(Msg::Off)),
        }
    }

    pub(super) fn show_resume(
        &mut self,
        ui: &mut Ui,
        row: Rect,
        lang: Language,
        connection: &Connection,
    ) {
        ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt("headphones")
                .max_rect(row)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                if ui
                    .button(Msg::Resume.text(lang))
                    .on_hover_text(Msg::Prepare.text(lang))
                    .clicked()
                {
                    self.set_enabled(connection, true);
                }
            },
        );
    }

    pub(super) fn failed(&self) -> bool {
        self.failed
    }

    pub(super) fn show_status(ui: &mut Ui, body: &mut Rect, lang: Language, label: Msg) {
        let response = ui.scope_builder(egui::UiBuilder::new().max_rect(*body), |ui| {
            if label == Msg::Failed {
                ui.colored_label(super::ERROR, label.text(lang))
            } else {
                ui.label(label.text(lang))
            }
        });
        body.min.y += response.response.rect.height().max(HEIGHT) + 6.;
    }

    // Returns true when the gain controls need a second row.
    pub(super) fn show_options(
        &mut self,
        ui: &mut Ui,
        row: Rect,
        lang: Language,
        connection: &Connection,
        status: Option<Msg>,
        right: f32,
    ) -> bool {
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        let active = connection.busy();
        let remaining = ui
            .scope_builder(egui::UiBuilder::new().max_rect(row).layout(layout), |ui| {
                if let Some(status) = status {
                    ui.label(status.text(lang));
                } else if !active {
                    ui.add_enabled(
                        !connection.blocked(),
                        egui::Checkbox::new(&mut self.enabled, Msg::Share.text(lang)),
                    );
                }
                ui.available_rect_before_wrap()
            })
            .inner;
        if !self.enabled || status == Some(Msg::Off) {
            return false;
        }
        let gain = Msg::Gain.text(lang);
        let width = |text: &str, style: egui::TextStyle| {
            ui.painter()
                .layout_no_wrap(
                    text.to_owned(),
                    style.resolve(ui.style()),
                    ui.visuals().text_color(),
                )
                .size()
                .x
        };
        let spacing = ui.spacing();
        let stop = Msg::Stop.text(lang);
        let button_width = if active {
            width(stop, egui::TextStyle::Button)
                + 2. * spacing.button_padding.x
                + spacing.item_spacing.x
        } else {
            0.
        };
        // Reserve the percentage field and keep the slider usable.
        let fixed =
            width(gain, egui::TextStyle::Body) + 2. * spacing.item_spacing.x + 52. + button_width;
        let wrap = remaining.width() < fixed + 44.;
        let area = if wrap {
            let mut next = row.translate(vec2(0., 44.));
            next.max.x = right;
            next
        } else {
            remaining
        };
        ui.scope_builder(egui::UiBuilder::new().max_rect(area).layout(layout), |ui| {
            ui.spacing_mut().slider_width = ui
                .spacing()
                .slider_width
                .min((area.width() - fixed).max(44.));
            ui.label(gain);
            self.gain_control(ui, connection, active);
            if active {
                let button = ui.button(stop);
                if status.is_none() {
                    button.clone().on_hover_text(Msg::Playing.text(lang));
                }
                if button.clicked() {
                    self.set_enabled(connection, false);
                }
            }
        });
        wrap
    }

    fn gain_control(&mut self, ui: &mut Ui, connection: &Connection, active: bool) {
        if ui
            .add(egui::Slider::new(&mut self.gain, 1..=20).suffix("%"))
            .changed()
            && active
        {
            connection.set_gain(self.gain);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suspend_deadline_preserves_audio_preference_and_gain_without_error_hint() {
        use crate::app::live::{AudioFailure, PowerGate};
        use crate::gui::Preview;

        for enabled in [true, false] {
            let gate = PowerGate::default();
            let (connection, _updates) = Connection::game_fixture_with_power(gate.clone());
            let mut app = Preview {
                connection,
                hidden: true,
                ..Default::default()
            };
            app.audio.gain = 9;
            app.audio.enabled = enabled;
            let worker = app
                .connection
                .prepare_audio(app.audio.request(Mode::Game))
                .unwrap();
            worker
                .state
                .send_replace(AudioState::Failed(AudioFailure::BleDeadline));
            gate.suspend();
            gate.resume();
            drop(worker);
            let ctx = egui::Context::default();
            app.advance(&ctx);
            app.advance(&ctx);
            assert!(app.hidden);
            assert!(!app.audio.failed);
            assert_eq!(app.audio.request(Mode::Game), Some((9, enabled)));
            assert_eq!(app.connection.audio_state(), AudioState::Off);
        }
    }

    #[test]
    fn game_audio_defaults_on_and_retains_gain_across_reconnects() {
        let mut controls = Controls::default();
        assert_eq!(controls.request(Mode::Game), Some((5, true)));
        controls.gain = 3;
        assert_eq!(controls.request(Mode::Input), None);
        assert_eq!(controls.request(Mode::Simulation), None);
        assert_eq!(controls.request(Mode::Game), Some((3, true)));
        assert_eq!(controls.request(Mode::Game), Some((3, true)));
    }

    #[test]
    fn idle_tray_toggle_preserves_gain_and_changes_the_next_request() {
        let mut controls = Controls::default();
        let connection = Connection::default();
        controls.gain = 3;
        controls.set_enabled(&connection, false);
        assert!(!controls.enabled());
        assert_eq!(controls.request(Mode::Game), Some((3, false)));
        assert_eq!(Controls::default().request(Mode::Game), Some((5, true)));
        controls.set_enabled(&connection, true);
        assert!(controls.enabled());
        assert_eq!(controls.request(Mode::Game), Some((3, true)));
    }

    #[test]
    fn report_audio_failure_once_per_transition() {
        let mut controls = Controls::default();
        let failure = AudioState::Failed(crate::app::live::AudioFailure::JackTimeout);
        assert!(controls.observe_failure(failure));
        assert_eq!(controls.request(Mode::Game), Some((5, false)));
        controls.enabled = true;
        assert!(!controls.observe_failure(failure));
        assert_eq!(controls.request(Mode::Game), Some((5, true)));
        assert!(!controls.observe_failure(AudioState::Starting));
        assert!(controls.observe_failure(failure));
        assert_eq!(controls.request(Mode::Game), Some((5, false)));
    }
}
