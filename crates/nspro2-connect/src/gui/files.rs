//! Offline resources and explicit launch of the separate maintenance process.
pub(crate) mod maintenance;
mod personal;
use super::{Language, Notice, Preview, Ui, egui, notices, persistence, preferences};
use crate::{offline, virtual_gamepad::preflight};
use maintenance::Operation;
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
    time::SystemTime,
};

messages! {
    Expiry => ["Certificate expires (UTC)","憑證到期時間 (UTC)","证书到期时间 (UTC)","証明書の有効期限 (UTC)","인증서 만료일 (UTC)"],
    Unsupported => ["Maintenance requires native Windows 11 x64 with code integrity on, test signing off and either Secure Boot or enforced memory integrity.","維護需要原生 Windows 11 x64，啟用程式碼完整性、停用測試簽署，並啟用安全開機或強制執行記憶體完整性。","维护需要原生 Windows 11 x64，启用代码完整性、关闭测试签名，并启用安全启动或强制执行内存完整性。","管理にはネイティブ Windows 11 x64 が必要です。コード整合性が有効、テスト署名が無効で、セキュアブートまたはメモリ整合性が適用されている必要があります。","관리에는 네이티브 Windows 11 x64가 필요합니다. 코드 무결성을 켜고 테스트 서명을 끈 상태에서 보안 부팅 또는 메모리 무결성 적용이 필요합니다."],
    Setup => ["Set up game mode","設定遊戲轉接","设置游戏转接","ゲームモードの設定","게임 모드 설정"],
    Guide => ["Game mode needs the bundled files. Open Driver maintenance to check the destination. You can keep a compatible driver.","遊戲轉接需要先部署內嵌資源。請到「驅動維護」確認安裝位置。已有相容驅動可繼續沿用。","游戏转接需要先部署内置资源。请到“驱动维护”确认安装位置。已有兼容驱动可继续使用。","ゲームモードには同梱ファイルが必要です。「ドライバー管理」で配置先を確認してください。互換性のあるドライバーはそのまま使えます。","게임 모드에는 내장 파일이 필요합니다. 드라이버 관리에서 설치 위치를 확인하세요. 호환되는 드라이버는 계속 사용할 수 있습니다."],
    StageScope => ["Deploy the bundled files for all users here. This keeps the existing driver and certificate trust.","在此部署內嵌檔案供所有使用者使用，保留既有驅動和憑證信任。","在此部署内置文件供所有用户使用，保留已有驱动和证书信任。","すべてのユーザーに同梱ファイルを配置します。既存のドライバーと証明書の信頼設定は維持されます。","모든 사용자용 내장 파일을 여기에 배포합니다. 기존 드라이버와 인증서 신뢰 설정을 유지합니다."],
    Stage => ["Confirm file deployment only","確認只部署資源","确认仅部署资源","ファイルのみ配置する","파일만 배포 확인"],
    Repair => ["Files are incomplete. Check the source before repairing.","資源不完整。請先核對安裝來源再修復。","资源不完整。请先核对安装来源再修复。","ファイルが不足しています。修復前に導入元を確認してください。","파일이 불완전합니다. 복구 전에 설치 출처를 확인하세요."],
    CheckFiles => ["Check the SDK and WinUHid in Settings > File locations.","請在「設定」的「檔案位置」檢查 SDK 與 WinUHid。","请在“设置”的“文件位置”检查 SDK 和 WinUHid。","「設定」の「保存場所」で SDK と WinUHid を確認してください。","설정의 파일 위치에서 SDK와 WinUHid를 확인하세요."],
    Unavailable => ["Folder unavailable","無法存取資料夾","无法访问文件夹","フォルダーを開けません","폴더를 열 수 없습니다"],
    Checking => ["Checking files and driver…","正在檢查檔案與驅動…","正在检查文件与驱动…","ファイルとドライバーを確認中…","파일 및 드라이버 확인 중…"],
    Present => ["Resource files present","已有資源檔案","已有资源文件","リソースがあります","리소스 파일이 있습니다"],
    Ready => ["WinUHid driver and account access verified.","已驗證 WinUHid 驅動與帳號權限。","已验证 WinUHid 驱动与账号权限。","WinUHid ドライバーとアカウントの権限を確認しました。","WinUHid 드라이버 및 계정 권한을 확인했습니다."],
    Retry => ["Connection will resume if verification succeeds.","驗證成功後將繼續連線。","验证成功后将继续连接。","確認に成功すると接続を再開します。","확인이 완료되면 연결을 재개합니다."],
    Missing => ["Resources missing or incomplete","資源尚未部署或不完整","资源尚未部署或不完整","リソースが未配置または不完全です","리소스가 없거나 불완전합니다"],
    Driver => ["Driver files","驅動檔案","驱动文件","ドライバーファイル","드라이버 파일"],
    Records => ["Maintenance records (administrators only)","維護紀錄（僅限管理員）","维护记录（仅管理员）","保守記録（管理者のみ）","유지 관리 기록(관리자 전용)"],
    Manage => ["Driver maintenance","驅動維護","驱动维护","ドライバー管理","드라이버 관리"],
    Scope => ["Review available changes for all users in a separate administrator window.","請在獨立的管理員視窗確認適用的變更，操作會影響所有使用者。","请在单独的管理员窗口确认适用的更改，操作会影响所有用户。","別の管理者画面で、すべてのユーザーに適用される変更を確認します。","별도의 관리자 창에서 모든 사용자에게 적용되는 변경 사항을 확인하세요."],
    Launch => ["Open maintenance window","開啟維護視窗","打开维护窗口","管理画面を開く","관리 창 열기"],
    Ineligible => ["Disconnect and run the GUI without administrator privileges.","請中斷連線並以一般權限執行主程式。","请断开连接并以普通权限运行主程序。","接続を解除して一般権限で起動してください。","연결을 끊고 일반 권한으로 실행하세요."],
    Waiting => ["Finish in the administrator window.","請在管理員視窗完成操作。","请在管理员窗口完成操作。","管理者画面で操作を完了してください。","관리자 창에서 작업을 완료하세요."],
    Failed => ["Maintenance failed. Check the administrator window for details.","維護失敗。請查看管理員視窗的詳細資訊。","维护失败。请查看管理员窗口的详细信息。","管理に失敗しました。管理者画面の詳細を確認してください。","관리 작업에 실패했습니다. 관리자 창에서 세부 정보를 확인하세요."],
    Cancelled => ["Maintenance cancelled.","已取消維護。","已取消维护。","管理をキャンセルしました。","관리 작업을 취소했습니다."],
    Reboot => ["Restart Windows before retrying.","請重新啟動 Windows 後再試。","请重新启动 Windows 后重试。","Windows を再起動してから再試行してください。","Windows를 다시 시작한 후 다시 시도하세요."],
    Done => ["Maintenance complete.","維護完成。","维护完成。","管理が完了しました。","관리 작업을 완료했습니다."],
    Removed => ["Uninstalled.","已解除安裝。","已卸载。","削除が完了しました。","제거했습니다."],
    Soon => ["Renew within 30 days","憑證將在 30 天內到期","证书将在 30 天内到期","証明書は30日以内に失効","인증서 30일 이내 만료"],
    Expired => ["Certificate expired","憑證已過期","证书已过期","証明書が失効しました","인증서 만료됨"],
    Delete => ["Also delete my personal data after uninstall","解除安裝後也刪除我的個人資料","卸载后也删除我的个人数据","削除後に自分の個人データも消去","제거 후 내 개인 데이터도 삭제"],
    Confirm => ["Uninstalled. Permanently delete these files for this account only? Closing keeps them.","已解除安裝。要永久刪除此帳號的下列檔案嗎？關閉即可保留。","已卸载。要永久删除此账号的下列文件吗？关闭即可保留。","削除が完了しました。このアカウントの次のファイルを完全に消去しますか？閉じると保持されます。","제거했습니다. 이 계정의 다음 파일을 영구 삭제할까요? 닫으면 유지됩니다."],
    Clear => ["Delete and exit","刪除並結束","删除并退出","消去して終了","삭제 후 종료"],
    Incomplete => ["Could not clear all personal data. Check the folder.","無法清除所有個人資料，請檢查資料夾。","无法清除所有个人数据，请检查文件夹。","個人データをすべて消去できませんでした。フォルダーを確認してください。","일부 개인 데이터를 삭제하지 못했습니다. 폴더를 확인하세요."],
}

