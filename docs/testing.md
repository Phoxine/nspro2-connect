# Testing on Windows

Run [automated checks](development.md#cargo-checks) first. Record automated results, Windows builds, and physical observations separately. Keep [test evidence](security.md#local-evidence) private until reviewed.

- Start with the [GUI input test](#gui-input-check) for BLE and controller input.
- Prepare the [driver and SDK](driver-setup.md) before testing [gameplay](#gui-gameplay-check), [mapping](#gui-mapping-check), or [reconnection](#five-reconnects-in-one-process).
- Use the [default playback build](#integrated-headphone-playback) for headphone tests and [resource measurements](#resource-baseline-and-regression-checks) for endurance checks.

## Core coverage

The [coverage workflow](../.github/workflows/coverage.yml) runs default-feature Core tests on Ubuntu 24.04 for PRs to `main`. The job summary gives line coverage for the tested revision. Download the `core-coverage` artifact within seven days to inspect individual lines in `core.lcov`. Compare runs with the same compiler and feature set. The report includes test code and excludes Windows adapters and optional playback. There is no minimum percentage.

To reproduce on Linux with the pinned toolchain, install `llvm-tools-preview` with rustup and `cargo-llvm-cov` 0.9.4, then run `cargo llvm-cov --locked -p nspro2-core --lcov --output-path core.lcov`. Generate a summary from the same run with `cargo llvm-cov report --locked -p nspro2-core --json --summary-only --output-path summary.json`.

## Third-party notices

[Prepare the offline notice cache](development.md#prepare-offline-third-party-notices). Run the shared Cargo checks and build all three public Windows x64 configurations. Automated GUI tests cover word wrapping, long URLs and CJK, preserved indentation and blank lines, independent tab positions, and simulated 100%, 125%, 150% and 200% scale. The Release Build PR job verifies that the default release EXE embeds every byte of the reviewed notice.

1. Build a local standard candidate using the [release procedure](release.md). With network access unavailable, open **Settings → Third-party notices** and verify the project, dependency and Rust standard library tabs against the attached notice.
2. Start at 740 × 560 logical points. Scroll partway through a wrapped passage and note the text at the top. Widen the window and return to the minimum. Verify the passage stays in view and the page only scrolls vertically. Scroll to the last line and repeat the resize to verify the view stays at the end.
3. Repeat in both themes. Switch notice tabs and verify each retains its reading position. Open the other Settings pages and return to the notices. On a display where the scales are available, repeat at 100%, 125%, 150% and 200% Windows DPI. Record observed DPI, dimensions and real Windows results separately from simulated scale tests.
4. In the private candidate, repeat the same viewer check with its bundled notice when the reviewed bundle inputs are available.

For cache acceptance, use a disposable worktree. Build twice with `cargo build --locked --offline -v` and confirm the second run reports the application as fresh and the cache timestamp is unchanged. Repeat with a different `CARGO_TARGET_DIR`. Check that a different explicit notice takes priority and that a missing or blank override fails. With the override unset, try removing and corrupting the local cache, then switching to a revision with different notice inputs. In each case the default build should still start and show the preparation command and license link. Restore the cache by rerunning preparation on the intended revision.

## Windows verification

Use a Windows 11 x64 machine with a working Bluetooth adapter and a Switch 2 Pro Controller. Gameplay checks also require a Steam game that supports controller input and rumble.

### GUI input check

1. On a host without WinUHid or SDK files, run `cargo run --locked`. Verify idle startup in gameplay mode. Select simulation (模擬模式) to check pointer and keyboard input, then select input testing (輸入測試) for the remaining steps.
2. Test cancellation during scanning and connection. Advertise one controller, connect and center both sticks for one second. Check that only the first player LED stays on after connection and again after reconnecting. Verify that mouse and keyboard simulation cannot change the live readings.
3. Check press and release on ABXY under both layouts, D-pad diagonals, L/R, L3/R3, +/−, Home, Capture, GL/GR and C. Confirm physical positions and prompt visual response. Check both sticks for center, direction and full cardinal travel (−32768 to 32767), and ZL/ZR for 0 and 255. Check that no virtual device, keystroke, screenshot or rumble is produced.
4. Disconnect manually and then repeat with link loss while holding inputs. Confirm cleared readings, a reason on failure and a fresh neutral session on manual retry. Close while connected and verify another launch can reconnect. Record the GUI results separately from CLI gameplay.

### GUI gameplay check

Run `sh scripts/check.sh` and `cargo build --locked --release`. Record automation and Windows builds separately from hardware results.

1. Follow [gameplay prerequisites](#gameplay-check) below. Run `target\release\nspro2-connect.exe` without arguments. Use standard privileges for the app, Steam and games. Enable Steam Overlay with F12 and check the physical shortcut.
2. In 遊戲轉接, check missing and invalid paths fail before scanning. Open **Settings → Driver setup** and browse to the reviewed `WinUHidDevs.dll`. Restart and check that the path is restored. Clear it and restart to check that it stays empty. Cancel during setup and confirm retry waits for cleanup. Connect with sticks centered. Check physical, virtual and rumble indicators. Mode and path should stay locked while mappings remain editable.
3. For each of **Kingdom Come: Deliverance II** and **Hollow Knight: Silksong**, test Steam running before connection and Steam launched after virtual Xbox creation. Start each run with Steam fully exited. Check single input delivery, both sticks and both ABXY layouts across manual reconnects. Confirm one screenshot per short press or hold in KCD II and rumble start, stop and recovery after link loss in Silksong.
4. Disconnect while holding controls, reconnect and close while connected. Check for stuck keys, lingering devices or rumble. Record any Steam or game restart needed for detection or recovery. Confirm path and layout survive reconnect. Restart and check that the saved layout returns and the path is empty.

### GUI mapping check

Record mapping results separately from previous gameplay checks. Use the same Windows Release build and standard privileges as above.

1. In both 模擬模式 and 輸入測試, edit several categories. Check cancel, single-key restore, reset confirmation and each choice when returning with edits. Verify only applied mappings appear on the test page and neither mode creates a virtual pad, sends keys or starts rumble.
2. During gameplay, switch Nintendo A/B/X/Y from Xbox B/A/Y/X to A/B/X/Y. Override one face button, change layout and confirm the override wins. Apply GL → Xbox A, GR → Xbox B and C → Space together. In Kingdom Come: Deliverance II verify confirm, back and jump without reconnecting or restarting the game.
3. Record the Steam shortcut, set it to F10 and verify physical F10 first. Select the Capture screenshot shortcut F10. Expect one screenshot per press including a three-second hold. Restore the Steam shortcut afterward.
4. Reconnect manually and verify all applied settings persist. Map GL and GR to Space, hold both, then change only GL to Xbox A. Space should remain down until GR releases. GL must wait for a fresh press. Hold an overridden face button and deflect a stick while restoring defaults. Check the old output releases only on Apply, the stick stays responsive and the new binding waits for release and repress. Check game rumble across Apply in Hollow Knight: Silksong.
5. Check Apply stays disabled without edits, during setup, pending submission and cleanup. Interrupt a pending update by disconnecting. If unconfirmed, expect a visible failure and preserved draft. Verify no stale outputs or delayed changes on retry. Restart and confirm the last successfully saved mapping.

### GUI layout and language checks

Complete the [mapping check](#gui-mapping-check) first. For each stage run `sh scripts/check.sh` and `cargo build --locked --release`. Record automated, Windows build and manual results separately.

1. At 100%, 125% and 150% display scaling, check the default and minimum window sizes. Verify centered controls, readable controller labels, aligned mapping columns and reachable footer actions. Hover over a long DLL path to verify the full value. Try pointer and keyboard simulation and both confirmation dialogs. Check for overlap and clipping.
2. Search for F10 under Capture. Distinguish the keyboard and screenshot actions. Check the default, disabled and Xbox groups with the filter cleared. With position layout, explicitly set A to Xbox B. Check the override marker and switch to name layout. Expect Xbox B until single-key restore returns A to Xbox A.
3. Repeat the layout checks in Traditional Chinese, Simplified Chinese, Japanese, Korean and English. Check menus, hints, errors and dialogs for missing glyphs, garbled text or truncation. Try an invalid DLL path and verify both localized guidance and the original diagnostic. On a host without Chinese fonts check English startup.
4. Check startup against the Windows display language. Click the gear, select a language, return to the system language and restart after another manual change. Expect the last manual selection. During gameplay, change language with an unapplied edit. Check the connection stays up, the draft remains editable and the old mapping stays active until Apply. Repeat the gameplay mapping, screenshot and rumble checks.

### GUI settings and recovery check

Use a disposable Windows profile or back up the entire `%LOCALAPPDATA%\NSPro2 Connect\` directory with the GUI closed. Restore the original files after testing.

1. Start without a settings file. Verify the system language, position layout, default Capture tap and empty DLL field. In simulation, apply name layout, a face override, a disabled source and a Capture tap. Edit another key without applying, switch languages and restart. Expect the new language, confirmed mappings and gameplay mode. Check that the draft did not persist.
2. Make two distinct successful saves. With the GUI closed, truncate a test copy of `settings.toml` in place. Restart and restore the previous settings from `settings.bak`. Repeat with an unsupported version and choose defaults. Verify that both original files were preserved byte for byte. Try a missing or corrupt backup and check that recovery remains available.
3. Make the test settings file read-only, then apply a mapping. Verify a localized save error, unchanged file and working runtime mapping. Clear the attribute and retry. Confirm persistence after restart. Repeat error checks in all five languages. Inspect the logs for timestamps and categories only. Check rotation at 5,000,000 bytes and at most three archived logs.
4. With Steam and the game running without elevation, interrupt Apply before acknowledgement. On failure, confirm the previous mapping survives reconnect and the draft can be reapplied. Restart after a successful retry. Repeat the [gameplay](#gui-gameplay-check) and [mapping](#gui-mapping-check) checks for KCD II screenshots and Silksong rumble, including manual reconnect and exit cleanup.

### GUI rumble check

Use the [GUI gameplay setup](#gui-gameplay-check) with Hollow Knight: Silksong and an isolated settings directory in a disposable profile. Start once with no file and once with a valid older file missing `rumble_enabled`. Compare saved language and mappings before and after toggling. Check both controls are disabled in simulation and input testing.

Have the operator confirm physical start, duration and stop separately from UI and file observations. Record the build, Windows version, Bluetooth adapter, driver, controller firmware if known, game and Steam setup. Keep forced failures in an isolated test build and label their evidence separately.

### GUI suspend check

Run `cargo test --locked power` first. The Windows test registers a listener and invokes its callback locally. Worker tests simulate cancellation without sleeping the host.

Save work and verify a normal sleep and wake with the game and GUI closed. Stop if the baseline stalls. Next, keep the game closed and test a connected GUI with headphone playback disabled. Only after a successful wake and manual reconnect, repeat with playback active. Check Windows sleep and wake events, the GUI's `Suspend` entry, released virtual device and stopped audio and rumble. Verify manual reconnect restores input, mapping, rumble and playback. The log records GUI observation and cannot confirm device teardown on its own. Stop on any stall and preserve the event timeline.

For playback, note the checkbox and gain before sleep. Check that a new `SuspendBleDeadline` entry leaves both intact without displaying an audio error or restoring a hidden window. A cycle without a deadline verifies ordinary cleanup only. Check that regular playback failures still produce `AudioFailure` and require re-enabling audio.

### GUI tray check

Launch the GUI twice in the same Windows login session. Repeat with the original window minimized and closed to the tray. Verify that each later launch exits after requesting restoration, leaving the original PID, settings and connection intact. Check that `nspro2-connect.exe --version` still works independently. After Exit, verify a new GUI can start.

Build with `cargo build --locked --release`. For `x86_64-pc-windows-msvc`, the Windows SDK resource compiler (`rc.exe`) embeds icons from [resources/icons](../resources/icons/). If detection fails, set `RC` to the full path of the SDK resource compiler. Check the resulting `target/release/nspro2-connect.exe`. Use an isolated settings directory and the [reviewed SDK](#gameplay-check). Start with an older file missing `close_to_tray`. Check the default close action before enabling the preference. Use the tray Exit command to end the process before inspecting saved settings.

Notify the operator before entering Hollow Knight: Silksong. Record physical feedback separately from UI state, key state and XInput observations. Use a disposable desktop session for Explorer restart testing. In an isolated test build, force notification icon creation and re-registration failures separately. Verify the main window remains accessible and can exit in each case. Keep these fault results separate from release observations.

### Resource baseline and regression checks

Keep a Windows 11 x64 Release build from before the module changes. Record its revision, feature flags, hardware, power plan, display settings, Bluetooth and driver versions, Steam settings and game scene. Archive both builds, lockfiles, hashes, raw measurements and open anomalies. Use matched conditions for formal testing before release. Run the app and the [resource monitor](../scripts/measure-resources.ps1) as the same standard user. Review the script and use a shell that permits local scripts. Keep execution policy unchanged. Select the exact PID from the first command and replace 1234 below.

```powershell
Get-Process -Name nspro2-connect | Select-Object Id, StartTime
.\scripts\measure-resources.ps1 -ProcessId 1234 -Scenario disconnected
.\scripts\measure-resources.ps1 -ProcessId 1234 -Scenario audio-on-play -Rounds 1 -DurationSeconds 3600
```

The first measurement runs three rounds, each with 60 seconds of warmup and 300 seconds of sampling at 1 Hz. Repeat with distinct scenario labels for connected idle, foreground input testing, minimized, tray, restored and gameplay with rumble off and on. Add repeated hide and restore cycles and [five reconnects](#five-reconnects-in-one-process). Note event times, resource recovery after each cycle, released keys and virtual devices, and final process exit. Use a separate CPU and graphics trace to investigate polling, timer wakes and redraws during idle and tray operation. Keep trace overhead out of comparison runs.

Each invocation writes timestamped raw and summary CSVs under ignored `local/`. CPU is the change in process CPU time divided by elapsed time and logical processor count, as a percentage. GPU is the busiest matching engine from Windows CIM. Check UTC timestamps, elapsed time and sample counts for gaps after slow counter queries or sleep. Missing optional counters are `NA`. Early target exit aborts the run and leaves partial raw data. Each five-minute window reports valid count, mean, nearest-rank P95, peak and last minus first sample. A missing endpoint makes the delta unavailable. Check working set, private bytes, handles, threads, GDI and USER counts for sustained growth across windows.

Record limits and reasons by scenario from the three baseline rounds, including run-to-run variation and acceptable growth after recovery. Leave missing evidence pending. Use `-Rounds 1` for foreground input and CLI rumble on and off. Compare the default CLI run with both the CLI and rumble-on limits when the game triggers rumble. Count it once. A single round cannot establish run-to-run variation. Investigate exceeded limits and retest. For each revision run these checks and record automated results, Windows x64 builds and hardware results separately.

```sh
sh scripts/check.sh
cargo build --locked --release
cargo build --locked --release --features audio-probe
```

For a full hardware regression, follow the GUI, CLI and probe checks in this guide. Keep CLI report rates and host timing separate from GUI resource measurements. Compare short audio-off and audio-on runs in the same scene on the final playback build, including buffering and rumble. Use the 3,600-second example for audio-on background gameplay only. Extend recording to exclude sleep and interruptions from one hour of actual play. Exercise wake, hot-plug and reconnect. If the EXE changes, repeat affected checks and obtain a full hour on the delivery build.

For an optional historical comparison with the original build, use matched CLI sessions that finish within minute 0 and below 100,000 samples. Confirm one summary per metric in both logs. Keep the full five-minute resource runs. To isolate the module moves over longer sessions, compare the original and structure-only builds with the same legacy sampler. A mean of minute percentiles cannot reconstruct a session percentile.

### Session and latency tools

Use Windows PowerShell in a shell that permits reviewed local scripts. Leave execution policy unchanged. The PowerShell Tests PR job runs these synthetic fixtures on Windows Server 2025 and requires the exact success message `Validation tool fixtures passed.` From the repository root, load the functions and run the fixtures.

```powershell
. ./scripts/Measure-Session.ps1
. ./scripts/Measure-FrameLatency.ps1
. ./scripts/Test-ReleasePackage.ps1
. ./scripts/Test-ValidationTools.ps1
Test-ValidationTools
```

- Pass one raw sampler CSV to `Measure-ResourceWindows -Path $raw -DurationSeconds 3600 -Rounds 1` for a one-hour recording. Use the sampler's actual duration and rounds. Export objects with `Export-Csv -NoTypeInformation`. Each metric has valid and missing counts, gaps, mean, nearest-rank P95, peak, last minus first and change in mean from the preceding window. Split or re-record ambiguous samples more than half a second outside their declared window. A gap marks a skipped tick or a UTC interval above 1.5 s within a round. `AboveInitial` flags a final memory or object reading above the first sample for follow-up. Compare equivalent loads after recovery before diagnosing a leak. Missing endpoints leave deltas blank.
- Retain stdout from a single playback session and run `Measure-AudioWindows -Path $log`. At teardown the application prints one `AudioWindow` line per 15,000 requests (about five minutes), including a final partial interval. It keeps 128 windows. Compare peak stereo pairs, overflow pairs, silence fills and WASAPI discontinuities. Window numbering starts at playback, independently of sampler warmup. Check start times and reconnects before comparing with resource intervals. Keep separate logs for each connection.
- For one fixed-rate video and scene, record one row per action in a CSV with headers `Trial,PressFrame,ResponseFrame`. Use unique trial IDs, the first visible physical press frame and the first visible game reaction frame. Run `Measure-FrameLatency -Path $frames -FramesPerSecond 240` with the actual camera rate. The frame difference times 1000 / fps gives milliseconds. Report frame resolution and nearest-rank P50, P95, P99 and maximum. Same-frame observations have zero measured frame difference.

### Integrated headphone playback

Run the default (`playback`), `--no-default-features` and `--features audio-probe` checks sequentially when sharing a Cargo target directory. For each configuration run `cargo test --locked --workspace --all-targets`, `cargo clippy --locked --workspace --all-targets -- -D warnings` and `cargo build --locked --workspace --release`, adding the feature flag before any `--`. Copy the EXE before switching features. Save hashes, Cargo.lock and logs alongside the candidate.

At cancellation the write counters can be short by one. Check the subsequent `Pending audio write at shutdown` line separately. Each cleanup attempt allows up to 100 ms for the outstanding write while holding the shared gate. A late success confirms host completion only. Record errors and check for `Capture cleanup` warnings before testing recovery.

Live playback targets 20 ms frames. It spaces the second submission at least 5 ms from the actual first submission, counting time spent waiting for completion. A frame can borrow up to 20 ms for scheduling jitter. The first write must still finish 5 ms before the hard deadline. The next frame waits for completion and at least 5 ms from the second submission. Check `rescheduled frames` at teardown alongside the capture counters. Three consecutive reschedules stop audio. A missed BLE deadline ends the stream. A pending write is never retried. The timed audio probe retains its original deadlines and pacing.

For GUI playback, look for `AudioWriteDeadline` in `%LOCALAPPDATA%\NSPro2 Connect\app.log`, including after automatic recovery. Each entry records the stream stage (setup, priming or streaming), write phase, reason, gate wait, remaining budget at submission, elapsed time since submission and whether the write was still pending. Timings are in microseconds. `None` means that the measured step was never reached. `AudioWriteCleanup` records the outcome of a pending write during cleanup. `AudioRecovery` records the planned delay, trigger stage and cause, the restart, and whether it reaches playback. Compare these entries with terminal `AudioFailure` and `SuspendBleDeadline` events.

In GUI Game bridge, BLE deadline misses and repeated audio scheduling overruns during priming or streaming should share one retry sequence of 1, 2, 4, 8, 16 and 32 seconds, followed by up to five 60-second waits. Verify that alternating between the two causes advances the same sequence, that the GUI shows the retry message during the wait and restart, and that it reports audio failure if the fifth 60-second retry also fails. Each restart requires confirmed cleanup and a fresh plugged report. Check stderr for the write phase, gate wait, remaining budget at submission, elapsed time and pending status. Compare these with the pending write outcome on stdout. A routing or format setup timeout, an actual write error or failed cleanup must leave audio failed. Stop and disconnect must cancel recovery. Resume, a new connection or 60 seconds of uninterrupted playback must restore the 1-second delay. Verify that unplugging during recovery keeps playback waiting until reinsertion and that gain, input and rumble survive. Compare startup under low and high load and check whether a recovery attempt is followed by `AudioRecovery outcome=Playing`. Split `AudioWindow` logs at each stream restart before analysis. Count any gap as downtime, even when playback recovers automatically.

Use Windows 11 x64 with the standard-user gameplay setup below and a default render endpoint that supports shared WASAPI loopback with conversion to 48 kHz stereo PCM. Install CMake and a C compiler for bundled libopus. Run `cargo test --locked --workspace --all-targets` and `cargo build --locked --release`. Keep the resulting executable for the endurance test. No additional routing driver is required.

Keep headphones off your ears initially. Playback streams **all default output** including other applications.

1. Verify the game page and tray both start with audio checked and the GUI shows 5% gain. For the short audio-off comparison, uncheck audio before connecting and verify no capture or audio writes even with headphones inserted. Then enable audio with the jack empty and confirm the waiting status and working game input without capture.
2. Insert headphones, confirm playback after priming and change gain within 1–20%. Remove them and verify capture and audio writes stop. Reinsert and verify playback resumes at the selected gain. Repeat rapidly and check that only one capture worker remains active. Check input, full downward left-stick travel and game rumble throughout.
3. Stop audio manually and verify reinsertion cannot restart it. Select Resume on the same connection with the jack empty, confirm waiting, then insert headphones and check the retained gain. Repeat with headphones already inserted and after connecting with audio unchecked.
4. Toggle Headphone audio from the tray while disconnected and connected. Verify both controls stay synchronized and the preference and gain survive ordinary reconnects and mode switches. Confirm a fresh process restores the checked default and 5% gain.
5. Verify a terminal playback failure requires reconnecting with audio explicitly re-enabled. Check tray restore, disconnect and exit. Inspect the local failure event and console counters for peak queued sample pairs, silence fills, dropped pairs and discontinuities. Check for cleanup warnings and confirm the default route is unchanged. Record integrated playback hardware evidence separately from prototype results.

### Gameplay check

1. Use the [reviewed test driver](driver-setup.md#driver-preparation) on a Windows 11 x64 host with a standard account authorized to access it. Check the [SDK hashes](driver-setup.md#sdk-hashes) and system runtime signatures. Copy only the matching `WinUHid.dll` and `WinUHidDevs.dll` from one build to a private directory. Verify ownership, write permissions and trusted ancestors. Avoid reparse points. The CLI checks the two filenames and hashes and holds read locks. The operator checks directory security and driver provenance.
2. Run `cargo run --locked -- connect --reviewed-dll "C:\Reviewed\WinUHidDevs.dll"` with the actual absolute path. Advertise one Pro 2 and leave both sticks centered. The CLI requests throughput optimization, falling back to default parameters on rejection. Calibration averages up to 12 near-center samples in the first 16 valid reports. Each axis correction is limited to ±128 raw units. A 10% radial deadzone follows normalization. Physical left stick output reaches full scale at 72% of the nominal radius based on the tested Pro 2. Check partial travel, diagonal motion and full downward travel in XInput. The right stick and simulated input retain a 100% outer radius. No calibration is persisted.
3. Check [each mapped control](research/ble-protocol.md) in Steam and a named game. The default `--layout position` maps by physical location. Append `--layout name` to match ABXY labels instead. The choice survives retries within the process. Compare right-stick up with positive XInput Y. Check single menu steps with Steam Input enabled or disabled per game if needed. Disconnect while holding a button, a trigger and a deflected stick. Check the game for stuck controls and XInput for device removal. Release controls, press Enter at the retry prompt and advertise again. Verify neutral, resumed gameplay and Ctrl+C cleanup.
4. Record the gameplay results including OS, radio, firmware and Steam settings. At teardown the CLI reports P50, P95, P99 and maximum microseconds by session-relative minute. Each metric retains the latest 1,024 nonempty windows, splitting at 100,000 samples and reporting evictions. Earlier builds kept only the first 100,000 samples per metric. Compare equivalent periods and keep percentiles separate across windows. Host polling intervals include scheduling. Mapping includes decode and queue insertion. Submission times synchronous SDK calls, excluding queue wait. These counters do not measure physical-to-display latency.

### Mapping and recovery checks

Run `sh scripts/check.sh` in Git Bash, then `cargo build --locked --release`. Record automated results and Windows x64 compilation separately from hardware evidence. Use the Release executable and the same game scene, Steam settings and test duration for comparisons.

1. Repeat the gameplay check in Kingdom Come: Deliverance II. Compare BLE rate, mapping and SDK submission times against the gameplay baseline. Capture queue depth, resets and timeouts alongside any slow submissions. Sample process CPU and memory during play. Keep game load and build mode in the record.
2. Test `--map GL=key:Space --map GR=key:Space` with a safe foreground input target at normal user privileges. Press both, release one and verify Space remains down until both release. Disconnect while held. Check release, then reconnect with a source held and verify it needs a fresh press.
3. Use the [BLE probe](research/ble-protocol.md) to confirm each extra source separately. For confirmed fields test `--layout name --map GL=xbox:A --map GR=xbox:B --map C=key:Space` and check Home recognition. With Steam Overlay enabled and F12 configured, check one screenshot per short, long and repeated Capture press. Test held Capture through reconnect. Record results and any unavailable fields in the test log.
4. Record the original Steam screenshot shortcut. Set it to F10 and restart the CLI with `--capture-key F10`. Check the physical keyboard first. Test one short press, a three-second hold and two rapid presses with full releases. Expect one, one and two screenshots respectively. Record actual counts and restore the original shortcut even if the check fails. The ordinary mapping `--map Capture=key:F10` holds F10 until release.
5. Check `--map A=xbox:X` in separate sessions with `--layout position` and `--layout name`. In the Steam controller test, physical A must produce only Xbox X in both layouts. Physical B must still produce Xbox A by position and Xbox B by name. Release both and verify neutral.

When the physical shortcut works but the controller does not, check the **Elevated** column in Task Manager's Details view for Steam, the game and the CLI. Exit the game and Steam fully and relaunch both normally. [Windows SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput) is subject to User Interface Privilege Isolation. Compare the CLI's submitted tap count at shutdown with the screenshots Steam actually saved.

### Game rumble

Append `--rumble probe` to the usual connect command. Hold the controller through subscription. Expect one short vibration after two seconds and a return to idle. Verify the count of 12 active writes and three stops. Restart without the option to test game feedback. Check a named game event, physical vibration and return to idle, then disconnect during vibration. Retry with Enter and check for a quiet start before triggering another event. Record callbacks and actual writes separately, including failures, alongside device and driver versions. Use `--rumble off` for an input-only control run.

### Five reconnects in one process

Use the [gameplay prerequisites](#gameplay-check) with Steam Overlay enabled and F12 assigned to screenshots. Run `target\release\nspro2-connect.exe connect --reviewed-dll "C:\Reviewed\WinUHidDevs.dll" --map C=key:Space` with the reviewed absolute path. Keep the same process and game scene throughout. After each physical disconnect, check for stuck input, release the controls unless indicated below, press Enter at the retry prompt and advertise again. Center the sticks for calibration. Check that input resumes from neutral and a single press produces one action.

| Round | Disconnect while | Check |
| --- | --- | --- |
| 1 | Idle | No unsolicited input |
| 2 | Holding a face button | Button releases |
| 3 | Holding ZL and C | Trigger and Space both release |
| 4 | Deflecting a stick | Movement stops |
| 5 | Holding Capture through reconnect | No additional screenshot until release and a fresh press, then exactly one |

Sample `Get-Process -Name nspro2-connect | Select-Object Id, CPU, WorkingSet64, PrivateMemorySize64` at comparable points each round. Compare CPU seconds over elapsed time and look for sustained memory growth. Record BLE Hz, end reason, unsubscribe and disconnect outcomes and durations, warnings and retry results in the test log. Omit device identifiers and raw reports. A timeout can precede the disconnect event. An opaque unsubscribe error still warrants investigation even when the controller is offline.

After the fifth reconnect, press Ctrl+C during gameplay. Check for six ready connections and five reconnects in the final summary. The BLE warning count accumulates per operation across sessions. Confirm that the virtual controller disappears and the bridge PID is gone.

On Windows, [btleplug 0.13.7](https://docs.rs/crate/btleplug/0.13.7/source/src/winrtble/ble/characteristic.rs) reports unsuccessful unsubscribe writes as `Other` for multiple GATT statuses. Even with a matching event and an offline query, that category cannot rule out permission or protocol failures. The CLI listens for the event through the unsubscribe write and excludes events caused by its own explicit disconnect.

### Hardware checks

| Area | Observable check |
| --- | --- |
| Virtual controller | `joy.cpl` and Steam detect the virtual Xbox device. Steam receives mapped buttons, triggers, and both sticks. |
| BLE lifecycle | Connect, disconnect while controls are active, and reconnect. Confirm neutral state on disconnect and usable input after reconnect. |
| Capture | Enable Steam Overlay and configure the same shortcut in Steam and the app. Verify one screenshot per press, including long presses. |
| Vibration | Trigger game feedback, verify the physical controller responds, and verify feedback stops and reconnect starts clean. |
| Headphone jack | Verify actual playback, volume behavior, and coexistence with input and vibration. |

Record the Windows release, controller firmware, adapter, driver version, and Steam or game used when they affect the result.

### Audio probes

Run the [Windows jack check](research/headphone-audio.md#windows-jack-check) with `cargo run --locked --example ble_probe -- --audio-check`. The BLE probe also builds on macOS for [experimental discovery](research/headphone-audio.md#mac-discovery-and-windows-handoff). Use the default baseline on macOS because the throughput preference is specific to Windows. Run the optional [offline audio experiment](research/headphone-audio.md#offline-results) with `cargo test --locked --workspace --features audio-probe --all-targets`. The shared script includes this feature, while `cargo build --locked` omits audio.

After the offline checks, follow the [Windows listening trial](research/headphone-audio.md#windows-listening-trial) for generated stereo tones and the [desktop playback trial](research/headphone-audio.md#windows-desktop-playback-trial) for WASAPI loopback and jack recovery. Record physical listening results separately from local write completion.

Run `cargo test --locked --workspace --features audio-probe --all-targets` and follow the [Windows coexistence trial](research/headphone-audio.md#windows-coexistence-trial). Record Windows compilation separately from the Silksong hardware comparison.
