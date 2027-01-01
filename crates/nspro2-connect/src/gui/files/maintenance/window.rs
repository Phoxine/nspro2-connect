//! One elevated operation per process. Only the worker touches the journal.
//! Each prompt has a fresh reply channel so consent cannot carry to the next step.
mod labels;
use crate::{
    gui::{self, Language, Locale, Notice, egui, i18n::LanguagePreference, pixel},
    offline::driver,
};
use labels::Msg;
use std::{cell::Cell, ffi::OsStr, io, process::ExitCode, rc::Rc, sync::mpsc};

const LANGUAGES: [Language; 5] = [
    Language::English,
    Language::Traditional,
    Language::Simplified,
    Language::Japanese,
    Language::Korean,
];

pub(crate) fn run(sid: &OsStr, lang: &OsStr, theme: &OsStr) -> ExitCode {
    let Some(language) = LANGUAGES
        .into_iter()
        .find(|l| lang == OsStr::new(&format!("{l:?}")))
    else {
        return ExitCode::FAILURE;
    };
    let (Some(user), Some(pixel)) = (sid.to_str(), theme.to_str().and_then(|s| s.parse().ok()))
    else {
        return ExitCode::FAILURE;
    };
    if !super::admin() || super::arguments(user, language, pixel).is_none() {
        return ExitCode::FAILURE;
    }
    gui::tray::detach_private_console();
    let code = Rc::new(Cell::new(3));
    let exit = code.clone();
    let user = user.to_owned();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([660., 450.])
            .with_min_inner_size([420., 300.]),
        ..Default::default()
    };
    let title = format!(
        "NSPro2 Connect  ·  {}",
        super::super::Msg::Manage.text(language)
    );
    let result = eframe::run_native(
        &title,
        options,
        Box::new(move |cc| {
            configure(&cc.egui_ctx, language, pixel);
            let mut app = Window::new(language, user, exit);
            app.start(&cc.egui_ctx, None);
            Ok(Box::new(app))
        }),
    );
    if result.is_err() {
        ExitCode::FAILURE
    } else {
        ExitCode::from(code.get())
    }
}

fn configure(ctx: &egui::Context, language: Language, pixel: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("pixel_theme"), pixel));
    gui::setup(ctx);
    let mut locale = Locale::default();
    locale.preference = LanguagePreference::Manual(language);
    locale.install(ctx);
}

fn action_label(action: &str) -> Msg {
    match action {
        "install" => Msg::Install,
        "repair" => Msg::Repair,
        "renew" => Msg::Renew,
        "rollback" => Msg::Rollback,
        "retire" => Msg::Retire,
        "grant" => Msg::Grant,
        "revoke" => Msg::Revoke,
        "uninstall" => Msg::Uninstall,
        _ => Msg::Failed,
    }
}

fn question(word: &str, details: &str) -> Option<Msg> {
    Some(match word {
        "INSTALL" => Msg::DoInstall,
        "REPAIR" => Msg::DoRepair,
        "RENEW" => Msg::DoRenew,
        "ROLLBACK" => Msg::DoRollback,
        "RESUME" => Msg::ResumeSigning,
        "UNINSTALL" if details.is_empty() => Msg::Resume,
        "UNINSTALL" => Msg::DoUninstall,
        "UNTRUST" => Msg::Untrust,
        "DELETE" => Msg::Delete,
        "ADD" if details.starts_with("LocalMachine\\Root\n") => Msg::AddRoot,
        "ADD" if details.starts_with("LocalMachine\\TrustedPublisher\n") => Msg::AddPublisher,
        "CHANGE" if details.starts_with("grant ") => Msg::DoGrant,
        "CHANGE" if details.starts_with("revoke ") => Msg::DoRevoke,
        _ => return None,
    })
}

