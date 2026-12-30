# Switch 2 Pro Controller BLE input

Windows tests covered discovery, notifications and the player light. The [decoder](../../crates/nspro2-core/src/protocol/mod.rs) uses the [BLE interface](https://github.com/ndeadly/switch2_controller_research/blob/a3306b473acff0d6844fb1e288883a3940df0baf/bluetooth_interface.md) and [report layout](https://github.com/ndeadly/switch2_controller_research/blob/a3306b473acff0d6844fb1e288883a3940df0baf/hid_reports.md) as references. The reviewed samples confirm only a subset of the fields.

## Discovery and subscription

1. Scan for one advertiser with company ID `0x0553` and manufacturer payload prefix `01 00 03 7e 05 69 20` after the ID. Stop scanning before connecting. If multiple matches appear together, isolate one controller.
2. Connect, discover services and locate the notification characteristic under service `ab7de9be-89fe-49ad-828f-118f09df7fd0`. Open the notification stream before subscribing to report `0x09`. The Windows probe received input without an initialization write.
3. Route notifications by characteristic UUID. On session exit invalidate pending input, release virtual controls, unsubscribe and disconnect. Start a fresh subscription on retry.

| Characteristic | Direction | Purpose |
| --- | --- | --- |
| `7492866c-ec3e-4619-8258-32755ffcc0f8` | Controller → host | Report `0x09` gameplay notifications |
| `649d4ac9-8eb7-4e6c-af44-1ea54fe5f005` | Host → controller | Basic command, write without response |
| `c765a961-d9d8-4d36-a20a-5315b111836a` | Controller → host | Command response notifications |

After each input subscription the GUI attempts one 16-byte `PLAYER_ONE` write on the basic command channel while consuming input. It allows one second for submission and continues on failure. `ble_probe --led` checks the ACK. The playback build also subscribes to command responses in GUI game mode even when headphone audio is unchecked, so users can enable playback without reconnecting. In the successful trial the probe subscribed to responses before sending the 16-byte `PLAYER_ONE` command once. The response began with `09 01 01 07`, byte 5 was `78` in hex, and the first player light stayed on. See [headphone research](headphone-audio.md) for the separate report `0x05` and extended input paths.

## Battery probe

For the baseline, run `cargo run --locked --example ble_probe -- --battery-check` with one advertising Pro 2 and USB unplugged. The [probe](../../crates/nspro2-windows/src/bluetooth/probe/battery_probe.rs) checks for Battery Service `180F` and Battery Level `2A19` under that service. When supported, it reads before and after observation and listens for notifications during report 09. Only a single byte in 0–100 qualifies as a native percentage. Check the printed discovery and read results even on successful exit.

The probe uses separate controller-to-host subscriptions under the Nintendo service. Earlier [Windows audio trials](headphone-audio.md) saw 05 stop while 09 continued. No controller commands are sent. Offsets exclude the report ID per the [report layout](https://github.com/ndeadly/switch2_controller_research/blob/a3306b473acff0d6844fb1e288883a3940df0baf/hid_reports.md).

1. Observe report 05 (`ab7de9be-89fe-49ad-828f-118f09df7fd2`) for eight seconds, then unsubscribe. Require both bytes at offsets 31–32. The first Windows sample was 63 bytes with `36 0e` at those offsets, consistent with 3638 mV little-endian. Keep the range for comparison only.
2. Observe report 09 for 100 seconds. After normal header and motion length checks, log byte 1 on first sample, changes and periodic snapshots. Bit 0 indicates external power and bit 1 charging. Bits 2–5 give a candidate tier (0–9, otherwise unknown). Preserve reserved bits 6–7 in the raw byte only. Times are relative to subscription completion for each phase.
3. Check the idle value, press buttons and move both sticks, then attach a standalone USB charger. Wait for the charging light and note both flags. Unplug, observe recovery, let the probe disconnect and rerun on battery. Compare first samples across sessions. Axis jitter alone cannot confirm a button press.

For a full-charge check, start with the charging light off and the charger attached. Keep it attached for at least 20 seconds of 09, then unplug and repeat the probe on battery. Record physical cable and light observations separately. On December 21, 2026, two plugged-in runs showed `0x21` changing to `0x20` before any unplug. One started at `0x23` with the light on. Bit 0 therefore cannot reliably detect cable removal. The battery-only reconnect stayed at `0x20`. All three runs reported tier 8 and exposed no standard Battery Service through Windows discovery.

See the [parser and synthetic tests](../../crates/nspro2-core/src/protocol/battery.rs). Neither tier nor voltage establishes a percentage.

## Game rumble

After subscribing to report 09, use `cc483f51-9258-427d-a939-630c31f72b05` under the same service with Write Without Response and ATT MTU ≥ 36. No extra initialization was needed on the Windows test system. Missing capabilities disable feedback for this session. Never fall back to the player light or audio channel.

The [encoder](../../crates/nspro2-core/src/protocol/rumble.rs) builds 33 bytes. A zero byte precedes two 16-byte actuator blocks in inferred left/right order. Each starts with `0x50 | (sequence & 15)` followed by three identical little-endian 40-bit frames. Increment the shared sequence once per write. Each frame contains four consecutive 10-bit fields from the low end, `0xe1`, amplitude, `0x1e1`, amplitude. Use four times the larger of the side's main and trigger motor percentages (0–100). This scaling is a local choice. Individual actuator order and perceived linearity remain unverified.

Wait 15 ms between writes while active. Stop retains both frequencies with zero amplitudes for three packets, then idles. A failed write or 250 ms timeout ends forwarding and triggers three best-effort stops. Successful submissions alone do not establish that the controller vibrated or stopped.

Protocol references reviewed as data only include [Switch2Connect](https://github.com/TommyWabg/Switch2Connect/blob/39df8dbaad6bdb97dd1266384a79209a0543b798/src/controller.py#L4123-L4159), [BetterJoy2 frames](https://github.com/undecimer/BetterJoy2/blob/d601498cb2e3dd7350380bdfa413e40284e669ef/BetterJoy/Controller/Switch2/Ns2Protocol.cs#L169-L219) and [timing](https://github.com/undecimer/BetterJoy2/blob/d601498cb2e3dd7350380bdfa413e40284e669ef/BetterJoy/Controller/Switch2/Switch2BleTransport.cs#L224-L255). [HdRumble](https://github.com/jony25/switch2-pro-controller-windows/blob/a0d619f812dbf055c6606805c8ef9b89af5902e7/src/Switch2ProManager/Protocol/HdRumble.cs#L19-L42) corroborates the block structure with different frequencies. Reviewed file blobs matched their pinned Git trees. No upstream program was executed, source imported or dependency added.

## Report 0x09

Offsets start at zero in the characteristic value. Byte 0 can vary. The decoder requires at least 15 bytes and all motion bytes declared by byte 14. Button and stick mapping ignores motion, bytes 0–1 and bytes 11–13.

| Offset | Interpretation used by the bridge |
| --- | --- |
| 1 | Bit 0 flags external power and bit 1 flags charging. Bits 2–5 encode the battery tier (0–9, otherwise unknown). Bits 6–7 are reserved. See [battery probe](#battery-probe) for limits on inferring cable state and charge percentage. |
| 2 | Bits 0–7 in order B, A, Y, X, R, ZR, Plus, R3 |
| 3 | Bits 0–7 in order Down, Right, Left, Up, L, ZL, Minus, L3 |
| 4 | Home `01`, Capture `02`, GR `04`, GL `08`, C `10` (hex masks). Ignore bits 5–7. |
| 5–7 | Left stick X and Y |
| 8–10 | Right stick X and Y |
| 13 | [Headphone status](headphone-audio.md#gameplay-headphone-detection) for GUI playback |
| 14 | Number of motion bytes beginning at offset 15 |

For each three-byte stick group `a b c`, decode unsigned 12-bit values as `X = a | ((b & 15) << 8)` and `Y = (b >> 4) | (c << 4)`. The [mapper](../../crates/nspro2-core/src/controller.rs) uses positive Y for up. It maps Nintendo A/B/X/Y by position to Xbox B/A/Y/X, L/R to LB/RB, Plus/Minus to Start/Back and ZL/ZR to LT/RT (0 or 255). Opposing D-pad directions cancel on each axis.

## Reproduction and limits

On 2026-12-17 the Windows Release probe with `--throughput` received 1,995 valid notifications at 66.5 Hz (mean 15.04 ms). The operator pressed Home, Capture, GL, GR and C separately in that order. Each press changed only the corresponding bit among the three button bytes and each release restored zero. The [reviewed excerpt](../../crates/nspro2-core/tests/fixtures/pro2-extra.txt) retains only offsets 2–4. Repeat the sequence after subscription with all other controls released. The decoder exposes all five inputs. Only Capture has a default action. Verify the [output mappings](../testing.md#mapping-and-recovery-checks) separately.

- Run `cargo test --locked -p nspro2-core --test gameplay`. The [integration tests](../../crates/nspro2-core/tests/gameplay.rs) place [reviewed control excerpts](../../crates/nspro2-core/tests/fixtures/pro2-controls.txt) into synthetic reports. The A exercise changed byte 2 from `02` to `00`. Separate movements changed the left and right stick groups. Synthetic cases exercise truncated motion, unrelated UUIDs and disconnect with held inputs.
- On Windows x64 run `cargo run --locked --example ble_probe` with one advertising controller. Press and release A, then move each stick separately within 30 seconds. Repeat with `-- --throughput` to compare. One Windows comparison measured mean host notification intervals of 58.04 ms (default) and 15.08 ms (throughput preference). These intervals exclude game rendering and display latency.
- The excerpts cannot establish every button bit, full stick travel or the direction observed by XInput. Check each control, especially right-stick Y, against a named game and record disconnect, recovery and host timings in the test log.
