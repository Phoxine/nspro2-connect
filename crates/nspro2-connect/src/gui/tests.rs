use super::*;
use egui::{Event, Modifiers, PointerButton, RawInput};

#[test]
fn verification_errors_select_localized_recovery_guidance() {
    use crate::virtual_gamepad::preflight::Kind;
    use Language::*;

    for (kind, expected) in [
        (Kind::MissingSdk, Notice::MissingDll),
        (Kind::InvalidSdk, Notice::InvalidSdk),
        (Kind::MissingDriver, Notice::MissingDriver),
        (Kind::Device, Notice::Device),
        (Kind::Version, Notice::DriverVersion),
        (Kind::Denied, Notice::Denied),
        (Kind::SignIn, Notice::SignIn),
        (Kind::Query, Notice::Query),
    ] {
        let notice = Notice::verification(kind);
        assert_eq!(notice, expected);
        for lang in [Traditional, Simplified, Japanese, Korean] {
            assert_ne!(notice.text(lang), notice.text(English), "{kind:?} {lang:?}");
        }
    }
}

fn finish_attempt(app: &mut Preview, ctx: &egui::Context) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while app.connection.busy() {
        assert!(Instant::now() < deadline, "{:?}", app.connection.state());
        app.poll_connection(ctx);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn cancelling_verification_suppresses_late_errors_and_retry_checks_again() {
    let ctx = egui::Context::default();
    let mut app = Preview {
        dll: "wrong.dll".into(),
        ..Default::default()
    };
    app.toggle_connection();
    assert_eq!(app.connection.state(), &State::Verifying);
    app.toggle_connection();
    finish_attempt(&mut app, &ctx);
    assert_eq!(app.connection.state(), &State::Idle);
    assert!(app.error.is_none());

    app.toggle_connection();
    finish_attempt(&mut app, &ctx);
    assert_eq!(app.error.take().unwrap().0, Notice::InvalidSdk);
    assert!(app.can_toggle());
    app.dll.clear();
    app.mode = Mode::Input;
    assert!(app.can_toggle());
    app.mode = Mode::Simulation;
    app.toggle_connection();
    assert!(!app.connection.busy());
    assert!(app.error.is_none());
}

#[test]
fn primary_action_paints_dark_text_on_orange() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let output = crate::gui::test_frame(&ctx, RawInput::default(), |root| {
        egui::CentralPanel::default().show(root, |ui| {
            ui.add(primary_button("Apply"));
        });
    });
    let mut fill = None;
    let mut label = None;
    for item in output.shapes {
        match item.shape {
            egui::Shape::Rect(rect) if rect.fill == PRIMARY => fill = Some(rect.rect),
            egui::Shape::Text(text) if text.galley.text() == "Apply" => {
                let color = text
                    .override_text_color
                    .unwrap_or(text.galley.job.sections[0].format.color);
                assert_eq!(color, BG);
                label = Some(text.pos);
            }
            _ => {}
        }
    }
    assert!(fill.unwrap().contains(label.unwrap()));
}

#[test]
fn visible_session_schedules_a_delayed_repaint() {
    let ctx = egui::Context::default();
    for _ in 0..3 {
        let _ = crate::gui::test_frame(&ctx, RawInput::default(), |_| {});
    }
    for remaining in [
        Duration::from_nanos(16_666_667),
        Duration::from_millis(3),
        Duration::ZERO,
    ] {
        let output = crate::gui::test_frame(&ctx, RawInput::default(), |ui| {
            schedule_poll(ui.ctx(), remaining)
        });
        assert_eq!(
            output.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
            remaining
        );
    }
}

#[test]
fn hidden_idle_window_only_polls_while_work_is_pending() {
    let mut app = Preview {
        hidden: true,
        ..Default::default()
    };
    assert!(!app.needs_background_timer());
    app.save_close_to_tray();
    assert!(app.needs_background_timer());
    // No storage worker in the fixture. Polling consumes the disconnected reply.
    app.poll_storage(&egui::Context::default());
    assert!(!app.needs_background_timer());

    let (session, _commands) = Connection::game_fixture();
    app.connection = session;
    assert!(app.needs_background_timer());
    app.hidden = false;
    assert!(!app.needs_background_timer());
    app.hidden = true;
    app.connection.shutdown().unwrap();
    assert!(!app.needs_background_timer());
}

#[test]
fn mapping_timeout_reported_by_both_channels_appears_once() {
    let mut app = Preview::default();
    app.session_error(Notice::MappingError, "timeout".into());
    app.session_error(Notice::ConnectionError, "timeout".into());
    let (notice, details) = app.error.take().unwrap();
    assert!(notice == Notice::MappingError);
    assert_eq!(details, "timeout");
}

#[test]
fn interrupted_apply_keeps_retry_guidance_unless_cleanup_failed() {
    for (failure, action) in [
        (Notice::ConnectionError, Notice::MappingError),
        (Notice::CleanupError, Notice::CleanupError),
    ] {
        for order in [
            [failure, Notice::MappingError],
            [Notice::MappingError, failure],
        ] {
            let mut app = Preview::default();
            app.session_error(order[0], "first".into());
            app.session_error(order[1], "second".into());
            let (notice, details) = app.error.take().unwrap();
            assert!(notice == action);
            assert_eq!(details, "first\nsecond");
        }
    }
}

