//! Page navigation is independent of the mapping editor and live session.
use super::*;

impl Preview {
    pub(super) fn preferences_open(&self) -> bool {
        #[cfg(feature = "offline-bundle")]
        {
            self.files.is_some()
        }
        #[cfg(not(feature = "offline-bundle"))]
        {
            self.standard_tab.is_some()
        }
    }

    pub(super) fn maintenance_running(&self) -> bool {
        #[cfg(feature = "offline-bundle")]
        {
            self.files.as_ref().is_some_and(files::Dialog::running)
        }
        #[cfg(not(feature = "offline-bundle"))]
        {
            false
        }
    }

    fn close_preferences(&mut self) {
        #[cfg(feature = "offline-bundle")]
        {
            self.files = None;
        }
        #[cfg(not(feature = "offline-bundle"))]
        {
            self.standard_tab = None;
        }
    }

    pub(super) fn preferences_toggle(&mut self, ui: &mut Ui) {
        let open = self.preferences_open();
        let title = Notice::Preferences.text(self.locale.language());
        let response = ui
            .add_enabled(
                !self.maintenance_running(),
                egui::Button::new("")
                    .min_size(vec2(38., HEIGHT))
                    .selected(open),
            )
            .on_hover_text(title);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), title)
        });
        // Draw the gear in both skins without depending on a symbol font.
        let center = response.rect.center();
        let color = if open || response.hovered() {
            CYAN
        } else {
            TEXT
        };
        let paint = ui.painter();
        paint.circle_stroke(center, 8., (3., color));
        paint.circle_stroke(center, 3., (1.8, color));
        for i in 0..8 {
            let axis = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
            paint.line_segment([center + 8. * axis, center + 12. * axis], (4., color));
        }
        if response.clicked() {
            if open {
                self.close_preferences();
            } else {
                #[cfg(feature = "offline-bundle")]
                self.open_files(ui.ctx());
                #[cfg(not(feature = "offline-bundle"))]
                {
                    self.open_standard(Tab::Language);
                }
            }
        }
    }

    pub(super) fn preferences(&mut self, ui: &mut Ui, header: Rect, body: Rect) {
        let lang = self.locale.language();
        label(
            ui,
            header,
            Align2::CENTER_CENTER,
            Notice::Preferences.text(lang),
            18.,
            TEXT,
        );
        let back = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(header)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
                |ui| {
                    ui.add_enabled(
                        !self.maintenance_running(),
                        egui::Button::new(Notice::Close.text(lang)).min_size(vec2(92., HEIGHT)),
                    )
                    .clicked()
                },
            )
            .inner;
        if back
            || (!self.maintenance_running()
                && self.error.is_none()
                && !self.storage_failed()
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)))
        {
            self.close_preferences();
            ui.ctx().request_repaint();
            return;
        }
        let previous = self.locale.preference;
        ui.scope_builder(
            egui::UiBuilder::new().id_salt("preferences").max_rect(body),
            |ui| {
                #[cfg(feature = "offline-bundle")]
                self.files_dialog(ui, lang);
                #[cfg(not(feature = "offline-bundle"))]
                self.standard_preferences(ui, lang);
            },
        );
        if previous != self.locale.preference {
            self.save_language();
        }
    }
}

messages! {
    Language => ["System language","系統語言","系统语言","システム言語","시스템 언어"],
    Locations => ["File locations","檔案位置","文件位置","保存場所","파일 위치"],
    Notices => ["Third-party notices","第三方授權公告","第三方许可声明","第三者ライセンス","타사 라이선스"],
    Personal => ["Settings, backup and logs","設定、備份與日誌","设置、备份和日志","設定、バックアップ、ログ","설정, 백업 및 로그"],
    Open => ["Open folder","開啟資料夾","打开文件夹","フォルダーを開く","폴더 열기"],
    Unavailable => ["Folder unavailable","無法存取資料夾","无法访问文件夹","フォルダーを開けません","폴더를 열 수 없습니다"],
}