pub(super) fn sdk_path() -> String {
    offline::install_dir()
        .ok()
        .and_then(|root| {
            root.join("sdk")
                .join("WinUHidDevs.dll")
                .into_os_string()
                .into_string()
                .ok()
        })
        .unwrap_or_default()
}

#[derive(Default)]
pub(super) struct Inventory {
    pending: Option<mpsc::Receiver<Report>>,
    report: Option<Report>,
}

struct Report {
    status: Msg,
    driver_error: Option<Notice>,
    fresh: bool,
    maintenance_allowed: bool,
    user: Option<String>,
    elevated: bool,
    expiry: Option<u64>,
}

impl Report {
    fn show_driver(&self, ui: &mut Ui, lang: Language) {
        if let Some(notice) = self.driver_error {
            ui.colored_label(super::PRIMARY, super::guidance(notice, lang));
        } else {
            ui.colored_label(super::SUCCESS, Msg::Ready.text(lang));
        }
    }
}

fn expiry_date(seconds: u64) -> Option<String> {
    use windows_sys::Win32::{Foundation::FILETIME, System::Time::FileTimeToSystemTime};
    let ticks = seconds
        .checked_add(11_644_473_600)?
        .checked_mul(10_000_000)?;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut date = Default::default();
    // SAFETY: both structures are live and non-overlapping during this synchronous conversion.
    if unsafe { FileTimeToSystemTime(&file, &mut date) } == 0 {
        return None;
    }
    Some(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        date.wYear, date.wMonth, date.wDay, date.wHour, date.wMinute
    ))
}