enum Event {
    Actions(Vec<&'static str>),
    Prompt(Msg, String, mpsc::Sender<bool>),
    End(Msg, String, u8),
}
fn outcome(result: io::Result<()>, action: &str) -> Event {
    match result {
        Ok(()) => Event::End(
            Msg::Success,
            String::new(),
            match action {
                "uninstall" => 10,
                "revoke" => 4,
                _ => 0,
            },
        ),
        Err(e) if e.kind() == io::ErrorKind::Interrupted => {
            Event::End(Msg::Cancelled, String::new(), 3)
        }
        Err(e)
            if e.raw_os_error()
                == Some(windows_sys::Win32::Foundation::ERROR_SUCCESS_REBOOT_REQUIRED as i32) =>
        {
            Event::End(Msg::Reboot, e.to_string(), 2)
        }
        Err(e) => Event::End(Msg::Failed, e.to_string(), 1),
    }
}

struct Window {
    lang: Language,
    user: String,
    target: String,
    code: Rc<Cell<u8>>,
    pending: Option<mpsc::Receiver<Event>>,
    state: Option<Event>,
    action: Option<&'static str>,
    confirmation: String,
    prompt_id: u64,
    received: std::time::Instant,
}

impl Window {
    fn new(lang: Language, user: String, code: Rc<Cell<u8>>) -> Self {
        Self {
            lang,
            target: user.clone(),
            user,
            code,
            pending: None,
            state: None,
            action: None,
            confirmation: String::new(),
            prompt_id: 0,
            received: std::time::Instant::now(),
        }
    }
    fn start(&mut self, ctx: &egui::Context, action: Option<&'static str>) {
        self.action = action;
        self.state = None;
        let user = if matches!(action, Some("grant" | "revoke")) {
            self.target.trim().to_owned()
        } else {
            self.user.clone()
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        let task = std::thread::Builder::new()
            .name("maintenance".into())
            .spawn(move || {
                let send = |event| {
                    let sent = tx.send(event).is_ok();
                    ctx.request_repaint();
                    sent
                };
                let event = match action {
                    None => match driver::inspect() {
                        Ok(actions) => Event::Actions(actions),
                        Err(e) => outcome(Err(e), ""),
                    },
                    Some(name) => outcome(
                        driver::gui_action(name, &user, |message, word| {
                            let details = message.split_once('\n').map_or("", |(_, s)| s);
                            let Some(label) = question(word, details) else {
                                return false;
                            };
                            let (reply, answer) = mpsc::channel();
                            send(Event::Prompt(label, details.into(), reply))
                                && answer.recv() == Ok(true)
                        }),
                        name,
                    ),
                };
                send(event);
            });
        if let Err(e) = task {
            self.receive(outcome(Err(e), ""));
        }
    }
    fn receive(&mut self, event: Event) {
        self.confirmation.clear();
        self.prompt_id += 1;
        self.received = std::time::Instant::now();
        if let Event::End(_, _, code) = &event {
            self.code.set(*code);
        }
        if !matches!(event, Event::Prompt(..)) {
            self.pending = None;
        }
        self.state = Some(event);
    }

    fn content(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        ui.spacing_mut().item_spacing = egui::vec2(10., 12.);
        ui.spacing_mut().interact_size.y = 34.;
        ui.heading(super::super::Msg::Manage.text(lang));
        ui.label(format!("WinUHid 0.1.0.0   ·   {}", self.user));
        ui.label(Msg::Scope.text(lang));
        ui.separator();
        if let Some(action) = self.action {
            ui.strong(action_label(action).text(lang));
        }
        match &self.state {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(Msg::Busy.text(lang));
                });
            }
            Some(Event::Actions(actions)) => {
                if actions.is_empty() {
                    ui.label(Msg::Foreign.text(lang));
                } else {
                    ui.label(Msg::Ready.text(lang));
                    if actions.contains(&"grant") {
                        ui.label(Msg::Account.text(lang));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.target)
                                .char_limit(184)
                                .desired_width(f32::INFINITY),
                        );
                    }
                    let mut chosen = None;
                    ui.horizontal_wrapped(|ui| {
                        for &action in actions {
                            if ui.button(action_label(action).text(lang)).clicked() {
                                chosen = Some(action);
                            }
                        }
                    });
                    if let Some(action) = chosen {
                        self.start(ui.ctx(), Some(action));
                    }
                }
            }
            Some(Event::Prompt(label, details, reply)) => {
                ui.strong(label.text(lang));
                if !details.is_empty() {
                    ui.label(details);
                }
                let decision = ui
                    .push_id(self.prompt_id, |ui| {
                        if *label == Msg::Delete {
                            ui.label(Msg::TypeDelete.text(lang));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.confirmation).char_limit(6),
                            );
                        }
                        let ready = self.received.elapsed()
                            >= std::time::Duration::from_millis(600)
                            && (*label != Msg::Delete || self.confirmation == "DELETE");
                        ui.horizontal(|ui| {
                            if ui.button(Notice::Cancel.text(lang)).clicked() {
                                Some(false)
                            } else if ui
                                .add_enabled(ready, gui::primary_button(Msg::Approve.text(lang)))
                                .clicked()
                            {
                                Some(true)
                            } else {
                                None
                            }
                        })
                        .inner
                    })
                    .inner;
                if let Some(approved) = decision {
                    let _ = reply.send(approved);
                    self.state = None;
                }
            }
            Some(Event::End(label, details, _)) => {
                ui.colored_label(
                    if *label == Msg::Success {
                        gui::SUCCESS
                    } else {
                        gui::PRIMARY
                    },
                    label.text(lang),
                );
                if !details.is_empty() {
                    ui.label(details);
                }
            }
        }
        if self.pending.is_none() && ui.button(Notice::Close.text(lang)).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(event) => self.receive(event),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.receive(Event::End(Msg::Failed, String::new(), 1))
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                if let Some(Event::Prompt(..)) = self.state {
                    self.state = None;
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        draw(self, ui);
    }
}

