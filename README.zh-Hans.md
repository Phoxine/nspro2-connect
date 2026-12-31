<p align="center">
  <a href="docs/user-guide/images/zh-Hans/game-controls.png"><img src="docs/user-guide/images/zh-Hans/game-controls.png" width="49%" alt="常规版游戏转接主界面，显示虚拟 Xbox 状态和耳机播放设置"></a>
  <a href="docs/user-guide/images/zh-Hans/button-mapping.png"><img src="docs/user-guide/images/zh-Hans/button-mapping.png" width="49%" alt="常规版按键设置界面，显示 ABXY 布局和按键映射选项"></a>
</p>

[English](README.md) · [繁體中文](README.zh-Hant.md) · [简体中文](README.zh-Hans.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

# NSPro2 Connect

NSPro2 Connect 可在 **Windows 11 x64** 上通过蓝牙连接一个 Nintendo Switch 2 Pro Controller，测试按键和摇杆，或通过游戏转接让 Steam 将其识别为 Xbox 手柄。游戏转接支持自定义按键、使用 Capture 键在 Steam 截图，以及通过手柄的 **3.5 mm 耳机孔**播放电脑声音。

## 使用须知

| 想做什么 | 需要准备什么 |
| --- | --- |
| 预览界面 | 选择 **模拟模式**，用鼠标或键盘操作即可 |
| 测试实体手柄 | 选择 **输入测试**，只需 Windows 蓝牙和一个 Nintendo Switch 2 Pro Controller |
| 在 Steam 玩游戏 | 选择 **游戏转接**。开始前需安装兼容的 WinUHid 驱动，并准备配套的 `WinUHidDevs.dll` 和 `WinUHid.dll`。 |

**游戏转接的驱动签名与权限**

- **驱动签名。** WinUHid 驱动程序包须有 Windows 信任的签名。已有兼容且受信任的驱动包即可直接安装。若从源代码自行构建测试包，签署步骤使用普通权限。[本机测试流程](docs/user-guide/README.zh-Hans.md#winuhid-local-build)
- **需要管理员权限。** 安装或卸载 WinUHid，以及创建设备访问权限组或为日常账号授权，都由 Windows 管理员处理。本机自行构建测试时，如需把测试证书导入“本地计算机”的信任存储区，也需要管理员权限。
- **日常使用普通权限。** 驱动安装完毕且账号获得设备访问权限后，以普通权限启动 NSPro2 Connect 和 Steam，在程序的 **齿轮 → 驱动设置**中选择 `WinUHidDevs.dll` 即可。[WinUHid 安装指南](docs/user-guide/README.zh-Hans.md#winuhid-setup)

- 游戏转接默认会把 Windows 默认输出的声音（包括通知和通话）送到手柄耳机。可以在连接前取消勾选 **声音传至耳机**。

## 快速开始

首版将通过 [GitHub Releases](https://github.com/Phoxine/nspro2-connect/releases) 提供 Windows 11 x64 常规版 `NSPro2-Connect-v0.1.0-windows-x64-standard.exe`。开放下载后，按[操作手册](docs/user-guide/README.zh-Hans.md#下载与启动)核对 SHA-256 并启动程序。模拟模式和输入测试可直接使用。

首版 EXE 尚未发布。想先试用或参与开发，可以从源代码构建。

<details>
<summary>从源代码构建</summary>

1. **准备构建工具。**

   | 工具名称 | 用途 | 官方来源 |
   | --- | --- | --- |
   | Rustup（安装 Rust 和 Cargo） | 使用 x64 MSVC 工具链编译 NSPro2 Connect，由 Cargo 下载依赖并执行构建。 | [Rust 官方安装页面](https://rust-lang.org/tools/install/) |
   | Visual Studio Build Tools（含 MSVC x64） | 提供 C/C++ 编译器和链接器，用于编译耳机播放所需的 libopus 并链接 Windows EXE。 | [Microsoft 下载页面](https://visualstudio.microsoft.com/downloads/) |
   | Windows SDK | 提供构建 Windows 应用所需的系统头文件和库。 | 在 Visual Studio Installer 中选择。[Microsoft 组件列表](https://learn.microsoft.com/en-us/visualstudio/install/workload-component-id-vs-build-tools#desktop-development-with-c) |
   | CMake | 配置并构建项目自带的 libopus 音频编解码库。 | 在 Visual Studio Installer 中选择 **C++ CMake tools for Windows**，也可以[从 CMake 官网下载](https://cmake.org/download/)。 |
   | Git for Windows（可选） | 用 `git clone` 获取源代码。也可以在下一步下载 ZIP。 | [Git for Windows 官网](https://gitforwindows.org/) |

   在 Visual Studio Installer 中选择 **使用 C++ 的桌面开发**，确认已勾选 MSVC x64 工具、Windows SDK 和 CMake。安装后在 PowerShell 中运行 `cargo --version` 和 `cmake --version`。如果找不到 CMake，把它的 `bin` 目录加入 `PATH`，再重新打开 PowerShell。[Windows 构建环境](docs/development.md#windows-setup-and-preflight)

2. **构建 EXE。** 从 GitHub 下载并解压源代码 ZIP，或用 Git 克隆本项目。在包含 `Cargo.toml` 的项目根目录打开 PowerShell，运行以下命令。

   ```powershell
   cargo build --locked --release
   ```

3. **启动程序。** 构建成功后，在 PowerShell 中运行 `.\target\release\nspro2-connect.exe`，或在文件资源管理器中双击该文件。

</details>

接着可参照[图文操作手册](docs/user-guide/README.zh-Hans.md)试用模拟模式，或[第一次连接手柄](docs/user-guide/README.zh-Hans.md#第一次连接手柄)测试输入。

### 首次使用游戏转接

1. **安装驱动。** 请管理员安装适用于 Windows 11 x64、签名受 Windows 信任的兼容 WinUHid 驱动，并在 **设备管理器**中确认 WinUHid 正常运行。目前尚未确认有兼容的公开下载。[WinUHid 安装指南](docs/user-guide/README.zh-Hans.md#winuhid-setup)说明了套件要求，以及本机测试用的构建、签名和安装流程。
2. **确认账号权限。** 请管理员确认你平时登录 Windows 的账号有权访问 WinUHid 设备。如果刚被加入指定的本地组，请注销后重新登录。
3. **配置 SDK。** 将同一组已验证的 `WinUHidDevs.dll` 和 `WinUHid.dll` 放在同一个文件夹。以普通权限打开 NSPro2 Connect，进入 **齿轮 → 驱动设置 → 浏览**，选择 `WinUHidDevs.dll`。程序会保存路径。
4. **连接并验证。** 如果手柄还连接在输入测试模式下，先断开连接。切换到 **游戏转接**，让手柄进入配对状态，再按 **连接手柄**。连接后到 **Steam → 设置 → 控制器**测试输入。[图文验证步骤](docs/user-guide/README.zh-Hans.md#在-steam-中确认手柄)

## 后续开发方向

| 功能 | 说明 | 研究进展或难点 |
| --- | --- | --- |
| 单一 EXE 发布 | 常规版发布后，目标是把程序、WinUHid 驱动和配套 SDK 整合成一个下载文件，省去另外找驱动和手动选择 DLL 的步骤。 | 已完成本机打包和短时间游戏测试。现用 WDK NuGet 10.0.26100.6584 附带微软的预发布条款，适用于评估、开发和测试，正式环境须有另一份微软协议授权。驱动还链接了 WDK 的 UMDF 库，仍需确认微软是否允许将这部分代码随驱动封装进 EXE 并公开分发。正式发布用的驱动签名，以及在全新 Windows 11 上的安装和卸载也需要验证。[WDK 套件条款](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584/License) · [Windows 驱动签名说明](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/signature-categories-and-driver-installation) |
| 陀螺仪支持 | 让手柄的动作感应可用于体感瞄准等操作。 | 蓝牙输入报告含有动作数据，当前按键映射和虚拟 Xbox One 输出均未使用它。还需验证动作数据的解析与校准，确认哪种虚拟控制器模式能将数据传给 Steam Input，并在游戏中验证瞄准效果。 |
| 电量百分比与低电量提醒 | 显示剩余电量百分比，并在电量过低时提醒。 | 目前可读取 0–9 级电量与充电状态，实测观察到 8、7、6 级。Windows 蓝牙发现尚未找到标准电量服务。还需确认手柄是否另有百分比数据，并记录完整放电过程、低电量等级与更新时机。 |
| HD Rumble 2 | 让手柄呈现更细腻的游戏振动效果。 | 目前会将 Xbox 游戏发出的马达强度转换为固定频率的蓝牙振动，已验证振动可以启动和停止。还需确认 Steam 或游戏能否提供更丰富的振动数据，并验证手柄如何呈现不同频率、强度和时序的效果。 |

[候选功能清单](docs/feature-backlog.md)

## 文档与开发

[文档索引](docs/index.md) · [开发指南](docs/development.md) · [程序架构](ARCHITECTURE.md)

## 致谢

NSPro2 Connect 是非官方项目，与 Nintendo 无隶属关系，也未获其背书。

| 项目 | 作者或账号 | 参考用途 |
| --- | --- | --- |
| [WinUHid](https://github.com/lurebat/WinUHid/tree/d880a9f3a42580ea7f6b96d37201f965feb4b310) | Cameron Gutman / lurebat | Windows 虚拟 HID 驱动与 Xbox One SDK |
| [Switch 2 Controller Research](https://github.com/ndeadly/switch2_controller_research/tree/a3306b473acff0d6844fb1e288883a3940df0baf) | ndeadly | BLE 服务、输入报告格式与按键字段 |
| [BetterJoy2](https://github.com/undecimer/BetterJoy2/tree/d601498cb2e3dd7350380bdfa413e40284e669ef) | undecimer | 振动数据包、耳机初始化与音频发送时序 |
| [Switch2Connect](https://github.com/TommyWabg/Switch2Connect/tree/39df8dbaad6bdb97dd1266384a79209a0543b798) | TommyWabg | 振动数据格式比对 |
| [switch2-pro-controller-windows](https://github.com/jony25/switch2-pro-controller-windows/tree/a0d619f812dbf055c6606805c8ef9b89af5902e7) | jony25 | 振动数据块与频率比对 |
| [Switch2 Native Bridge](https://github.com/JeremyDeJong/switch2-native-bridge/tree/2d9ef53c4ec07bce7fcbc68e4f355b2105392c07) | JeremyDeJong | 耳机检测及音频实验 |

## 许可证

本项目原创内容采用 MIT 许可证。第三方组件适用各自的许可条款。[MIT 许可证](LICENSE) · [第三方声明](resources/licenses/README.md)