#[test]
fn physical_snapshot_ignores_simulation_and_preserves_calibrated_values() {
    let ctx = egui::Context::default();
    let mut preview = Preview::default();
    let frame = |preview: &Preview| {
        let mut result = Snapshot::default();
        let pos = pos2(134., 54.);
        let input = RawInput {
            events: vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
                Event::Key {
                    key: Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let _ = crate::gui::test_frame(&ctx, input, |root| {
            egui::CentralPanel::default().show(root, |ui| {
                result =
                    preview.draw_input(ui, Rect::from_min_size(egui::Pos2::ZERO, vec2(600., 430.)));
            });
        });
        result
    };
    assert_eq!(frame(&preview), Snapshot::default());
    assert!(preview.mode == Mode::Game);
    assert_eq!(preview.active.layout, Layout::Position);
    preview.mode = Mode::Input;
    assert_eq!(frame(&preview), Snapshot::default());
    preview.mode = Mode::Simulation;
    assert!(frame(&preview).pressed[1]);
    let mut snapshot = Snapshot {
        sticks: [(1234, -4321), (i16::MAX, 0)],
        ..Default::default()
    };
    snapshot.pressed[16] = true;
    preview.connection = Connection::fixture(snapshot);
    assert_eq!(frame(&preview), snapshot);
}

#[test]
fn labels_follow_physical_layout_and_extra_defaults() {
    for (layout, expected) in [
        (Layout::Position, ["Xbox A", "Xbox B", "Xbox X", "Xbox Y"]),
        (Layout::Name, ["Xbox B", "Xbox A", "Xbox Y", "Xbox X"]),
    ] {
        let mut config = Config::default();
        config.layout = layout;
        assert_eq!(
            [0, 1, 2, 3].map(|i| output(&config, i, Language::Traditional)),
            expected
        );
        assert_eq!(
            output(&config, 16, Language::Traditional),
            "截圖 F12（點按）"
        );
        for i in 17..21 {
            assert_eq!(output(&config, i, Language::Traditional), "未指派");
        }
    }
}

#[test]
fn simultaneous_preview_keys_clear_on_focus_loss() {
    let mut input = egui::InputState::default();
    input.focused = true;
    input.keys_down.extend([Key::A, Key::Space, Key::Q]);
    let (buttons, sticks) = keyboard(&input, false);
    assert!(buttons[1] && buttons[16] && buttons[13]);
    assert_eq!(buttons.iter().filter(|&&b| b).count(), 3);
    assert_eq!(sticks, [Vec2::ZERO; 2]);
    input.focused = false;
    assert_eq!(keyboard(&input, false).0, [false; 21]);
}

#[test]
fn focused_pad_button_owns_space_and_enter() {
    for (key, shortcut) in [(Key::Space, 16), (Key::Enter, 6)] {
        let ctx = egui::Context::default();
        let frame = |event: Option<(Key, bool)>| {
            let mut pressed = [false; 21];
            let input = RawInput {
                events: event
                    .into_iter()
                    .map(|(key, pressed)| Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    })
                    .collect(),
                ..Default::default()
            };
            let _ = crate::gui::test_frame(&ctx, input, |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    pressed = preview_input(ui).0;
                    pad::show(ui, ui.max_rect(), &mut pressed, &mut [Vec2::ZERO; 2], true);
                });
            });
            pressed
        };
        let mut expected = [false; 21];
        expected[shortcut] = true;
        assert_eq!(frame(Some((key, true))), expected);
        frame(Some((key, false)));
        frame(Some((Key::Tab, true)));
        frame(Some((Key::Tab, false)));
        expected[shortcut] = false;
        expected[0] = true;
        assert_eq!(frame(Some((key, true))), expected);
        assert_eq!(frame(None), expected, "holding {key:?} between events");
        assert_eq!(frame(Some((key, false))), [false; 21]);
    }
}

#[test]
fn pixel_pad_buttons_match_their_visible_positions() {
    for (pos, expected) in [
        (pos2(134., 54.), 12),
        (pos2(466., 54.), 4),
        (pos2(505., 68.), 4),
        (pos2(440., 85.), 21),
        (pos2(160., 85.), 21),
        (pos2(108., 19.), 13),
        (pos2(492., 19.), 5),
        (pos2(261., 157.), 16),
        (pos2(300., 255.), 20),
        (pos2(217., 227.), 21),
        (pos2(217., 255.), 8),
        (pos2(245., 227.), 9),
        (pos2(189., 227.), 10),
        (pos2(217., 199.), 11),
        // Below the pixel buttons, inside the previous C and down targets.
        (pos2(300., 279.), 21),
        (pos2(217., 279.), 21),
    ] {
        let ctx = egui::Context::default();
        let mut pressed = [false; 21];
        for events in [
            vec![],
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        ] {
            let _ = crate::gui::test_frame(
                &ctx,
                RawInput {
                    events,
                    ..Default::default()
                },
                |root| {
                    egui::CentralPanel::default().show(root, |ui| {
                        pad::show(
                            ui,
                            Rect::from_min_size(pos2(0., 0.), vec2(600., 430.)),
                            &mut pressed,
                            &mut [Vec2::ZERO; 2],
                            true,
                        );
                    });
                },
            );
        }
        // Index 21 is outside the button array and represents empty shell.
        assert_eq!(pressed, std::array::from_fn(|i| i == expected), "{pos:?}");
    }
}

#[test]
fn dragging_each_pixel_stick_clamps_and_recenters_without_clicking_l3_or_r3() {
    for (index, center) in [pos2(138., 158.), pos2(383., 227.)].into_iter().enumerate() {
        check_stick_drag(index, center);
    }
}

fn check_stick_drag(index: usize, center: egui::Pos2) {
    let ctx = egui::Context::default();
    let frame = |events| {
        let mut buttons = [false; 21];
        let mut sticks = [Vec2::ZERO; 2];
        let _ = crate::gui::test_frame(
            &ctx,
            RawInput {
                events,
                ..Default::default()
            },
            |root| {
                egui::CentralPanel::default().show(root, |ui| {
                    pad::show(
                        ui,
                        Rect::from_min_size(pos2(0., 0.), vec2(600., 430.)),
                        &mut buttons,
                        &mut sticks,
                        true,
                    );
                });
            },
        );
        assert_eq!(buttons, [false; 21]);
        assert_eq!(sticks[1 - index], Vec2::ZERO);
        xbox_stick(sticks[index].x, sticks[index].y)
    };
    let click = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let up = center - vec2(0., 100.);
    frame(vec![]);
    assert_eq!(
        frame(vec![Event::PointerMoved(center), click(center, true)]),
        (0, 0)
    );
    let drag = |x, y| frame(vec![Event::PointerMoved(center + vec2(x, y))]);
    assert_eq!(drag(4., 0.), (0, 0));
    assert_eq!(drag(-100., 0.), (i16::MIN, 0));
    assert_eq!(drag(100., 0.), (i16::MAX, 0));
    assert_eq!(drag(0., 100.), (0, i16::MIN));
    assert_eq!(drag(-100., -100.), (-23170, 23170));
    assert_eq!(drag(0., -100.), (0, i16::MAX));
    assert_eq!(frame(vec![click(up, false)]), (0, 0));
}

