[English](README.md) · [繁體中文](README.zh-Hant.md) · [简体中文](README.zh-Hans.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

# NSPro2 Connect 操作手冊

[專案首頁](../../README.zh-Hant.md) · [下載與啟動](#下載與啟動) · [第一次連接手把](#第一次連接手把) · [WinUHid 安裝指南](#winuhid-setup) · [在 Steam 確認手把](#在-steam-確認手把) · [常見問題](#常見問題)

本手冊適用於 Windows 11 x64 一般版。

| 想做什麼 | 在右上角選擇 | 要準備什麼 |
| --- | --- | --- |
| 看看介面 | **模擬模式** | 用滑鼠或鍵盤操作，無需手把或驅動 |
| 確認實體手把有反應 | **輸入測試** | Windows 藍牙與一支 Nintendo Switch 2 Pro Controller，無需 WinUHid |
| 讓 Steam 把手把視為 Xbox 控制器 | **遊戲轉接** | 上述手把與藍牙，再準備相容的 WinUHid 驅動、帳號存取權和兩份 SDK DLL |

## 下載與啟動

首版 EXE 尚未上架。開放下載後，請從 [GitHub Releases](https://github.com/Phoxine/nspro2-connect/releases) 下載四個檔案：`NSPro2-Connect-v0.1.0-windows-x64-standard.exe`、`NSPro2-Connect-v0.1.0-windows-x64-standard.exe.sha256`、`LICENSE` 和 `THIRD-PARTY-NOTICES.txt`。想先試用或參與開發，可依[原始碼建置說明](../../README.zh-Hant.md#快速開始)操作。

一般版 EXE 需要 Microsoft Visual C++ 可轉散發套件（x64）。如有需要，請先安裝或更新至最新支援的 x64 套件，再啟動 EXE。[Microsoft 官方下載](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170#latest-supported-redistributable-version)

在下載資料夾開啟 PowerShell，執行下列指令。將顯示的 SHA-256 與 `NSPro2-Connect-v0.1.0-windows-x64-standard.exe.sha256` 中的值比對。兩者一致後，在檔案總管雙擊 EXE 啟動。

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\NSPro2-Connect-v0.1.0-windows-x64-standard.exe
```

使用正式發行的 EXE 時，可按 **齒輪 → 第三方授權公告** 離線閱讀授權內容。GitHub Releases 也提供同一份 `THIRD-PARTY-NOTICES.txt`。

選 **模擬模式** 試用介面，或選 **輸入測試** 連接手把。若要在 Steam 使用 Xbox 遊戲轉接，請另外完成 [WinUHid 安裝設定](#winuhid-setup)。

## 第一次連接手把

1. 開啟 Windows 藍牙，在程式右上角選 **輸入測試**。
2. 長按手把的 **SYNC** 鍵，直到玩家指示燈閃動。一次只讓一支目標手把進入配對狀態，再按右上角的 **連接手把**。[Nintendo 的 SYNC 鍵說明](https://www.nintendo.com/en-gb/Support/Troubleshooting/How-to-Pair-the-Nintendo-Switch-2-Pro-Controller-to-Nintendo-Switch-2-2881586.html#button-pairing-or-wireless-pairing)
3. 畫面顯示 **已連線** 後，將兩支搖桿置中約一秒。按幾個按鍵或推動搖桿，確認畫面上的按鍵亮起，底部的搖桿數值有變化。

![一般版輸入測試畫面，右上角可選模式和連接手把，底部顯示扳機與搖桿數值](images/zh-Hant/input-test.png)

<a name="winuhid-setup"></a>

## WinUHid 安裝指南

**手上沒有安裝套件？** 目前還沒有確認可供一般版使用的公開套件下載點。你可以先用 **輸入測試**確認手把。若想在自己的 Windows 測試機從原始碼重現我們的建置、簽章與安裝，請看下方的[本機自建流程](#winuhid-local-build)。

**已取得相容套件？** 準備適用於 Windows 11 x64、版本為 `0.1.0.0` 的已簽署 WinUHid 驅動，以及一組通過一般版驗證的 `WinUHid.dll` 和 `WinUHidDevs.dll`。接著照這三步做。

1. **先裝驅動。** 請管理員依套件提供者的說明安裝。裝好後，右鍵點 Windows 的「開始」按鈕，開啟 **裝置管理員**，確認看得到 WinUHid，而且沒有錯誤。如果 Windows 已信任驅動的簽章，就可以直接進下一步。若安裝要求匯入憑證、開啟測試模式或降低 Windows 安全防護，先停止，由管理員向套件提供者確認。[Microsoft 驅動簽章說明](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/signature-categories-and-driver-installation)
2. **確認帳號有權限。** 請管理員確認你平常登入 Windows 的帳號可以使用 WinUHid。若剛被加入套件指定的本機群組，登出 Windows 再登入。
3. **最後選 DLL。** 將兩份已驗證的 DLL 一起放進只存放這兩個檔案的資料夾，並限制該資料夾的寫入權限。以一般權限開啟 NSPro2 Connect，按 **齒輪 → 驅動設定 → 瀏覽**，選取 **WinUHidDevs.dll**。按 **關閉**返回主畫面，程式會記住路徑。接著選 **遊戲轉接**，按 **連接手把**。

![齒輪設定的驅動設定頁，左側選驅動設定，右側按瀏覽選取 WinUHidDevs.dll](images/zh-Hant/settings-driver.png)

<details>
<summary>原始碼與套件驗證資料</summary>

- WinUHid 上游提供原始碼及測試安裝說明。目前未確認有可直接搭配一般版的發行檔。[WinUHid 原始碼](https://github.com/lurebat/WinUHid) · [上游發行頁](https://github.com/lurebat/WinUHid/releases)
- 管理員可參考版本、套件簽章及帳號存取權的檢查方式。[驅動準備](../driver-setup.md#driver-preparation) · [套件驗證](../driver-setup.md#read-only-driver-review)
- 兩份 DLL 的 SHA-256 都要符合一般版指定值。SDK 建置腳本供開發與驗證使用，需要另外準備建置材料。[指定 SHA-256](../driver-setup.md#sdk-hashes) · [SDK 建置腳本](../../scripts/Build-WinUHidSdk.ps1)

</details>

<a name="winuhid-local-build"></a>

### 從原始碼建置、簽章與安裝

這是本機開發與測試流程。以下會從固定的 WinUHid 原始碼產生三份 DLL，再製作含 `.inf`、`.cat` 和 `WinUHidDriver.dll` 的驅動套件。每台測試機要用自己的群組 SID 和簽署憑證。本流程使用的 WDK NuGet 版有開發與測試用途限制，DevGen 也只供測試。請在可復原的 Windows 11 x64 測試機上操作，維持原本的 Windows 開機與安全設定。[WDK NuGet 條款](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584/License) · [Microsoft DevGen 說明](https://learn.microsoft.com/en-us/windows-hardware/drivers/devtest/devgen)

#### 1. 取得原始碼和建置材料

以下指令都從 **NSPro2 Connect 原始碼的根目錄**執行，使用同一支[本機測試維護腳本](../../scripts/Invoke-WinUHidTestMaintenance.ps1)，以 `-Action` 選擇階段。

| 階段 | 腳本會做什麼 | 你需要做什麼 |
| --- | --- | --- |
| `Build` | 取得固定版本的 WinUHid 原始碼、核對 WDK 材料，再編譯驅動與 SDK。 | 先安裝開發工具，下載指定的 NuGet 和兩份 CAB。在一般權限的 x64 開發環境執行。 |
| `Prepare` | 保存安裝前狀態，建立驅動專用群組並授權指定帳號。 | 記下日常使用帳號的 SID，切到管理員 PowerShell，核對後確認。 |
| `Sign` | 製作限權 INF 和 CAT，建立測試憑證、簽署並保存雜湊。 | 切回獲授權帳號的普通桌面 PowerShell，確認 Windows 私鑰提示。 |
| `Install` | 核對簽章及本機信任、建立 WinUHid 裝置並安裝驅動。 | 先親自在 Windows 核對並匯入本機測試憑證，再以管理員權限確認安裝。完成後重新登入並在程式裡選 SDK DLL。 |

範例把下載的工具材料放在 `C:\WinUHidTest`，請換成你有寫入權限的資料夾。

| 需要的材料 | 從哪裡取得 |
| --- | --- |
| Visual Studio 2022 C++ x64 工具與 Windows SDK `10.0.26100.0` | 安裝 Visual Studio 2022 的「使用 C++ 的桌面開發」工作負載，並選取該版 Windows SDK。它提供編譯器、TraceWPP 和 SignTool。[Microsoft 的 25H2 工具清單](https://learn.microsoft.com/en-us/windows-hardware/drivers/other-wdk-downloads) |
| `microsoft.windows.wdk.x64.10.0.26100.6584.nupkg` | 在該版本的 NuGet 頁面選 **Download package**。備料腳本從封裝擷取 UMDF 2.15 標頭與函式庫，以及 StampInf 和 InfVerif。[指定版 WDK NuGet](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584) |
| `1c3f6986ba821501fd034bb4a8ae537b.cab` 和 `df4751bef4fb9442625389fc81d63c30.cab` | 從 Microsoft 的 **Windows 11 25H2 WDK 26100.6584** 安裝來源取得。在獨立 WDK 安裝程式選擇下載檔案供其他電腦安裝，再於下載內容的 `Installers` 資料夾找這兩個檔名。第一個 CAB 提供 Inf2Cat 及相依檔，第二個提供 DevGen。這兩份 CAB 與上列 NuGet 是不同的輸入。腳本會核對 CAB 的 Microsoft 簽章與 SHA-256。[Microsoft WDK 下載](https://learn.microsoft.com/en-us/windows-hardware/drivers/other-wdk-downloads) |

#### 2. 執行 Build，備料並編譯三份 DLL

用一般權限開啟 **x64 Native Tools Command Prompt for VS 2022**，輸入 `powershell`，再切到 NSPro2 Connect 根目錄。下列資料夾應包含第 1 步下載的 **一份 NuGet 和兩份 CAB**。

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Build -InputDirectory C:\WinUHidTest
```

腳本會從 GitHub 取得 [WinUHid 的 C/C++ 原始碼](https://github.com/lurebat/WinUHid)，固定在 `d880a9f3a42580ea7f6b96d37201f965feb4b310`。如果材料資料夾已有 `source`，會核對提交後使用該副本。若下載受阻，可自行將同一提交的 Git 工作副本放到該資料夾，建議關閉 Git 的自動換行轉換（`core.autocrlf=false`）。

| 產物或位置 | 用途 |
| --- | --- |
| `local\wdk-audit\`、`local\sdk-d880\`、`local\wdk-official\` | 備料後的驅動及 SDK 原始碼、INF 範本、已核對的 WDK 檔案、Inf2Cat 和 DevGen。 |
| `local\wdk-audit\build\checked-<識別碼>\review\package\WinUHidDriver.dll` | Windows 驅動本體，`Sign` 會將它納入待簽署套件。 |
| `local\xone-<識別碼>\WinUHid.dll`、`WinUHidDevs.dll` | NSPro2 Connect 使用的配套 SDK。兩檔雜湊必須符合一般版，稍後在齒輪選 `WinUHidDevs.dll`。 |
| `local\winuhid-test-build.json` | 記錄驅動 DLL 和 SDK 產物的位置，下一步的簽章流程會自行讀取。 |

如果備料已完成，想重跑編譯，只需執行同一支腳本的 `-Action Build`，省略 `-InputDirectory`。若要更換備料來源，請先另存舊的備料目錄或使用新工作目錄。遇到工具版本、簽章或雜湊不符時，請核對材料後再試。腳本遵守 PowerShell 的現有執行政策。[備料腳本](../../scripts/Initialize-WinUHidTestInputs.ps1) · [驅動建置](../../scripts/Build-WinUHidDriver.ps1) · [SDK 建置](../../scripts/Build-WinUHidSdk.ps1)

#### 3. 執行 Prepare，建立裝置存取群組

用未提升權限、之後要執行 NSPro2 Connect 的 Windows 帳號執行 `whoami /user`，記下顯示的 SID。必須使用這台電腦的本機使用者帳號。接著在**管理員 PowerShell**切回專案根目錄，將範例中的 SID 換成剛剛記下的值。

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Prepare -UserSid '在這裡貼上要使用手把的帳號 SID'
```

維護腳本會載入所需的檢查工具。`-Action Prepare` 會保存原始狀態，在 `%ProgramFiles%\NSPro2WinUHid` 建立受保護的紀錄資料夾，建立同名本機群組，並只加入 `-UserSid` 指定的帳號。如果電腦已有 WinUHid 或同名群組，請先核對現有安裝的來源和用途。

| 產物或位置 | 用途 |
| --- | --- |
| Windows 本機群組 `NSPro2WinUHid` | 放入第 3 步指定的帳號，群組 SID 會寫進專用 INF。 |
| `%ProgramFiles%\NSPro2WinUHid\before.txt`、`group.txt`、`user.txt` | 保存安裝前的系統狀態、專用群組 SID 和獲授權的帳號 SID。之後的管理員步驟會從這裡讀取帳號。 |

#### 4. 執行 Sign，再由你確認憑證信任

切回第 3 步授權的帳號，在 Windows 桌面用**一般權限 PowerShell**執行：

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Sign
```

腳本會讀取已建置的驅動 DLL，依這台電腦的群組 SID 產生 INF、建立 CAT、建立不可匯出的本機簽署私鑰，接著簽署並驗證 CAT。Windows 出現建立或使用私鑰的提示時，請在桌面確認。中途取消簽署時，可在同一帳號重新執行 `Sign`，它會重用已記錄的待簽署套件與簽署身分。

| 產物或位置 | 用途 |
| --- | --- |
| `local\winuhid-candidate\` | 包含驅動 DLL、依本機群組限制存取的 INF，以及已簽署的 CAT。修改 INF 或 DLL 後，就需要重新產生及簽署 CAT。 |
| Windows 目前使用者的「個人」憑證存放區 | 保存測試簽署憑證與不可匯出的本機私鑰。 |
| `local\<指紋>.cer` | 公開憑證。腳本輸出會列出路徑和 **SignerThumbprint**（簽署憑證指紋）。 |
| `local\winuhid-test-signer.json`、`local\winuhid-test-signing.json` | 保存簽署身分和已簽署 CAT 的 SHA-256，供重試、安裝和移除時核對。 |

打開腳本列出的 `.cer`，核對指紋與 `SignerThumbprint` 相符。若同意信任這張自己建立的測試憑證，按 **安裝憑證 → 本機電腦**，再選擇 **受信任的根憑證授權單位**。這一步會改變整台測試機的信任設定，需要你在 Windows 確認。請保留核對過的指紋，第 5 步會用到。[Microsoft 的測試憑證安裝說明](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/installing-test-certificates)

#### 5. 執行 Install，再確認手把連線

回到**管理員 PowerShell**，指定你在第 4 步確認的憑證指紋。腳本會讀取已保存的帳號 SID 和 CAT 雜湊，核對憑證信任與套件檔案，再用 DevGen 建立 `Root\WinUHid`、用 PnPUtil 安裝驅動。請在提示時確認操作。

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Install -SignerThumbprint '貼上已核對的憑證指紋'
```

| 安裝結果或紀錄 | 用途 |
| --- | --- |
| 裝置管理員中的 WinUHid 裝置、Windows Driver Store 中的驅動套件 | Windows 用這份套件啟動 `Root\WinUHid` 裝置。 |
| `package\`、`devgen.exe` | 驗證過的驅動套件與裝置建立工具副本，存於 `%ProgramFiles%\NSPro2WinUHid\`。 |
| `root-added.txt`、`hashes.txt`、`signer.txt`、`instance.txt`、`oem.txt` | 先記錄本次確認的根憑證，再保存套件雜湊、簽署者指紋、裝置執行個體與 Windows 指派的 `oem*.inf`。移除時會核對這些資料。 |
| `devgen.log`、`install.log`、`trust-changes.csv` | 同一資料夾中的裝置建立與安裝記錄。只有偵測到額外信任變更時才會產生 `trust-changes.csv`。若安裝因此停下，先核對變更及裝置狀態再繼續。 |

安裝後在**裝置管理員**確認 WinUHid 已啟動、版本為 `0.1.0.0`。將授權帳號登出再登入，然後把第 2 步產出的兩份配套 SDK 放到同一個受保護的資料夾。以一般權限開啟 NSPro2 Connect，按 **齒輪 → 驅動設定 → 瀏覽**選取 `WinUHidDevs.dll`，再到[遊戲轉接](#在-steam-確認手把)確認輸入。

#### 移除本機測試安裝

1. 先退出 NSPro2 Connect，讓虛擬手把釋放。在**管理員 PowerShell**執行下列指令，核對後確認移除。腳本自動比對同一份安裝與簽章紀錄。

   ```powershell
   .\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Remove
   ```

2. 用 `certlm.msc` 核對並移除第 4 步自己新增的根憑證。比對 `%ProgramFiles%\NSPro2WinUHid\root-added.txt` 的指紋，再執行下列指令移除本次建立的群組並核對安裝前狀態。

   ```powershell
   .\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action RemoveGroup
   ```

裝置移除記錄在 `remove.log`，執行套件刪除時還會留下 `delete.log`。可用同一支腳本的 `-Action Audit` 先看核對結果。若腳本提示安裝紀錄不符、信任有額外變更或裝置仍被共用，請先保留紀錄並核對。移除流程保留安裝紀錄和個人簽署私鑰。

## 在 Steam 確認手把

1. 若手把還在輸入測試中，先按 **中斷連線**，再把右上角的模式切到 **遊戲轉接**。
2. 如果不想把電腦的聲音送到手把耳機，先取消左上方的 **聲音傳至耳機**。讓手把重新廣播後，按 **連接手把**。連線並校正搖桿後，確認畫面上的 **虛擬 Xbox** 狀態。
3. 以一般權限啟動 Steam，前往 **設定 → 控制器**，選擇辨識到的控制器，再開啟輸入測試。歷次實測顯示為 **Xbox One Controller**。預設依實體位置對應，按 Nintendo **A** 時，Steam 的 Xbox **B** 應有反應。

![一般版遊戲轉接頁，右上方切換模式，中央查看虛擬 Xbox 狀態，左上方設定耳機播放](images/zh-Hant/game-controls.png)

## 日常操作

### 耳機、震動和 Steam 截圖

- **耳機**　將 3.5 mm 耳機插到手把。遊戲轉接預設勾選 **聲音傳至耳機**，增益從 5% 開始。耳機會收到 Windows 預設輸出播放的所有聲音，包括通知和通話。以低增益試聽，再依需要調整。連線時可用 **停播**或**恢復播放**控制。
- 畫面顯示「耳機音訊中斷，正在自動重試」時，可以繼續遊戲，也可以按 **停播**取消。重試會依序等待 1、2、4、8、16、32 秒，接著最多等待五次 60 秒。若最後一次仍失敗，請勾選 **聲音傳至耳機**後重新連線。
- **震動**　使用主畫面右上方的 **遊戲震動**開關。已連線且震動可用時，按 **測試震動**可短暫試震。
- **Steam 截圖**　Capture 預設點按 F12。請在 Steam 開啟遊戲內介面，並確認截圖快捷鍵是 F12。如果 Steam 用其他鍵，請在按鍵設定中替 Capture 選擇對應的點按截圖動作。

### 自訂按鍵

1. 按手把圖下方的 **按鍵設定**。在上方選擇 ABXY **依實體位置**或**依按鍵名稱**。
2. 從左欄選按鍵類別，再用右欄的輸出選單指定 Xbox 按鍵、鍵盤按鍵或停用。要修改 GL、GR 或 C，選左欄的 **額外按鍵**。
3. 按右下角的 **套用**保存。**取消**會回到目前生效的設定。使用 **恢復預設**後，也要再按 **套用**。

![一般版按鍵設定頁，上方切換 ABXY 配置，左側切換按鍵類別，右下角套用](images/zh-Hant/button-mapping.png)

最小化視窗後可從 Windows 系統匣雙擊手把圖示還原。若希望關閉視窗時仍保留背景連線，可在按鍵設定的右上角勾選 **關閉時縮小至系統匣**。要結束程式，請從系統匣選 **退出**。

## 常見問題

| 看到的情況 | 接下來怎麼做 |
| --- | --- |
| 找不到手把，或同時偵測到多支手把 | 確認 Windows 藍牙已開啟，只讓目標手把的玩家指示燈閃動，再按 **重新連線**。可先用 **輸入測試**確認實體訊號。 |
| 找不到 DLL 或驗證失敗 | 從錯誤視窗開啟 **驅動設定**，核對同一資料夾中的兩份 DLL 和 SHA-256，再重新選取 `WinUHidDevs.dll`。 |
| 找不到 WinUHid、裝置異常或版本不符 | 依[安裝指南](#winuhid-setup)檢查裝置管理員和版本，請套件供應者或管理員確認安裝狀態。 |
| Windows 提示缺少 `VCRUNTIME140.dll` 或 `VCRUNTIME140_1.dll` | 確認套件的 Visual C++ 執行階段需求，從 Microsoft 取得 x64 版。[官方下載](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170#latest-supported-redistributable-version) |
| WinUHid 拒絕存取 | 請管理員確認目前帳號有權限。若剛加入指定群組，請登出再登入，以一般權限啟動程式。 |
| Steam 沒找到 Xbox 手把 | 確認程式已切到 **遊戲轉接**，且畫面顯示虛擬 Xbox 已連線，再返回 Steam 的 **設定 → 控制器**。 |
| 睡眠、斷線後沒有自己連回 | 喚醒後等程式完成清理，再按 **連接手把**或**重新連線**。 |

![SDK DLL 找不到時的錯誤視窗，可前往驅動設定或複製錯誤摘要](images/zh-Hant/sdk-error.png)

如需回報問題，按 **複製錯誤摘要**，附上 Windows 版本、操作步驟與預期結果。齒輪中的 **檔案位置**可開啟個人設定、備份與日誌資料夾。分享前先檢查內容是否含有帳號、檔案路徑或裝置識別碼。

進階指令與檢查方式請見[測試文件](../testing.md)和[開發文件](../development.md)。
