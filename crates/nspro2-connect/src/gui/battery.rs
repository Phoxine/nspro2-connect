//! Show the controller's reported tier without implying a charge percentage.
use super::{Align2, CYAN, Language, Rect, SUCCESS, State, Ui, egui, label, vec2};

messages! {
    Level => ["Battery level", "電量級別", "电量级别", "電池レベル", "배터리 단계"],
    Charging => ["Charging", "充電中", "充电中", "充電中", "충전 중"],
    Hint => ["The controller reports levels without a percentage.", "手把回報的級別，無法換算為百分比", "手柄报告的级别，无法换算为百分比", "コントローラーの報告値です。百分率ではありません", "컨트롤러가 보고한 단계이며 백분율이 아닙니다"],
    Unknown => ["Unknown", "未知", "未知", "不明", "알 수 없음"],
}

#[derive(Clone, Copy)]
pub(super) struct Reading {
    level: Option<u8>,
    charging: bool,
}

impl Reading {
    pub(super) fn from_state(state: &State) -> Option<Self> {
        let State::Connected(snapshot) = state else {
            return None;
        };
        let power = snapshot.power?;
        Some(Self {
            level: power.level,
            charging: power.charging,
        })
    }

    pub(super) fn text(self, lang: Language) -> String {
        let level = self.level.map_or_else(
            || Msg::Unknown.text(lang).to_owned(),
            |level| level.to_string(),
        );
        let mut text = format!("{} {level}", Msg::Level.text(lang));
        if self.charging {
            text.push_str(" · ");
            text.push_str(Msg::Charging.text(lang));
        }
        text
    }

    pub(super) fn show(self, ui: &mut Ui, row: Rect, lang: Language, compact: bool) -> f32 {
        // The number is the raw tier. A proportional fill would suggest a
        // calibrated maximum or equally spaced steps.
        let color = if self.charging { SUCCESS } else { CYAN };
        let cell = Rect::from_center_size(row.left_center() + vec2(17., 0.), vec2(34., 22.));
        ui.painter().rect_stroke(
            cell,
            4.,
            egui::Stroke::new(1.5_f32, color),
            egui::StrokeKind::Inside,
        );
        ui.painter().rect_filled(
            Rect::from_center_size(cell.right_center() + vec2(2.5, 0.), vec2(3., 9.)),
            1.,
            color,
        );
        let digit = self.level.map_or_else(|| "?".to_owned(), |v| v.to_string());
        label(ui, cell, Align2::CENTER_CENTER, &digit, 15., color);
        let caption = if self.charging {
            Msg::Charging
        } else {
            Msg::Level
        };
        let bounds = if compact {
            cell
        } else {
            ui.painter().text(
                cell.right_center() + vec2(12., 0.),
                Align2::LEFT_CENTER,
                caption.text(lang),
                egui::FontId::proportional(15.),
                color,
            )
        };
        ui.interact(
            cell.union(bounds),
            ui.scope_id().with("battery"),
            egui::Sense::hover(),
        )
        .on_hover_text(format!("{}\n{}", self.text(lang), Msg::Hint.text(lang)));
        bounds.right() + 12.
    }
}

#[test]
fn live_tiers_clear_on_disconnect_and_only_the_charging_bit_marks_charging() {
    use nspro2_core::{
        controller::Snapshot,
        protocol::{INPUT, battery},
    };
    let text = |byte| {
        let mut report = [0; 15];
        report[1] = byte;
        Reading::from_state(&State::Connected(Snapshot {
            power: battery::power(INPUT, &report),
            ..Default::default()
        }))
        .unwrap()
        .text(Language::Traditional)
    };
    assert_eq!(text(0), "電量級別 0");
    assert_eq!(text(0x18), "電量級別 6");
    assert_eq!(text(0x21), "電量級別 8");
    assert_eq!(text(0x23), "電量級別 8 · 充電中");
    assert_eq!(text(0x2a), "電量級別 未知 · 充電中");
    for state in [
        State::Idle,
        State::Cleaning,
        State::Searching,
        State::Connected(Snapshot::default()),
    ] {
        assert!(Reading::from_state(&state).is_none());
    }
}