#[test]
fn preview_edits_wait_for_apply_and_cancel_restores_last_confirmation() {
    use nspro2_core::controller::Mapping;
    for mode in [Mode::Simulation, Mode::Input] {
        let mut preview = Preview {
            mode,
            settings: true,
            ..Default::default()
        };
        if mode == Mode::Input {
            preview.connection = Connection::fixture(Snapshot::default());
        }
        preview.draft.layout = Layout::Name;
        preview
            .draft
            .assign(20, Some(Mapping::Key("Space")))
            .unwrap();
        assert_eq!(output(&preview.active, 20, Language::Traditional), "未指派");
        preview.back();
        assert!(preview.confirm_back && preview.settings);
        preview.discard();
        assert!(!preview.confirm_back && preview.settings);
        assert_eq!(preview.draft, Config::default());

        preview.draft.layout = Layout::Name;
        preview
            .draft
            .assign(20, Some(Mapping::Key("Space")))
            .unwrap();
        preview.apply(false);
        assert!(preview.settings);
        assert_eq!(preview.active, preview.draft);
        assert_eq!(
            output(&preview.active, 20, Language::Traditional),
            "鍵盤 Space"
        );
        assert!(!preview.connection.busy());
        preview.draft.reset();
        assert_ne!(preview.draft, preview.active);
        preview.discard();
        assert_eq!(preview.draft.layout, Layout::Name);
        preview.draft.reset();
        preview.back();
        preview.apply(true);
        assert!(!preview.settings && !preview.confirm_back);
        assert_eq!(preview.active, Config::default());
        preview.settings = true;
        preview.back();
        assert!(!preview.settings && !preview.confirm_back);
    }
}

#[test]
fn editor_categories_cover_every_button_once_at_minimum_window_size() {
    let mut seen = [false; SOURCES.len()];
    let ctx = egui::Context::default();
    for (category, (_, buttons)) in editor::CATEGORIES.iter().enumerate() {
        let mut preview = Preview {
            category,
            settings: true,
            ..Default::default()
        };
        for &i in *buttons {
            assert!(!seen[i]);
            seen[i] = true;
            preview
                .draft
                .assign(i, Some(nspro2_core::controller::Mapping::Off))
                .unwrap();
        }
        let _ = crate::gui::test_frame(&ctx, RawInput::default(), |root| {
            egui::CentralPanel::default().show(root, |ui| {
                preview.settings(ui, Rect::from_min_size(pos2(24., 62.), vec2(692., 482.)));
            });
        });
        assert_ne!(preview.draft, preview.active);
    }
    assert!(seen.into_iter().all(|s| s));
}

#[test]
fn language_changes_preserve_session_and_edits_at_each_scale() {
    use Language::*;
    use i18n::LanguagePreference::{Manual, System};
    let snapshot = Snapshot {
        power: Some(nspro2_core::protocol::battery::Power {
            raw: 0x18,
            level: Some(6),
            external: false,
            charging: false,
        }),
        sticks: [(i16::MIN, i16::MIN); 2],
        ..Default::default()
    };
    let mut preview = Preview {
        connection: Connection::fixture_without_rumble(snapshot),
        dll: format!(r"C:\{}WinUHidDevs.dll", r"long folder\".repeat(30)),
        ..Default::default()
    };
    preview.active.layout = Layout::Name;
    #[cfg(feature = "playback")]
    let _playback = {
        let worker = preview.connection.prepare_audio(Some((20, true))).unwrap();
        worker
            .state
            .send_replace(crate::app::live::AudioState::Playing);
        worker
    };
    preview
        .active
        .assign(
            nspro2_core::controller::CAPTURE,
            Some(nspro2_core::controller::Mapping::Tap("Backspace")),
        )
        .unwrap();
    preview
        .draft
        .assign(1, Some(nspro2_core::controller::Mapping::Off))
        .unwrap();
    let active = preview.active.clone();
    let draft = preview.draft.clone();
    let mut idle = Preview {
        active: active.clone(),
        draft: draft.clone(),
        dll: preview.dll.clone(),
        ..Default::default()
    };
    let mut input_test = Preview {
        mode: Mode::Input,
        connection: Connection::fixture(snapshot),
        active: active.clone(),
        draft: draft.clone(),
        ..Default::default()
    };
    let ctx = egui::Context::default();
    setup(&ctx);
    for preference in [
        Manual(English),
        Manual(Traditional),
        Manual(Simplified),
        Manual(Japanese),
        Manual(Korean),
        System,
    ] {
        preview.locale.preference = preference;
        idle.locale.preference = preference;
        input_test.locale.preference = preference;
        preview.locale.install(&ctx);
        for (pixel, scale) in [false, true]
            .into_iter()
            .flat_map(|pixel| [1., 1.25, 1.5].map(|scale| (pixel, scale)))
        {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pixel_theme"), pixel));
            pixel::typography(&ctx, pixel);
            for size in [
                vec2(740., 560.),
                vec2(960., 720.),
                vec2(1080., 760.),
                vec2(1280., 800.),
            ] {
                for (mode, connected, settings) in [
                    (Mode::Game, true, false),
                    (Mode::Game, true, true),
                    (Mode::Game, false, false),
                    (Mode::Input, true, false),
                    (Mode::Input, false, false),
                    (Mode::Simulation, false, false),
                ] {
                    let preview = if !connected {
                        idle.mode = mode;
                        &mut idle
                    } else if mode == Mode::Input {
                        &mut input_test
                    } else {
                        &mut preview
                    };
                    preview.settings = settings;
                    preview.connected_at = connected.then(Instant::now);
                    let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
                    let mut input = RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    };
                    input
                        .viewports
                        .get_mut(&egui::ViewportId::ROOT)
                        .unwrap()
                        .native_pixels_per_point = Some(scale);
                    let frame = crate::gui::test_frame(&ctx, input, |ui| run_preview(preview, ui));
                    assert_eq!(frame.pixels_per_point, scale);
                    if mode == Mode::Input && connected {
                        let battery = visible_label(&frame, "6");
                        assert!(
                            battery.bottom() <= 52.,
                            "{preference:?} {size:?} {battery:?}"
                        );
                    }
                    if !settings {
                        let lang = preview.locale.language();
                        visible_label(&frame, Notice::Test.text(lang));
                        visible_label(&frame, Notice::Settings.text(lang));
                        #[cfg(feature = "playback")]
                        if mode == Mode::Game {
                            let action = if connected {
                                audio::Msg::Stop
                            } else {
                                audio::Msg::Share
                            };
                            let control = visible_label(&frame, action.text(lang));
                            let gain = visible_label(&frame, audio::Msg::Gain.text(lang));
                            if !connected {
                                let spacing = &ctx.global_style().spacing;
                                let checkbox =
                                    control.left() - spacing.icon_width - spacing.icon_spacing;
                                assert!((checkbox - 24.).abs() < 2.);
                                assert!(
                                    (gain.left() - control.right() - spacing.item_spacing.x).abs()
                                        < 2.
                                );
                                assert!((gain.center().y - control.center().y).abs() < 2.);
                                let rumble = visible_label(&frame, Notice::GameRumble.text(lang));
                                assert!((rumble.right() - size.x + 24.).abs() < 2.);
                                assert!(frame.shapes.iter().any(|item| {
                                    let bounds = item.shape.visual_bounding_rect();
                                    matches!(
                                        item.shape,
                                        egui::Shape::Rect(_) | egui::Shape::Mesh(_)
                                    ) && (bounds.left() - checkbox).abs() < 2.
                                        && bounds.width() >= 70.
                                        && bounds.top() > size.y / 2.
                                }));
                            }
                        }
                        assert!(!frame.shapes.iter().any(|item| matches!(&item.shape,
                            egui::Shape::Text(t) if t.galley.text() == editor::Msg::Reset.text(lang))));
                    }
                    let mut labels: Vec<Rect> = vec![];
                    let mut found_back = false;
                    let heading = Notice::Settings.text(preview.locale.language());
                    let mut found_heading = false;
                    let mut found_tray_preference = false;
                    let toggle = visible_label(&frame, "8-bit");
                    assert!(toggle.bottom() < 52. && toggle.left() < 120.);
                    for item in frame.shapes {
                        if let egui::Shape::Text(text) = item.shape {
                            assert_ne!(text.galley.text(), "NSPro2 Connect");
                            if text
                                .galley
                                .text()
                                .contains(Notice::Center.text(preview.locale.language()))
                            {
                                assert!(
                                    !text.galley.elided,
                                    "{preference:?} {size:?} {scale} center prompt"
                                );
                            }
                            assert!(!text.galley.text().contains('\u{fffd}'));
                            assert!(!text.galley.text().contains("WinUHidDevs.dll"));
                            found_heading |= text.galley.text() == heading;
                            if text.galley.text()
                                == Notice::CloseToTray.text(preview.locale.language())
                            {
                                found_tray_preference = true;
                                assert!(!text.galley.elided);
                                assert_eq!(text.galley.rows.len(), 1);
                            }
                            if settings && text.galley.text().starts_with('←') {
                                found_back = true;
                                assert_eq!(
                                    text.galley.rows.len(),
                                    1,
                                    "{preference:?} {size:?} {scale}"
                                );
                                assert!(!text.galley.elided);
                            }
                            let bounds = text.galley.rect.translate(text.pos.to_vec2());
                            assert!(
                                !labels.iter().any(|r| r.intersects(bounds.shrink(1.))),
                                "overlap {preference:?} {} {bounds:?}",
                                text.galley.text()
                            );
                            labels.push(bounds);
                            assert!(
                                screen
                                    .intersect(item.clip_rect)
                                    .expand(2.)
                                    .contains_rect(bounds),
                                "{preference:?} {size:?} {} {bounds:?} {:?}",
                                text.galley.text(),
                                item.clip_rect
                            );
                        }
                    }
                    if settings {
                        assert!(
                            found_tray_preference,
                            "missing tray setting for {preference:?}"
                        );
                        assert!(found_back, "missing back button for {preference:?}");
                        assert!(found_heading, "missing settings heading for {preference:?}");
                    }
                    assert_eq!(
                        matches!(preview.connection.state(), State::Connected(_)),
                        connected
                    );
                    assert_eq!(preview.active, active);
                    assert_eq!(preview.draft, draft);
                }
            }
        }
    }
}

