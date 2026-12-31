[English](README.md) · [繁體中文](README.zh-Hant.md) · [简体中文](README.zh-Hans.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

# NSPro2 Connect User Guide

[Project README](../../README.md) · [Download and run](#download-and-run) · [First connection](#connect-the-controller-for-the-first-time) · [WinUHid setup](#winuhid-setup) · [Steam](#check-the-controller-in-steam) · [Troubleshooting](#troubleshooting)

This guide covers the standard edition on Windows 11 x64.

| What you want to do | Mode | What you need |
| --- | --- | --- |
| Preview the app | **Simulation** | A mouse or keyboard |
| Test a physical controller | **Input test** | Windows Bluetooth and one Nintendo Switch 2 Pro Controller |
| Use the controller as an Xbox controller in Steam | **Game bridge** | The controller and Bluetooth, plus a compatible WinUHid driver, account access and two matching SDK DLLs |

## Download and run

The first prebuilt release is pending. Once it is available, download all four files from [GitHub Releases](https://github.com/Phoxine/nspro2-connect/releases): `NSPro2-Connect-v0.1.0-windows-x64-standard.exe`, `NSPro2-Connect-v0.1.0-windows-x64-standard.exe.sha256`, `LICENSE`, and `THIRD-PARTY-NOTICES.txt`. To try the app now, follow the [source build instructions](../../README.md#quick-start).

The standard EXE requires the Microsoft Visual C++ Redistributable (x64). Install or update to the latest supported x64 package if needed before running the EXE. [Microsoft download](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170#latest-supported-redistributable-version)

Open PowerShell in the download folder and run the command below. Compare the result with the value in `NSPro2-Connect-v0.1.0-windows-x64-standard.exe.sha256`. If they match, double-click the EXE to start it.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\NSPro2-Connect-v0.1.0-windows-x64-standard.exe
```

In the release EXE, open **gear → Third-party notices** to read the license notices offline. GitHub Releases also provides the same notices as `THIRD-PARTY-NOTICES.txt`.

Use **Simulation** or **Input test** to get started. For Steam, complete [WinUHid setup](#winuhid-setup).

## Connect the controller for the first time

1. Turn on Bluetooth in Windows. Select **Input test** in the upper-right menu.
2. Hold the controller’s **SYNC** button until the player LEDs flash. Put only the controller you want to use into pairing mode, then click **Connect**. [Nintendo’s SYNC button instructions](https://www.nintendo.com/en-gb/Support/Troubleshooting/How-to-Pair-the-Nintendo-Switch-2-Pro-Controller-to-Nintendo-Switch-2-2881586.html#button-pairing-or-wireless-pairing)
3. When the app shows **Connected**, leave both sticks centered for about a second. Press a few buttons and move the sticks. The on-screen buttons should light up and the stick values should change.

![Input test with Connect at the upper right and stick values at the bottom](images/en/input-test.png)

<a name="winuhid-setup"></a>

## WinUHid setup

**Still looking for a package?** We have yet to verify a public download compatible with the standard build. You can use **Input test** now. For a development test on your own Windows PC, follow the [local build instructions](#winuhid-local-build).

**Already have a compatible package?** You need a signed WinUHid `0.1.0.0` driver for Windows 11 x64 and a matching pair of `WinUHid.dll` and `WinUHidDevs.dll` that pass the standard build’s verification.

1. Ask an administrator to install the driver following the package provider’s instructions. Open **Device Manager** from the Windows Start context menu and check that WinUHid appears without an error. If Windows cannot verify the signature or the installer requests test mode or reduced security settings, stop and check with the provider. [Microsoft’s driver signing guidance](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/signature-categories-and-driver-installation)
2. Ask the administrator to give the Windows account you play with access to WinUHid. If you were just added to the relevant local group, sign out and back in.
3. Put both verified DLLs together in a protected folder containing only those two files. Run NSPro2 Connect as a standard user. Open the **gear → Driver setup → Browse**, select **WinUHidDevs.dll**, then click **Close**. The app remembers the path for this account.

![Driver setup with Browse on the right for selecting WinUHidDevs.dll](images/en/settings-driver.png)

<details>
<summary>Source and verification references</summary>

- [WinUHid source](https://github.com/lurebat/WinUHid) and [upstream releases](https://github.com/lurebat/WinUHid/releases).
- [Driver preparation](../driver-setup.md#driver-preparation), [package verification](../driver-setup.md#read-only-driver-review) and [the standard build’s SDK SHA-256 hashes](../driver-setup.md#sdk-hashes).

</details>

<a name="winuhid-local-build"></a>

### Build, sign and install from source for local testing

Use a recoverable Windows 11 x64 test PC. This workflow uses WDK inputs limited to development and testing and DevGen, which is provided for testing. Keep the existing Windows boot and security settings. [WDK package terms](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584/License) · [Microsoft DevGen documentation](https://learn.microsoft.com/en-us/windows-hardware/drivers/devtest/devgen)

Run the commands from the NSPro2 Connect repository root. The [maintenance script](../../scripts/Invoke-WinUHidTestMaintenance.ps1) uses `-Action` to select each stage.

| Action | What the script does | What you do |
| --- | --- | --- |
| `Build` | Checks the inputs and builds three DLLs. | Install the tools and download the three files below. Use a standard x64 developer session. |
| `Prepare` | Captures the previous system state and creates a local group for the specified user. | Find the account SID and confirm the action in an administrator session. |
| `Sign` | Makes the INF and CAT, creates a local test signer, signs the CAT and saves its hash. | Sign in as the authorized user and confirm Windows private-key prompts. |
| `Install` | Verifies the package and existing trust, creates the device and installs the driver. | Verify and import your test certificate in Windows, then confirm installation as administrator. |

#### 1. Prepare the tools and downloads

Put the three downloads in a writable folder such as `C:\WinUHidTest`.

| Input | Source |
| --- | --- |
| Visual Studio 2022 x64 C++ tools and Windows SDK `10.0.26100.0` | Select **Desktop development with C++** and that SDK. It includes TraceWPP and SignTool. [Microsoft’s 25H2 tool list](https://learn.microsoft.com/en-us/windows-hardware/drivers/other-wdk-downloads) |
| `microsoft.windows.wdk.x64.10.0.26100.6584.nupkg` | Select **Download package**. The script extracts the pinned UMDF 2.15 headers and libraries, StampInf and InfVerif. [WDK NuGet package](https://www.nuget.org/packages/Microsoft.Windows.WDK.x64/10.0.26100.6584) |
| `1c3f6986ba821501fd034bb4a8ae537b.cab` and `df4751bef4fb9442625389fc81d63c30.cab` | In the standalone Windows 11 25H2 WDK `26100.6584` setup, choose the download option for installing on another PC. Find both files in `Installers`. They provide Inf2Cat and its dependencies, and DevGen, respectively. [Microsoft WDK downloads](https://learn.microsoft.com/en-us/windows-hardware/drivers/other-wdk-downloads) |

#### 2. Build the driver and SDK

Open **x64 Native Tools Command Prompt for VS 2022** as a standard user, start `powershell` and return to the project root.

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Build -InputDirectory C:\WinUHidTest
```

The script fetches the [WinUHid C/C++ source](https://github.com/lurebat/WinUHid) at `d880a9f3a42580ea7f6b96d37201f965feb4b310`, or checks an existing Git checkout in the input folder’s `source` subfolder. If downloading fails, you can place a Git checkout of that commit there yourself with `core.autocrlf=false`.

| Output | Use |
| --- | --- |
| `local\wdk-audit\`, `local\sdk-d880\`, `local\wdk-official\` | Staged source, INF template and verified WDK tools. |
| `local\wdk-audit\build\checked-<id>\review\package\WinUHidDriver.dll` | Driver binary used by `Sign`. |
| `local\xone-<id>\WinUHid.dll` and `WinUHidDevs.dll` | SDK pair. Build checks both hashes against the standard build’s values. |
| `local\winuhid-test-build.json` | Records where the driver and SDK were built. |

To rebuild with the same inputs, run `-Action Build` without `-InputDirectory`. To change sources, archive the staged directories or use a fresh checkout. Keep the existing PowerShell execution policy.

#### 3. Prepare the account

As the local Windows user who will use the controller, run `whoami /user` and copy the SID. Then open **administrator PowerShell**, return to the project root and use that SID.

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Prepare -UserSid 'PASTE-LOCAL-USER-SID'
```

The script creates `NSPro2WinUHid` with only the chosen user. It saves the system baseline and group and user SIDs in `before.txt`, `group.txt` and `user.txt` under `%ProgramFiles%\NSPro2WinUHid\`. If WinUHid or the group already exists, check the existing installation first.

#### 4. Sign the package and review certificate trust

In an ordinary desktop PowerShell session as the account authorized in step 3, run:

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Sign
```

Confirm Windows prompts when it creates or uses the protected private key. If you cancel signing, rerun `Sign` as the same user. It reuses the recorded candidate and signing identity.

| Output | Use |
| --- | --- |
| `local\winuhid-candidate\` | Driver DLL, INF restricted to the local group and signed CAT. Rebuild and re-sign the CAT if you change the INF or DLL. |
| Current user’s Personal certificate store | Holds the signing certificate and its non-exportable key. |
| `local\<thumbprint>.cer` | Public certificate. The script prints its path and **SignerThumbprint**. |
| `local\winuhid-test-signer.json` and `local\winuhid-test-signing.json` | Signing identity and signed CAT SHA-256 used for retrying, installing and removing the package. |

Open the `.cer` and compare its thumbprint with **SignerThumbprint**. If you agree to trust the certificate you just created, choose **Install Certificate → Local Machine → Trusted Root Certification Authorities**. This changes trust for the entire test PC. Keep the confirmed thumbprint for the next step. [Microsoft test certificate instructions](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/installing-test-certificates)

#### 5. Install and verify the controller

Return to **administrator PowerShell**. Supply the confirmed thumbprint and approve the prompts. The script reads the saved user SID and CAT hash, checks trust and package integrity, then creates `Root\WinUHid` with DevGen and installs its driver with PnPUtil.

```powershell
.\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Install -SignerThumbprint 'PASTE-VERIFIED-THUMBPRINT'
```

Under `%ProgramFiles%\NSPro2WinUHid\`, `root-added.txt` records the expected root certificate. `hashes.txt`, `signer.txt`, `instance.txt` and `oem.txt` identify the installed package, signer and device. If installation stops after detecting an unexpected trust change, check `trust-changes.csv`, `devgen.log`, `install.log` and the device state before continuing.

In **Device Manager**, verify that WinUHid is running and shows version `0.1.0.0`. Sign out and back in as the authorized user. Put only the two matching SDK DLLs in a protected folder. Open the app as a standard user and choose `WinUHidDevs.dll` in **Driver setup**.

#### Remove a local test installation

1. Exit NSPro2 Connect to release the virtual controller. Optionally check the receipts with `-Action Audit`. Run the following in **administrator PowerShell** and confirm removal.

   ```powershell
   .\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action Remove
   ```

2. Open `certlm.msc` and remove only the root certificate whose thumbprint matches `root-added.txt`. Then remove the dedicated group and compare with the baseline.

   ```powershell
   .\scripts\Invoke-WinUHidTestMaintenance.ps1 -Action RemoveGroup
   ```

Keep `remove.log` and, if created, `delete.log`. If the script finds a shared device, mismatching receipts or unexpected trust changes, review the records before proceeding. The local signing key and receipts are preserved.

## Check the controller in Steam

1. If connected in **Input test**, click **Disconnect** and switch to **Game bridge**.
2. Clear **Send audio to headphones** if you do not want PC audio sent to the controller. Put the controller back into pairing mode, click **Connect** and center both sticks. Check the virtual Xbox status in the app.
3. Open Steam as a standard user. Go to **Settings → Controller** and open the detected controller’s input test. It appeared as **Xbox One Controller** in previous tests. By default, pressing Nintendo **A** should light up Xbox **B**.

![Game bridge mode with the virtual Xbox status, audio and rumble controls](images/en/game-controls.png)

## Everyday use

- **Headphones**. Plug 3.5 mm headphones into the controller. Game bridge starts at 5% gain with headphone playback on. It sends everything on the Windows default output, including notifications and calls. Start at low gain and use **Stop** or **Resume** during a connection.
- If Game bridge shows that headphone audio is retrying, you can keep playing or select **Stop** to cancel. Retries wait 1, 2, 4, 8, 16 and 32 seconds, then up to five waits of 60 seconds. If the final attempt fails, reconnect with **Send audio to headphones** selected.
- **Rumble**. Use **Game rumble** in the upper right. When connected and rumble is available, **Test rumble** plays a short test.
- **Steam screenshots**. Capture taps F12 by default. Enable the Steam Overlay and use the same shortcut in both apps.
- **Button mapping**. Open **Button settings**, choose the ABXY layout by position or name, then select an output from the button’s menu. Find GL, GR and C under **Extra buttons**. Click **Apply** to save changes, including after using **Reset defaults**.

![Button settings with the ABXY layout at the top and Apply at the lower right](images/en/button-mapping.png)

Double-click the Windows tray icon to restore the app after minimizing. Enable **Minimize to system tray on close** in Button settings to keep the connection running when you close the window. Use **Exit** in the tray to quit.

## Troubleshooting

| What you see | What to do |
| --- | --- |
| Controller not found or several controllers detected | Turn on Bluetooth, put only the target controller into pairing mode and click **Retry**. Try **Input test** first. |
| SDK DLL missing or verification failed | Open **Driver setup** from the error, check the two DLLs and their hashes, then select `WinUHidDevs.dll` again. |
| WinUHid missing, unhealthy or wrong version | Check Device Manager and the driver version. [WinUHid setup](#winuhid-setup) |
| Access denied | Ask an administrator to check your account access. Sign out and back in after a group change. |
| Windows reports a missing `VCRUNTIME140.dll` or `VCRUNTIME140_1.dll` | Check the package’s runtime requirements. [Microsoft Visual C++ x64 download](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170#latest-supported-redistributable-version) |
| Steam shows no Xbox controller | Check that **Game bridge** is selected and the virtual Xbox is connected, then return to **Settings → Controller** in Steam. |
| No automatic reconnection after sleep or disconnect | Wait for cleanup, then click **Connect** or **Retry**. |

![Missing DLL error with the Driver setup and Copy error summary buttons](images/en/sdk-error.png)

When reporting a problem, select **Copy error summary** and add your Windows version, steps and expected result. Open **File locations** in the gear menu for settings, backups and logs. Review any account names, paths or device IDs before sharing. [Testing](../testing.md) · [Development](../development.md)
