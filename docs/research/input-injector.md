# F44 InputInjector feasibility on Windows 11 x64

**Archived feasibility review.** NSPro2 Connect continues to use WinUHid for game input and rumble. This review examined API documentation and published reports. The project did not build, deploy, or test an InputInjector prototype.

## When to reconsider InputInjector

The [F44 driver-free controller study](../feature-backlog.md#f44-driver-free-game-bridge) requires both game input and rumble. Before scheduling a standalone Rust probe, look for evidence that both of the following are possible on Windows 11 x64.

- **Standard-user input.** An unpackaged desktop EXE can deliver controller input to a separate game process without elevation, Developer Mode, or machine policy changes.
- **Rumble feedback.** The bridge can receive motor commands from that process, associate them with the correct virtual controller, and stop vibration on disconnect.

Both questions remain open. The [Steam Input and SDL3 assessment](steam-sdl.md) compares other approaches. The [proposed checks](#proposed-standalone-acceptance-sequence) below describe how to evaluate a future prototype.

## Microsoft contracts

- [InputInjector](https://learn.microsoft.com/en-us/uwp/api/windows.ui.input.preview.injection.inputinjector) documents the restricted `inputInjectionBrokered` capability. Call `TryCreate`, then `InitializeGamepadInjection` to initialize a virtual pad, `InjectGamepadInput` to send state and `UninitializeGamepadInjection` to tear it down. The contract gives no recovery deadline after process death or guarantee of XInput slot allocation, Control Panel visibility or Steam recognition.
- [InjectedInputGamepadInfo](https://learn.microsoft.com/en-us/uwp/api/windows.ui.input.preview.injection.injectedinputgamepadinfo) can carry a button mask, both stick pairs and independent triggers in one reading. This supports constructing simultaneous inputs. Consumer mapping, quantization and delivered frequency need measurement.
- The injector's public methods expose no gamepad output callback. [Gamepad.Vibration](https://learn.microsoft.com/en-us/uwp/api/windows.gaming.input.gamepad.vibration) describes motor speeds on a Windows.Gaming.Input gamepad. Its getter alone establishes neither association with this injector nor visibility of writes by another process. A successful [XInputSetState](https://learn.microsoft.com/en-us/windows/win32/api/xinput/nf-xinput-xinputsetstate) in the game only tests the sending side.

### Portable EXE only

An unpackaged executable lacks a package manifest for the restricted declaration. Microsoft distinguishes AppContainer from full-trust desktop processes in its [capability guidance](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/app-capability-declarations). The injector documentation gives no explicit portable desktop exemption. Test as a standard user with Developer Mode and test signing already off. Requiring elevation, policy changes or developer settings fails this route.

## Implementation evidence and tradeoffs

[VirtualGamePad-PC](https://github.com/kitswas/VirtualGamePad-PC#history-of-the-servers-development) describes an experimental WinRT executor. Its [troubleshooting guide](https://kitswas.github.io/VirtualGamePad/troubleshooting/) calls for elevation and Developer Mode. The author's [Rust example](https://github.com/microsoft/windows-rs/issues/2574) reports access denied (0x80070005) at injection after successful initialization. These reports describe specific configurations. They do not establish universal Windows prerequisites. [Same-instance reuse](https://github.com/microsoft/microsoft-ui-xaml/issues/8639) and [repeated initialization](https://github.com/microsoft/microsoft-ui-xaml/issues/10860) have also produced crashes or hangs in published examples. Reproduce on the target build before attributing failures to Windows or Rust.

| Backend | Input and feedback evidence | Deployment and maintenance |
| --- | --- | --- |
| InputInjector | Native virtual input. Cross-process compatibility and rumble return remain open. | Potentially removes both third-party driver and SDK DLL. Standard-user access remains unverified. |
| [WinUHid](../driver-setup.md#driver-preparation) | Current Xbox reports and [feedback callbacks](../../crates/nspro2-windows/src/virtual_gamepad/winuhid.rs). Verified gameplay and rumble. | Separate privileged driver preparation, signing checks and verified SDK DLL. Existing recovery path. |
| [ViGEmBus](https://github.com/nefarius/ViGEmBus) | Xbox 360 emulation and [client notification API](https://github.com/nefarius/ViGEmClient/blob/b66d02d57e32cc8595369c53418b843e958649b4/include/ViGEm/Client.h). Project support is limited to probes. | Separate kernel driver and client integration. Archived upstream adds maintenance risk and retains driver installation costs. |

### Rust integration estimate

The [Windows adapter manifest](../../crates/nspro2-windows/Cargo.toml) enables the optional `windows` 0.62.2 dependency through `playback` for audio. Its current feature list omits the gamepad injection bindings. The [0.62.2 projection](https://docs.rs/crate/windows/0.62.2/source/src/Windows/UI/Input/Preview/Injection/mod.rs) exposes the lifecycle above with `Result` returns. A standalone probe would need `UI_Input_Preview_Injection` and `Gaming_Input` for `InjectedInputGamepadInfo::CreateInstanceFromGamepadReading`. Keep WinRT initialization and teardown on the owning worker.

Adapting mapped Xbox state requires explicit button translation, asymmetric signed stick normalization to [−1, 1] and trigger scaling to [0, 1]. The larger unknown is replacing callback ownership and disconnect handling. If adopted, isolate this in the [virtual gamepad adapter](../../ARCHITECTURE.md#architectural-boundaries), reuse the existing mapping and rumble path, and keep Windows calls out of protocol parsing and GUI handlers.

## Proposed standalone acceptance sequence

These checks are unscheduled. Record the OS build, deployment, privilege and sandbox context, Steam version and settings, existing controllers and per-call results including HRESULTs. Use a separate observer and establish a baseline before injection. Only the unpackaged EXE is in scope. Stop on failure and record downstream checks as untested.

| Stage | Procedure and pass condition |
| --- | --- |
| F44-A · Lifecycle | Observe Windows.Gaming.Input additions and removals. Initialize, send neutral, press and release one button, send neutral again and uninitialize. Require one new responsive pad and return to baseline. Repeat 100 cycles with fresh injectors and separately with reuse under an external timeout. Force-stop the probe mid-press and relaunch. Require no stale input, duplicate pad, hang or crash. Record cleanup time and isolate reuse failures from the fresh-instance path. |
| F44-B · Consumers | Check `joy.cpl` separately. With Steam closed, poll all four XInput slots from another process. Test each button, diagonals, both sticks at center and both extremes, triggers at zero, half and full, then chords with both triggers and sticks moving. Hold states long enough for polling and verify release. Repeat with Steam Input on and off. Require correct independent XInput readings and one usable controller in Steam Input. Record Control Panel discrepancies separately. |
| F44-C · Real input | Feed one Pro 2 through existing BLE decoding and mapping. In Kingdom Come: Deliverance II verify movement, camera, simultaneous actions and release against WinUHid with identical Steam settings. Require no duplicate or stuck actions. |
| F44-D · Feedback and recovery | From a second process send distinct left-only, right-only, combined and zero motor commands. Correlate device identity, timing and amplitudes at the injector side and at Pro 2. Check another pad cannot trigger it. Repeat with actual Hollow Knight: Silksong rumble. Disconnect during vibration, reconnect and repeat. Require stop on loss, neutral restart, fresh feedback and no stale rumble. Missing or ambiguous feedback blocks full replacement. |
| F44-E · Decision | Compare matched release builds against WinUHid on the same host and input trace. Record requested and observed updates/s, missed transitions and process CPU at idle and under load. Timestamp distinct transitions before submission and at first matching XInput observation with a shared performance counter. Report polling interval, sample count and median/p95/p99 delay separately from API duration. This excludes physical and display latency. Compare install, trust, update and removal steps. Recommend replacement only if F44-A through F44-D pass, deployment is simpler and repeated runs show no material regression against baseline variability. Otherwise retain WinUHid. |
