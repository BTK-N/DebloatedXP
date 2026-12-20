<p align="center"><img src="assets/logo.png" alt="DebloatedXP" width="140"></p>

<h1 align="center">DebloatedXP</h1>

<p align="center"><b>Your Windows 10 / 11 desktop, rebuilt in native Rust — fast, quiet, and free of bloat.</b><br>Custom taskbar, file manager, live video wallpapers, instant MFT search, Task Manager, Settings, and a full system debloater in one installer.</p>

<p align="center">
  <a href="https://github.com/BTK-N/DebloatedXP/releases/latest"><img src="https://img.shields.io/github/v/release/BTK-N/DebloatedXP?style=for-the-badge&logo=github&label=release&color=DC0C18" alt="Latest release"></a>
  <a href="https://github.com/BTK-N/DebloatedXP/releases"><img src="https://img.shields.io/github/downloads/BTK-N/DebloatedXP/total?style=for-the-badge&label=downloads&color=0078D4" alt="Downloads"></a>
  <a href="https://github.com/BTK-N/DebloatedXP/stargazers"><img src="https://img.shields.io/github/stars/BTK-N/DebloatedXP?style=for-the-badge&logo=github&color=E3B341" alt="Stars"></a>
</p>
<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D4?style=flat-square" alt="Windows 10 | 11 x64">
  <img src="https://img.shields.io/badge/made%20with-Rust-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Made with Rust">
  <img src="https://img.shields.io/badge/no-.NET%20%C2%B7%20Electron%20%C2%B7%20WebView2-6E5494?style=flat-square" alt="No .NET, Electron, or WebView2">
  <img src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-555?style=flat-square" alt="License">
</p>

<p align="center">
  <a href="https://github.com/BTK-N/DebloatedXP/releases/latest"><b>⬇ Download DebloatedXP.exe</b></a> ·
  <a href="#install">Install</a> ·
  <a href="#whats-inside">What's inside</a> ·
  <a href="#themes--ui">Themes & UI</a> ·
  <a href="#remove--rollback">Remove</a>
</p>

> [!WARNING]
> **Read this first.** DebloatedXP hides the stock Windows taskbar, replaces Windows Search / Task Manager / file handling (depending on what you tick), and can disable telemetry services or startup items. `DebloatedXP.exe` is unsigned, so SmartScreen will warn on first run. A System Restore point is created automatically before installing, and every reversible change is journaled for one-click uninstall.

## Why DebloatedXP

<table>
<tr>
<td width="33%" valign="top">⚡ <b>Native & Instant</b><br>Written in Rust on Win32, Direct3D 11, and GPUI: MFT disk search answers in milliseconds and folder windows open immediately without Electron or WebView2 bloat.</td>
<td width="33%" valign="top">🪶 <b>Tiny Memory Footprint</b><br>Full shell suite (<code>topbar</code> + <code>reshell</code> + <code>rs-launcher</code>) runs around ~16 MB private RAM, and the hardware-decoded wallpaper runtime trims to ~3 MB Working Set.</td>
<td width="33%" valign="top">↩️ <b>Reversible by Default</b><br>Original registry keys, service startup types, and startup approvals are saved before any tweak is applied. One click on <b>Uninstall / Rollback</b> restores Windows.</td>
</tr>
<tr>
<td width="33%" valign="top">🎬 <b>Built-in Live Wallpapers</b><br>Includes <code>DXP Wallpaper</code> with hardware video decode (H.264/HEVC/AV1), GIFs, and auto-pause during fullscreen games — without needing Wallpaper Engine.</td>
<td width="33%" valign="top">🧹 <b>Deep Debloat + Monitor</b><br>Standalone <code>DebloatedXP Debloater</code> app plus checklist controls to disable non-essential Microsoft services and startup apps while picking what to keep.</td>
<td width="33%" valign="top">🎨 <b>Unified Dark/Themed UI</b><br>9 built-in themes (including Sukuna, Ruby, Floating Dock, Tiling, White Road, Terminal, Win98, Win7), themed modal popups, custom desktop/icon context menus, and 6 languages.</td>
</tr>
</table>

## Install

