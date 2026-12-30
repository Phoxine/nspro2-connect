# Post-MVP feature backlog

These 15 items track work to evaluate after MVP acceptance. Feature IDs are for tracking only. Development priorities and release dates remain open.

| ID | Feature | Status |
| --- | --- | --- |
| F41 | [Battery level and charging](#f41-battery-level-and-charging) | Raw levels and charging indicator implemented. Percentages and low-battery alerts need more data. |
| F42 | [Virtual controller selection](#f42-virtual-controller-selection) | Xbox One implemented. Initial WinUHid research complete for three alternatives. |
| F43 | Gyroscope support | Pending evaluation |
| F44 | [Driver-free game bridge](#f44-driver-free-game-bridge) | Research complete. Development deferred. Keep WinUHid for the MVP. |
| F45 | Microphone input | Pending evaluation |
| F46 | HD Rumble 2 | Pending evaluation |
| F47 | Xbox Impulse Triggers | Pending evaluation |
| F48 | Macros | Pending evaluation |
| F49 | Turbo (rapid fire) | Pending evaluation |
| F50 | Multiple mapping profiles | Pending evaluation |
| F51 | Compatibility with elevated processes | Pending evaluation |
| F52 | Automatic Bluetooth reconnection | Pending evaluation |
| F53 | Adjustable stick deadzones in the GUI | Pending evaluation |
| F54 | Adjustable rumble intensity | Pending evaluation |
| F57 | [Wake and reconnect with a regular button](#f57-wake-and-reconnect-with-a-regular-button) | Pending evaluation |

F55 (GUI rumble controls and testing) and F56 (system tray) are part of the MVP and retain their original IDs. F55 covers the on/off switch and a timed rumble test. F54 tracks intensity separately.

## F41 Battery level and charging

Game bridge and Input test read the battery level from report `0x09`. The main window and system tray tooltip show levels 0 through 9 as reported. Other values appear as unknown. The charging flag controls the charging indicator and cannot reliably tell whether a cable is attached. Disconnecting clears the reading. After reconnection, the app waits for the first valid report.

### Windows observations

- The [BLE battery probe](research/ble-protocol.md#battery-probe) began on December 20, 2026. Across three connections, Windows exposed neither the standard Battery Service (`180F`) nor its Battery Level characteristic (`2A19`).
- With the charging light off, the controller reported level 8. In two runs the raw value changed from `0x21` to `0x20` while power remained connected. A Bluetooth reconnect on battery power returned `0x20`.
- By December 28, 2026, tests had recorded levels 8, 7 and 6. The main window and tray tooltip both displayed level 6.

### Open questions

- Does the charging indicator update when charging starts or stops during a connection?
- Which levels does the controller use? Record raw values, levels and transition times during normal discharge. Check whether changes arrive without reconnecting. Gather low-level readings before choosing an alert threshold.
- Does the controller report a percentage directly? Prefer that value if available. A full-charge reading alone cannot establish percentage ranges or equal spacing between levels. Until a discharge curve is available, use voltage only as a cross-check.

## F42 Virtual controller selection

**Xbox One is the only implemented profile and would remain the default.** The proposal keeps one physical Switch 2 Pro Controller (Pro 2) connected over Windows BLE. Users would choose which virtual controller Steam and games see through the existing WinUHid driver.

Test the first-generation Switch Pro Controller (Pro 1) and DualSense independently. Start with Pro 1 if the goal is to preserve button mappings, screenshots, headphone playback and basic rumble. For Pro 2, first determine whether WinUHid can handle initialization and Steam recognition. See the [WinUHid research and validation steps](research/winuhid-controller-modes.md). USB/IP bridges require additional drivers and are covered under [F44](#f44-driver-free-game-bridge).

### Feature comparison

The last three columns describe proposed mappings and available evidence. Each profile needs its own hardware tests, including features the app could reuse. Third-party examples establish what other projects have demonstrated.

| Feature | Xbox One (current) | Pro 1 | Standard PS5 DualSense | Pro 2 |
| --- | --- | --- | --- | --- |
| ABXY | By position or name | ABXY | ×, ○, □, △ by position | ABXY |
| D-pad, sticks and stick clicks | Supported | Same controls | D-pad, sticks, L3/R3 | Same controls |
| L/R and ZL/ZR | LB/RB and LT/RT | L/R and ZL/ZR | L1/R1 and L2/R2 | L/R and ZL/ZR |
| + and − | Menu/View | + and − | Options/Create | + and − |
| Home | Unassigned by default, remappable | Investigate Home | Investigate PS button | Investigate Home |
| Capture | One F12 tap by default | Reuse F12 | Reuse F12 | Reuse F12 |
| Custom GL/GR/C mappings | Unassigned by default, remappable | Reuse app mappings | Reuse app mappings | Reuse app mappings |
| Separate GL/GR/C buttons in Steam | No equivalents | No equivalents | No equivalents | USB bridge example for GL/GR. C unknown. |
| 3.5 mm headphone playback | Short playback test passed | Reuse BLE playback | Reuse BLE playback | Reuse BLE playback |
| Basic game rumble | Start, stop and reconnect tested | Third-party example. Verify Steam feedback. | Third-party example. Verify feedback conversion. | USB bridge example. WinUHid unverified. |
| HD Rumble 2 (F46) | Unimplemented | Original HD Rumble needs conversion | Advanced haptics need separate evaluation | Full effects unverified |
| Gyroscope (F43) | No motion data in this output | Third-party example | Third-party example | USB bridge example |
| Existing WinUHid driver | Tested | Custom HID example | Upstream example requires a separate SDK build | Feasibility unknown |
| Steam recognition | Xbox One confirmed | Target Switch Pro | Target DualSense | Target Switch 2 Pro |

The physical triggers provide only released and fully pressed values in every profile. In-game button prompts depend on the game and Steam Input settings. Mapping a rear button in the app does not establish that Steam can detect it independently.

## F44 Driver-free game bridge

**Keep WinUHid for the MVP.** The [Steam Input, SDL3 and USB/IP study](research/steam-sdl.md) found no verified driver-free solution that meets all requirements. A portable executable must run as a standard user, use native Windows BLE, support Steam and XInput games, return rumble to the controller and recover after disconnection.

Revisit this decision when new evidence emerges for native Steam wireless support or a Windows virtual controller API.

- **[Steam Input](research/steam-sdl.md#can-steam-own-the-wireless-connection)**. Steam announced Windows USB support. The Pro 2 uses custom GATT services, so opening a BLE connection in the app alone does not give Steam access to input. After MVP acceptance, test wireless input and game rumble with Steam alone before investigating a shared connection.
- **[SDL3](research/steam-sdl.md#virtual-joystick-scope)**. A virtual joystick can receive rumble within the same SDL instance. The study found no cross-process interface for a separate Steam game. This approach is deferred.
- **[USB/IP bridges](research/steam-sdl.md#usbip-bridge)**. A bridge can present a BLE controller to Steam as a wired Pro 2. Known Windows implementations require additional drivers.
- **[InputInjector](research/input-injector.md)**. The initial study is complete. Defer a prototype until there is reliable evidence for both standard-user input injection and game rumble across processes.

## F57 Wake and reconnect with a regular button

**Proposed workflow.** Pair once using SYNC. For later connections, start a connection or retry in the app, then press a regular controller button to wake and reconnect without pressing SYNC again. The user initiates each attempt. F52 covers automatic Bluetooth reconnection.

Before adopting this workflow, verify the following.

1. Determine how the controller registers BLE hosts and retains pairing records.
2. Test which buttons wake the controller. Repeat reconnection after controller sleep and after restarting the app.
3. Check whether pairing or reconnecting to the PC affects the existing pairing with a Switch 2 console.