fn warning(now: u64, expiry: u64) -> Option<Msg> {
    if expiry <= now {
        Some(Msg::Expired)
    } else if expiry - now <= 30 * 86_400 {
        Some(Msg::Soon)
    } else {
        None
    }
}

impl Inventory {
    #[cfg(test)]
    pub(super) fn fresh_install(driver_error: Option<Notice>, maintenance_allowed: bool) -> Self {
        Self {
            pending: None,
            report: Some(Report {
                status: Msg::Missing,
                driver_error,
                fresh: true,
                maintenance_allowed,
                user: Some("S-1-5-21-111-222-333-1001".into()),
                elevated: false,
                expiry: None,
            }),
        }
    }

    pub(super) fn start(ctx: &egui::Context) -> Self {
        // Navigation tests supply their own reports and must not probe host devices.
        if cfg!(test) {
            return Self::default();
        }
        Self::check(ctx, false)
    }

    fn check(ctx: &egui::Context, after_success: bool) -> Self {
        let (tx, result) = mpsc::channel();
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("resource-status".into())
            .spawn(move || {
                let installed = offline::installed();
                // Do not contend for the gameplay reservation during startup
                // or ordinary inspection. A successful operation must pass
                // the same SDK, reservation and access checks as Connect.
                let driver = if after_success && installed {
                    preflight::verify(Path::new(&sdk_path())).map(drop)
                } else {
                    preflight::verify_driver()
                };
                let _ = tx.send(Report {
                    driver_error: driver.err().map(|e| Notice::verification(e.kind)),
                    maintenance_allowed: crate::virtual_gamepad::identity::check_platform().is_ok(),
                    fresh: offline::install_dir()
                        .is_ok_and(|root| matches!(root.try_exists(), Ok(false))),
                    status: if installed {
                        Msg::Present
                    } else {
                        Msg::Missing
                    },
                    user: crate::virtual_gamepad::identity::current_user().ok(),
                    elevated: maintenance::admin(),
                    expiry: offline::driver::expiry(),
                });
                ctx.request_repaint();
            });
        Self {
            pending: Some(result),
            report: None,
        }
    }