1. Download `DebloatedXP.exe` from the [latest release](https://github.com/BTK-N/DebloatedXP/releases/latest) (Windows 10/11 x64).
2. Run `DebloatedXP.exe` (it prompts for administrator elevation via UAC).
3. Choose either:
   - **Express (recommended):** Installs the core suite (`rust-search`, `rtaskmgr-win32`, `topbar` + `reshell`, `dxp-files`, `dxp-wallpaper`, `wiztree`, `photoview`, `rust-settings`, and `debloater`).
   - **Custom:** Tick or untick individual tools, and click **⚙** on configurable items (`topbar`, `disable-startup`, `disable-ms-services`) to customize what gets kept enabled before applying.
4. **Try without installing:** From the welcome screen you can launch a temporary 15-minute bar trial; closing it restores the stock Windows taskbar cleanly.

**Languages:** Switchable in the installer corner menu, **Bar settings → Language**, or **Settings → Personalization** (`English`, `Русский`, `日本語`, `Português (Brasil)`, `简体中文`, `Čeština`). Saved in `%ProgramData%\WinRust\lang.txt`.

## What's Inside

| Component | What you get | System changes |
|---|---|---|
| **rust-search** | Instant NTFS MFT file search (`Alt+Space` / `Win+S`), enhanced `Win+R` Run mode (history, tab completion, `Ctrl+Shift+Enter` as admin), inline calculator, quick `kill <app>`, and sandboxed mod store (`mods`) | Disables `WSearch` service, blocks `SearchHost.exe` via IFEO, hides taskbar search clutter |
| **rtaskmgr-win32** | Native Rust Task Manager (`Ctrl+Shift+Esc`) with **Speed** profiles (`Game` / `Work`), standby RAM purger, boot-slowdown trace, DPC/driver latency view, startup manager, and `rs-du` disk cleaner | Redirects `taskmgr.exe` cleanly via IFEO (system binary stays untouched) |
| **topbar** + **ReShell** | Replacement taskbar (`topbar.exe`) with themed Bar Settings (`Position`, `Size`, `Theme`, `Opacity`, `Buttons`, `Multi-monitor`), Start menu, notifications, clock/Wi-Fi/volume flyouts, and custom themed DebloatedXP popups. `reshell.exe` provides desktop/window hotkeys (`Win+Ctrl+1/2/3`, `Win+\``, `Win+1..9`, `Win+D`, `Win+I`, `Win+E`, native `Win+Shift+S` snipping passthrough), taskbar watchdog, and custom themed desktop + icon right-click menus | Hides the stock Windows taskbar while preserving Explorer's desktop icons (`SysListView32`); restores stock taskbar automatically on exit or uninstall |
| **dxp-files** | High-speed GPUI file manager (`C:\Program Files\DXPFiles\dxp-files.exe`) with tabs, dual panes, ZIP/7z archive browsing, built-in `dxp-look` (DirectLook) quick preview, file converter, and custom Open/Save dialogs (`dxp_files_dialog.dll`) | Routes folder opens, drives, Recycle Bin, This PC, and `Win+E` to `dxp-files`; keeps `explorer.exe` desktop shell intact |
| **dxp-wallpaper** | Hardware-accelerated live wallpaper engine (`Direct3D 11` + `Media Foundation`) supporting MP4/MKV/WEBM (`H.264/HEVC/AV1`), animated GIFs, 8K images, and auto-pause in fullscreen games/apps | Installs to `Program Files\DXPWallpaper` with a logon restore task and Start menu shortcut |
| **wiztree** | Instant MFT disk-space treemap analyzer (`DebloatedXP Disk`) | Installed binary + elevated Start menu shortcut |
| **photoview** | Fast EXIF-aware image viewer (`DebloatedXP Photo Viewer`) | Registered under **Open with** for common image formats |
| **rust-settings** | Native Rust Settings (`Win+I`): Display, Sound, Network/Wi-Fi, Bluetooth, Power, Night Light, Personalization, Right-click context menu filter, and Updates | Redirects `Win+I` and bar links; rare system-only URIs still open Windows Settings cleanly |
| **debloater** | Standalone **DebloatedXP Debloater** dashboard to monitor, disable, or clean telemetry tweaks, Store bloat apps, startup apps, and services on demand | Installed to `Program Files\debloater`; only applies changes when you click **Apply / Disable / Delete** |
| **disable-startup** *(optional)* | Bulk-disables startup Run entries, scheduled tasks, and UWP startup tasks (`⚙` opens checklist to keep selected apps enabled) | Saves prior startup approval/enabled state so uninstall restores everything |
| **disable-ms-services** *(optional)* | Disables non-essential Microsoft services such as telemetry, maps, error reporting, and companion services (`⚙` opens checklist; core OS & third-party services are excluded) | Saves original service start modes before changing; restored on uninstall |
| **debloat** *(CLI / Speed)* | Reversible policy & service debloat: Copilot, Recall, telemetry, Start/Settings ads, Edge background mode, Game Bar DVR, plus opt-in `updaters`, `ntfs`, `dns`, `background`, `vbs` groups | Run via CLI (`DebloatedXP.exe install debloat --yes`) or Task Manager **Speed** tab |
| **purge** *(CLI only)* | Permanent Tiny11-style removal of bundled Store junk apps (Clipchamp, News, Weather, Xbox overlays, Teams, Cortana, Skype, Widgets) and telemetry tasks (`--onedrive`, `--edge` optional) | **Irreversible** — excluded from Express/bulk install (`DebloatedXP.exe install purge --yes`) |

## Themes & UI

Open **Bar settings** from the gear icon on the bar (or right-click the bar → **Bar settings**) to customize:
- **Themes:** `Normal`, `Terminal`, `Floating dock`, `Tiling`, `White road`, `Ruby`, `Windows 98` *(BETA)*, `Windows 7` *(BETA)*, and `Sukuna`.
- **Custom Colors & Saved Looks:** Override any of the 7 palette slots (`Background`, `Lines`, `Hover`, `Pressed`, `Accent`, `Text`, `Secondary text`), save presets, and adjust bar opacity (`40% – 100%`).
- **Position & Size:** Dock bar on `Bottom`, `Top`, `Left`, or `Right`, toggle auto-hide + delay (`0.5s – 5s`), and scale bar, icon, and text sizes live.
- **Popups & Context Menus:** Confirmation dialogs and desktop/icon right-click menus automatically follow the active DebloatedXP theme palette.

## Remove / Rollback

- Open **DebloatedXP** (installed copy in `Program Files\DebloatedXP\DebloatedXP.exe` or downloaded `DebloatedXP.exe`) and click **Remove / Rollback** — or uninstall via **Windows Settings → Apps → Installed apps → DebloatedXP**.
- Everything reversible (Windows taskbar, `WSearch`, `taskmgr.exe`, folder associations, services, startup apps, policies) is restored to its pre-install state.
- **Emergency recovery:** If your desktop ever ends up without a bar or taskbar, press `Ctrl+Alt+Del` → **Task Manager** → Run `explorer.exe`.

---

## For Developers

### Repository Layout
```text
src/                 Installer GUI & CLI (DebloatedXP.exe)
common/              winrust-common: i18n macros, themes/palettes, themed popups, registry, MFT & startup helpers
ReShell/             Desktop hotkeys, taskbar watchdog, themed desktop & desktop-icon context menus
plugins/             topbar, rtaskmgr-win32, rs-du, rust-search, rust-settings, debloater, debloat, purge, wiztree, photoview
apps/dxp-files/      GPUI file manager suite (dxp-files, dxp-look, dxp_files_dialog.dll)
apps/dxp-wallpaper/  Direct3D 11 / Media Foundation live wallpaper suite
scripts/             Build, plugin refresh, and release helper scripts
tools/               Manifest signing utility (winrust-sign)
```

### Build from Source
Requires Windows 10/11 x64 and stable Rust (`1.85+`, MSVC toolchain):

```powershell
# Run workspace & search tests
cargo test --workspace
cargo test --manifest-path plugins\rust-search\Cargo.toml

# Build all plugins + apps into payload\ and bundle target\release\DebloatedXP.exe
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
```

### CLI Usage
Run from an **elevated (Administrator)** terminal:
```powershell
DebloatedXP.exe list
DebloatedXP.exe install all --yes
DebloatedXP.exe install <plugin>... --yes
DebloatedXP.exe uninstall <plugin>
DebloatedXP.exe rollback --yes
DebloatedXP.exe try 15
DebloatedXP.exe autoupdate
```

## License

Licensed under either [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option.