fn run_preview(preview: &mut Preview, ui: &mut egui::Ui) {
    preview.advance(ui.ctx());
    preview.show(ui);
}

fn render_frame(
    ctx: &egui::Context,
    preview: &mut Preview,
    events: Vec<Event>,
) -> egui::FullOutput {
    crate::gui::test_frame(
        ctx,
        RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(740., 560.))),
            events,
            ..Default::default()
        },
        |ui| run_preview(preview, ui),
    )
}

fn locate(frame: egui::FullOutput, label: &str) -> egui::Pos2 {
    frame
        .shapes
        .into_iter()
        .find_map(|s| {
            if let egui::Shape::Text(text) = s.shape
                && text.galley.text().starts_with(label)
            {
                Some(text.galley.rect.translate(text.pos.to_vec2()).center())
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("missing {label}"))
}

pub(super) fn click(pos: egui::Pos2) -> Vec<Event> {
    let event = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    vec![Event::PointerMoved(pos), event(true), event(false)]
}

pub(super) fn visible_label(frame: &egui::FullOutput, label: &str) -> Rect {
    frame
        .shapes
        .iter()
        .find_map(|item| {
            if let egui::Shape::Text(text) = &item.shape
                && text.galley.text() == label
            {
                let bounds = text.galley.rect.translate(text.pos.to_vec2());
                assert!(!text.galley.elided, "{label}");
                assert!(
                    item.clip_rect.expand(2.).contains_rect(bounds),
                    "{label} {bounds:?} {:?}",
                    item.clip_rect
                );
                Some(bounds)
            } else {
                None
            }
        })
        .unwrap_or_else(|| panic!("missing {label}"))
}

const GEAR: egui::Pos2 = pos2(43., 26.);

#[test]
#[cfg(feature = "playback")]
fn gear_page_replaces_the_controller_and_returns_in_each_theme_and_language() {
    use Language::*;
    use preferences::Msg::{Language as SystemLanguage, Locations, Notices};
    for lang in [English, Traditional, Simplified, Japanese, Korean] {
        for pixel in [false, true] {
            let ctx = egui::Context::default();
            setup(&ctx);
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pixel_theme"), pixel));
            pixel::typography(&ctx, pixel);
            let mut preview = Preview {
                connection: Connection::fixture_without_rumble(Snapshot::default()),
                rumble_disabled: true,
                ..Default::default()
            };
            preview.audio.set_enabled(&preview.connection, false);
            preview.draft.set("C=key:Space").unwrap();
            let draft = preview.draft.clone();
            preview.locale.preference = i18n::LanguagePreference::Manual(lang);
            preview.locale.install(&ctx);
            for size in [vec2(740., 560.), vec2(1080., 760.)] {
                for scale in [1., 1.25] {
                    let mut frame = |events| {
                        let mut input = RawInput {
                            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                            events,
                            ..Default::default()
                        };
                        input
                            .viewports
                            .get_mut(&egui::ViewportId::ROOT)
                            .unwrap()
                            .native_pixels_per_point = Some(scale);
                        let output =
                            crate::gui::test_frame(&ctx, input, |ui| run_preview(&mut preview, ui));
                        assert_eq!(output.pixels_per_point, scale);
                        output
                    };
                    let main = frame(vec![]);
                    visible_label(&main, Notice::Test.text(lang));
                    assert!(main.shapes.iter().any(|item| matches!(&item.shape,
                        egui::Shape::Circle(c) if c.center.distance(GEAR) < 2. && (c.radius - 8.).abs() < 1.
                    )));
                    let teeth = main.shapes.iter().filter(|item| {
                        matches!(&item.shape,
                            egui::Shape::LineSegment { points, .. }
                                if (points[0].distance(GEAR) - 8.).abs() < 2.
                                && (points[1].distance(GEAR) - 12.).abs() < 2.
                        )
                    });
                    assert_eq!(teeth.count(), 8);
                    frame(click(GEAR));
                    let mut page = frame(vec![]);
                    let mut bottom = 52.;
                    #[cfg(feature = "offline-bundle")]
                    let driver = files::Msg::Manage.text(lang);
                    #[cfg(not(feature = "offline-bundle"))]
                    let driver = preferences::StandardNotice::DriverSetup.text(lang);
                    let system_language = SystemLanguage.text(lang);
                    let locations = Locations.text(lang);
                    for tab in [system_language, locations, driver, Notices.text(lang)] {
                        let label = visible_label(&page, tab);
                        assert!(label.top() > bottom && label.right() < size.x / 2.);
                        bottom = label.bottom();
                        if tab != system_language {
                            frame(click(label.center()));
                            page = frame(vec![]);
                        }
                        visible_label(&page, "8-bit");
                        assert!(
                            page.shapes.iter().any(|item| item
                                .shape
                                .visual_bounding_rect()
                                .contains(label.center())
                                && match &item.shape {
                                    egui::Shape::Rect(r) => r.fill == SELECTED,
                                    egui::Shape::Mesh(m) =>
                                        m.vertices.iter().any(|v| v.color == SELECTED),
                                    _ => false,
                                }),
                            "{lang:?} {pixel} {size:?} {scale} {tab:?}"
                        );
                        assert!(!page.shapes.iter().any(|item| matches!(&item.shape,
                            egui::Shape::Text(t) if t.galley.text() == Notice::Test.text(lang)
                        )));
                        if tab == system_language {
                            for name in [
                                Notice::System.text(lang),
                                "繁體中文",
                                "简体中文",
                                "日本語",
                                "한국어",
                                "English",
                            ] {
                                assert!(visible_label(&page, name).left() > label.right());
                            }
                        } else if tab == locations {
                            visible_label(&page, preferences::Msg::Personal.text(lang));
                        }
                        #[cfg(not(feature = "offline-bundle"))]
                        if tab == driver {
                            assert!(
                                visible_label(
                                    &page,
                                    preferences::StandardNotice::Browse.text(lang)
                                )
                                .left()
                                    > label.right()
                            );
                            visible_label(&page, preferences::StandardNotice::Locked.text(lang));
                        }
                    }
                    let close = visible_label(&page, Notice::Close.text(lang));
                    assert!(close.left() > size.x / 2.);
                    #[cfg(feature = "offline-bundle")]
                    locate(page, "NSPro2 Connect | Windows x64 playback");
                    let escape = Event::Key {
                        key: Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    };
                    frame(click(close.center()));
                    visible_label(&frame(vec![]), Notice::Test.text(lang));
                    for events in [click(GEAR), vec![escape]] {
                        frame(click(GEAR));
                        visible_label(&frame(vec![]), Notice::System.text(lang));
                        frame(events);
                        visible_label(&frame(vec![]), Notice::Test.text(lang));
                    }
                    assert!(!preview.preferences_open());
                    assert!(matches!(preview.connection.state(), State::Connected(_)));
                    assert_eq!(preview.draft, draft);
                    assert!(preview.rumble_disabled && !preview.audio.enabled());
                }
            }
        }
    }
}

#[test]
#[cfg(feature = "offline-bundle")]
fn setup_warning_opens_maintenance_in_each_theme_and_language() {
    use Language::*;
    for lang in [English, Traditional, Simplified, Japanese, Korean] {
        for pixel in [false, true] {
            let ctx = egui::Context::default();
            setup(&ctx);
            let mut preview = Preview::default();
            preview.locale.preference = i18n::LanguagePreference::Manual(lang);
            preview.locale.install(&ctx);
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pixel_theme"), pixel));
            pixel::typography(&ctx, pixel);
            render_frame(&ctx, &mut preview, vec![]);
            ctx.fonts_mut(|fonts| {
                assert!(fonts.has_glyphs(&FontId::monospace(13.), "©“”—öźÉ"));
            });
            if pixel {
                // Verification may finish after the user has opened Settings.
                preview.open_files(&ctx);
            }
            preview.error = Some((Notice::MissingDll, "missing SDK".into()));
            let mut frame = |events| render_frame(&ctx, &mut preview, events);
            frame(vec![]);
            let mut setup = frame(vec![]);
            visible_label(&setup, files::Msg::Setup.text(lang));
            // Prefer the modal action over the identically named tab behind it.
            setup.shapes.reverse();
            let manage = visible_label(&setup, files::Msg::Manage.text(lang));
            frame(click(manage.center()));
            preview.inventory = files::Inventory::fresh_install(None, false);
            let mut frame = |events| render_frame(&ctx, &mut preview, events);
            frame(vec![]);
            let maintenance = frame(vec![]);
            visible_label(&maintenance, files::Msg::Stage.text(lang));
            visible_label(&maintenance, files::Msg::StageScope.text(lang));
            visible_label(&maintenance, files::Msg::Unsupported.text(lang));
            assert!(!maintenance.shapes.iter().any(|item| matches!(&item.shape,
                egui::Shape::Text(t) if t.galley.text() == files::Msg::Launch.text(lang))));
            preview.inventory = files::Inventory::fresh_install(Some(Notice::MissingDriver), true);
            render_frame(&ctx, &mut preview, vec![]);
            let setup = render_frame(&ctx, &mut preview, vec![]);
            visible_label(&setup, Notice::MissingDriver.text(lang));
            visible_label(&setup, files::Msg::Launch.text(lang));
            visible_label(&setup, files::Msg::Retry.text(lang));
            assert!(!setup.shapes.iter().any(|item| matches!(&item.shape,
                egui::Shape::Text(t) if t.galley.text() == files::Msg::Stage.text(lang))));
            assert!(preview.error.is_none());
            assert!(!preview.files.as_ref().unwrap().running());
        }
    }
}

#[test]
#[cfg(feature = "offline-bundle")]
fn offline_files_and_notices_open_without_leaving_settings() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut preview = Preview {
        settings: true,
        dll: files::sdk_path(),
        ..Default::default()
    };
    preview.locale.preference = i18n::LanguagePreference::Manual(Language::English);
    let lang = Language::English;
    let frame = render_frame(&ctx, &mut preview, vec![]);
    visible_label(&frame, "8-bit");
    render_frame(&ctx, &mut preview, click(GEAR));
    let frame = render_frame(&ctx, &mut preview, vec![]);
    let files = visible_label(&frame, preferences::Msg::Locations.text(lang));
    render_frame(&ctx, &mut preview, click(files.center()));
    assert!(preview.files.is_some());
    render_frame(&ctx, &mut preview, vec![]);
    let frame = render_frame(&ctx, &mut preview, vec![]);
    visible_label(&frame, preferences::Msg::Personal.text(lang));
    let manage = visible_label(&frame, files::Msg::Manage.text(lang));
    render_frame(&ctx, &mut preview, click(manage.center()));
    let frame = render_frame(&ctx, &mut preview, vec![]);
    visible_label(&frame, files::Msg::Manage.text(lang));
    let notices = visible_label(&frame, preferences::Msg::Notices.text(lang));
    render_frame(&ctx, &mut preview, click(notices.center()));
    let frame = render_frame(&ctx, &mut preview, vec![]);
    let close = visible_label(&frame, Notice::Close.text(lang));
    locate(frame, "NSPro2 Connect | Windows x64 playback");
    render_frame(&ctx, &mut preview, click(close.center()));
    assert!(preview.files.is_none());
    assert!(preview.settings);
    assert_eq!(preview.dll, files::sdk_path());
}

#[test]
fn theme_hint_and_language_choices_fit_the_minimum_window() {
    use i18n::LanguagePreference::{Manual, System};
    let ctx = egui::Context::default();
    setup(&ctx);
    ctx.global_style_mut(|style| style.interaction.tooltip_delay = 0.);
    let mut preview = Preview::default();
    preview.locale.preference = Manual(Language::English);
    let mut frame = |events| render_frame(&ctx, &mut preview, events);
    let toggle = visible_label(&frame(vec![]), "8-bit");
    frame(vec![Event::PointerMoved(toggle.center())]);
    frame(vec![]);
    let output = frame(vec![]);
    visible_label(&output, Notice::PixelTheme.text(Language::English));
    assert!(!output.shapes.iter().any(|item| matches!(&item.shape,
        egui::Shape::Text(t) if t.galley.text() == "English")));
    frame(click(GEAR));
    frame(vec![]);
    let menu = frame(vec![]);
    let follow = visible_label(&menu, Notice::System.text(Language::English));
    frame(click(follow.center()));
    assert_eq!(preview.locale.preference, System);
}

#[test]
fn sdk_guidance_fits_and_can_be_dismissed_in_each_language() {
    use Language::*;
    let ctx = egui::Context::default();
    setup(&ctx);
    for lang in [English, Traditional, Simplified, Japanese, Korean] {
        let mut preview = Preview {
            error: Some((Notice::MissingDll, "missing SDK".into())),
            ..Default::default()
        };
        preview.locale.preference = i18n::LanguagePreference::Manual(lang);
        preview.locale.install(&ctx);
        let displayed = preview.locale.language();
        render_frame(&ctx, &mut preview, vec![]);
        let frame = render_frame(&ctx, &mut preview, vec![]);
        let message = visible_label(&frame, guidance(Notice::MissingDll, displayed));
        let close = visible_label(&frame, Notice::Close.text(displayed));
        assert!(message.bottom() < close.top());
        render_frame(&ctx, &mut preview, click(close.center()));
        assert!(preview.error.is_none(), "{lang:?}");
    }
}

#[test]
fn mapping_popup_scrolls_to_last_choice_and_back_dialog_preserves_draft() {
    use nspro2_core::controller::Mapping;
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut preview = Preview {
        settings: true,
        ..Default::default()
    };
    preview.locale.preference = i18n::LanguagePreference::Manual(Language::English);
    let mut frame = |events| render_frame(&ctx, &mut preview, events);
    let button = locate(frame(vec![]), "Default (Xbox B)");
    frame(click(button));
    frame(vec![]);
    let list = visible_label(&frame(vec![]), "Default").center();
    frame(vec![
        Event::PointerMoved(list),
        Event::MouseWheel {
            source: egui::MouseWheelSource::Wheel,
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -10000.),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::NONE,
        },
    ]);
    let last = visible_label(&frame(vec![]), "Keyboard Down");
    frame(click(last.center()));
    assert_eq!(preview.draft.custom(1), Some(Mapping::Key("Down")));
    preview.back();
    render_frame(&ctx, &mut preview, vec![]);
    let dialog = render_frame(&ctx, &mut preview, vec![]);
    let keep = visible_label(&dialog, "Keep editing");
    let discard = visible_label(&dialog, "Discard");
    assert!(keep.right() < discard.left());
    render_frame(&ctx, &mut preview, click(keep.center()));
    assert!(preview.settings && !preview.confirm_back);
    assert_eq!(preview.draft.custom(1), Some(Mapping::Key("Down")));
    assert_eq!(preview.active, Config::default());
}

