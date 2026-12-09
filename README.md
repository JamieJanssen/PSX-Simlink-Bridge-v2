# PSX Simlink Bridge

Version 2.0.0-beta.11 (Windows x64 and macOS ARM64) — live Aerowinx PSX telemetry via the official [Navigraph Simlink Source SDK](https://github.com/navigraph/simlink-source-sdk).

## Download

Download the latest version:

- [Windows x64 (.exe)](https://github.com/JamieJanssen/PSX-Simlink-Bridge-v2/releases/latest/download/PSX-Simlink-Bridge-Windows-x64.exe)
- [macOS ARM64 (.zip)](https://github.com/JamieJanssen/PSX-Simlink-Bridge-v2/releases/latest/download/PSX-Simlink-Bridge-macOS-arm64.zip)

[All releases](https://github.com/JamieJanssen/PSX-Simlink-Bridge-v2/releases)

The direct links are version-independent and require both assets to be available in the release marked Latest by GitHub. GitHub excludes pre-releases from these links.

## Building from source

Requires Rust 1.95 or newer. Run the following commands from the repository root.

### Windows (x64)

```cmd
git pull
cargo build --release
```

Output: `target/release/PSX-Simlink-Bridge-Windows-x64.exe`

### macOS (Apple Silicon)

Requires native ARM64 Rust, Xcode Command Line Tools and the root `psx.icns`.

```bash
git pull
./build_macos.sh
```

Output:

- `target/macos/PSX Simlink Bridge.app`
- `target/macos/PSX-Simlink-Bridge-macOS-arm64.zip`

The build script automatically creates, ad-hoc signs, verifies and packages the application.

Both platforms use the version defined in `Cargo.toml`.

### Build details

The release profile uses LTO, one codegen unit, symbol stripping and opt-level 3. Windows uses native WinHTTP and Windows TLS for update checks. The Windows executable includes the PSX icon and matches the GitHub release asset name.

The Windows INI filename is always `PSX-Simlink-Bridge.ini`, regardless of the executable name. If it is absent, existing settings are loaded from `PSX-Simlink-Bridge-Windows-x64.ini` or `psx_simlink_bridge.ini` (in that order), and the legacy file is renamed when possible.

The macOS build compiles Rust and native Objective-C/AppKit, renames the Cargo binary inside the app bundle, and packages it using ditto. The deployment target is macOS 13.0 (not yet validated on that version). Intel/Universal builds are not included. Ad-hoc signing is not notarization; Gatekeeper may still block downloaded builds.

Both platforms use the same Rust PSX/SDK worker and telemetry parser.

## macOS interface and preferences

Native AppKit window and menu-bar status item with green/orange badge. Click the status item for Show / Hide Window, Settings, Debug, About and Quit. Closing or minimizing the window keeps the bridge running. Start minimized opens only the status item. `--headless` creates no main window, status item or Dock icon. If updates are enabled and a compatible newer release is found, only the update panel appears; the bridge remains headless after dismissal. AppKit is initialized only when that panel is needed. A per-user advisory lock prevents duplicates; normal relaunch requests the existing GUI to show, but a headless instance stays headless.

Settings are stored in UserDefaults, domain `com.jamiejanssen.psxsimlinkbridge.v2`, not an INI. AppKit saves the main window frame natively and restores it on an available display. Save applies immediately, Default fills factory values, Cancel discards edits. CLI overrides are session-only unless explicitly saved in Settings.

PSX Launcher executable and arguments:

```sh
"/Applications/PSX Simlink Bridge.app/Contents/MacOS/PSX-Simlink-Bridge-macOS-arm64" --headless
```

## Window position (Windows)

Since beta.9, the main window saves its position after an interactive move in `[Window]` (`x` and `y`, signed screen coordinates). On startup the saved position is clamped to the nearest available monitor's work area. Tray/headless startup does not overwrite the position. Window size and other settings are unchanged. Window position and multi-monitor behavior still require Windows testing.

## Connection and telemetry

Since beta.7, the position offset is no longer displayed in the main window. It remains configurable in Settings; the default and telemetry behavior are unchanged.

PSX defaults to 127.0.0.1:10747. The SDK discovers SimLink locally and via mDNS on the network, manages its connection independently of PSX, and handles reconnection and protocol rate limiting. The bridge registers as Aerowinx PSX.

New valid PSX `Qs121` position messages drive ownship emissions (typically around 5 Hz). Multiple positions received in one TCP read are coalesced to the latest state. The SDK applies its own 10 Hz limit and may coalesce or drop queued data; the bridge does not periodically repeat old positions. Since Windows beta.10 / macOS beta.2, one initial ownship submission is made as soon as the current PSX session has complete required flight data and SimLink is connected, even if no new Qs121 arrives. SimLink reconnects trigger a new initial submission; PSX reconnects discard the old state. Failed initial submissions retry on fresh positions or at most once per second while idle. After successful initialization, transmission remains event-driven.

On Windows the bridge uses a native window and a persistent notification area icon with a green badge when both connections are active, or orange otherwise. Minimizing or closing the window hides it in the notification area; Exit stops the application. If Windows cannot register the tray icon, normal taskbar minimization remains available as a fallback. Settings, Debug and About are available from the window and tray menu. Debug shows recent SDK logs and telemetry diagnostics.

Settings (PSX host, port, offset and Start minimized) are stored in an INI alongside the executable. Default fills in all factory settings (127.0.0.1, port 10747, offset -17 m, Start minimized off); Save applies and persists them. Cancel discards unsaved changes. CLI options override the loaded values for the current launch. Windows and macOS have native interfaces; the console remains available on other platforms.

RX counts valid PSX position messages; TX counts successful submissions to the SDK while connected, not confirmed network transmissions. Both are rolling five-second rates. Windows display data is refreshed every 500 ms and the main window is repainted only when displayed values change and it is visible. Verbose SDK logs are filtered when Debug is closed; the Windows PSX idle read timeout is 100 ms. Incoming telemetry remains event-driven, independent of display refresh.

Windows startup modes:
- Normal: window and tray icon.
- Start minimized: tray icon only.
- `--headless`: neither window nor tray icon, regardless of the INI setting. Intended for PSX Launcher. This replaces the former `--hide` argument. Settings displays a reminder below Start minimized.
- Starting the executable normally again restores an existing GUI instance instead of launching a duplicate; an existing headless instance stays headless. Starting it again with `--headless` leaves the existing instance unchanged.

## Options

- `-ip HOST` / `--ip HOST`: PSX host.
- `-port PORT` / `--port PORT`: PSX port.
- `--offset METERS`: absolute position offset; default -17 m (forward), positive aft, zero unmodified.
- `--debug`: open the Debug window on Windows/macOS (unless `--headless` is set), or console diagnostics elsewhere.
- `--headless`: Windows/macOS hidden startup, without a main window or tray/status icon; update alerts still appear if enabled.
- `--help`: usage.

The previous manual SimLink host and port options have been removed: discovery is handled by the official SDK. Displayed coordinates remain the original PSX coordinates.

## Updates (Windows and macOS)

Beta 8 uses [PSX-Updater 0.2.0](https://github.com/JamieJanssen/PSX-Updater), pinned to a Git commit. It checks this repository's public Releases API on startup without blocking telemetry. Settings > Check for updates is enabled by default; Save applies immediately and persists in the INI (Windows) or UserDefaults (macOS). Disabled launches make no update requests, including headless launches. Since beta.11, enabled headless launches check for updates and display only the update panel if needed. The popup offers Download, Later and Skip version. Download opens the compatible asset in the browser. No automatic installation. macOS beta.1 uses the same pinned updater 0.2.0 and its existing non-Windows reqwest/rustls backend, native AppKit panel and UserDefaults preferences. Console-only builds have no updater.

Windows and macOS share a version from beta.11 onward but assets may be published independently: tags use semantic versions (e.g. `v2.0.0-beta.11`) and the updater selects only releases containing its exact platform asset (`PSX-Simlink-Bridge-Windows-x64.exe` or `PSX-Simlink-Bridge-macOS-arm64.zip`). Do not reuse a version for a different build of the same platform. The final stable release can contain both assets.

The displayed altitude now uses Qs562 indicated altitude, showing a dash until available. SimLink payload remains unchanged.

macOS beta.1 built successfully and live telemetry was confirmed after a new position message. The initial-send fix in macOS beta.2 / Windows beta.10 still requires live testing, including both connection orders and reconnects. Beta.11 headless update alerts and unified versioning require testing on both platforms. The shared-worker refactor requires a Windows regression build. Existing PSX telemetry mappings are unchanged; G-force, pause and slew remain provisional. Traffic is not included.

