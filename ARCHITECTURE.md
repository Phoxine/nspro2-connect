# NSPro2 Connect Architecture

## Overview

NSPro2 Connect presents one Nintendo Switch 2 Pro Controller to Windows 11 x64 games as a virtual Xbox controller. The physical controller communicates over Bluetooth Low Energy (BLE). The GUI and CLI share input and game feedback logic. GUI Game bridge also supports headphone playback by default.

```mermaid
flowchart LR
    UI[GUI or CLI] -->|Controls| Session[Gameplay session]
    Session -->|Starts| Input[Input bridge]
    Pad[Switch 2 Pro Controller] -->|BLE reports| Input
    Input -->|Physical state| GUI[GUI display]
    Input -->|Mapped states| Worker[Output worker]
    Worker --> Xbox[WinUHid Xbox controller]
    Worker --> Keys[Windows keyboard input]
    Xbox --> Game[Steam or game]
    Keys --> Game
    Game -->|Motor feedback| Xbox
    Xbox -->|Callback| Rumble[Rumble writer]
    Rumble -->|BLE| Pad
    Desktop[Windows audio output] -.-> Audio[Headphone playback]
    Audio -.->|BLE| Pad
```

The GUI also offers two modes that bypass gameplay output. **Input test** displays live controller data without loading the virtual controller SDK. **Simulation** runs locally without Bluetooth. Neither mode sends keyboard events or rumble.

## Code map

The Rust workspace separates portable logic from device access. Both the application and the Windows adapters depend on the core. The application also depends on the adapters.

| Crate | Responsibility |
| --- | --- |
| `nspro2-core` | Decode controller reports, map inputs and process audio without requiring Windows or hardware. |
| `nspro2-windows` | Provide Bluetooth transport, WinUHid integration, keyboard injection and Windows audio capture. |
| `nspro2-connect` | Run the GUI, CLI and diagnostic probes. Coordinate workers, configuration and session cleanup. |

Use these modules as starting points for a change.

| Area | Crate | Modules |
| --- | --- | --- |
| Nintendo packet formats and report fields | Core | `protocol` |
| Calibration, button mappings and output transitions | Core | `controller`, `bridge` |
| Audio buffering, conversion and encoding | Core | `audio` |
| Device discovery, notifications and writes | Windows | `bluetooth` |
| Virtual device, SDK callbacks and simulated keys | Windows | `virtual_gamepad`, `keyboard` |
| Desktop audio capture | Windows | `loopback` |
| Presentation, settings and live controls | Application | `gui`, `app::live` |
| Session coordination and teardown | Application | `app`, `app::cleanup` |
| Rumble scheduling and playback supervision | Application | `app::rumble`, `app::trial` |

See [development and validation](docs/development.md) for toolchain requirements, build configurations and automated checks.

## Data flow

### Controller input

A single BLE subscription supplies [input reports](docs/research/ble-protocol.md#report-0x09). The decoder extracts physical controls and status fields. The GUI samples the latest calibrated snapshot independently of gameplay output. Changing the Xbox layout leaves the physical display unchanged.

During gameplay the bridge maps controls to Xbox inputs, keyboard events or no output. A bounded queue preserves button, trigger and key transitions. The bridge can combine analog updates only when doing so preserves digital state and pending taps. Queue overflow ends the session to avoid continuing with inconsistent input.

The output worker applies a live mapping change after processing earlier frames. It submits the resulting state before acknowledging the change to the GUI. A held source whose target changed stays inactive until release. Other sources can keep a shared target pressed. The GUI saves confirmed mappings separately from the editor draft.

### Rumble feedback

The virtual controller callback publishes motor values to a mailbox owned by the current device. A separate writer converts feedback into [controller rumble commands](docs/research/ble-protocol.md#game-rumble) and serializes BLE writes. A stop request invalidates earlier feedback. If a write fails, input can continue with rumble disabled for that session.

### Headphone playback

In GUI Game bridge, the default `playback` feature captures Windows output through WASAPI loopback, converts and encodes the audio as Opus, and sends paced packets over BLE. Capture requires both a playback request and a current report that headphones are connected. Windows audio routing stays unchanged. CLI `connect` leaves playback off. The separate `coexist` trial requires `audio-probe`.

Unplugging headphones stops capture and transmission. [Playback recovery](docs/research/headphone-audio.md#playback-recovery) requires confirmed capture shutdown and fresh headphone status. A terminal audio failure can leave gameplay running when cleanup succeeds.

## Session lifecycle

The application owns one controller session at a time. Each GUI connection attempt has independent status and cancellation channels. The diagram shows the GUI lifecycle. Only the GUI registers for Windows suspend notifications.

```mermaid
stateDiagram-v2
    [*] --> Disconnected
    Disconnected --> Scanning : Connect or retry
    Scanning --> Connecting
    Connecting --> Initializing
    Initializing --> Ready
    Scanning --> Disconnecting : Cancel or fail
    Connecting --> Disconnecting : Cancel or fail
    Initializing --> Disconnecting : Cancel or fail
    Ready --> Disconnecting : Stop, suspend or lose input
    Disconnecting --> Disconnected : Cleanup complete
```

Each gameplay attempt verifies the [driver and SDK](docs/driver-setup.md) and acquires fresh SDK locks. The output worker starts before input notifications arrive. A disconnect event, closed stream or input timeout ends gameplay. A timeout alone cannot establish that the Bluetooth link is down.

Teardown invalidates the session, stops producers and releases simulated keys. The output worker attempts to return the virtual controller to neutral. The rumble writer shuts down before BLE unsubscribe. Disconnect and worker cleanup still run if unsubscribe fails.

A [manual retry](docs/testing.md#five-reconnects-in-one-process) starts a fresh session after cleanup. Unconfirmed worker termination, uncertain virtual device release or failed key release blocks retry. Late acknowledgements from a previous attempt cannot change the new session.

## Architectural boundaries

- **Protocol and mapping.** Keep Nintendo wire formats in the protocol layer. Test decoding and mapping with ordinary data, independent of drivers and GUI state.
- **Platform access.** Keep device I/O and SDK calls in adapters. GUI-specific Win32 calls belong in the application. Keep rendering, settings writes and blocking SDK calls off the input reader.
- **Output ownership.** The output worker owns the SDK library and virtual device. Keep callback state alive through device destruction. Never hold the keyboard or queue lock across an SDK call, so a stalled submission cannot prevent key release.
- **Deployment.** Normal startup never installs a driver, changes machine trust or requests elevation. The private `offline-bundle` feature isolates privileged maintenance from gameplay and serializes resource changes against active SDK readers.
