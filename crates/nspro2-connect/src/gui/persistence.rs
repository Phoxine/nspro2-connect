use super::{
    Notice, Preview, egui,
    log::{self, Event},
    storage::{self, Changes, Failure, Settings},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread,
};

enum Job {
    Load,
    Recover(bool),
    Save(Changes),
    Record(Event),
}
type Reply = Result<Option<Settings>, Failure>;
type Request = (Job, SyncSender<Reply>);

struct Worker {
    tx: Arc<SyncSender<Request>>,
    handle: thread::JoinHandle<()>,
}

impl Worker {
    fn start(dir: Option<PathBuf>, ctx: egui::Context) -> Option<Self> {
        let (tx, rx) = mpsc::sync_channel::<Request>(16);
        let handle = thread::Builder::new()
            .name("gui-storage".into())
            .spawn(move || {
                if let Some(dir) = &dir {
                    log::record(dir, Event::Startup);
                }
                for (job, reply) in rx {
                    let Some(dir) = &dir else {
                        let _ = reply.send(Err(Failure::Io));
                        ctx.request_repaint();
                        continue;
                    };
                    let result = match job {
                        Job::Record(event) => {
                            log::record(dir, event);
                            continue;
                        }
                        Job::Load => storage::load(dir).map(Some),
                        Job::Recover(backup) => storage::recover(dir, backup)
                            .inspect(|_| log::record(dir, Event::Recovery))
                            .map(Some),
                        Job::Save(ref changes) => storage::update(dir, changes).map(|_| None),
                    };
                    if let Err(error) = result {
                        log::record(
                            dir,
                            match error {
                                Failure::Invalid => Event::Invalid,
                                Failure::Version => Event::Version,
                                Failure::Backup => Event::Backup,
                                Failure::Io if matches!(job, Job::Save(_)) => Event::Save,
                                Failure::Io => Event::Load,
                            },
                        );
                    }
                    #[cfg(not(feature = "offline-bundle"))]
                    let result = result.map(|settings| {
                        settings.map(|mut settings| {
                            settings.sdk_path = storage::load_sdk_path(dir);
                            settings
                        })
                    });
                    let _ = reply.send(result);
                    ctx.request_repaint();
                }
                if let Some(dir) = dir {
                    log::record(&dir, Event::Exit);
                }
            })
            .ok()?;
        Some(Self {
            tx: Arc::new(tx),
            handle,
        })
    }
}

#[derive(Default)]
pub(super) struct Persistence {
    changes: Changes,
    worker: Option<Worker>,
    pending: Option<Receiver<Reply>>,
    loading: bool,
    failure: Option<Failure>,
    session_only: bool,
}

impl Drop for Persistence {
    fn drop(&mut self) {
        if let Some(Worker { tx, handle }) = self.worker.take() {
            drop(tx);
            let _ = handle.join();
        }
    }
}

pub(super) fn personal_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("NSPro2 Connect"))
}

impl Persistence {
    pub(super) fn pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn start(ctx: &egui::Context) -> Self {
        let mut state = Self {
            changes: Changes::default(),
            worker: Worker::start(personal_dir(), ctx.clone()),
            loading: true,
            pending: None,
            failure: None,
            session_only: false,
        };
        state.request(Job::Load);
        state
    }

    pub(super) fn record(&self, event: Event) {
        if let Some(worker) = &self.worker {
            let _ = worker
                .tx
                .try_send((Job::Record(event), mpsc::sync_channel(1).0));
        }
    }

    #[cfg(feature = "playback")]
    pub(super) fn audio_deadline_reporter(&self) -> Option<crate::playback::DeadlineReporter> {
        // Playback must not keep the storage worker alive during GUI shutdown.
        let tx = Arc::downgrade(&self.worker.as_ref()?.tx);
        Some(Arc::new(move |diagnostic| {
            if let Some(tx) = tx.upgrade() {
                let _ = tx.try_send((
                    Job::Record(Event::AudioWrite(diagnostic)),
                    mpsc::sync_channel(1).0,
                ));
            }
        }))
    }