#[cfg(not(feature = "offline-bundle"))]
mod standard {
    messages! {
        Dll => ["Driver DLL","驅動 DLL","驱动 DLL","ドライバー DLL","드라이버 DLL"],
        Path => ["Full path to WinUHidDevs.dll","WinUHidDevs.dll 完整路徑","WinUHidDevs.dll 完整路径","WinUHidDevs.dll のフルパス","WinUHidDevs.dll 전체 경로"],
        Browse => ["Browse","瀏覽","浏览","参照","찾아보기"],
        DriverSetup => ["Driver setup","驅動設定","驱动设置","ドライバー設定","드라이버 설정"],
        DriverGuide => ["Open WinUHid setup guide","開啟 WinUHid 安裝指南","打开 WinUHid 安装指南","WinUHid 導入ガイドを開く","WinUHid 설치 안내 열기"],
        Prepare => ["For Xbox game input, install a compatible WinUHid driver, check that your account has access, and select WinUHidDevs.dll from the folder with both verified SDK files.","若要在遊戲中使用 Xbox 手把，請先安裝相容的 WinUHid 驅動、確認帳號已獲授權，再於兩份已驗證的 SDK 檔案所在資料夾選取 WinUHidDevs.dll。","如需在游戏中使用 Xbox 手柄，请先安装兼容的 WinUHid 驱动，确认账号已有权限，再从存放两份已验证 SDK 文件的文件夹中选择 WinUHidDevs.dll。","ゲームで Xbox コントローラーとして使うには、対応する WinUHid ドライバーを導入し、アカウントの権限を確認してから、検証済みの SDK 2 件があるフォルダーで WinUHidDevs.dll を選んでください。","게임에서 Xbox 컨트롤러로 사용하려면 호환되는 WinUHid 드라이버를 설치하고 계정 권한을 확인한 뒤, 검증된 SDK 파일 두 개가 있는 폴더에서 WinUHidDevs.dll을 선택하세요."],
        SavedForUser => ["The SDK path is saved for this Windows account.","SDK 路徑會儲存在目前的 Windows 帳號設定。","SDK 路径会保存在当前 Windows 账号的设置中。","SDK パスは現在の Windows アカウントの設定に保存されます。","SDK 경로는 현재 Windows 계정의 설정에 저장됩니다."],
        Locked => ["Disconnect the game bridge to change the SDK path.","請先中斷遊戲轉接，再變更 SDK 路徑。","请先断开游戏转接，再更改 SDK 路径。","SDK パスを変更するにはゲーム連携を切断してください。","SDK 경로를 바꾸려면 게임 연결을 먼저 끊으세요."],
        PrepareNotices => ["To read the notices offline, prepare the license evidence from the workspace root, then rebuild.", "若要離線閱讀公告，請在工作區根目錄準備授權證據，再重新建置。", "如需离线阅读声明，请在工作区根目录准备许可证据，然后重新构建。", "オフラインで読むには、ワークスペースのルートでライセンス資料を準備してから再ビルドしてください。", "오프라인에서 읽으려면 작업 공간 루트에서 라이선스 자료를 준비한 뒤 다시 빌드하세요."],
        LicenseGuide => ["View third-party licenses","查看第三方授權","查看第三方许可","第三者ライセンスを表示","타사 라이선스 보기"],
    }
}

#[cfg(not(feature = "offline-bundle"))]
pub(super) use standard::Msg as StandardNotice;

#[cfg(not(feature = "offline-bundle"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Language,
    Locations,
    Driver,
    Notices,
}

#[cfg(not(feature = "offline-bundle"))]
fn driver_guide_url(lang: Language) -> String {
    let file = match lang {
        Language::English => "README.md",
        Language::Traditional => "README.zh-Hant.md",
        Language::Simplified => "README.zh-Hans.md",
        Language::Japanese => "README.ja.md",
        Language::Korean => "README.ko.md",
    };
    format!(
        "https://github.com/Phoxine/nspro2-connect/blob/main/docs/user-guide/{file}#winuhid-setup"
    )
}
#[cfg(not(feature = "offline-bundle"))]
impl Preview {
    pub(super) fn open_standard(&mut self, tab: Tab) {
        self.standard_tab = Some(tab);
        self.open_folder_failed = false;
    }

