# Changelog

## [0.1.0]

The standard download is for Windows 11 x64. Download all four release assets and verify the executable's SHA-256 before starting it. See the [user guide](https://github.com/Phoxine/nspro2-connect/blob/v0.1.0/docs/user-guide/README.md#download-and-run) for setup.

### Added

- Connect one Nintendo Switch 2 Pro Controller over Windows Bluetooth. Test input without a virtual driver or use Game bridge to present an Xbox controller to Steam.
- Remap buttons to Xbox controls or individual keyboard keys. Use Capture for Steam screenshots and switch between ABXY layouts by position or label.
- View battery and charging status, control game rumble, and manage connections from the system tray. The desktop interface supports five languages.
- Send Windows desktop audio to the controller's 3.5 mm jack.

### Changed

- Read third-party notices offline from the gear menu in the standard release EXE.

- The default build now includes `playback` and requires CMake and a C compiler for libopus. Use `--no-default-features` to omit playback. GUI Game bridge starts with headphone audio selected and sends the entire default output mix when headphones are detected.
- Apply mappings during gameplay and keep confirmed GUI settings across launches. A held button whose mapping changes must be released before it can trigger its new action.

### Fixed

- Clear simulated key state during disconnect cleanup and block a retry when the app cannot confirm key or virtual device release.

### Compatibility and known limitations

- Simulation runs offline. Bluetooth Input test requires a paired Switch 2 Pro Controller.
- Game bridge requires a separately installed and trusted WinUHid driver, access for the Windows account running the app, and both matching SDK DLLs. A compatible public WinUHid package is still unverified.
- Reconnection is manual. Battery readings are raw levels. The app cannot infer a percentage from them.
- Short gameplay tests covered headphone playback alongside input, rumble and manual reconnection. Long-session stability and end-to-end latency still need verification.