    fn request(&mut self, job: Job) {
        // Writes are FIFO and include all unconfirmed changes. Only the most recent
        // result matters, even when language and mapping change in one frame.
        let (reply, rx) = mpsc::sync_channel(1);
        self.pending = Some(rx);
        self.failure = None;
        if let Some(worker) = &self.worker {
            let _ = worker.tx.try_send((job, reply));
        }
    }
}

impl Preview {
    pub(super) fn save_close_to_tray(&mut self) {
        self.persistence.changes.close_to_tray = Some(self.close_to_tray);
        self.save_settings();
    }

    pub(super) fn set_rumble(&mut self, enabled: bool) {
        self.rumble_disabled = !enabled;
        self.connection.set_rumble(enabled);
        self.persistence.changes.rumble_enabled = Some(enabled);
        self.save_settings();
    }

    pub(super) fn save_language(&mut self) {
        self.persistence.changes.language = Some(self.locale.preference);
        self.save_settings();
    }

    #[cfg(not(feature = "offline-bundle"))]
    pub(super) fn save_sdk_path(&mut self) {
        self.persistence.changes.sdk_path = Some(self.dll.trim().to_owned());
        self.save_settings();
    }

    pub(super) fn save_mapping(&mut self) {
        self.persistence.changes.config = Some(self.active.clone());
        self.save_settings();
    }

    fn save_settings(&mut self) {
        if self.persistence.loading || self.persistence.session_only {
            return;
        }
        self.persistence
            .request(Job::Save(self.persistence.changes.clone()));
    }