    fn standard_preferences(&mut self, ui: &mut Ui, lang: Language) {
        let Some(tab) = &mut self.standard_tab else {
            return;
        };
        let content = sidebar(
            ui,
            tab,
            [
                (Tab::Language, Msg::Language.text(lang)),
                (Tab::Locations, Msg::Locations.text(lang)),
                (Tab::Driver, StandardNotice::DriverSetup.text(lang)),
                (Tab::Notices, Msg::Notices.text(lang)),
            ],
        );
        let tab = *tab;
        ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
            if tab == Tab::Notices && !super::notices::EMBEDDED.is_empty() {
                super::notices::show(ui, lang);
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt(tab as u8)
                .auto_shrink([false, false])
                .show(ui, |ui| match tab {
                    Tab::Language => {
                        ui.spacing_mut().item_spacing.y = 14.;
                        self.locale.radios(ui, Notice::System.text(lang));
                    }
                    Tab::Locations => personal_location(
                        ui,
                        lang,
                        persistence::personal_dir().as_deref(),
                        "settings.toml   settings.bak   sdk-path.txt   app.log",
                        &mut self.open_folder_failed,
                    ),
                    Tab::Driver => {
                        ui.label(StandardNotice::Prepare.text(lang));
                        ui.hyperlink_to(
                            StandardNotice::DriverGuide.text(lang),
                            driver_guide_url(lang),
                        );
                        ui.separator();
                        ui.strong(StandardNotice::Dll.text(lang));
                        self.driver_path(ui, lang);
                        ui.weak(if self.locked() {
                            StandardNotice::Locked.text(lang)
                        } else {
                            StandardNotice::SavedForUser.text(lang)
                        });
                    }
                    Tab::Notices => {
                        if cfg!(target_env = "msvc") && cfg!(feature = "default") && cfg!(feature = "playback")
                            && !cfg!(feature = "audio-probe")
                        {
                            ui.label(StandardNotice::PrepareNotices.text(lang));
                            ui.label(egui::RichText::new(
                                "./scripts/New-PlaybackEvidence.ps1 -DistributionReview -StandardRelease",
                            ).monospace());
                        }
                        ui.hyperlink_to(
                            StandardNotice::LicenseGuide.text(lang),
                            "https://github.com/Phoxine/nspro2-connect/tree/main/resources/licenses",
                        );
                    }
                });
        });
    }
}

pub(super) fn sidebar<T: PartialEq>(
    ui: &mut Ui,
    selected: &mut T,
    tabs: impl IntoIterator<Item = (T, &'static str)>,
) -> Rect {
    let body = ui.max_rect();
    let nav = Rect::from_min_size(body.min, vec2(204., body.height()));
    ui.scope_builder(egui::UiBuilder::new().max_rect(nav), |ui| {
        ui.spacing_mut().item_spacing.y = 10.;
        for (tab, name) in tabs {
            let button = if tab == *selected {
                egui::Button::new(RichText::new(name).color(CYAN))
                    .fill(SELECTED)
                    .stroke((1., CYAN))
            } else {
                egui::Button::new(name)
            };
            if ui.add_sized([nav.width(), 48.], button).clicked() {
                *selected = tab;
            }
        }
    });
    let mut content = body;
    content.min.x = nav.right() + 18.;
    ui.painter().rect_filled(content, 4., PANEL);
    content.shrink(16.)
}

pub(super) fn personal_location(
    ui: &mut Ui,
    lang: Language,
    dir: Option<&std::path::Path>,
    files: &str,
    open_failed: &mut bool,
) {
    ui.strong(Msg::Personal.text(lang));
    if let Some(dir) = dir {
        ui.label(dir.display().to_string());
        ui.monospace(files);
        if ui.button(Msg::Open.text(lang)).clicked() {
            *open_failed = !open_personal(dir);
        }
    }
    if dir.is_none() || *open_failed {
        ui.colored_label(ERROR, Msg::Unavailable.text(lang));
    }
}
fn open_personal(dir: &std::path::Path) -> bool {
    use std::{
        os::windows::ffi::OsStrExt,
        path::{Component, Prefix},
    };
    use windows_sys::{
        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        core::w,
    };
    let Some(Component::Prefix(prefix)) = dir.components().next() else {
        return false;
    };
    if !matches!(prefix.kind(), Prefix::Disk(_)) || !dir.is_absolute() || !dir.is_dir() {
        return false;
    }
    let path: Vec<_> = dir.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: both strings stay NUL-terminated for the call. Request only the
    // folder verb without parameters. The return value is a status, not owned.
    let status = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            w!("explore"),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    status as usize > 32
}