fn draw(app: &mut Window, root: &mut egui::Ui) {
    egui::CentralPanel::default()
        .frame(egui::Frame::new().inner_margin(22).fill(gui::BG))
        .show(root, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| app.content(ui));
        });
    pixel::finish(root.ctx());
}
#[cfg(test)]
mod tests {
    use super::*;
    use gui::tests::{click, visible_label};

    #[test]
    fn prompts_fail_closed_and_distinguish_scope() {
        assert!(matches!(
            outcome(Ok(()), "revoke"),
            Event::End(Msg::Success, _, 4)
        ));
        assert_eq!(
            question("ADD", "LocalMachine\\Root\nabc"),
            Some(Msg::AddRoot)
        );
        assert_eq!(
            question("ADD", "LocalMachine\\TrustedPublisher\nabc"),
            Some(Msg::AddPublisher)
        );
        assert_eq!(question("ADD", "LocalMachine\\Other\nabc"), None);
        assert_eq!(
            question("CHANGE", "revoke NSPro2ConnectUsers"),
            Some(Msg::DoRevoke)
        );
        assert_eq!(question("CHANGE", "unknown"), None);
        assert_eq!(question("OTHER", ""), None);
        assert!(matches!(
            outcome(Ok(()), "uninstall"),
            Event::End(Msg::Success, _, 10)
        ));
        assert!(matches!(
            outcome(Err(io::ErrorKind::Interrupted.into()), "uninstall"),
            Event::End(Msg::Cancelled, _, 3)
        ));
    }

    #[test]
    fn window_actions_and_cancel_in_ten_presentations() {
        for lang in LANGUAGES {
            for pixel in [false, true] {
                let ctx = egui::Context::default();
                configure(&ctx, lang, pixel);
                let mut app = Window::new(
                    lang,
                    "S-1-5-21-111-222-333-1001".into(),
                    Rc::new(Cell::new(3)),
                );
                let frame = |app: &mut Window, events| {
                    crate::gui::test_frame(
                        &ctx,
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(660., 450.),
                            )),
                            events,
                            ..Default::default()
                        },
                        |ui| draw(app, ui),
                    )
                };
                let actions = vec![
                    "repair",
                    "renew",
                    "rollback",
                    "retire",
                    "grant",
                    "revoke",
                    "uninstall",
                ];
                app.receive(Event::Actions(actions.clone()));
                frame(&mut app, vec![]);
                let menu = frame(&mut app, vec![]);
                for action in actions {
                    visible_label(&menu, action_label(action).text(lang));
                }
                let (tx, rx) = mpsc::channel();
                app.action = Some("install");
                app.receive(Event::Prompt(Msg::DoInstall, app.user.clone(), tx));
                frame(&mut app, vec![]);
                let prompt = frame(&mut app, vec![]);
                visible_label(&prompt, Msg::Approve.text(lang));
                let cancel = visible_label(&prompt, Notice::Cancel.text(lang));
                frame(&mut app, click(cancel.center()));
                assert_eq!(rx.try_recv(), Ok(false));
                let (tx, rx) = mpsc::channel();
                app.confirmation = "DELETE".into();
                app.receive(Event::Prompt(Msg::Delete, "signer".into(), tx));
                assert!(app.confirmation.is_empty());
                app.received -= std::time::Duration::from_secs(1);
                frame(&mut app, vec![]);
                let prompt = frame(&mut app, vec![]);
                let approve = visible_label(&prompt, Msg::Approve.text(lang)).center();
                frame(&mut app, click(approve));
                frame(&mut app, click(approve));
                assert!(rx.try_recv().is_err());
                app.confirmation = "DELETE".into();
                frame(&mut app, vec![]);
                frame(&mut app, click(approve));
                assert_eq!(rx.try_recv(), Ok(true));
            }
        }
    }
}