#[test]
fn pixel_theme_defaults_on_and_switches_without_disrupting_play_or_edits() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut preview = Preview {
        connection: Connection::fixture(Snapshot::default()),
        ..Default::default()
    };
    preview.active.layout = Layout::Name;
    preview.draft.set("C=key:Space").unwrap();
    let active = preview.active.clone();
    let draft = preview.draft.clone();
    assert!(pixel::enabled(&ctx));
    for enabled in [false, true] {
        let switch = locate(render_frame(&ctx, &mut preview, vec![]), "8-bit");
        render_frame(&ctx, &mut preview, click(switch));
        assert_eq!(pixel::enabled(&ctx), enabled);
        let output = render_frame(&ctx, &mut preview, vec![]);
        let background = if enabled { pixel::BACKDROP } else { BG };
        assert!(output.shapes.iter().any(|item| matches!(&item.shape,
            egui::Shape::Rect(rect) if rect.fill == background && rect.rect.width() == 740.
        )));
        assert_eq!(
            ctx.global_style().visuals.override_text_color,
            Some(if enabled { pixel::CREAM } else { TEXT })
        );
        assert!(matches!(preview.connection.state(), State::Connected(_)));
        assert_eq!(preview.active, active);
        assert_eq!(preview.draft, draft);
    }
}

