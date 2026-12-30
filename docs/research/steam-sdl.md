# F44 Steam Input and SDL3 on Windows 11 x64

**Decision.** Keep [WinUHid](../driver-setup.md) for the game bridge. The [F44 study](../feature-backlog.md#f44-driver-free-game-bridge) looks for a portable alternative that works as a standard user over native BLE without installing another driver or changing system trust. Games must receive input and send rumble back to the correct controller after reconnection.

This review compares published documentation, source snapshots and third-party reports. The project has not tested these alternatives on hardware. The [InputInjector assessment](input-injector.md) remains archived pending evidence of standard-user access and cross-process motor feedback.

| Approach | What would justify further work |
| --- | --- |
| [Steam Input](#can-steam-own-the-wireless-connection) | A specific Windows client build demonstrates direct BLE gameplay and game-triggered rumble with the bridge closed. |
| [SDL3](#virtual-joystick-scope) | A supported driver-free interface carries both input and feedback between independent processes. |
| [USB/IP](#usbip-bridge) | The reviewed implementations require a virtual USB driver. Keep them as protocol references. |

## A — Steam Input

Valve's [November 2025 beta announcement](https://steamcommunity.com/groups/SteamClientBeta/announcements/detail/599669707226744434) covered Windows USB support for Switch 2 controllers. The [separate rumble item](https://www.nintendolife.com/news/2025/11/valves-steam-client-adds-switch-2-pro-controller-support) concerned GameCube adapters. Neither establishes native Pro 2 BLE or wireless rumble.

Once Steam recognizes a device, its [Windows overlay](https://partner.steamgames.com/doc/features/steam_controller/steam_input_gamepad_emulation_bestpractices) can present Xbox input through game APIs. The [ISteamInput interface](https://partner.steamgames.com/doc/api/ISteamInput) lets games enumerate connected handles and request vibration. No public method was found for a companion EXE to register a BLE input stream and receive another game's vibration requests. First-generation Switch Pro support does not resolve that gap.

### Can Steam own the wireless connection?

The [December 2025 client release coverage](https://twistedvoxel.com/steam-client-update-for-december-19-moves-windows-users-to-64-bit-and-adds-new-controller-support/) also specifies USB. The cited release reports do not establish direct Pro 2 BLE gameplay and rumble on Windows. Verify both on the exact Steam build under test before drawing a compatibility conclusion.

| Layer | Evidence | Consequence for a portable companion |
| --- | --- | --- |
| Discovery and input | [Protocol research](https://github.com/ndeadly/switch2_controller_research/blob/a3306b473acff0d6844fb1e288883a3940df0baf/bluetooth_interface.md) describes proprietary GATT attributes in place of standard HID over GATT. Our [Windows reader](ble-protocol.md#discovery-and-subscription) subscribes to report `0x09`. | A BLE connection alone gives Steam no generic HID gamepad. Steam or a compatible input provider must understand this service. Opening the connection in our EXE does not publish those reports to Steam. |
| Feedback | Our [BLE rumble implementation](ble-protocol.md#game-rumble) writes sequenced motor frames to a dedicated characteristic. The existing [gameplay checks](../testing.md#gameplay-check) use a virtual Xbox controller, so their results cannot establish direct Steam BLE support. | Native operation needs a working feedback path to the physical pad. Steam could own it entirely. In that case the companion should leave motor writes to Steam and needs no cross-process rumble callback. |
| Coexistence | [Microsoft's GATT client guide](https://learn.microsoft.com/en-us/windows/apps/develop/devices-sensors/gatt-client) describes how other apps' device references affect disconnection. | Multiple references do not establish safe simultaneous subscriptions or writes. Check feature startup, shutdown and recovery independently before assuming [headphone audio](headphone-audio.md) can share the session. |

### Proposed Windows checks

Consider these checks after MVP acceptance. They have not been run. Record Windows and Steam builds, stable or beta channel, controller firmware, Steam Input settings and the device name and count for each run. Use ordinary privileges and existing settings. Keep Remote Play, adapters and virtual controllers out of the test. No driver removal is needed.

1. **Isolate the transport.** With the bridge closed, establish an empty Steam controller list. Use USB as a positive control if available, then unplug it and confirm removal. Wake the Pro 2 wirelessly with Steam alone. Check for live button, stick and release events in Steam's controller test. A remembered name or Windows BLE advertisement alone fails to demonstrate input. If there is no response, record the build and stop. A failed USB control also warrants checking the test setup.
2. **Verify the round trip.** Require exactly one responsive pad, correct simultaneous actions in Kingdom Come: Deliverance II and game-triggered Hollow Knight: Silksong rumble. Disconnect during vibration and reconnect. Require neutral input, no stale vibration and fresh feedback on the next event. A settings-page vibration test is supplemental. Record in-game compatibility separately from system-wide XInput visibility.
3. **Check companion ownership only after standalone success.** A future companion-only mode must suppress virtual output, duplicate mappings and motor writes. Start and close it while Steam remains active, then reverse the launch order. Add battery reads and playback separately. Check for lost notifications, duplicate input, disrupted rumble or audio and repeat reconnects. If a companion-only mode is unavailable, mark this step untested. Keep WinUHid until all required paths pass.

## B — SDL3

### Physical controller support

In the reviewed [Switch 2 HIDAPI driver](https://raw.githubusercontent.com/libsdl-org/SDL/aaf6c03b93e4eb27ce8001e1e040bddecc43c241/src/joystick/hidapi/SDL_hidapi_switch2.c), `HIDAPI_DriverSwitch2_InitUSB` uses libusb and `HIDAPI_DriverSwitch2_InitBluetooth` explicitly returns an unsupported error. This is a source observation about SDL revision aaf6c03, independent of Valve's shipped client.

### Virtual joystick scope

Our BLE reader could feed [SDL_AttachVirtualJoystick](https://wiki.libsdl.org/SDL3/SDL_AttachVirtualJoystick). The [virtual driver](https://raw.githubusercontent.com/libsdl-org/SDL/aaf6c03b93e4eb27ce8001e1e040bddecc43c241/src/joystick/virtual/SDL_virtualjoystick.c) adds the device to SDL's own list and calls the [descriptor's `Rumble` callback](https://wiki.libsdl.org/SDL3/SDL_VirtualJoystickDesc) with local user data. The [test controller example](https://github.com/libsdl-org/SDL/blob/aaf6c03b93e4eb27ce8001e1e040bddecc43c241/test/testcontroller.c) demonstrates this within one program. This path alone exposes no Windows device to a separately launched game. Reopen only if a supported bridge can deliver both input and game-originated feedback across processes without installing a driver. Validate with independent producer and consumer processes before adding BLE.

## USB/IP bridge

USB/IP carries USB transactions. A local bridge can implement the wired device protocol while the physical controller remains on BLE. Steam then sees a USB device. The virtual USB device makes the controller visible outside the bridge process.

- [Switch2 Native Bridge](https://github.com/JeremyDeJong/switch2-native-bridge) reports BLE input and calibration forwarded through HIDMaestro's composite USB Pro 2 emulation, with Steam rumble returned to the controller. Its installer adds drivers including usbip-win2 and trusts a driver certificate.
- [Switch2ProWirelessViiper](https://github.com/ZX8592/Switch2ProWirelessViiper) uses VIIPER's `ns2pro` USB device. An earlier review of VIIPER for Xbox 360 emulation flagged broad local device access in [usbip-win2 v.0.9.8.1](https://github.com/vadimgrn/usbip-win2/releases/tag/v.0.9.8.1). That finding applies to the reviewed driver version. The project has not evaluated the `ns2pro` device.

Both designs help explain how Steam can handle a wireless controller through its wired support. Even a loopback-only deployment still needs the virtual USB driver in these implementations. Keep them as protocol references outside the portable shortlist.