    pub(super) fn poll(&mut self) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(report) => self.report = Some(report),
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {}
            }
            self.pending = None;
        }
    }

    pub(super) fn warning(&self) -> Option<Msg> {
        let expiry = self.report.as_ref()?.expiry?;
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()?
            .as_secs();
        warning(now, expiry)
    }

    pub(super) fn setup_hint(&self, lang: Language) -> Option<&'static str> {
        let report = self.report.as_ref()?;
        if let Some(notice) = report.driver_error {
            return Some(super::guidance(notice, lang));
        }
        (report.status == Msg::Missing).then(|| Msg::Guide.text(lang))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Language,
    Locations,
    Maintenance,
    Notices,
}

pub(super) struct Dialog {
    root: Option<PathBuf>,
    personal: Option<PathBuf>,
    tab: Tab,
    result: Option<mpsc::Receiver<std::io::Result<u32>>>,
    feedback: Option<Msg>,
    retry_generation: Option<u64>,
    cleanup: bool,
    clear_on_exit: bool,
    open_failed: bool,
}

impl Preview {
    pub(super) fn open_maintenance(&mut self, ctx: &egui::Context, retry: bool) {
        if self.files.is_none() {
            self.open_files(ctx);
        }
        if let Some(dialog) = &mut self.files {
            dialog.tab = Tab::Maintenance;
            // A prior maintenance success cannot authorize a new connection attempt.
            if dialog.feedback == Some(Msg::Done) {
                dialog.feedback = None;
            }
            dialog.retry_generation = retry.then(|| self.connection.generation());
        }
    }

    pub(super) fn open_files(&mut self, ctx: &egui::Context) {
        self.inventory = Inventory::start(ctx);
        self.files = Some(Dialog {
            root: offline::install_dir().ok(),
            personal: persistence::personal_dir(),
            tab: Tab::Language,
            result: None,
            feedback: None,
            retry_generation: None,
            cleanup: false,
            clear_on_exit: false,
            open_failed: false,
        });
    }

    pub(super) fn driver_warning(&mut self, ui: &mut Ui) {
        let lang = self.locale.language();
        let (title, hint) = if let Some(msg) = self.inventory.warning() {
            (msg.text(lang), Msg::Manage.text(lang))
        } else if !self.connection.busy()
            && let Some(hint) = self.inventory.setup_hint(lang)
        {
            (Msg::Manage.text(lang), hint)
        } else {
            return;
        };
        if ui
            .button(egui::RichText::new(title).color(super::PRIMARY))
            .on_hover_text(hint)
            .clicked()
        {
            self.open_maintenance(ui.ctx(), false);
        }
    }

    pub(super) fn files_dialog(&mut self, ui: &mut Ui, lang: Language) {
        let ctx = ui.ctx().clone();
        let idle = !self.connection.busy()
            && !self.connection.blocked()
            && !self.connection.applying()
            && !self.persistence.pending();
        let Some(dialog) = &mut self.files else {
            return;
        };
        dialog.show(ui, &mut self.locale, lang, &mut self.inventory, idle);
        if idle
            && dialog.should_retry(&self.inventory, self.connection.generation())
            && self.mode == super::Mode::Game
            && self.can_toggle()
        {
            self.files = None;
            self.toggle_connection();
            ctx.request_repaint();
        } else if self.files.as_ref().is_some_and(|d| d.clear_on_exit) {
            self.exiting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    pub(super) fn finish_cleanup(&mut self) {
        let Some(dialog) = self.files.as_ref().filter(|d| d.clear_on_exit) else {
            return;
        };
        // Join the personal storage worker before removing its exit log.
        drop(std::mem::take(&mut self.persistence));
        let user = self
            .inventory
            .report
            .as_ref()
            .and_then(|r| r.user.as_deref());
        if let (Some(path), Some(sid)) = (&dialog.personal, user)
            && personal::clear(path, sid).is_ok()
        {
            return;
        }
        use windows_sys::{
            Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
            core::w,
        };
        let message = Msg::Incomplete
            .text(self.locale.language())
            .encode_utf16()
            .chain([0])
            .collect::<Vec<_>>();
        // SAFETY: static title and terminated message remain live until return.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                message.as_ptr(),
                w!("NSPro2 Connect"),
                MB_ICONERROR,
            );
        }
    }
}