#[test]
fn clicking_cancel_during_game_search_restores_connect_without_an_error() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut preview = Preview {
        mode: Mode::Game,
        connection: Connection::searching_fixture(),
        ..Default::default()
    };
    preview.locale.install(&ctx);
    let lang = preview.locale.language();
    let frame = render_frame(&ctx, &mut preview, vec![]);
    assert_eq!(preview.connection.state(), &State::Searching);
    let cancel = visible_label(&frame, Notice::Cancel.text(lang));
    render_frame(&ctx, &mut preview, click(cancel.center()));
    finish_attempt(&mut preview, &ctx);
    let frame = render_frame(&ctx, &mut preview, vec![]);
    assert_eq!(preview.connection.state(), &State::Idle);
    assert!(preview.error.is_none());
    assert!(preview.can_toggle());
    visible_label(&frame, Notice::Connect.text(lang));
}

#[test]
fn game_search_keeps_cancel_visible_without_search_status_or_headphone_hint() {
    use Language::*;
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut preview = Preview {
        connection: Connection::searching_fixture(),
        ..Default::default()
    };
    #[cfg(feature = "playback")]
    let _playback = preview
        .connection
        .prepare_audio(preview.audio.request(Mode::Game))
        .unwrap();
    let mut input = Preview {
        mode: Mode::Input,
        connection: Connection::searching_fixture(),
        ..Default::default()
    };
    for lang in [English, Traditional, Simplified, Japanese, Korean] {
        preview.locale.preference = i18n::LanguagePreference::Manual(lang);
        input.locale.preference = preview.locale.preference;
        preview.locale.install(&ctx);
        let lang = preview.locale.language();
        let frame = render_frame(&ctx, &mut preview, vec![]);
        assert_eq!(preview.connection.state(), &State::Searching);
        assert!(visible_label(&frame, Notice::Cancel.text(lang)).bottom() <= 52.);
        let connecting = format!("●  {}", Notice::Connecting.text(lang));
        assert!(visible_label(&frame, &connecting).bottom() <= 52.);
        for item in frame.shapes {
            let egui::Shape::Text(text) = item.shape else {
                continue;
            };
            if text.pos.y < 52. {
                assert!(!text.galley.text().contains(Notice::Searching.text(lang)));
            }
            #[cfg(feature = "playback")]
            assert!(!text.galley.text().contains(audio::Msg::Prepare.text(lang)));
        }
        let frame = render_frame(&ctx, &mut input, vec![]);
        let searching = format!("●  {}", Notice::Searching.text(lang));
        assert!(visible_label(&frame, &searching).bottom() <= 52.);
    }
}

