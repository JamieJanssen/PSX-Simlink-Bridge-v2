# PSX Simlink Bridge

Version 2.0.0-beta.9 — live Aerowinx PSX telemetry via the official [Navigraph Simlink Source SDK](https://github.com/navigraph/simlink-source-sdk).

## Build and run

Requires Rust 1.95 or newer. Beta 8 enables LTO, one codegen unit, symbol stripping and opt-level 3 for release builds. The updater now uses native WinHTTP and Windows TLS instead of compiling reqwest/rustls on Windows. Actual binary size and runtime behavior remain to be measured.

```sh
cargo build --release
cargo run --release
```

Windows executable: `target/release/PSX-Simlink-Bridge-Windows-x64.exe` (includes the PSX icon and matches the GitHub release asset name).

The Windows INI filename is always `PSX-Simlink-Bridge.ini`, regardless of the executable name. If it is absent, existing settings are loaded from `PSX-Simlink-Bridge-Windows-x64.ini` or `psx_simlink_bridge.ini` (in that order), and the legacy file is renamed when possible. The Cargo binary target currently uses the same name on other platforms; platform-specific packaging will be handled separately.

## Window position (Windows)

Since beta.9, the main window saves its position after an interactive move in `[Window]` (`x` and `y`, signed screen coordinates). On startup the saved position is clamped to the nearest available monitor's work area. Tray/headless startup does not overwrite the position. Window size and other settings are unchanged. Window position and multi-monitor behavior still require Windows testing.

## Connection and telemetry

Since beta.7, the position offset is no longer displayed in the main window. It remains configurable in Settings; the default and telemetry behavior are unchanged.

PSX defaults to 127.0.0.1:10747. The SDK discovers SimLink locally and via mDNS on the network, manages its connection independently of PSX, and handles reconnection and protocol rate limiting. The bridge registers as Aerowinx PSX.

New valid PSX `Qs121` position messages drive ownship emissions (typically around 5 Hz). Multiple positions received in one TCP read are coalesced to the latest state. The SDK applies its own 10 Hz limit and may coalesce or drop queued data; the bridge does not repeat old positions.

On Windows the bridge uses a native window and a persistent notification area icon with a green badge when both connections are active, or orange otherwise. Minimizing or closing the window hides it in the notification area; Exit stops the application. If Windows cannot register the tray icon, normal taskbar minimization remains available as a fallback. Settings, Debug and About are available from the window and tray menu. Debug shows recent SDK logs and telemetry diagnostics.

Settings (PSX host, port, offset and Start minimized) are stored in an INI alongside the executable. Default fills in all factory settings (127.0.0.1, port 10747, offset -17 m, Start minimized off); Save applies and persists them. Cancel discards unsaved changes. CLI options override the loaded values for the current launch. The Windows application has no console. On other platforms the console remains available.

RX counts valid PSX position messages; TX counts successful submissions to the SDK while connected, not confirmed network transmissions. Both are rolling five-second rates. Windows display data is refreshed every 500 ms and the main window is repainted only when displayed values change and it is visible. Verbose SDK logs are filtered when Debug is closed; the Windows PSX idle read timeout is 100 ms. Incoming telemetry remains event-driven, independent of display refresh.

Windows startup modes:
- Normal: window and tray icon.
- Start minimized: tray icon only.
- `--headless`: neither window nor tray icon, regardless of the INI setting. Intended for PSX Launcher. This replaces the former `--hide` argument. Settings displays a reminder below Start minimized.
- Starting the executable normally again restores an existing instance instead of launching a duplicate. Starting it again with `--headless` leaves the existing instance unchanged.

## Options

- `-ip HOST` / `--ip HOST`: PSX host.
- `-port PORT` / `--port PORT`: PSX port.
- `--offset METERS`: absolute position offset; default -17 m (forward), positive aft, zero unmodified.
- `--debug`: open the Debug window on Windows (unless `--headless` is set), or console diagnostics elsewhere.
- `--headless`: Windows-only hidden startup, without a tray icon.
- `--help`: usage.

The previous manual SimLink host and port options have been removed: discovery is handled by the official SDK. Displayed coordinates remain the original PSX coordinates.

## Updates (Windows)

Beta 8 uses [PSX-Updater 0.2.0](https://github.com/JamieJanssen/PSX-Updater), pinned to a Git commit. It checks this repository's public Releases API on startup without blocking telemetry. Settings > Check for updates is enabled by default; Save applies immediately and persists in the INI. Disabled and headless launches make no update requests. The popup offers Download, Later and Skip version. Download opens the compatible Windows x64 release asset in the browser. No automatic installation. macOS/console update UI is not integrated yet.

The displayed altitude now uses Qs562 indicated altitude, showing a dash until available. SimLink payload remains unchanged.

Development build: compilation, live testing and CPU measurements of this revision are pending. Existing PSX telemetry mappings are unchanged; G-force, pause and slew remain provisional. Traffic is not included.

Prebuilt binaries, when published, are available from the [Releases page](https://github.com/JamieJanssen/PSX-Simlink-Bridge-v2/releases).