impl Dialog {
    fn should_retry(&self, inventory: &Inventory, generation: u64) -> bool {
        !self.running()
            && self.retry_generation == Some(generation)
            && self.feedback == Some(Msg::Done)
            && inventory.report.as_ref().is_some_and(|report| {
                report.status == Msg::Present && report.driver_error.is_none() && !report.elevated
            })
    }

    pub(super) fn running(&self) -> bool {
        self.result.is_some() || self.clear_on_exit
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        locale: &mut super::Locale,
        lang: Language,
        inventory: &mut Inventory,
        idle: bool,
    ) {
        let ctx = ui.ctx();
        if let Some(rx) = &self.result {
            let feedback = match rx.try_recv() {
                Ok(Ok(10)) if self.cleanup => Some(Msg::Confirm),
                Ok(Ok(10)) => Some(Msg::Removed),
                Ok(Ok(0)) => Some(Msg::Done),
                Ok(Ok(4)) => {
                    self.retry_generation = None;
                    Some(Msg::Done)
                }
                Ok(Ok(2)) => Some(Msg::Reboot),
                Ok(Ok(3)) => Some(Msg::Cancelled),
                Ok(Err(e))
                    if e.raw_os_error()
                        == Some(windows_sys::Win32::Foundation::ERROR_CANCELLED as i32) =>
                {
                    Some(Msg::Cancelled)
                }
                Err(mpsc::TryRecvError::Empty) => None,
                _ => Some(Msg::Failed),
            };
            if let Some(message) = feedback {
                self.feedback = Some(message);
                self.result = None;
                self.cleanup = false;
                *inventory = Inventory::check(ctx, message == Msg::Done);
            }
        }
        inventory.poll();
        let content = preferences::sidebar(
            ui,
            &mut self.tab,
            [
                (Tab::Language, preferences::Msg::Language.text(lang)),
                (Tab::Locations, preferences::Msg::Locations.text(lang)),
                (Tab::Maintenance, Msg::Manage.text(lang)),
                (Tab::Notices, preferences::Msg::Notices.text(lang)),
            ],
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
            let area = egui::ScrollArea::vertical()
                .id_salt(self.tab as u8)
                .auto_shrink([false, false]);
            if self.tab == Tab::Language {
                ui.spacing_mut().item_spacing.y = 14.;
                locale.radios(ui, Notice::System.text(lang));
            } else if self.tab == Tab::Notices {
                notices::show(ui, lang);
            } else if self.tab == Tab::Maintenance {
                area.show(ui, |ui| self.manage(ui, lang, inventory, idle));
            } else {
                area.show(ui, |ui| self.locations(ui, lang, inventory));
            }
        });
    }

    fn locations(&mut self, ui: &mut Ui, lang: Language, inventory: &Inventory) {
        preferences::personal_location(
            ui,
            lang,
            self.personal.as_deref(),
            "settings.toml   settings.bak   app.log",
            &mut self.open_failed,
        );
        ui.separator();
        let Some(root) = &self.root else {
            ui.label(Msg::Unavailable.text(lang));
            return;
        };
        let status = match &inventory.report {
            Some(report) => report.status,
            None if inventory.pending.is_some() => Msg::Checking,
            None => Msg::Unavailable,
        };
        ui.strong(status.text(lang));
        for (title, name) in [
            ("SDK", "sdk"),
            (Msg::Driver.text(lang), "driver"),
            (Msg::Records.text(lang), "maintenance"),
        ] {
            ui.label(egui::RichText::new(title).color(super::CYAN));
            ui.label(root.join(name).display().to_string());
        }
        if let Some(app) = root.parent() {
            ui.label(app.join("Driver").join("journal").display().to_string());
        }
    }

    fn manage(&mut self, ui: &mut Ui, lang: Language, inventory: &Inventory, idle: bool) {
        if self.running() {
            ui.spinner();
            ui.label(Msg::Waiting.text(lang));
            return;
        }
        if let Some(message) = self.feedback {
            ui.strong(message.text(lang));
        }
        if let Some(warning) = inventory.warning() {
            ui.colored_label(super::PRIMARY, warning.text(lang));
        }
        let Some(report) = &inventory.report else {
            ui.spinner();
            ui.label(
                if inventory.pending.is_some() {
                    Msg::Checking
                } else {
                    Msg::Unavailable
                }
                .text(lang),
            );
            return;
        };
        let (Some(user), Some(root)) = (&report.user, &self.root) else {
            ui.label(Msg::Unavailable.text(lang));
            return;
        };
        let eligible = idle && !report.elevated;
        if self.feedback != Some(Msg::Confirm) {
            report.show_driver(ui, lang);
            let date = report
                .expiry
                .and_then(expiry_date)
                .unwrap_or_else(|| "—".into());
            ui.label(format!("{}   {date}", Msg::Expiry.text(lang)));
            if self.retry_generation.is_some() {
                ui.label(Msg::Retry.text(lang));
            }
        }
        if report.status == Msg::Missing && self.feedback != Some(Msg::Confirm) {
            if report.fresh && report.driver_error.is_none() {
                ui.label(Msg::StageScope.text(lang));
                ui.monospace(root.display().to_string());
                if ui
                    .add_enabled(eligible, egui::Button::new(Msg::Stage.text(lang)))
                    .clicked()
                {
                    self.cleanup = false;
                    self.launch(ui.ctx(), user, Operation::Stage, lang);
                    return;
                }
            } else if !report.fresh && report.maintenance_allowed {
                ui.label(Msg::Repair.text(lang));
            } else {
                ui.label(Msg::Missing.text(lang));
            }
            ui.separator();
        }
        if !report.maintenance_allowed && self.feedback != Some(Msg::Confirm) {
            if !eligible {
                ui.label(Msg::Ineligible.text(lang));
            }
            ui.label(Msg::Unsupported.text(lang));
            return;
        }
        ui.label(Msg::Scope.text(lang));
        ui.monospace(root.display().to_string());
        if let Some(app) = root.parent() {
            ui.monospace(app.join("Driver").join("journal").display().to_string());
        }
        ui.monospace(user);
        if !eligible {
            ui.label(Msg::Ineligible.text(lang));
            return;
        }
        ui.separator();
        let confirm = self.feedback == Some(Msg::Confirm);
        if !confirm && self.personal.is_some() {
            ui.checkbox(&mut self.cleanup, Msg::Delete.text(lang));
        }
        if (self.cleanup || confirm)
            && let Some(dir) = &self.personal
        {
            ui.label(preferences::Msg::Personal.text(lang));
            ui.label(dir.display().to_string());
            ui.monospace("settings.toml   settings.bak   settings.invalid-*.toml   settings.lock");
            ui.monospace("app.log   app.1.log   app.2.log   app.3.log   app.log.lock");
        }
        if confirm {
            if ui.button(Msg::Clear.text(lang)).clicked() {
                self.clear_on_exit = true;
            }
        } else if ui.button(Msg::Launch.text(lang)).clicked() {
            self.launch(ui.ctx(), user, Operation::Manage, lang);
        }
    }

    fn launch(&mut self, ctx: &egui::Context, user: &str, operation: Operation, lang: Language) {
        let (tx, result) = mpsc::channel();
        let pixel = super::pixel::enabled(ctx);
        let ctx = ctx.clone();
        let user = user.to_owned();
        self.result = Some(result);
        if std::thread::Builder::new()
            .name("driver-maintenance".into())
            .spawn(move || {
                let _ = tx.send(maintenance::launch(&user, operation, lang, pixel));
                ctx.request_repaint();
            })
            .is_err()
        {
            self.result = None;
            self.feedback = Some(Msg::Failed);
        }
    }
}

