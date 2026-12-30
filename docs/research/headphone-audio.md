# Pro 2 headphone output over BLE

In GUI Game bridge, the default `playback` feature sends the Windows default output mix over Bluetooth to wired headphones plugged into the controller. It leaves the PC output active. For the GUI, see [gameplay headphone detection](#gameplay-headphone-detection) and [playback recovery](#playback-recovery). The `audio-probe` examples below are separate experiments with their own timing and subscriptions.

Windows short tests confirmed basic hot-plug playback and, in GuGu Pizza, simultaneous audio, input, rumble and manual reconnection. Long-session stability, end-to-end latency and automatic recovery after a BLE write deadline still need hardware verification.

## Evidence and limits

The [GATT inventory](https://github.com/ndeadly/switch2_controller_research/blob/a3306b473acff0d6844fb1e288883a3940df0baf/bluetooth_interface.md) associates extended headset reports with firmware 2.0.0 or newer. BetterJoy2 provides a candidate playback sequence. Its [protocol definitions](https://github.com/undecimer/BetterJoy2/blob/d601498cb2e3dd7350380bdfa413e40284e669ef/BetterJoy/Controller/Switch2/Ns2Protocol.cs), [transport](https://github.com/undecimer/BetterJoy2/blob/d601498cb2e3dd7350380bdfa413e40284e669ef/BetterJoy/Controller/Switch2/Switch2BleTransport.cs) and [streamer](https://github.com/undecimer/BetterJoy2/blob/d601498cb2e3dd7350380bdfa413e40284e669ef/BetterJoy/Controller/Switch2/Switch2AudioStreamer.cs) are the sources for the following wire and timing hypotheses.

| Characteristic under service `ab7de9be-89fe-49ad-828f-118f09df7fd0` | Proposed check |
| --- | --- |
| `ab7de9be-89fe-49ad-828f-118f09df7fd2` | On report 0x05, BetterJoy2 reads bit 4 of byte 7 after checking for at least eight bytes. Compare plug transitions with the physical jack. |
| `7492866c-ec3e-4619-8258-32755ffcc0f9` | Extended notification. Check for a 112-byte report, state at offset 13 and declared data length at 14 before reading further. Candidate states are 00 unplugged, 05/0D headphones and 07/0F headset (hex). Retain only state and timing. |
| `3dacbc7e-6955-40b5-8eaf-6f9809e8b380` | Write without response. The inventory leaves its function open. BetterJoy2 uses it for setup. |
| `cc483f51-9258-427d-a939-630c31f72b06` | Write without response for the two halves of each playback frame. |

The [current parser](../../crates/nspro2-core/src/protocol/mod.rs) expects report 0x09 on the UUID ending in `c0f8`. Keep the report layouts distinct. [Independent experiments](https://github.com/jony25/switch2-pro-controller-windows/blob/a0d619f812dbf055c6606805c8ef9b89af5902e7/docs/AUDIO_RESEARCH.md) decoded 100-byte mono microphone frames. Reusing that framing for output produced noise. Their control-bit hypothesis also differs from BetterJoy2's headers. Require a recognizable test signal.

## What other bridges established

- Switch2 Native Bridge v0.9.3 reports that firmware 2.1.4 stops normal notifications while the headset input subscription is active. Its [read-only probe](https://github.com/JeremyDeJong/switch2-native-bridge/blob/2d9ef53c4ec07bce7fcbc68e4f355b2105392c07/AudioProbe.cs) checks firmware with command 10/01, compares quiet and talking phases, and checks input recovery after unsubscribe. Its [test guide](https://github.com/JeremyDeJong/switch2-native-bridge/blob/2d9ef53c4ec07bce7fcbc68e4f355b2105392c07/docs/TESTING.md) separates controller noise from sound heard in headphones.
- The [output experiment](https://github.com/JeremyDeJong/switch2-native-bridge/blob/2d9ef53c4ec07bce7fcbc68e4f355b2105392c07/AudioLab.cs) starts with 50-byte blocks based on the incoming report. It varies the state, first byte, lengths and block count while keeping the headset input subscription off. It deliberately skips the command characteristic ending in `b380`. The [v0.9.3 correction](https://github.com/JeremyDeJong/switch2-native-bridge/tree/2d9ef53c4ec07bce7fcbc68e4f355b2105392c07#known-limits) attributes the odd-state response to controller noise and rumble. This leaves the two-step setup and 120-byte halves used by [BetterJoy2 Beta 2](https://github.com/undecimer/BetterJoy2/commit/28dcbf34b9c0ee45714bf8eea2a1afd0b73a704f) untested by that experiment.
- [BetterJoy2 Beta 3](https://github.com/undecimer/BetterJoy2/tree/d601498cb2e3dd7350380bdfa413e40284e669ef) reports Windows hardware verification of BLE headphone output. [Switch2Connect](https://github.com/TommyWabg/Switch2Connect/tree/39df8dbaad6bdb97dd1266384a79209a0543b798) lists wireless jack audio as unsupported. Its DualSense haptics use a separate path.

For the first playback trial, leave `c0f9` unsubscribed. Check jack detection on 0x05 separately from the 0x09 baseline. If extended state is needed, isolate that subscription in a short read-only trial, compare counters and cadence before, during and after it, and require normal controls to recover before continuing. Disconnect on failed recovery. Observe changes in button reports during playback independently. The reported interruption occurred during audio **input** discovery.

## Candidate playback experiment

1. Use the two BLE setup payloads identified by `BleAudioSetupOne` and `BleAudioSetupTwo` in the pinned protocol source. Send 18:03, wait 25 ms, send 17:02, then wait 10 ms. Abort on a failed write. Verify routing by listening because a local write completion alone gives no playback confirmation.
2. Prime with eight 20 ms idle frames (FC FF FE followed by zeros to 240 bytes). Feed 960 signed 16-bit samples per channel per frame at 48 kHz stereo. BetterJoy2 uses restricted low delay, fullband CELT, forced stereo, complexity 2 and 96 kbit/s CBR. Check for exactly 240 encoded bytes and TOC FC. [RFC 6716 §3.1](https://www.rfc-editor.org/rfc/rfc6716#section-3.1) gives configuration 31, stereo, one frame. Record any encoder mismatch before attempting playback.
3. Prefix the first 120 bytes with `00 04 78` and the remaining 120 with `00 02 78`. Target offsets 0 and 5 ms each 20 ms, as calculated by the streamer. Each characteristic value is **123 bytes** including its header. Check that one write fits the negotiated ATT payload (MTU at least 126). Stop the trial on partial failure, unplug, cancellation or disconnect. Cancel pending sends, discard buffered PCM and release capture and subscriptions. Verify silence and clean restart. A dedicated disable command remains unknown.

The frame arithmetic gives 100 writes/s and 12,300 value bytes/s before link overhead. At the measured connection intervals, that requires an average of 1.5 writes per 15 ms event or 6 per 60 ms event. Measure queue growth and actual write timing on Windows. The 66.3 Hz input measurement alone cannot predict sustained output throughput.

## Mac discovery and Windows handoff

On macOS 13.7.8 (22H730), BCM_4350 v134 c5628, the Rust probe connected and discovered both write-without-response channels and the extended notification characteristic. The reported MTU was 185. Separate 0x05 and 0x09 subscriptions yielded zero reports in their initial five-second windows. The extended subscription yielded zero reports over 30 seconds. Direct reads of all three characteristics failed. Controller firmware and the cause remain unknown. No routing or playback writes were attempted.

On Windows, repeat the baseline and jack check below. If 0x05 is silent, run `cargo run --locked --example ble_probe -- --headset-check` separately. This diagnostic attempts status reads on all three channels and subscribes to the extended report. It displays the candidate A and jack fields without storing audio. Unsubscribe and disconnect at the end, then repeat the baseline to check recovery.

## Gameplay headphone detection

The playback-enabled GUI build uses controller-to-host BLE notifications on gameplay report 0x09. It needs no separate 0x05 jack subscription. The game connection prepares command response notifications and the shared BLE write gate even when the checkbox is clear. Enabling playback requires fresh headphone status before capture or audio writes can begin.

The [protocol parser and fixtures](../../crates/nspro2-core/src/protocol/mod.rs) require the gameplay characteristic, a 15-byte header and all motion bytes declared at offset 14. At zero-based offset 13, use the low nibble. Values `0x5` and `0xD` indicate presence, `0x0` indicates absence and `0x4` is treated as absent while settling. On 2026-12-20 the tested headphones produced 50 reports with values from `0x15`/`0x1D` through `0x75`/`0x7D` in 500 ms during playback. Comparing the entire byte caused a false timeout. The meaning of the high nibble is unconfirmed. Other low-nibble values and truncated reports supply no jack update. The [battery probe](ble-protocol.md#battery-probe) and the independent jack check use separate subscriptions.

The monitor timestamps recognized reports on receipt. A report aged 500 ms or more cannot start or sustain playback, even if it remained unread during player light setup or capture shutdown. Unknown values do not refresh the deadline. A jack status timeout stops audio for the session while game input continues. A reconnect or mode change invalidates Connect, Disconnect and Audio actions from an earlier tray menu. Open and Exit remain available.

While waiting or playing, the monitor also remembers gaps of at least 500 ms between recognized reports. A burst of fresh reports cannot hide an expired interval. Manual Resume starts a new observation period. On cancellation the session retains any submitted BLE write through [bounded cleanup](../testing.md#integrated-headphone-playback).

## Playback recovery

The GUI [stream controller](../../crates/nspro2-connect/src/app/trial.rs) retries BLE write deadline misses and repeated audio scheduling overruns during the initial silent frames (priming) or active playback. It discards the interrupted frame, confirms cleanup and waits 1, 2, 4, 8, 16 and 32 seconds, followed by up to five 60-second waits and restart attempts. Both failures share the same retry sequence. If the last attempt also fails, audio enters the failed state. Game bridge shows an automatic-retry message during the wait and restart. The controller monitors jack reports while waiting and requires a fresh plugged report before opening a new stream. If the headphones are unplugged, playback waits for reinsertion.

Routing or format setup timeouts, transport errors and failed cleanup stop audio. A failed WASAPI stop also disables audio for the connection. If the capture worker cannot be confirmed to have exited, the game session can end to prevent overlapping capture. Manual Stop or disconnect cancels recovery. Manual Resume, a new connection or 60 seconds of uninterrupted playback resets the retry sequence.

The [recovery tests](../../crates/nspro2-connect/src/app/trial/recovery_tests.rs) exercise these transitions with simulated events. Use the [Windows playback checks](../testing.md#integrated-headphone-playback) to verify audible recovery and record downtime separately.

## Windows jack check

Record the Windows version, adapter and driver, firmware if available, and headphone type. With one Pro 2 advertising and the jack empty, run the baseline and reconnect for the second command.

```sh
cargo run --locked --example ble_probe -- --throughput
cargo run --locked --example ble_probe -- --audio-check
```

Wait for the initial report 0x05 flag. Insert and remove the plug three times over 30 seconds. Match each action to one transition, starting and ending at false. Check setup and output both report writable and the MTU supports a 123-byte value (at least 126). Repeat discovery after reconnect if either channel is missing or capacity is insufficient. The probe reports observations even if there are zero transitions. A successful exit alone cannot confirm jack detection. The extended input capability is listed for follow-up. The check subscribes only to 0x05 and sends no playback or LED commands.

The initial observation window lasts 30 seconds. The first false-to-true transition starts a fresh 30-second window for the three cycles.

## Windows listening trial

Use one advertising Pro 2, the offline build prerequisites below and wired headphones plugged into the controller. Keep them off your ears until you have ruled out loud transients. Start a fresh connection for each run.

```sh
cargo run --locked --features audio-probe --example audio_probe -- --play
```

The Windows x64 probe requests throughput optimization. Use `--play-default` to compare the default link. It subscribes to the command response before 0x05, checks the initial jack flag and sends the two setup commands and eight idle frames described above. It requests 1 ms timer resolution during transmission. Each of three rounds has four one-second segments of silence, left 500 Hz, silence and right 500 Hz. Peak input is fixed at 1024 PCM units. No microphone subscription, game capture, endpoint change or extra audio driver is involved.

Ctrl+C, a disconnect, an unplug report, a malformed jack report, a failed write or a missed deadline stops transmission. After the initial report, a 500 ms notification gap also stops the trial. Only if notifications stall and the listener confirms the plug is in place, `--play-confirmed` allows the same bounded trial without the gap check. It still requires an initial plugged report and stops on any observed removal. Removal during a notification outage can go undetected. The probe attempts unsubscribe and disconnect on exit. A submitted write cannot be recalled. Check the reported write counts and timings separately from audible output, distortion, controller noise, vibration and clean stop. Reconnect to repeat and run the 0x09 baseline again.

## Windows desktop playback trial

Run the desktop loopback example with a plugged headset and one advertising Pro 2. The arguments are whole seconds (1–300) and fixed linear PCM gain in percent (1–20). Start with headphones off your ears.

```sh
cargo run --locked --features audio-probe --example audio_probe -- --loopback 120 3
```

This streams **all sound on the default console render endpoint**, including notifications. Close unrelated audio sources first. The original speakers can remain audible. The probe neither changes the default endpoint nor saves PCM or Opus to disk. It opens no microphone. Restart after changing the output device. It shares the jack watchdog, cancellation and cleanup of `--play`.

The [WASAPI adapter](../../crates/nspro2-windows/src/loopback.rs) requests shared loopback with conversion to 48 kHz stereo signed 16-bit PCM. It drains packets on the playback thread into a bounded 40 ms queue. A discontinuity resets the queue. Short reads insert a silent frame. The probe reports counts of active frames per side, silence fills, discarded sample pairs and WASAPI discontinuity flags. A pause can leave no packets to read. Neither a silence fill nor a discontinuity flag alone proves audible breakup.

Use a stereo test video, pause and resume it, change the player volume and switch videos during the trial. Check perceived sync separately from the BLE write timings. Stop with Ctrl+C or unplug and reconnect for a fresh trial.

To test automatic recovery on the same connection, run `cargo run --locked --features audio-probe --example audio_probe -- --loopback-replug 60 3`. Start plugged in. Remove the plug for three seconds, then reinsert it without pairing again. Repeat three times. This mode stops capture and transmission on removal but keeps both BLE subscriptions. Three consecutive plugged reports start fresh WASAPI capture, Opus encoding, setup and priming. Pauses count toward the fixed session duration. A disconnect or notification timeout still ends the trial.

## Windows coexistence trial

On Windows 11 x64, follow the [gameplay prerequisites](../testing.md#gameplay-check) for the reviewed WinUHid driver and DLLs. Run the CLI, Steam and *Hollow Knight: Silksong* without elevation. Build with CMake and a C compiler available. Substitute your reviewed absolute DLL path.

1. Build once with `audio-probe` and use the same executable for both runs. The CLI `connect` command leaves playback off even when the build includes it. Record input cadence and rumble starts and stops during a repeatable encounter. Exit the process before the second run.

   ```powershell
   cargo build --locked --release --features audio-probe
   .\target\release\nspro2-connect.exe connect --reviewed-dll "C:\Reviewed\WinUHidDevs.dll"
   ```

2. Plug in headphones, keep them off your ears initially and close unrelated sound sources. The `coexist` trial streams **all default output audio** and speakers may remain audible.

   ```powershell
   .\target\release\nspro2-connect.exe coexist --reviewed-dll "C:\Reviewed\WinUHidDevs.dll" 120 2
   ```

3. The two numbers set duration (1–300 seconds) and fixed gain (1–20 percent). The default layout follows Xbox button positions. Append `--layout name` to match the printed A, B, X and Y labels instead. Center both sticks for calibration. Repeat the encounter with default mappings and game rumble. Check movement, rapid taps, physical vibration and prompt stops while listening for gaps, distortion and lag.
4. Let the trial expire. In separate runs, disconnect the controller or press Ctrl+C. Check that playback and vibration stop, held controls release and the virtual pad disappears. A timeout or playback failure ends the session. Start a fresh process for each run.

Keep the headphones plugged in throughout the trial. The prototype requires a positive report 0x05 before subscribing to gameplay report 0x09. During the initial Windows test, periodic 0x05 reports stopped while 0x09 continued. Any observed removal or malformed jack report ends playback, but removal can go undetected. The trial requires valid gameplay input before playback and ends after a 500 ms input gap. Use Ctrl+C to stop before unplugging.

Record host and controller versions, adapter and driver, duration, gain, input intervals, queue statistics, rumble writes, audio write timing, silence fills, dropped samples and cleanup warnings alongside physical observations. Local write delays cannot establish end-to-end latency.

## Validation order

- **Jack detection.** Run the [jack check](#windows-jack-check) and record transport capabilities and plug transitions before testing setup.
- **Encoding and listening.** First test the Rust [opus 0.4.0 encoder](https://docs.rs/opus/0.4.0/opus/struct.Encoder.html) offline with LowDelay, fixed bitrate and VBR off. Round-trip silence and alternating left/right tones. Check frame size, TOC, reassembly and rejection of truncated frames. Then play short low-level alternating tones with headphones off the ears initially. Record channel order, gaps, stop and restart. Compare default and high-throughput connections.
- **Game audio and rumble.** After recognizable playback, capture a named game's default render mix with WASAPI loopback, convert to the tested PCM format and vary software gain. Check local speaker duplication before deciding on an independent endpoint. Compare input cadence with audio off/on, add rumble and its stop command, and log duration, queue depth, underruns, write failures and measured audio delay. Bound queued audio and prioritize stop commands. Restore the original output on exit.

## Offline results

On macOS with Rust 1.100.1 and CMake 4.3.2, run from the repository root with C build tools installed.

```sh
cargo test --locked -p nspro2-core --features audio-probe
cargo test --locked --features audio-probe --example audio_probe
cargo run --locked --features audio-probe --example audio_probe
```

The [probe](../../crates/nspro2-connect/examples/audio_probe.rs) generated four one-second segments from a 500 Hz tone at a peak of 1024 PCM units. It applied mute, left only, right only and right at 50% linear gain. All 200 frames had TOC FC and 240 bytes. Reassembling 400 candidate values preserved every byte. Decoding returned 960 samples per channel per frame. After two settling frames, active channel energy exceeded the opposite channel by over 10×. The last segment's RMS relative to the preceding right-channel tone was 0.500 (accepted range 0.45–0.55). This measures digital gain before the headphone amplifier. Eight idle frames decoded to silence within one PCM unit. [Framing tests](../../crates/nspro2-core/src/protocol/audio.rs) rejected short, oversized and wrong-TOC input.

The [virtual timeline](../../crates/nspro2-core/src/audio/trial.rs) scheduled 418 writes with zero simulated service time. Setup started at 0 and 25 ms, priming at 35 ms and content at 195 ms. The final half was due at 4180 ms. A first write taking at least 5 ms postpones the second by 5 ms after completion. The experiment aborts at the next frame boundary on overrun, a local trial policy. Tests inject small MTU, failed writes at each position, slow writes and termination between halves. A new run starts at setup. These are synchronous sink simulations. In-flight cancellation, real scheduling jitter, sustained BLE throughput, physical volume and jack output still require hardware.

## Streaming stress experiment

Run `cargo run --locked --features audio-probe --example audio_probe -- --stress` on a host with the same build tools as the offline probe. The [capture buffer](../../crates/nspro2-core/src/audio/buffer.rs) accepts stereo i16 pairs in arbitrary batches. It passes 48 kHz through and linearly interpolates 44.1 kHz with integer phase carried across calls. Playback consumes 960 pairs at a time. A 40 ms cap drops the oldest pairs on overflow. A short read retains partial samples and substitutes one idle packet for that tick.

The [stress trial](../../crates/nspro2-core/src/audio/stress.rs) feeds a generated 500 Hz tone in chunks of up to 127 pairs. Every second it defers one 20 ms batch until the following tick. Each audio write occupies 2 ms of virtual time. A feedback update occupies another 1 ms. A stop arrives 1 ms into an audio write, clears pending intensity and takes the next slot. No physical feedback packet is generated.

| macOS run, 600 simulated seconds per rate | 44.1 kHz | 48 kHz |
| --- | ---: | ---: |
| Audio writes including priming | 60,016 | 60,016 |
| Idle substitutions after priming | 1 | 1 |
| Dropped stereo pairs | 0 | 0 |
| Stop requests served | 600 | 600 |
| Maximum simulated wait to start a stop | 1 ms | 1 ms |

The first stalled tick created a 20 ms reserve that covered subsequent identical stalls. One frame remained queued at the end. The wait depends on the chosen service times and arrival phase. Real capture jitter, clock drift, resampling quality, driver queuing and stop latency require separate measurements.

## Adoption status

Bridge repositories were read as protocol references only. BetterJoy2's [root license](https://github.com/undecimer/BetterJoy2/blob/d601498cb2e3dd7350380bdfa413e40284e669ef/LICENSE) is MIT. GitHub reported the commit signature as unverified. Its [project file](https://github.com/undecimer/BetterJoy2/blob/d601498cb2e3dd7350380bdfa413e40284e669ef/BetterJoy/BetterJoy.csproj) references Concentus 2.2.3 and NAudio.Wasapi 2.2.1.

Both `playback` and `audio-probe` use crates.io opus 0.4.0 (MIT or Apache-2.0) and opusic-sys 0.7.9 (BSD-3-Clause). The local Windows Release build statically links bundled [libopus 1.6.1](https://opus-codec.org/). Include the native COPYING file and binding and wrapper notices in the release review. Versions and checksums are in [Cargo.lock](../../Cargo.lock).

### Historical dependency review

The 2026-12-17 probe review covered wrapper entry points, the CMake build and generated signal tests. OSV returned no matches for 98 registry packages and the additional OSS-Fuzz opus 1.6.1 query at that time. These results apply only to that snapshot. Repeat the [security review](../security.md#third-party-security-verification) for the full playback release.