#[cfg(feature = "playback")]
#[test]
fn sharing_desktop_output_defaults_on_only_in_game_mode_and_can_be_unchecked() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut preview = Preview::default();
    preview.locale.preference = i18n::LanguagePreference::Manual(Language::English);
    let share = "Send audio to headphones";
    for mode in [Mode::Input, Mode::Simulation] {
        preview.mode = mode;
        assert!(
            !render_frame(&ctx, &mut preview, vec![])
                .shapes
                .iter()
                .any(|s| {
                    matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().starts_with(share))
                })
        );
    }
    preview.mode = Mode::Game;
    let frame = render_frame(&ctx, &mut preview, vec![]);
    let checkbox = visible_label(&frame, share).center();
    visible_label(&frame, "Gain");
    assert!(!frame.shapes.iter().any(|item| matches!(&item.shape,
        egui::Shape::Text(t) if t.galley.text().contains("Send all Windows default output")
            || t.galley.text().contains("Keep headphones off your ears at first"))));
    assert_eq!(preview.audio.request(preview.mode), Some((5, true)));
    render_frame(&ctx, &mut preview, click(checkbox));
    assert_eq!(preview.audio.request(preview.mode), Some((5, false)));
    let checkbox = locate(render_frame(&ctx, &mut preview, vec![]), share);
    assert_eq!(preview.audio.request(preview.mode), Some((5, false)));
    render_frame(&ctx, &mut preview, click(checkbox));
    assert_eq!(preview.audio.request(preview.mode), Some((5, true)));
}

#[cfg(feature = "playback")]
fn assert_audio_off_inline(frame: &egui::FullOutput, lang: Language) {
    let off = visible_label(frame, audio::Msg::Off.text(lang));
    assert!((off.left() - 24.).abs() < 2.);
    for control in [audio::Msg::Gain, audio::Msg::Stop] {
        assert!(!frame.shapes.iter().any(|item| matches!(&item.shape,
            egui::Shape::Text(text) if text.galley.text() == control.text(lang))));
    }
}

#[test]
#[cfg(feature = "playback")]
fn audio_start_retry_and_wait_fit_in_all_languages() {
    use crate::app::live::AudioState;
    use Language::*;
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut preview = Preview {
        connection: Connection::searching_fixture(),
        ..Default::default()
    };
    let worker = preview.connection.prepare_audio(Some((20, true))).unwrap();
    for lang in [English, Traditional, Simplified, Japanese, Korean] {
        preview.locale.preference = i18n::LanguagePreference::Manual(lang);
        preview.locale.install(&ctx);
        let lang = preview.locale.language();
        for pixel in [true, false] {
            ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pixel_theme"), pixel));
            pixel::typography(&ctx, pixel);
            for (state, label) in [
                (AudioState::Starting, audio::Msg::Starting),
                (AudioState::Retrying, audio::Msg::Retrying),
                (AudioState::Waiting, audio::Msg::Waiting),
                (AudioState::Off, audio::Msg::Off),
            ] {
                worker.state.send_replace(state);
                for width in [740., 960., 1071., 1080.] {
                    let frame = crate::gui::test_frame(
                        &ctx,
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                egui::Pos2::ZERO,
                                vec2(width, 760.),
                            )),
                            ..Default::default()
                        },
                        |ui| run_preview(&mut preview, ui),
                    );
                    let status = visible_label(&frame, label.text(lang));
                    let rumble = visible_label(&frame, Notice::GameRumble.text(lang));
                    assert!((status.left() - 24.).abs() < 2.);
                    assert!((rumble.right() - width + 24.).abs() < 2.);
                    if state == AudioState::Off {
                        assert!(preview.audio.enabled());
                        assert_audio_off_inline(&frame, lang);
                        continue;
                    }
                    let gain = visible_label(&frame, audio::Msg::Gain.text(lang));
                    let stop = visible_label(&frame, audio::Msg::Stop.text(lang));
                    assert!((stop.center().y - gain.center().y).abs() < 2.);
                    if gain.top() > status.bottom() {
                        assert!(width < 1071., "{lang:?} {pixel} {state:?} {width}");
                        assert!((gain.left() - status.left()).abs() < 2.);
                    } else {
                        assert!(
                            stop.right() + ctx.global_style().spacing.icon_width < rumble.left()
                        );
                    }
                }
            }
        }
    }
}

