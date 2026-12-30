# F42 controller modes on WinUHid

**Xbox One is the only virtual controller profile implemented in NSPro2 Connect.** The [F42 proposal](../feature-backlog.md#f42-virtual-controller-selection) would let users choose which controller games see while keeping one physical Switch 2 Pro Controller connected over Windows BLE. Xbox One would remain the default.

The initial feasibility review on 2026-12-21 examined upstream interfaces and third-party reports. The project has neither built nor tested the three alternative profiles below. Each must work with the installed WinUHid driver under a standard account, without additional drivers or changes to Windows trust.

## What the existing SDK can do

The [Xbox adapter](../../crates/nspro2-windows/src/virtual_gamepad/winuhid.rs) packs Xbox state and owns a feedback callback. Our [SDK build](../../scripts/Build-WinUHidSdk.ps1) compiles only the Xbox One helper alongside the core library. The [loader](../../crates/nspro2-windows/src/virtual_gamepad/sdk.rs) verifies both DLLs against the [pinned hashes](../driver-setup.md#sdk-hashes). A new helper requires a reviewed SDK build and matching pins.

The reviewed [WinUHid header](https://github.com/lurebat/WinUHid/blob/d880a9f3a42580ea7f6b96d37201f965feb4b310/WinUHid/WinUHid.h) also exposes custom vendor and product IDs, a HID report descriptor, input submission and feature and output report events. Those primitives allow other HID profiles. They do not establish arbitrary USB endpoint support.

## Candidate profiles

The physical Pro 2 has digital triggers. Mapping them to a virtual analog axis gives only released and fully pressed values. See the [feature comparison](../feature-backlog.md#feature-comparison) for proposed mappings.

| Candidate | Published evidence | What to verify in this project |
| --- | --- | --- |
| Switch Pro (first generation) | [pad2go](https://github.com/patrickdeangelis/pad2go) documents Windows WinUHid Switch output with sticks, buttons, motion and rumble for SDL-based emulators. | Can Steam initialize the HID device, obtain calibration and receive live reports? Confirm game feedback independently of emulator discovery. |
| Standard PS5 DualSense | [WinUHid](https://github.com/lurebat/WinUHid) provides a DualSense helper. [Switch2Connect](https://github.com/TommyWabg/Switch2Connect) lists PS5 emulation through WinUHid. | Review the helper against the installed driver and build a matched SDK pair. Verify ABI, callback lifetime and hashes before loading. Keep the current Xbox build reproducible. Test basic motor feedback separately from advanced haptics and adaptive triggers. |
| Switch 2 Pro via WinUHid | [SDL's Switch 2 driver](https://github.com/libsdl-org/SDL/blob/aaf6c03b93e4eb27ce8001e1e040bddecc43c241/src/joystick/hidapi/SDL_hidapi_switch2.c) initializes USB through libusb bulk endpoints. [Existing USB/IP bridges](steam-sdl.md#usbip-bridge) emulate a wired device and require additional drivers. | Determine whether Steam accepts a HID-only initialization path. SDL illustrates one consumer, and Valve's internal sequence is unconfirmed. A matching name or VID/PID alone is insufficient. If required transfers cannot be served by WinUHid, defer this mode. |

## Proposed integration boundaries

These requirements apply to a future implementation. The current GUI and CLI have no profile selector.

- **Input.** Preserve all 21 [physical sources](../../crates/nspro2-core/src/controller.rs) and both sticks before Xbox packing. Reuse the mapping rules, translate logical targets per profile and keep motion samples available for F43. Retain existing Xbox settings and default behavior. GL, GR and C can still produce mapped actions even when the virtual profile lacks those controls. Avoid emitting both a native Capture event and F12 for one press.
- **Feedback.** Let each adapter validate report IDs and lengths and distinguish motor commands from LED or setup messages. Decode first-generation Nintendo rumble or DualSense basic motor output into the existing [Pro 2 BLE feedback path](ble-protocol.md#game-rumble). Verify sequence, timing and stop behavior before considering native forwarding. Matching payload sizes alone do not prove compatibility. F46 covers HD Rumble 2 fidelity.
- **Headphones.** The [playback path](headphone-audio.md) captures Windows output and sends audio to the physical Pro 2 over BLE. It does not require a jack on the virtual device. Keep plug detection, pause, resume and gain independent of profile selection. Verify shared BLE load under simultaneous input and vibration.
- **Lifecycle.** Select one profile while disconnected. Release held keys, send neutral input and stop rumble before detaching. Drain callbacks before unloading the SDK and reject feedback from a previous connection. On failure, show the reason and offer Xbox One without creating a second pad. Keep driver installation separate from mode selection.

## Verification after MVP

Use Xbox One as the baseline. On Windows x64, run the existing automated tests for input mappings, Xbox report encoding and feedback handling.

```sh
cargo test --locked -p nspro2-core --test gameplay
cargo test --locked -p nspro2-windows --lib virtual_gamepad::winuhid::tests
```

These tests cannot establish Steam recognition or physical rumble. The following checks are proposed for each candidate.

1. **Without hardware**, test mapping and report encoding for every button, D-pad diagonals, stick limits, trigger endpoints, simultaneous controls and release. Cover truncated output, unknown report IDs, stale callbacks and disconnect during rumble. Check existing Xbox configurations still load unchanged.
2. **On Windows 11 x64**, build each candidate with reviewed dependencies. Record OS, driver and SDK versions, hashes and controller firmware. Use the existing driver under a standard account. Exercise one virtual pad at a time with synthetic input before connecting BLE. Record Steam's device identity, working controls and removal. Test Steam Input enabled and disabled separately. Record direct game support independently of Steam's Xbox emulation.
3. **With a physical Pro 2**, compare against Xbox One in Kingdom Come: Deliverance II for movement, camera, extra mappings and a single Capture screenshot. In Hollow Knight: Silksong verify game-driven vibration, stop, disconnect and [reconnect](../testing.md#five-reconnects-in-one-process). Repeat the [playback checks](../testing.md#integrated-headphone-playback) with headphones, including hot-plug and simultaneous rumble. Compare input delay, CPU usage and audio interruptions under the same load.
4. **Decision.** Require working Steam recognition, mappings, game rumble, playback coexistence and clean reconnects before offering a mode. Record untested capabilities separately. Keep USB/IP as a reference only. All candidates must use the existing driver deployment process.