#[test]
fn only_successful_uninstall_with_opt_in_offers_personal_cleanup() {
    let ctx = egui::Context::default();
    for (opt_in, code, expected) in [
        (false, 10, Msg::Removed),
        (true, 10, Msg::Confirm),
        (true, 0, Msg::Done),
        (true, 1, Msg::Failed),
        (true, 2, Msg::Reboot),
        (true, 3, Msg::Cancelled),
    ] {
        let mut app = Preview::default();
        app.open_files(&ctx);
        let (tx, rx) = mpsc::channel();
        let dialog = app.files.as_mut().unwrap();
        assert!(!dialog.cleanup);
        dialog.cleanup = opt_in;
        dialog.result = Some(rx);
        assert!(!app.can_toggle());
        tx.send(Ok(code)).unwrap();
        let _ = crate::gui::test_frame(&ctx, Default::default(), |ui| {
            app.files_dialog(ui, Language::English);
        });
        let dialog = app.files.as_ref().unwrap();
        assert_eq!(dialog.feedback, Some(expected));
        assert!(!dialog.clear_on_exit && !dialog.cleanup && !dialog.running());
    }
}

#[test]
fn retry_requires_requested_game_session_and_successful_revalidation() {
    let ctx = egui::Context::default();
    let mut app = Preview::default();
    let generation = app.connection.generation();
    let mut inventory = Inventory::fresh_install(None, true);
    app.open_maintenance(&ctx, true);
    let dialog = app.files.as_mut().unwrap();
    dialog.feedback = Some(Msg::Done);
    assert!(!dialog.should_retry(&inventory, generation));
    inventory.report.as_mut().unwrap().status = Msg::Present;
    assert!(dialog.should_retry(&inventory, generation));
    app.open_maintenance(&ctx, true);
    let dialog = app.files.as_mut().unwrap();
    assert!(!dialog.should_retry(&inventory, generation));
    dialog.feedback = Some(Msg::Done);
    assert!(!dialog.should_retry(&inventory, generation.wrapping_add(1)));
    for failure in [
        Notice::Denied,
        Notice::SignIn,
        Notice::InvalidSdk,
        Notice::GameBusy,
    ] {
        inventory.report.as_mut().unwrap().driver_error = Some(failure);
        assert!(!dialog.should_retry(&inventory, generation));
    }
    inventory.report.as_mut().unwrap().driver_error = None;
    for feedback in [Msg::Cancelled, Msg::Failed, Msg::Reboot, Msg::Removed] {
        dialog.feedback = Some(feedback);
        assert!(!dialog.should_retry(&inventory, generation));
    }
    app.open_maintenance(&ctx, false);
    let dialog = app.files.as_mut().unwrap();
    dialog.feedback = Some(Msg::Done);
    assert!(!dialog.should_retry(&inventory, generation));
}

