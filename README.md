<p align="center">
  <a href="docs/user-guide/images/en/game-controls.png"><img src="docs/user-guide/images/en/game-controls.png" width="49%" alt="Standard Game bridge screen showing virtual Xbox status and headphone playback settings"></a>
  <a href="docs/user-guide/images/en/button-mapping.png"><img src="docs/user-guide/images/en/button-mapping.png" width="49%" alt="Standard button mapping screen showing the ABXY layout and output options"></a>
</p>

[English](README.md) · [繁體中文](README.zh-Hant.md) · [简体中文](README.zh-Hans.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

# NSPro2 Connect

Use NSPro2 Connect to connect one Nintendo Switch 2 Pro Controller over Bluetooth on **Windows 11 x64**. Test buttons and sticks, or use Game bridge to present the controller to Steam as an Xbox controller. Game bridge supports button remapping, Steam screenshots with the Capture button, and PC audio playback through the controller’s **3.5 mm headphone jack**.

## What you need

| What you want to do | What you need |
| --- | --- |
| Preview the app | Select **Simulation** and use a mouse or keyboard |
| Test a physical controller | Select **Input test**. You need Windows Bluetooth and one Nintendo Switch 2 Pro Controller |
| Play on Steam | Select **Game bridge**. First install a compatible WinUHid driver and prepare matching `WinUHidDevs.dll` and `WinUHid.dll` files. |

**Game bridge driver signing and permissions**

- **Driver signing.** The WinUHid driver package needs a signature that Windows trusts. If you have a compatible, trusted package, it is ready to install. If you build a package from source for local testing, sign the test package as a standard user. [Local test procedure](docs/user-guide/README.md#winuhid-local-build)
- **Administrator access.** A Windows administrator installs or removes WinUHid and sets up the driver access group or grants access to your everyday account. Importing a test certificate into the Local Computer trust store for a local test installation also requires administrator access.
- **Everyday use.** Once the driver is installed and your account has device access, run NSPro2 Connect and Steam as a standard user. In NSPro2 Connect, select `WinUHidDevs.dll` under **Gear icon → Driver setup**. [WinUHid setup guide](docs/user-guide/README.md#winuhid-setup)

- By default, Game bridge sends audio from the Windows default output, including notifications and calls, to the controller’s headphones. Clear **Send audio to headphones** before connecting to disable playback.

## Quick start

[GitHub Releases](https://github.com/Phoxine/nspro2-connect/releases) will provide the standard Windows 11 x64 `NSPro2-Connect-v0.1.0-windows-x64-standard.exe`. Once it is available, download it and follow the [user guide](docs/user-guide/README.md#download-and-run) to verify the SHA-256 checksum and launch the app. Simulation and Input test work before you set up WinUHid.

The first prebuilt release is pending. To try the app now or contribute, build it from source.

<details>
<summary>Build from source</summary>

1. **Install the build tools.**

   | Tool | What it does | Official source |
   | --- | --- | --- |
   | Rustup (installs Rust and Cargo) | Builds NSPro2 Connect with the x64 MSVC toolchain. Cargo downloads dependencies and runs the build. | [Rust installation](https://rust-lang.org/tools/install/) |
   | Visual Studio Build Tools (with MSVC x64) | Provides the C/C++ compiler and linker to build libopus for headphone playback and link the Windows EXE. | [Microsoft downloads](https://visualstudio.microsoft.com/downloads/) |
   | Windows SDK | Provides system headers and libraries for building Windows apps. | Select it in Visual Studio Installer. [Microsoft component list](https://learn.microsoft.com/en-us/visualstudio/install/workload-component-id-vs-build-tools#desktop-development-with-c) |
   | CMake | Configures and builds the bundled libopus audio codec. | Select **C++ CMake tools for Windows** in Visual Studio Installer, or [download CMake](https://cmake.org/download/). |
   | Git for Windows (optional) | Gets the source with `git clone`. You can also download a ZIP in the next step. | [Git for Windows](https://gitforwindows.org/) |

   In Visual Studio Installer, select **Desktop development with C++** and make sure the MSVC x64 tools, Windows SDK, and CMake are selected. Run `cargo --version` and `cmake --version` in PowerShell. If PowerShell cannot find CMake, add its `bin` directory to `PATH` and reopen PowerShell. [Windows build setup](docs/development.md#windows-setup-and-preflight)

2. **Build the EXE.** Download and extract the source ZIP from GitHub or clone the repository with Git. Open PowerShell in the project root containing `Cargo.toml` and run the build command.

   ```powershell
   cargo build --locked --release
   ```

3. **Start the app.** After the build succeeds, run `.\target\release\nspro2-connect.exe` in PowerShell or double-click the file in File Explorer.

</details>

See the [illustrated user guide](docs/user-guide/README.md) to try Simulation or [connect the controller for the first time](docs/user-guide/README.md#connect-the-controller-for-the-first-time) to test input.

### Set up Game bridge for the first time

1. **Install the driver.** Have an administrator install a compatible WinUHid driver for Windows 11 x64 with a signature trusted by Windows. Confirm that WinUHid appears without errors in **Device Manager**. A compatible public download is still unverified. The [WinUHid setup guide](docs/user-guide/README.md#winuhid-setup) covers package requirements and how to build, sign and install a driver for local testing.
2. **Check account access.** Have an administrator check that your everyday Windows account can access WinUHid. If they just added you to the designated local group, sign out and back in.
3. **Configure the SDK.** Keep the matching, verified `WinUHidDevs.dll` and `WinUHid.dll` in one folder. Open NSPro2 Connect as a standard user, then go to **Gear icon → Driver setup → Browse** and select `WinUHidDevs.dll`. The app saves the path.
4. **Connect and verify.** If the controller is connected in Input test, disconnect it first. Switch to **Game bridge**, put the controller in pairing mode and click **Connect**. Then test input under **Steam → Settings → Controller**. [Illustrated verification steps](docs/user-guide/README.md#check-the-controller-in-steam)

## Future development

| Feature | What it would do | Research status or open issues |
| --- | --- | --- |
| Single-EXE release | After releasing the standard build, package the app, WinUHid driver and matching SDK in one download so users can skip sourcing the driver and selecting the DLL manually. | A local package has passed short gameplay tests. WDK NuGet 10.0.26100.6584 comes with Microsoft prerelease terms for evaluation, development and testing. Live use requires permission under another Microsoft agreement. The driver links a WDK UMDF library, so we still need to confirm Microsoft permits public redistribution of that code in the driver bundled with the EXE. We also need to verify release driver signing and installation and removal on a clean Windows 11 system. [WDK package terms](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584/License) · [Windows driver signing](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/signature-categories-and-driver-installation) |
| Gyroscope support | Use controller motion for actions such as gyro aiming. | Bluetooth reports contain motion data. Button mapping and the virtual Xbox One output currently leave it unused. We still need to validate decoding and calibration, find a virtual controller mode that can pass motion data to Steam Input, and test aiming in a game. |
| Battery percentage and low-battery alerts | Show remaining charge as a percentage and alert users when it is low. | The app reads levels 0–9 and charging status. Tests have observed levels 8, 7 and 6. Windows Bluetooth discovery has yet to find the standard Battery Service. We still need to check for a separate percentage reading and capture a full discharge cycle, low levels and update timing. |
| HD Rumble 2 | Produce more detailed vibration effects on the controller. | The app converts Xbox motor strength into fixed-frequency Bluetooth rumble. Starting and stopping rumble has been tested. We still need to find out whether Steam or games can provide richer feedback data and test how the controller handles different frequencies, strengths and timing. |

[Feature backlog](docs/feature-backlog.md)

## Documentation & Development

[Documentation](docs/index.md) · [Development](docs/development.md) · [Architecture](ARCHITECTURE.md)

## Acknowledgements

NSPro2 Connect is an unofficial project with no affiliation with or endorsement from Nintendo.

| Project | Author or account | What we used it for |
| --- | --- | --- |
| [WinUHid](https://github.com/lurebat/WinUHid/tree/d880a9f3a42580ea7f6b96d37201f965feb4b310) | Cameron Gutman / lurebat | Windows virtual HID driver and Xbox One SDK |
| [Switch 2 Controller Research](https://github.com/ndeadly/switch2_controller_research/tree/a3306b473acff0d6844fb1e288883a3940df0baf) | ndeadly | BLE services, input reports and button fields |
| [BetterJoy2](https://github.com/undecimer/BetterJoy2/tree/d601498cb2e3dd7350380bdfa413e40284e669ef) | undecimer | Rumble packets, headphone initialization and audio timing |
| [Switch2Connect](https://github.com/TommyWabg/Switch2Connect/tree/39df8dbaad6bdb97dd1266384a79209a0543b798) | TommyWabg | Comparing rumble data formats |
| [switch2-pro-controller-windows](https://github.com/jony25/switch2-pro-controller-windows/tree/a0d619f812dbf055c6606805c8ef9b89af5902e7) | jony25 | Rumble block layout and frequency comparison |
| [Switch2 Native Bridge](https://github.com/JeremyDeJong/switch2-native-bridge/tree/2d9ef53c4ec07bce7fcbc68e4f355b2105392c07) | JeremyDeJong | Headphone detection and audio experiments |

## License

Original project work is under MIT. Third-party components retain their own terms. [MIT license](LICENSE) · [Third-party notices](resources/licenses/README.md)