    pub(super) fn poll_storage(&mut self, ctx: &egui::Context) {
        let state = &mut self.persistence;
        let Some(rx) = &state.pending else { return };
        match rx.try_recv() {
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
                return;
            }
            Ok(Ok(Some(settings))) => {
                #[cfg(not(feature = "offline-bundle"))]
                {
                    self.dll = settings.sdk_path;
                }
                self.active = settings.config;
                self.close_to_tray = settings.close_to_tray;
                self.rumble_disabled = !settings.rumble_enabled;
                self.draft = self.active.clone();
                self.locale.preference = settings.language;
                self.locale.install(ctx);
                state.loading = false;
            }
            Ok(Ok(None)) => state.changes = Changes::default(),
            Ok(Err(error)) => state.failure = Some(error),
            Err(TryRecvError::Disconnected) => state.failure = Some(Failure::Io),
        }
        state.pending = None;
    }

    pub(super) fn storage_dialog(&mut self, root: &mut egui::Ui) {
        let lang = self.locale.language();
        let state = &mut self.persistence;
        let Some(error) = state.failure else {
            egui::CentralPanel::default().show(root, |ui| {
                ui.spinner();
                ui.label(Notice::Wait.text(lang));
            });
            return;
        };
        let message = match error {
            _ if !state.loading => Notice::SaveError,
            Failure::Invalid => Notice::Damaged,
            Failure::Version => Notice::Version,
            Failure::Backup => Notice::BadBackup,
            Failure::Io => Notice::ReadError,
        };
        egui::Modal::new(egui::Id::unique("storage")).show(root.ctx(), |ui| {
            ui.set_width(420.);
            ui.colored_label(super::ERROR, message.text(lang));
            super::report_button(ui, lang, message, self.mode);
            if self.persistence.loading {
                if error != Failure::Io {
                    if ui.button(Notice::RestoreBackup.text(lang)).clicked() {
                        self.persistence.request(Job::Recover(true));
                    }
                    if ui.button(Notice::Defaults.text(lang)).clicked() {
                        self.persistence.request(Job::Recover(false));
                    }
                }
                if ui.button(Notice::TryAgain.text(lang)).clicked() {
                    self.persistence.request(Job::Load);
                }
                if ui.button(Notice::Temporary.text(lang)).clicked() {
                    self.persistence.session_only = true;
                    self.persistence.loading = false;
                    self.persistence.failure = None;
                }
            } else if ui.button(Notice::TryAgain.text(lang)).clicked() {
                self.save_settings();
            } else if ui.button(Notice::Close.text(lang)).clicked() {
                self.persistence.failure = None;
            }
        });
    }

    pub(super) fn loading(&self) -> bool {
        self.persistence.loading
    }
    pub(super) fn storage_failed(&self) -> bool {
        self.persistence.failure.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        app::live::Connection,
        gui::{Language, i18n::LanguagePreference},
    };
    use std::time::{Duration, Instant};

    fn wait(app: &mut Preview, ctx: &egui::Context) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while app.persistence.pending.is_some() {
            assert!(Instant::now() < deadline);
            app.poll_storage(ctx);
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    #[cfg(not(feature = "offline-bundle"))]
    fn sdk_path_survives_restart_and_can_be_cleared_without_rewriting_settings() {
        let dir = std::env::temp_dir().join(format!("nspro2-sdk-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let ctx = egui::Context::default();
        let launch = || {
            let mut app = Preview::default();
            app.persistence.worker = Worker::start(Some(dir.clone()), ctx.clone());
            app.persistence.loading = true;
            app.persistence.request(Job::Load);
            wait(&mut app, &ctx);
            assert!(!app.loading());
            app
        };

        let mut app = launch();
        assert!(app.dll.is_empty());
        app.close_to_tray = true;
        app.save_close_to_tray();
        wait(&mut app, &ctx);
        let settings = std::fs::read(dir.join("settings.toml")).unwrap();

        let path = r"C:\遊戲 'SDK'\WinUHidDevs.dll";
        app.dll = path.into();
        app.save_sdk_path();
        wait(&mut app, &ctx);
        drop(app);
        let mut app = launch();
        assert_eq!(app.dll, path);
        assert!(app.close_to_tray);
        assert_eq!(std::fs::read(dir.join("settings.toml")).unwrap(), settings);

        app.dll.clear();
        app.save_sdk_path();
        wait(&mut app, &ctx);
        drop(app);
        assert!(launch().dll.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn disconnect_keeps_draft_out_of_preference_saves_and_retry_survives_restart() {
        let dir = std::env::temp_dir().join(format!("nspro2-gui-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let ctx = egui::Context::default();
        let launch = || {
            let mut app = Preview::default();
            app.persistence.worker = Worker::start(Some(dir.clone()), ctx.clone());
            app.persistence.loading = true;
            app.persistence.request(Job::Load);
            wait(&mut app, &ctx);
            assert!(!app.loading());
            app
        };
        let mut app = launch();
        let (session, commands) = Connection::game_fixture();
        app.connection = session;
        app.draft.set("C=key:Space").unwrap();
        let draft = app.draft.clone();
        app.apply(false);
        let language = LanguagePreference::Manual(Language::English);
        app.locale.preference = language;
        app.save_language();
        assert!(!app.close_to_tray);
        app.close_to_tray = true;
        app.save_close_to_tray();
        app.set_rumble(false);
        drop(commands);
        app.connection.shutdown().unwrap();
        app.finish_apply();
        wait(&mut app, &ctx);
        assert!(app.error.is_some());
        assert_eq!(app.draft, draft);
        assert_eq!(app.active, Default::default());
        assert_eq!(
            storage::load(&dir).unwrap(),
            Settings {
                language,
                close_to_tray: true,
                rumble_enabled: false,
                ..Settings::default()
            }
        );

        let (session, mut commands) = Connection::game_fixture();
        app.connection = session;
        app.error = None;
        app.apply(false);
        commands.try_recv().unwrap().reply.send(Ok(())).unwrap();
        app.finish_apply();
        drop(app); // exit drains the worker even before the next GUI frame
        let mut app = launch();
        assert_eq!(app.locale.preference, language);
        assert!(app.close_to_tray);
        assert!(app.rumble_disabled);
        assert_eq!(app.active, draft);
        assert_eq!(app.draft, draft);
        let lock = std::fs::File::open(dir.join("settings.lock")).unwrap();
        lock.lock().unwrap();
        app.draft.reset();
        app.apply(false);
        assert!(app.rumble_disabled);
        app.set_rumble(true);
        wait(&mut app, &ctx);
        assert!(app.storage_failed());
        assert!(!app.rumble_disabled);
        assert!(!storage::load(&dir).unwrap().rumble_enabled);
        assert_eq!(storage::load(&dir).unwrap().config, draft);
        drop(lock);
        app.save_settings();
        wait(&mut app, &ctx);
        assert!(!app.storage_failed());
        assert!(storage::load(&dir).unwrap().rumble_enabled);
        assert_eq!(storage::load(&dir).unwrap().config, Default::default());
        drop(app);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
