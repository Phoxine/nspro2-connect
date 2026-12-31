<p align="center">
  <a href="docs/user-guide/images/zh-Hant/game-controls.png"><img src="docs/user-guide/images/zh-Hant/game-controls.png" width="49%" alt="一般版遊戲轉接主畫面，顯示虛擬 Xbox 狀態與耳機播放設定"></a>
  <a href="docs/user-guide/images/zh-Hant/button-mapping.png"><img src="docs/user-guide/images/zh-Hant/button-mapping.png" width="49%" alt="一般版按鍵設定畫面，顯示 ABXY 配置與按鍵對應選單"></a>
</p>

[English](README.md) · [繁體中文](README.zh-Hant.md) · [简体中文](README.zh-Hans.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

# NSPro2 Connect

NSPro2 Connect 可在 **Windows 11 x64** 上透過藍牙連接一支 Nintendo Switch 2 Pro Controller，測試按鍵與搖桿，或透過遊戲轉接讓 Steam 將它辨識為 Xbox 手把。遊戲轉接支援自訂按鍵、使用 Capture 鍵在 Steam 截圖，以及透過手把的 **3.5 mm 耳機孔**播放電腦的聲音。

## 使用須知

| 想做什麼 | 需要準備什麼 |
| --- | --- |
| 預覽介面 | 選 **模擬模式**，用滑鼠或鍵盤操作即可 |
| 測試實體手把 | 選 **輸入測試**，只需 Windows 藍牙與一支 Nintendo Switch 2 Pro Controller |
| 在 Steam 遊玩 | 選 **遊戲轉接**。開始前需安裝相容的 WinUHid 驅動，並準備配套的 `WinUHidDevs.dll` 和 `WinUHid.dll`。 |

**遊戲轉接的驅動簽章與權限**

- **驅動簽章。** WinUHid 驅動套件須有 Windows 信任的簽章。已有相容且受信任的套件即可直接安裝。若從原始碼自建測試套件，簽署步驟使用一般權限。[本機測試流程](docs/user-guide/README.zh-Hant.md#winuhid-local-build)
- **需要管理員權限。** 安裝或移除 WinUHid，以及建立驅動存取群組或授權日常使用帳號，都由 Windows 管理員處理。本機自建測試若需將測試憑證匯入「本機電腦」的信任存放區，也需要管理員權限。
- **日常使用一般權限。** 驅動裝妥且帳號取得裝置存取權後，以一般權限啟動 NSPro2 Connect 和 Steam，在程式的 **齒輪 → 驅動設定**選取 `WinUHidDevs.dll` 即可。[WinUHid 安裝指南](docs/user-guide/README.zh-Hant.md#winuhid-setup)

- 遊戲轉接預設會將 Windows 預設輸出的聲音（包括通知和通話）送到手把耳機。可在連線前取消勾選 **聲音傳至耳機**。

## 快速開始

首版會透過 [GitHub Releases](https://github.com/Phoxine/nspro2-connect/releases) 提供 Windows 11 x64 一般版 `NSPro2-Connect-v0.1.0-windows-x64-standard.exe`。開放下載後，依[操作手冊](docs/user-guide/README.zh-Hant.md#下載與啟動)核對 SHA-256 並啟動程式。模擬模式和輸入測試可直接使用。

首版 EXE 尚未上架。想先試用或參與開發，可從原始碼建置。

<details>
<summary>從原始碼建置</summary>

1. **準備建置工具。**

   | 工具名稱 | 用途 | 官方來源 |
   | --- | --- | --- |
   | Rustup（安裝 Rust 與 Cargo） | 使用 x64 MSVC 工具鏈編譯 NSPro2 Connect，並由 Cargo 下載相依套件、執行建置。 | [Rust 官方安裝頁](https://rust-lang.org/tools/install/) |
   | Visual Studio Build Tools（含 MSVC x64） | 提供 C/C++ 編譯器與連結器，用來編譯耳機播放功能所需的 libopus，並連結 Windows EXE。 | [Microsoft 下載頁](https://visualstudio.microsoft.com/downloads/) |
   | Windows SDK | 提供建置 Windows 應用程式所需的系統標頭與程式庫。 | 在 Visual Studio Installer 選取。[Microsoft 元件清單](https://learn.microsoft.com/en-us/visualstudio/install/workload-component-id-vs-build-tools#desktop-development-with-c) |
   | CMake | 設定並建置專案內附的 libopus 音訊編碼程式庫。 | 在 Visual Studio Installer 選取 **C++ CMake tools for Windows**，也可[從 CMake 官網下載](https://cmake.org/download/)。 |
   | Git for Windows（選用） | 用 `git clone` 取得原始碼。也可以在下一步下載 ZIP。 | [Git for Windows 官網](https://gitforwindows.org/) |

   安裝 Visual Studio Build Tools 時，選取 **使用 C++ 的桌面開發**，並確認已勾選 MSVC x64 工具、Windows SDK 和 CMake。安裝後在 PowerShell 執行 `cargo --version` 和 `cmake --version`。若找不到 CMake，將它的 `bin` 目錄加入 `PATH`，再重新開啟 PowerShell。完整步驟見 [Windows 建置環境](docs/development.md#windows-setup-and-preflight)。

2. **建置 EXE。** 從 GitHub 下載原始碼 ZIP 並解壓縮，或用 Git 複製本專案。在含有 `Cargo.toml` 的專案根目錄開啟 PowerShell，執行以下指令。

   ```powershell
   cargo build --locked --release
   ```

3. **啟動程式。** 建置成功後，在 PowerShell 執行 `.\target\release\nspro2-connect.exe`，或在檔案總管雙擊該檔案。

</details>

接著可依[圖文操作手冊](docs/user-guide/README.zh-Hant.md)試用模擬模式，或[第一次連接手把](docs/user-guide/README.zh-Hant.md#第一次連接手把)測試輸入。

### 首次使用遊戲轉接

1. **安裝驅動。** 請管理員安裝適用於 Windows 11 x64、簽章受 Windows 信任的相容 WinUHid 驅動，並在 **裝置管理員**確認 WinUHid 運作正常。目前尚未確認有相容的公開套件可下載。套件要求及本機測試用的建置、簽章與安裝流程見 [WinUHid 安裝指南](docs/user-guide/README.zh-Hant.md#winuhid-setup)。
2. **確認帳號權限。** 請管理員確認你平常登入 Windows 的帳號有 WinUHid 裝置存取權。若剛被加入指定的本機群組，請登出再登入。
3. **設定 SDK。** 將同一組經驗證的 `WinUHidDevs.dll` 和 `WinUHid.dll` 放在同一個資料夾。用一般權限開啟程式，按 **齒輪 → 驅動設定 → 瀏覽**，選取 `WinUHidDevs.dll`。程式會記住路徑。
4. **連線並驗證。** 若正在輸入測試，先中斷連線。切換到 **遊戲轉接**，讓手把進入配對狀態，再按 **連接手把**。連線後到 **Steam → 設定 → 控制器**做輸入測試。[圖文驗證步驟](docs/user-guide/README.zh-Hant.md#在-steam-確認手把)

## 後續開發方向

| 功能 | 說明 | 研究現況或瓶頸 |
| --- | --- | --- |
| 單一 EXE 發行 | 一般版發行後，目標是將程式、WinUHid 驅動和配套 SDK 整合為一個下載檔，省去另外找驅動和手動選 DLL 的步驟。 | 已完成本機封裝與短時間遊玩測試。目前使用的 WDK NuGet 10.0.26100.6584 隨附預發行條款，使用範圍為評估、開發與測試，正式環境需另有微軟授權依據。驅動也連結了 WDK 的 UMDF 程式庫，仍需確認微軟是否允許把這部分隨驅動封裝進 EXE 並公開散布。確認後還需驗證正式發行用的驅動簽章，以及在乾淨 Windows 11 上的安裝與移除。[WDK 套件條款](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584/License) · [Windows 驅動簽章說明](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/signature-categories-and-driver-installation) |
| 陀螺儀支援 | 讓手把的動作感測可用於體感瞄準等操作。 | 藍牙輸入報告含有動作資料，目前按鍵映射和虛擬 Xbox One 輸出都未使用它。待驗證動作資料的解析與校正，再確認哪種虛擬控制器模式能把資料交給 Steam Input，並在遊戲中驗證瞄準效果。 |
| 電量百分比與低電量提醒 | 顯示剩餘電量百分比，並在電量偏低時提醒。 | 目前可讀取 0–9 級電量與充電狀態，已實測觀察到 8、7、6 級。Windows 的藍牙探索尚未找到標準電量服務，仍需確認手把是否另有百分比資料，並記錄完整放電過程、低電量等級及更新時機。 |
| HD Rumble 2 | 讓手把呈現更細緻的遊戲震動效果。 | 目前會將 Xbox 遊戲送出的馬達強度轉成固定頻率的藍牙震動，已實測震動可啟動和停止。仍需確認 Steam 或遊戲能否提供更細緻的震動資料，以及手把如何呈現不同頻率、強度和時序的效果。 |

[候選功能清單](docs/feature-backlog.md)

## 文件與開發

[文件索引](docs/index.md) · [開發指南](docs/development.md) · [程式架構](ARCHITECTURE.md)

## 致謝

NSPro2 Connect 是非官方專案，與 Nintendo 無隸屬關係，也未獲其背書。

| 專案 | 作者或帳號 | 參考用途 |
| --- | --- | --- |
| [WinUHid](https://github.com/lurebat/WinUHid/tree/d880a9f3a42580ea7f6b96d37201f965feb4b310) | Cameron Gutman / lurebat | Windows 虛擬 HID 驅動與 Xbox One SDK |
| [Switch 2 Controller Research](https://github.com/ndeadly/switch2_controller_research/tree/a3306b473acff0d6844fb1e288883a3940df0baf) | ndeadly | BLE 服務、輸入報告格式與按鍵欄位 |
| [BetterJoy2](https://github.com/undecimer/BetterJoy2/tree/d601498cb2e3dd7350380bdfa413e40284e669ef) | undecimer | 震動封包、耳機初始化與音訊傳送時序 |
| [Switch2Connect](https://github.com/TommyWabg/Switch2Connect/tree/39df8dbaad6bdb97dd1266384a79209a0543b798) | TommyWabg | 震動資料格式比對 |
| [switch2-pro-controller-windows](https://github.com/jony25/switch2-pro-controller-windows/tree/a0d619f812dbf055c6606805c8ef9b89af5902e7) | jony25 | 震動資料區塊與頻率比對 |
| [Switch2 Native Bridge](https://github.com/JeremyDeJong/switch2-native-bridge/tree/2d9ef53c4ec07bce7fcbc68e4f355b2105392c07) | JeremyDeJong | 耳機偵測及音訊實驗 |

## 授權

本專案原創內容採 MIT 授權。第三方元件各自適用其授權條款。[MIT 授權](LICENSE) · [第三方公告](resources/licenses/README.md)