#[test]
#[cfg(feature = "playback")]
fn connected_game_audio_switches_between_gain_and_resume() {
    use crate::app::live::AudioState;
    let ctx = egui::Context::default();
    setup(&ctx);
    let (connection, _updates) = Connection::game_fixture();
    let mut preview = Preview {
        connection,
        ..Default::default()
    };
    preview.locale.preference = i18n::LanguagePreference::Manual(Language::English);
    let worker = preview
        .connection
        .prepare_audio(preview.audio.request(Mode::Game))
        .unwrap();
    worker.state.send_replace(AudioState::Playing);
    let frame = render_frame(&ctx, &mut preview, vec![]);
    let gain = visible_label(&frame, "Gain");
    let stop = visible_label(&frame, "Stop");
    assert!(gain.right() < stop.left());
    render_frame(&ctx, &mut preview, click(stop.center()));
    assert!(*worker.stop.borrow());
    worker.state.send_replace(AudioState::Stopped);
    let frame = render_frame(&ctx, &mut preview, vec![]);
    let resume = visible_label(&frame, "Resume");
    assert!(!frame.shapes.iter().any(|s| matches!(&s.shape,
        egui::Shape::Text(t) if matches!(t.galley.text(), "Gain" | "Stop" | "Reset defaults"))));
    render_frame(&ctx, &mut preview, click(resume.center()));
    assert!(!*worker.stop.borrow());
}

#[test]
#[cfg(feature = "playback")]
fn unchecked_game_stays_off_until_explicit_resume() {
    use crate::app::live::AudioState;
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut preview = Preview::default();
    preview.locale.preference = i18n::LanguagePreference::Manual(Language::English);
    preview.audio.set_enabled(&preview.connection, false);
    let (connection, _updates) = Connection::game_fixture();
    preview.connection = connection;
    let worker = preview
        .connection
        .prepare_audio(preview.audio.request(Mode::Game))
        .unwrap();
    assert!(*worker.stop.borrow());
    assert_eq!(preview.connection.audio_state(), AudioState::Starting);
    let frame = render_frame(&ctx, &mut preview, vec![]);
    assert!(!preview.audio.enabled());
    assert_audio_off_inline(&frame, Language::English);
    worker.state.send_replace(AudioState::Stopped);
    let resume = locate(render_frame(&ctx, &mut preview, vec![]), "Resume");
    render_frame(&ctx, &mut preview, click(resume));
    assert!(!*worker.stop.borrow());
    assert!(preview.audio.enabled());
}

#[test]
fn disconnected_rumble_switch_only_changes_in_game_mode() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut preview = Preview::default();
    preview.locale.preference = i18n::LanguagePreference::Manual(Language::English);
    preview.draft.set("C=key:Space").unwrap();
    let draft = preview.draft.clone();
    for mode in [Mode::Simulation, Mode::Input, Mode::Game] {
        preview.mode = mode;
        let switch = locate(render_frame(&ctx, &mut preview, vec![]), "Game rumble");
        render_frame(&ctx, &mut preview, click(switch));
        assert_eq!(preview.rumble_disabled, mode == Mode::Game);
        assert_eq!(preview.draft, draft);
    }
}

#[test]
fn mapping_search_focus_is_scoped_to_each_popup() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut preview = Preview {
        settings: true,
        ..Default::default()
    };
    preview.locale.preference = i18n::LanguagePreference::Manual(Language::English);
    let mut frame = |events| render_frame(&ctx, &mut preview, events);
    let mut ids = std::collections::HashSet::new();
    for (label, key) in [("Default (Xbox B)", "F10"), ("Default (Xbox A)", "F11")] {
        let button = locate(frame(vec![]), label);
        frame(click(button));
        frame(vec![]);
        let id = ctx.memory(|m| m.focused()).expect("search has focus");
        assert!(ids.insert(id), "search focus reused for {label}");
        frame(vec![Event::Paste(key.into())]);
        let option = locate(frame(vec![]), &format!("Keyboard {key}"));
        frame(click(option));
        frame(vec![]);
    }
    for (index, key) in [(0, "F11"), (1, "F10")] {
        assert_eq!(
            preview.draft.custom(index),
            Some(nspro2_core::controller::Mapping::Key(key))
        );
    }
    assert_eq!(preview.active, Config::default());
}

#[test]
fn search_popup_selects_a_keyboard_override_without_applying_it() {
    let mut preview = Preview {
        settings: true,
        ..Default::default()
    };
    preview.locale.preference = i18n::LanguagePreference::Manual(Language::English);
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut frame = |events| render_frame(&ctx, &mut preview, events);
    let button = locate(frame(vec![]), "Default (Xbox B)");
    frame(click(button));
    frame(vec![]);
    frame(vec![Event::Text("f10".into())]);
    let option = locate(frame(vec![]), "Keyboard F10");
    frame(click(option));
    assert_eq!(
        preview.draft.custom(1),
        Some(nspro2_core::controller::Mapping::Key("F10"))
    );
    assert_eq!(preview.active, Config::default());
}

#[test]
#[cfg(not(feature = "offline-bundle"))]
fn first_click_on_long_path_edits_the_visible_filename() {
    let ctx = egui::Context::default();
    setup(&ctx);
    let mut preview = Preview {
        dll: format!(r"C:\{}WinUHidDevs.dll", r"folder\".repeat(30)),
        ..Default::default()
    };
    preview.locale.preference = i18n::LanguagePreference::Manual(Language::English);
    let mut frame = |events| render_frame(&ctx, &mut preview, events);
    frame(vec![]);
    frame(click(GEAR));
    let driver = locate(
        frame(vec![]),
        preferences::StandardNotice::DriverSetup.text(Language::English),
    );
    frame(click(driver));
    let pos = frame(vec![])
        .shapes
        .into_iter()
        .find_map(|item| {
            if let egui::Shape::Text(t) = item.shape
                && t.galley.text().ends_with(".dll")
                && t.pos.x < 0.
            {
                Some(item.clip_rect.right_center() - vec2(10., 0.))
            } else {
                None
            }
        })
        .unwrap();
    let pointer = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(vec![Event::PointerMoved(pos), pointer(true)]);
    frame(vec![pointer(false)]);
    frame(vec![Event::Text("@".into())]);
    assert!(
        preview
            .dll
            .split("WinUHidDevs")
            .nth(1)
            .unwrap()
            .contains('@'),
        "{}",
        preview.dll
    );
}
