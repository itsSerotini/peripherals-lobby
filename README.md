# Peripherals Lobby

> [!WARNING]
> **Use at your own risk.** This project talks to peripheral firmware through **unofficial**
> protocols obtained by reverse engineering (the vendor driver's code, USB traffic captures and
> testing). It **writes settings directly into the devices' memory** (headset EQ, mouse DPI/polling,
> keyboard Fn layer and lighting).
>
> - A wrong command can leave a device with an unwanted configuration that may only be undone with
>   the original software or a factory reset.
> - Firmware updates may change the protocols without notice.
> - The diagnostic tools (`probe.exe`, `pstune.exe`) include commands that **write** to the device
>   (see [Usage](#usage)).
> - Independent project, **not affiliated** with Sony, MonsGeek/Akko, Solakaka or Delux. Trademarks
>   belong to their respective owners.
> - No warranty of any kind.

A Windows tray app that shows the **battery of several wireless peripherals in a single icon** and
brings together, in one panel, the **settings** that normally require a separate app per vendor.
It removes the hassle of opening three different programs just to check how much battery is left in
your mouse, keyboard and headset.

![Platform](https://img.shields.io/badge/platform-Windows-0078D6) ![Language](https://img.shields.io/badge/Rust-no%20dependencies-orange)

---

## Key features

- **One tray icon** with a level "pill" per connected device (green/yellow/red, blue while
  charging); tooltip with the values.
- **"Devices" panel** (PlayStation Link style): connected/disconnected, last reading,
  **USB cable · Charging** state, removal of old devices.
- **Automatic detection** when a device is plugged in or removed (on any port) and after resuming
  from sleep; periodic refresh at a configurable interval.
- **Low battery alert** (Windows notification).
- **Per-device settings pages:**
  - **PULSE Elite:** EQ presets (including *Volume+* and *Music*), 5-band EQ in *Custom* mode,
    sidetone (hear your own voice), microphone mute.
  - **Solakaka E9 Pro:** DPI (6 levels), 125–8000 Hz polling rate, lift-off distance, angle snap,
    motion sync, ripple control, power options and lighting effects.
  - **MonsGeek/Akko FUN60:** **Fn layer** remapping (record a key/shortcut, media, system, lighting,
    connection, profile, arrows, *WASD as arrows*, factory reset) and built-in lighting effects with
    brightness/speed.
  - **8BitDo Ultimate (2.4G / Bluetooth):** button remapping (including the P1/P2 back paddles),
    trigger and stick dead zone / travel, vibration strength per motor, factory reset of the profile.
    Works over the USB cable **and the 2.4 GHz receiver** (the vendor app only allows the cable).
    The controller pauses for ~3–5 s while a change is written (it leaves gamepad mode to save).
- **Languages:** Portuguese, English and Spanish (follows the Windows language or a manual choice).
- **Settings:** start with Windows, show disconnected devices, language, refresh interval,
  low battery alert threshold.
- **Lightweight:** single executable (~350 KB), ~2 MB of private memory.

### Supported devices

| Device | Connection | Battery | Settings |
|---|---|---|---|
| Sony PULSE Elite | PlayStation Link adapter | ✅ (via the Sony driver) | ✅ |
| Solakaka E9 Pro | 2.4 GHz receiver / USB cable | ✅ (on the cable: "Charging" only) | ✅ |
| MonsGeek/Akko FUN60 (tested: FUN60 MAX) | 2.4 GHz receiver / USB cable | ✅ (on the cable: "Charging" only) | ✅ |
| Mice with the XCTECH `249A:5C2F` receiver (tested: Delux M500) | 2.4 GHz receiver | ✅ | — |
| 8BitDo Ultimate wireless controller for PC (`2DC8:3106`) | 2.4 GHz receiver / USB cable | — (not reported, neither by XInput nor by the vendor protocol) | ✅ (cable and receiver) |

---

## Tech stack

- **Rust** (2021 edition), **no external crates** — Win32 calls declared by hand
  (`user32`, `gdi32`, `shell32`, `advapi32`, `setupapi`, `hid`, `dwmapi`, `shcore`).
- **Win32 HID** (`HidD_SetFeature`/`GetFeature`, input reports) for the mouse and keyboard.
- **`sony_pslink_api.dll`** (installed by Sony's *PS Link Driver*) for the PULSE Elite.
- Hand-drawn UI: custom anti-aliased rasterizer (`src/gfx.rs`) + GDI text.
- **PowerShell** for the install script.
- **C / 32-bit MSVC** only for the `tools/hidspy` capture tool (optional).

---

## Download (no build needed)

1. Grab the latest **`PeripheralsLobby-vX.Y.Z.zip`** from the
   [Releases page](https://github.com/itsSerotini/peripherals-lobby/releases/latest) and extract it.
2. Right-click **`install.ps1`** → *Run with PowerShell* (or run
   `powershell -ExecutionPolicy Bypass -File .\install.ps1` in that folder).

Nothing else is needed: the exe only uses DLLs that ship with Windows 10/11 (the C runtime is linked
statically). Only the **PULSE Elite** needs Sony's *PS Link Driver*. The exe is not code-signed, so
Windows SmartScreen may warn on first run (*More info → Run anyway*).

## Building from source

### Prerequisites

- **Windows 10/11 x64.**
- **Rust** (`stable-x86_64-pc-windows-msvc` toolchain) — <https://rustup.rs>.
- **Visual Studio Build Tools / Visual Studio 2022** with the C++ workload (MSVC linker).
- For the **PULSE Elite**: Sony's **PS Link Driver** installed (the Sony app does not need to be running).
- No environment variables are required.

### Step by step

```powershell
git clone https://github.com/itsSerotini/peripherals-lobby.git
cd peripherals-lobby
```

1. **Build:**

   ```powershell
   cargo build --release
   ```

   Release builds (GitHub Actions) set `RUSTFLAGS=-C target-feature=+crt-static` so the exe does not
   need the Visual C++ Redistributable; plain `cargo build` links it dynamically.

2. **Copy the executables to `dist\`** (the installer reads from there):

   ```powershell
   Copy-Item .\target\release\PeripheralsLobby.exe, .\target\release\probe.exe, .\target\release\pstune.exe .\dist\ -Force
   ```

3. **Install and launch:**

   ```powershell
   powershell -ExecutionPolicy Bypass -File .\install.ps1
   ```

   The script copies the app to `%LOCALAPPDATA%\Programs\PeripheralsLobby`, launches it and prints the
   startup entry. It also stops and removes the old version (*Battery Lobby*), if present.

> **Tip:** on Windows 11 the icon may end up in the hidden tray area. Pin it under
> *Settings → Personalization → Taskbar → Other system tray icons*.

---

## Usage

### Day to day

| Action | Result |
|---|---|
| Hover the icon | Tooltip with each device's battery |
| Left click | Opens the *Devices* panel |
| **›** on a row | Opens that device's settings page |
| **⚙** in the panel footer | Opens *Settings* |
| Right click | Menu: *Refresh now*, *Settings*, *Exit* |

Preferences are stored in `HKCU\Software\PeripheralsLobby`.

### App command line

```powershell
PeripheralsLobby.exe --dump-icons    # renders sample icons and panels to .\icon-samples\
PeripheralsLobby.exe --e9-selftest   # resends the saved settings to the E9 Pro and writes e9-selftest.txt
```

### Diagnostic tools (`dist\`)

> [!CAUTION]
> Commands marked with ✏️ **write to the device**.

```powershell
probe.exe [seconds] [VIDs in hex...]    # lists HID collections and listens for reports (e.g. probe.exe 15 249A)
probe.exe 1 04F3 feat                   # reads feature reports from the E9 Pro receiver (read-only)
probe.exe kbread                        # reads the FUN60 id, lighting and Fn layer (read-only)
probe.exe kbwired <PID hex>             # explores the keyboard connected by cable
probe.exe kbtest                        # ✏️ rewrites lighting/Fn+Esc and restores them (test)
probe.exe kbwasd                        # ✏️ tests WASD→arrows and restores
probe.exe kbone <index> <HID>           # ✏️ writes one Fn key and restores it
probe.exe 1 3151 kb <hex bytes...>      # sends a command to the FUN60 through the receiver and reads the reply
probe.exe 1 04F3 e9 <cmd> <hex data>    # ✏️ sends a command to the E9 Pro
probe.exe u2 read [file]                # reads the 8BitDo Ultimate config (switches it to config mode for ~3 s)
probe.exe u2 write <file>               # ✏️ writes a saved 8BitDo config (1652 bytes) back
probe.exe u2 trig <0|1> <start> <end>   # ✏️ sets a trigger range (0..255) and reads it back

pstune.exe                              # reads all PULSE Elite settings
pstune.exe set <req hex> <hex bytes>    # ✏️ sends a raw command to the PULSE Elite
```

---

## Project structure

```text
peripherals-lobby/
├── Cargo.toml              # package and binaries (PeripheralsLobby, probe, pstune)
├── install.ps1             # installs to %LOCALAPPDATA%\Programs\PeripheralsLobby
├── dist/                   # executables used by the installer
├── src/
│   ├── main.rs             # tray, periodic scan, settings threads
│   ├── devices.rs          # detection and battery reading for each device
│   ├── flyout.rs           # panel and settings pages
│   ├── pslink.rs           # PULSE Elite through sony_pslink_api.dll
│   ├── e9.rs               # Solakaka E9 Pro protocol
│   ├── kb.rs / kbmap.rs    # MonsGeek FUN60 protocol and tables
│   ├── i18n.rs             # PT/EN/ES translations
│   ├── settings.rs         # preferences and start with Windows
│   ├── hid.rs / win.rs     # Win32 FFI (HID, windows, GDI, registry)
│   ├── gfx.rs / icon.rs    # rasterizer and tray icon
│   └── bin/
│       ├── probe.rs        # HID diagnostics
│       └── pstune.rs       # PULSE Elite diagnostics
└── tools/
    ├── hidspy/             # proxy hid.dll (C) used to capture the E9 Pro protocol
    └── check-rename.ps1    # checks the Battery Lobby → Peripherals Lobby migration
```

---

### Publishing a release

Push a version tag; `.github/workflows/release.yml` builds on Windows and attaches the zip and the exe
to a new GitHub Release:

```powershell
git tag v1.0.0
git push origin v1.0.0
```

## Contributing

1. Open an *issue* describing the device or the problem:
   <https://github.com/itsSerotini/peripherals-lobby/issues>.
2. To **add a device**, include the output of `probe.exe 15 <VID>` (VID/PID, HID collections and
   reports) and how the official software reads the battery, if you know.
3. Fork the repo, create a branch, keep the project **free of external dependencies** and open a
   *pull request*.
4. Before submitting, build with `cargo build --release` and check the visuals with `--dump-icons`.