#[test]
fn expiry_is_utc_and_rejects_overflow() {
    assert_eq!(expiry_date(0).as_deref(), Some("1970-01-01 00:00"));
    assert_eq!(
        expiry_date(1_709_208_000).as_deref(),
        Some("2024-02-29 12:00")
    );
    assert_eq!(expiry_date(u64::MAX), None);
}

#[test]
fn header_alerts_open_maintenance_without_requesting_a_connection() {
    use super::tests::{click, visible_label};
    let ctx = egui::Context::default();
    super::setup(&ctx);
    for (expiry, title) in [(None, Msg::Manage), (Some(0), Msg::Expired)] {
        let mut app = Preview {
            inventory: Inventory::fresh_install(None, true),
            ..Default::default()
        };
        app.inventory.report.as_mut().unwrap().expiry = expiry;
        let lang = app.locale.language();
        let frame = crate::gui::test_frame(&ctx, Default::default(), |ui| app.show(ui));
        let button = visible_label(&frame, title.text(lang));
        let input = egui::RawInput {
            events: click(button.center()),
            ..Default::default()
        };
        let _ = crate::gui::test_frame(&ctx, input, |ui| app.show(ui));
        let dialog = app.files.unwrap();
        assert!(dialog.tab == Tab::Maintenance && dialog.retry_generation.is_none());
    }
}

#[test]
fn renewal_threshold_includes_exactly_thirty_days() {
    assert_eq!(warning(100, 99), Some(Msg::Expired));
    assert_eq!(warning(100, 100), Some(Msg::Expired));
    assert_eq!(warning(100, 100 + 30 * 86_400), Some(Msg::Soon));
    assert_eq!(warning(100, 101 + 30 * 86_400), None);
}
