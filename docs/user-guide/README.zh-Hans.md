[English](README.md) · [繁體中文](README.zh-Hant.md) · [简体中文](README.zh-Hans.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

# NSPro2 Connect 操作手册

[项目首页](../../README.zh-Hans.md) · [下载与启动](#下载与启动) · [第一次连接手柄](#第一次连接手柄) · [WinUHid 安装指南](#winuhid-setup) · [在 Steam 中确认手柄](#在-steam-中确认手柄) · [常见问题](#常见问题)

本手册适用于 Windows 11 x64 常规版。

| 想做什么 | 在右上角选择 | 要准备什么 |
| --- | --- | --- |
| 看看界面 | **模拟模式** | 用鼠标或键盘操作，无需手柄或驱动 |
| 确认手柄是否有反应 | **输入测试** | Windows 蓝牙与一个 Nintendo Switch 2 Pro Controller，无需 WinUHid |
| 让 Steam 把手柄视为 Xbox 控制器 | **游戏转接** | 上述手柄与蓝牙，再准备兼容的 WinUHid 驱动、账号访问权限和两份 SDK DLL |

## 下载与启动

首版 EXE 尚未发布。开放下载后，请从 [GitHub Releases](https://github.com/Phoxine/nspro2-connect/releases) 下载四个文件：`NSPro2-Connect-v0.1.0-windows-x64-standard.exe`、`NSPro2-Connect-v0.1.0-windows-x64-standard.exe.sha256`、`LICENSE` 和 `THIRD-PARTY-NOTICES.txt`。想先试用或参与开发，可以按[源代码构建说明](../../README.zh-Hans.md#快速开始)操作。

常规版 EXE 需要 Microsoft Visual C++ 可再发行程序包（x64）。如有需要，请先安装或更新至受支持的最新 x64 版本，再启动 EXE。[Microsoft 官方下载](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170#latest-supported-redistributable-version)

在下载文件夹打开 PowerShell，运行以下命令。将显示的 SHA-256 与 `NSPro2-Connect-v0.1.0-windows-x64-standard.exe.sha256` 中的值比对。两者一致后，在文件资源管理器中双击 EXE 启动。

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\NSPro2-Connect-v0.1.0-windows-x64-standard.exe
```

使用正式发布的 EXE 时，可点击 **齿轮 → 第三方许可声明** 离线阅读许可内容。GitHub Releases 也提供同一份 `THIRD-PARTY-NOTICES.txt`。

选择**模拟模式**试用界面，或选择**输入测试**连接手柄。若要在 Steam 中使用 Xbox 游戏转接，请另行完成 [WinUHid 安装设置](#winuhid-setup)。

## 第一次连接手柄

1. 打开 Windows 蓝牙，在程序右上角选 **输入测试**。
2. 长按手柄的 **SYNC** 键，直到玩家指示灯闪动。一次只让一个目标手柄进入配对状态，再按右上角的 **连接手柄**。[Nintendo 的 SYNC 键说明](https://www.nintendo.com/en-gb/Support/Troubleshooting/How-to-Pair-the-Nintendo-Switch-2-Pro-Controller-to-Nintendo-Switch-2-2881586.html#button-pairing-or-wireless-pairing)
3. 界面显示 **已连接** 后，将两支摇杆置中约一秒。按几个按键或推动摇杆，确认界面上的按键亮起，底部的摇杆数值有变化。

![常规版输入测试界面，右上角可选模式和连接手柄，底部显示扳机与摇杆数值](images/zh-Hans/input-test.png)

<a name="winuhid-setup"></a>

## WinUHid 安装指南

**手上没有安装软件包？** 目前还没有确认可供常规版使用的公开软件包下载点。你可以先用 **输入测试**确认手柄。若想在自己的 Windows 测试电脑从源代码重现我们的构建、签名与安装，请看下方的[本地构建流程](#winuhid-local-build)。

**已取得兼容软件包？** 准备适用于 Windows 11 x64、版本为 `0.1.0.0` 的已签名 WinUHid 驱动，以及一组通过常规版验证的 `WinUHid.dll` 和 `WinUHidDevs.dll`。接着照这三步做。

1. **先安装驱动。** 请管理员依软件包的提供方的说明安装。装好后，右键点 Windows 的「开始」按钮，开启 **设备管理器**，确认看得到 WinUHid，而且没有错误。如果 Windows 已信任驱动的签名，就可以直接进下一步。若安装要求导入证书、开启测试模式或降低 Windows 安全防护，先停止，由管理员向软件包的提供方确认。[Microsoft 驱动签名说明](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/signature-categories-and-driver-installation)
2. **确认账号有权限。** 请管理员确认你平常登录 Windows 的账号可以使用 WinUHid。若刚被加入软件包指定的本地组，注销 Windows 再登录。
3. **最后选 DLL。** 将两份已验证的 DLL 一起放进只存放这两个文件的文件夹，并限制该文件夹的写入权限。以普通权限开启 NSPro2 Connect，按 **齿轮 → 驱动设置 → 浏览**，选择 **WinUHidDevs.dll**。按 **关闭**返回主界面，程序会记住路径。接着选 **游戏转接**，按 **连接手柄**。

![齿轮设置的驱动设置页，左侧选驱动设置，右侧按浏览选择 WinUHidDevs.dll](images/zh-Hans/settings-driver.png)

<details>
<summary>源代码与软件包验证资料</summary>

- WinUHid 上游提供源代码及测试安装说明。目前未确认有可直接搭配常规版的发布包。[WinUHid 源代码](https://github.com/lurebat/WinUHid) · [上游发行页](https://github.com/lurebat/WinUHid/releases)
- 管理员可参考版本、软件包签名及账号访问权限的检查方式。[驱动准备](../driver-setup.md#driver-preparation) · [软件包验证](../driver-setup.md#read-only-driver-review)
- 两份 DLL 的 SHA-256 都要符合常规版指定值。SDK 构建脚本供开发与验证使用，需要另外准备构建材料。[指定 SHA-256](../driver-setup.md#sdk-hashes) · [SDK 构建脚本](../../scripts/Build-WinUHidSdk.ps1)

</details>

<a name="winuhid-local-build"></a>

### 从源代码构建、签名与安装

这是本机开发与测试流程。以下会从固定的 WinUHid 源代码产生三份 DLL，再制作含 `.inf`、`.cat` 和 `WinUHidDriver.dll` 的驱动软件包。每台测试电脑要用自己的组 SID 和签名证书。本流程使用的 WDK NuGet 版有开发与测试用途限制，DevGen 也只供测试。请在可恢复的 Windows 11 x64 测试电脑上操作，维持原本的 Windows 开机与安全设置。[WDK NuGet 条款](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584/License) · [Microsoft DevGen 说明](https://learn.microsoft.com/en-us/windows-hardware/drivers/devtest/devgen)

#### 1. 取得源代码和构建材料

以下命令都从 **NSPro2 Connect 源代码的根目录**执行，使用同一个[本机测试维护脚本](../../scripts/Invoke-WinUHidTestMaintenance.ps1)，以 `-Action` 选择阶段。

| 阶段 | 脚本会做什么 | 你需要做什么 |
| --- | --- | --- |
| `Build` | 取得固定版本的 WinUHid 源代码、核对 WDK 材料，再编译驱动与 SDK。 | 先安装开发工具，下载指定的 NuGet 和两份 CAB。在普通权限的 x64 开发环境中运行。 |
| `Prepare` | 保存安装前状态，创建驱动专用组并授权指定账号。 | 记下日常使用账号的 SID，切到管理员 PowerShell，核对后确认。 |
| `Sign` | 制作限权 INF 和 CAT，创建测试证书、签名并保存哈希。 | 切回获授权账号的普通桌面 PowerShell，确认 Windows 私钥提示。 |
| `Install` | 核对签名及本机信任、创建 WinUHid 设备并安装驱动。 | 先亲自在 Windows 核对并导入本机测试证书，再以管理员权限确认安装。完成后重新登录并在程序里选 SDK DLL。 |

示例把下载的工具材料放在 `C:\WinUHidTest`，请换成你有写入权限的文件夹。

| 需要的材料 | 从哪里取得 |
| --- | --- |
| Visual Studio 2022 C++ x64 工具与 Windows SDK `10.0.26100.0` | 安装 Visual Studio 2022 的「使用 C++ 的桌面开发」工作负载，并选择该版 Windows SDK。它提供编译器、TraceWPP 和 SignTool。[Microsoft 的 25H2 工具清单](https://learn.microsoft.com/en-us/windows-hardware/drivers/other-wdk-downloads) |
| `microsoft.windows.wdk.x64.10.0.26100.6584.nupkg` | 在该版本的 NuGet 页面选 **Download package**。准备输入文件脚本从软件包中提取 UMDF 2.15 头文件与库文件，以及 StampInf 和 InfVerif。[指定版 WDK NuGet](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584) |
| `1c3f6986ba821501fd034bb4a8ae537b.cab` 和 `df4751bef4fb9442625389fc81d63c30.cab` | 从 Microsoft 的 **Windows 11 25H2 WDK 26100.6584** 安装来源取得。在独立 WDK 安装程序选择下载文件供其他电脑安装，再于下载内容的 `Installers` 文件夹找这两个文件名。第一个 CAB 提供 Inf2Cat 及依赖文件，第二个提供 DevGen。这两份 CAB 与上列 NuGet 是不同的输入。脚本会核对 CAB 的 Microsoft 签名与 SHA-256。[Microsoft WDK 下载](https://learn.microsoft.com/en-us/windows-hardware/drivers/other-wdk-downloads) |

#### 2. 执行 Build，准备输入文件并编译三份 DLL

用普通权限开启 **x64 Native Tools Command Prompt for VS 2022**，输入 `powershell`，再切到 NSPro2 Connect 根目录。下列文件夹应包含第 1 步下载的 **一个 NuGet 软件包和两个 CAB 文件**。

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Build -InputDirectory C:\WinUHidTest
```

脚本会从 GitHub 取得 [WinUHid 的 C/C++ 源代码](https://github.com/lurebat/WinUHid)，固定在 `d880a9f3a42580ea7f6b96d37201f965feb4b310`。如果材料文件夹已有 `source`，会核对提交后使用该副本。若下载受阻，可自行将同一提交的 Git 工作副本放到该文件夹，建议关闭 Git 的自动换行转换（`core.autocrlf=false`）。

| 输出文件或位置 | 用途 |
| --- | --- |
| `local\wdk-audit\`、`local\sdk-d880\`、`local\wdk-official\` | 准备完成后的驱动及 SDK 源代码、INF 模板、已核对的 WDK 文件、Inf2Cat 和 DevGen。 |
| `local\wdk-audit\build\checked-<识别码>\review\package\WinUHidDriver.dll` | Windows 驱动本体，`Sign` 会将它纳入待签名软件包。 |
| `local\xone-<识别码>\WinUHid.dll`、`WinUHidDevs.dll` | NSPro2 Connect 使用的配套 SDK。两个文件的哈希必须符合常规版，稍后在齿轮选 `WinUHidDevs.dll`。 |
| `local\winuhid-test-build.json` | 记录驱动 DLL 和 SDK 输出文件的位置，下一步的签名流程会自行读取。 |

如果准备输入文件已完成，想重新运行编译，只需执行同一个脚本的 `-Action Build`，省略 `-InputDirectory`。若要更换准备输入文件来源，请先另存旧的准备输入文件目录或使用新工作目录。遇到工具版本、签名或哈希不符时，请核对材料后再试。脚本遵守 PowerShell 的现有执行策略。[准备输入文件脚本](../../scripts/Initialize-WinUHidTestInputs.ps1) · [驱动构建](../../scripts/Build-WinUHidDriver.ps1) · [SDK 构建](../../scripts/Build-WinUHidSdk.ps1)

#### 3. 执行 Prepare，创建设备访问权限组

用未提升权限、之后要执行 NSPro2 Connect 的 Windows 账号执行 `whoami /user`，记下显示的 SID。必须使用这台电脑的本机用户账号。接着在**管理员 PowerShell**切回项目根目录，将示例中的 SID 换成刚刚记下的值。

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Prepare -UserSid '在这里粘贴要使用手柄的账号 SID'
```

维护脚本会载入所需的检查工具。`-Action Prepare` 会保存原始状态，在 `%ProgramFiles%\NSPro2WinUHid` 创建受保护的记录文件夹，创建同名本地组，并只加入 `-UserSid` 指定的账号。如果电脑已有 WinUHid 或同名组，请先核对现有安装的来源和用途。

| 输出文件或位置 | 用途 |
| --- | --- |
| Windows 本地组 `NSPro2WinUHid` | 放入第 3 步指定的账号，组 SID 会写进专用 INF。 |
| `%ProgramFiles%\NSPro2WinUHid\before.txt`、`group.txt`、`user.txt` | 保存安装前的系统状态、专用组 SID 和获授权的账号 SID。之后的管理员步骤会从这里读取账号。 |

#### 4. 执行 Sign，再由你确认证书信任

切回第 3 步授权的账号，在 Windows 桌面用**普通权限 PowerShell**执行：

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Sign
```

脚本读取已构建的驱动 DLL，根据本机组的 SID 生成 INF 和 CAT，创建不可导出的本地签名私钥，然后签名并验证 CAT。Windows 出现创建或使用私钥的提示时，请在桌面确认。中途取消签名时，可在同一账号重新执行 `Sign`，它会重用已记录的待签名软件包与签名身份。

| 输出文件或位置 | 用途 |
| --- | --- |
| `local\winuhid-candidate\` | 包含驱动 DLL、依本地组限制访问的 INF，以及已签名的 CAT。修改 INF 或 DLL 后，就需要重新产生及签名 CAT。 |
| Windows 当前用户的「个人」证书存储 | 保存测试签名证书与不可导出的本机私钥。 |
| `local\<指纹>.cer` | 公开证书。脚本输出会列出路径和 **SignerThumbprint**（签名证书指纹）。 |
| `local\winuhid-test-signer.json`、`local\winuhid-test-signing.json` | 保存签名身份和已签名 CAT 的 SHA-256，供重试、安装和移除时核对。 |

打开脚本列出的 `.cer`，核对指纹与 `SignerThumbprint` 相符。若同意信任这张自己创建的测试证书，按 **安装证书 → 本地计算机**，再选择 **受信任的根证书颁发机构**。这一步会改变整台测试电脑的信任设置，需要你在 Windows 确认。请保留核对过的指纹，第 5 步会用到。[Microsoft 的测试证书安装说明](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/installing-test-certificates)

#### 5. 执行 Install，再确认手柄连接

回到**管理员 PowerShell**，指定你在第 4 步确认的证书指纹。脚本会读取已保存的账号 SID 和 CAT 哈希，核对证书信任与软件包文件，再用 DevGen 创建 `Root\WinUHid`、用 PnPUtil 安装驱动。请在提示时确认操作。

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Install -SignerThumbprint '粘贴已核对的证书指纹'
```

| 安装结果或记录 | 用途 |
| --- | --- |
| 设备管理器中的 WinUHid 设备、Windows Driver Store 中的驱动软件包 | Windows 用这份软件包启动 `Root\WinUHid` 设备。 |
| `package\`、`devgen.exe` | 验证过的驱动软件包与设备创建工具副本，存于 `%ProgramFiles%\NSPro2WinUHid\`。 |
| `root-added.txt`、`hashes.txt`、`signer.txt`、`instance.txt`、`oem.txt` | 先记录本次确认的根证书，再保存软件包哈希、签名者指纹、设备实例与 Windows 指派的 `oem*.inf`。移除时会核对这些资料。 |
| `devgen.log`、`install.log`、`trust-changes.csv` | 同一文件夹中的设备创建与安装记录。只有检测到额外信任变更时才会产生 `trust-changes.csv`。若安装因此停下，先核对变更及设备状态再继续。 |

安装后在**设备管理器**确认 WinUHid 已启动、版本为 `0.1.0.0`。将授权账号注销再登录，然后把第 2 步产出的两份配套 SDK 放到同一个受保护的文件夹。以普通权限开启 NSPro2 Connect，按 **齿轮 → 驱动设置 → 浏览**选择 `WinUHidDevs.dll`，再到[游戏转接](#在-steam-中确认手柄)确认输入。

#### 移除本机测试安装

1. 先退出 NSPro2 Connect，让虚拟手柄释放。在**管理员 PowerShell**执行下列命令，核对后确认移除。脚本自动比对同一份安装与签名记录。

   ```powershell
   .\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Remove
   ```

2. 用 `certlm.msc` 核对并移除第 4 步自己新增的根证书。比对 `%ProgramFiles%\NSPro2WinUHid\root-added.txt` 的指纹，再执行下列命令移除本次创建的组并核对安装前状态。

   ```powershell
   .\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action RemoveGroup
   ```

设备移除记录在 `remove.log`，执行软件包删除时还会留下 `delete.log`。可用同一个脚本的 `-Action Audit` 先看核对结果。若脚本提示安装记录不符、信任有额外变更或设备仍被共用，请先保留记录并核对。移除流程保留安装记录和个人签名私钥。

## 在 Steam 中确认手柄

1. 若手柄还在输入测试中，先按 **断开连接**，再把右上角的模式切到 **游戏转接**。
2. 如果不想把电脑的声音送到手柄耳机，先取消左上方的 **声音传至耳机**。让手柄重新广播后，按 **连接手柄**。连接并校正摇杆后，确认界面上的 **虚拟 Xbox** 状态。
3. 以普通权限启动 Steam，前往 **设置 → 控制器**，选择识别到的控制器，再开启输入测试。历次实测显示为 **Xbox One Controller**。默认按实际位置对应，按 Nintendo **A** 时，Steam 的 Xbox **B** 应有反应。

![常规版游戏转接页面，右上方切换模式，中央查看虚拟 Xbox 状态，左上方设置耳机播放](images/zh-Hans/game-controls.png)

## 日常操作

### 耳机、振动和 Steam 截图

- **耳机**　将 3.5 mm 耳机插到手柄。游戏转接默认勾选 **声音传至耳机**，增益从 5% 开始。耳机会收到 Windows 默认输出播放的所有声音，包括通知和通话。以低增益试听，再按需要调整。连接时可用 **停止播放** 或**恢复播放**控制。
- 画面显示“耳机音频中断，正在自动重试”时，可以继续游戏，也可以点击 **停止播放**取消。重试会依次等待 1、2、4、8、16、32 秒，然后最多等待五次 60 秒。如果最后一次仍失败，请勾选 **声音传至耳机**后重新连接。
- **振动**　使用主界面右上方的 **游戏振动**开关。已连接且振动可用时，按 **测试振动**可短暂振动。
- **Steam 截图**　Capture 默认点按 F12。请在 Steam 开启游戏内界面，并确认截图快捷键是 F12。如果 Steam 用其他键，请在按键设置中替 Capture 选择对应的点按截图动作。

### 自定义按键

1. 按手柄图下方的 **按键设置**。在上方选择 ABXY **按实际位置**或**按按键名称**。
2. 从左栏选按键类别，再用右栏的输出菜单指定 Xbox 按键、键盘按键或停用。要修改 GL、GR 或 C，选左栏的 **额外按键**。
3. 按右下角的 **应用**保存。**取消**会回到目前生效的设置。使用 **恢复默认** 后，也要再按 **应用**。

![常规版按键设置页，上方切换 ABXY 配置，左侧切换按键类别，右下角应用](images/zh-Hans/button-mapping.png)

最小化窗口后可从 Windows 系统托盘双击手柄图标还原。若希望关闭窗口时仍保留后台连接，可在按键设置的右上角勾选 **关闭时最小化到系统托盘**。要结束程序，请从系统托盘选 **退出**。

## 常见问题

| 看到的情况 | 接下来怎么做 |
| --- | --- |
| 找不到手柄，或同时检测到多支手柄 | 确认 Windows 蓝牙已开启，只让目标手柄的玩家指示灯闪动，再按 **重新连接**。可先用 **输入测试**确认手柄输入。 |
| 找不到 DLL 或验证失败 | 从错误窗口开启 **驱动设置**，核对同一文件夹中的两份 DLL 和 SHA-256，再重新选择 `WinUHidDevs.dll`。 |
| 找不到 WinUHid、设备异常或版本不符 | 依[安装指南](#winuhid-setup)检查设备管理器和版本，请软件包供应者或管理员确认安装状态。 |
| Windows 提示缺少 `VCRUNTIME140.dll` 或 `VCRUNTIME140_1.dll` | 确认软件包的 Visual C++ 运行库需求，从 Microsoft 取得 x64 版。[官方下载](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170#latest-supported-redistributable-version) |
| WinUHid 拒绝访问 | 请管理员确认当前账号有权限。若刚加入指定组，请注销再登录，以普通权限启动程序。 |
| Steam 没找到 Xbox 手柄 | 确认程序已切到 **游戏转接**，且界面显示虚拟 Xbox 已连接，再返回 Steam 的 **设置 → 控制器**。 |
| 睡眠、断线后没有自己连回 | 唤醒后等程序完成清理，再按 **连接手柄**或**重新连接**。 |

![SDK DLL 找不到时的错误窗口，可前往驱动设置或复制错误摘要](images/zh-Hans/sdk-error.png)

如需报告问题，按 **复制错误摘要**，附上 Windows 版本、操作步骤与预期结果。齿轮中的 **文件位置**可开启个人设置、备份与日志文件夹。分享前先检查内容是否含有账号、文件路径或设备识别码。

进阶命令与检查方式请见[测试文档](../testing.md)和[开发文档](../development.md)。
