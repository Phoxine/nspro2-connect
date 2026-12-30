# WinUHid driver setup

The [input test](testing.md#gui-input-check) works without a virtual controller. The game bridge needs a separately provisioned driver and matching SDK. The standard application does not install either component.

## Driver preparation

Gameplay requires the Windows 11 `Root\WinUHid` binding with section `WinUHid_Win11.NT`, driver 0.1.0.0 and the two reviewed SDK files. Each attempt opens `\\.\WinUHid` for read and write with read, write and delete sharing, then closes it without an IOCTL. No elevation is requested. A fresh sign-in is suggested only on denied access with confirmed direct membership and a missing enabled group in the token. Other denials require checking authorization.

For the optional hardware tests on an already provisioned host, place the two reviewed files alone in the protected `local/03a-reviewed-sdk/` directory. The ignored tests use this fixed path. Standard GUI builds accept a protected directory of your choice. As the designated standard user, run `cargo test --locked --workspace preflight -- --ignored` to verify current group membership and repeat the installed pair check twice. A separate test cancels two attempts before discovery. This skips discovery and virtual device creation. Use `cargo test --locked --bin nspro2-connect cancelling_verification` for isolated GUI cancellation and retry coverage. Verify another account only in a separate deployment exercise.

An unsigned, locally built EXE is acceptable for personal use after reviewing the source and dependencies. Check driver trust separately. Prefer a production signature. A reviewed self-build can qualify for daily use if it works under the host's existing security policy. Record any added certificate's scope, purpose and removal procedure before deciding whether to trust it.

[WinUHid's installation guide](https://github.com/lurebat/WinUHid#installing-the-driver) describes test signing. Verify the exact revision and package. [Windows test mode](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/the-testsigning-boot-configuration-option) changes machine-wide policy. If required, restrict that path to a separately approved experiment on a recoverable test host. Do not require test mode, disabling Secure Boot or memory integrity, or antivirus exclusions for everyday use. The app must never install drivers or change system trust automatically.

The BLE probe can run independently of the virtual controller driver. Before testing the virtual Xbox path, verify the WinUHid source, version, signing status, and installation and removal steps. If building the driver from source is necessary, check which Windows Driver Kit (WDK) and Visual Studio versions match that WinUHid revision. Confirm elevated operations, driver installation or removal, certificate changes and any required reboot with the user before proceeding. [WinUHid installation notes](https://github.com/lurebat/WinUHid#installing-the-driver) · [Third-party security verification](security.md#third-party-security-verification)

## Read-only driver review

The Windows x64 fallback probe is separate from the WinUHid SDK probe. Run `cargo run --locked --example vigem_probe` to enumerate a present ViGEmBus interface and check ABI version 1. The version request needs read/write access. It does not attach a controller or install software. A missing interface is a failed prerequisite. The upstream bus is archived and the service runs in kernel mode at system startup.

Review [Test-ControllerDriverPackage.ps1](../scripts/Test-ControllerDriverPackage.ps1) before use. It expects the Microsoft-signed x64 SignTool from SDK 10.0.26100.0. In PowerShell, dot-source it where permitted. Keep the existing execution policy.

```powershell
. .\scripts\Test-ControllerDriverPackage.ps1
Get-CimInstance Win32_SystemDriver | Where-Object Name -Match 'WinUHid|ViGEm' | Select-Object Name, State
Test-ControllerDriverPackage -Application C:\Review\setup.exe
Test-ControllerDriverPackage -Catalog C:\Review\driver.cat -Inf C:\Review\driver.inf -Driver C:\Review\driver.sys
```

Replace the paths with files from the same reviewed release. For UMDF, pass the driver DLL named by the INF instead of a SYS. Check each client DLL separately with `-Application`. Compare SHA-256, signer and version with the publisher. The check uses [SignTool](https://learn.microsoft.com/en-us/windows-hardware/drivers/devtest/signtool) kernel policy for SYS packages and Authenticode policy for UMDF DLLs. It checks the catalog and both member files. This is a signature screen only. Inspect any additional files, installation actions, trust changes and removal instructions separately. A passing check does not authorize installation or guarantee that Windows will load the driver.

## WinUHid candidate and rollback checks

The [driver build](../scripts/Build-WinUHidDriver.ps1) and [SDK build](../scripts/Build-WinUHidSdk.ps1) depend on separately prepared WinUHid source and Windows kit inputs. A clean checkout lacks those inputs. The [Traditional Chinese local test guide](user-guide/README.zh-Hant.md#winuhid-local-build) shows how to stage the reviewed inputs, build the driver and SDK, and test-sign the package. Review the scripts and [pinned upstream revision](https://github.com/lurebat/WinUHid/tree/d880a9f3a42580ea7f6b96d37201f965feb4b310) before attempting a build.

### SDK hashes

For standard builds, compare each file with the first pair in [the SDK pins](../crates/nspro2-windows/src/virtual_gamepad/sdk/pins.rs), guarded by `cfg(not(feature = "offline-bundle"))`. The second pair belongs to a different build. Never mix pairs. Replace the example directory with the absolute path of the protected SDK directory.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath 'C:\Reviewed\WinUHid.dll', 'C:\Reviewed\WinUHidDevs.dll'
```

Stop on a mismatch. Keep only the two DLLs in that directory. Verify its owner and write access, including parent directories, and select `WinUHidDevs.dll` under **Driver setup** in the gear menu. The standard build remembers the path for each Windows user. The [loader](../crates/nspro2-windows/src/virtual_gamepad/sdk.rs) verifies both files before loading.

### Verification and recovery

1. Before deployment, record existing device instances, driver packages, permissions, and trust settings privately. Confirm a recovery path for the exact package. Use a separate recoverable test system for experimental packages.
2. After authorized provisioning, run the [gameplay check](testing.md#gameplay-check) as the standard user. Verify Xbox input in Steam and check that disconnect releases the device. Steam and XInput worked on a test host where the `joy.cpl` properties page reported `gcdef.dll` errors. Record these results separately.
3. For rollback, close the bridge and follow the reviewed removal procedure for the specific package. Compare the resulting state with the baseline. Preserve pre-existing packages, certificates, and group memberships. Stop if ownership is unclear.
