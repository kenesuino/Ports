<div align="center">

<img src="PORTS.svg" width="96" height="96" alt="Ports logo" />

# Ports

**Workspace-aware Windows desktop terminal manager with interactive ConPTY sessions and descendant-tracked localhost port control.**

[![Rust 2024](https://img.shields.io/badge/Rust-2024_Edition-b7410e?style=flat-square&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform Windows x64](https://img.shields.io/badge/Platform-Windows_10_%2F_11_(x64)-2d2d2d?style=flat-square&logo=windows&logoColor=white)](https://github.com/kenesuino/Ports)
[![Version 0.1.0](https://img.shields.io/badge/Version-0.1.0-4a7a5f?style=flat-square)](https://github.com/kenesuino/Ports)
[![GitHub Repository](https://img.shields.io/badge/GitHub-kenesuino%2FPorts-24292f?style=flat-square&logo=github)](https://github.com/kenesuino/Ports)

*100% pure Rust (`eframe` / `egui` + `portable-pty` + `vt100` + `windows-sys`) — zero WebView, zero Electron.*

</div>

---

## Why Ports?

Local full-stack development quickly turns into a tangle of anonymous terminal tabs and *"address already in use"* errors. **Ports** separates saved **workspace definitions** from **live OS processes**, attributes every loopback TCP socket back to the exact terminal that spawned it (including grandchildren inside Windows Job Objects), and surfaces live, waiting, and conflicted ports alongside interactive shells in one calm desktop workspace.

---

## Key Features

### Workspace-Scoped Terminal Management
- **Multi-Shell ConPTY Sessions** — Launch `pwsh`, `powershell`, `cmd`, or `wsl` (with optional distro selection) inside a custom `vt100`-backed hardware-accelerated terminal canvas.
- **Persistent Workspaces & Ad-Hoc Scope** — Organize repeatable multi-terminal workspace profiles, pin/unpin workspaces in the sidebar, launch extra named copies, and keep loose ad-hoc sessions grouped under **Other terminals** (`@other`).
- **Batch Lifecycle Controls** — Trigger **Start All**, **Stop All**, and **Restart All** with live `running/total · ports` counters per workspace.
- **Buffer Search & Scrollback** — Configurable scrollback (`100`–`100,000` lines), font sizing (`9px`–`20px`), smooth-sliding `Ctrl+F` output search, `Ctrl+Shift+C` screen copy, and clean ConPTY DSR (`\x1b[6n`) cursor handling.

### Descendant-Aware Localhost Port Control
- **True Process-Tree Attribution** — Assigns each PTY session to a Windows Job Object and correlates `GetExtendedTcpTable` IPv4/IPv6 listeners across all descendant processes.
- **Expected Ports & Conflict Detection** — Define expected ports (`3000, 5173`, etc.) per terminal definition to see waiting vs. live chips and automatic **conflict alerts** when an external process already occupies an expected port.
- **Smart Ports Inspector** — Filter listeners by port, process name, PID, custom label, terminal, or workspace (`listener_matches_query`), inspect **Managed** vs. collapsible **External** groups, assign persistent `:port` labels, copy URLs/PIDs in one click, open services in the browser, run manual or opt-in **Auto-Probe** HTTP `HEAD` health checks, and terminate runaway external listeners safely with PID + process creation-time verification.

### Calm Material UI & Refined Motion
- **Three Non-Neon Material Themes** — Switch live between **Material Black** (`#0d0d0d` default), **Material Gray** (`#161616`), and **Material Light** (`#fafafa`) with WCAG AA verified contrast and synchronized Windows 11 DWM chrome.
- **Frameless Borderless Chrome** — Custom `34px` Material title bar with Minimize / Maximize-or-Restore / Close controls, centered Command Palette search bar, and full 8-way borderless edge/corner resizing.
- **Smooth Collapsible Panels & Accordions** — Both the left **Workspaces** sidebar (`Ctrl+Shift+B`) and right **Ports Inspector** (`Ctrl+Shift+E`) collapse smoothly with `cubic_out` slide-fade transitions, persistent panel widths, rotating chevrons, sliding segmented switches, and full `reduced_motion` support.

### Security & Reliability
- **SHA-256 Command Fingerprinting** — Startup and restart commands in workspace profiles are fingerprinted with SHA-256 and require explicit review & approval before first execution or whenever modified.
- **Identity-Safe Termination** — Process termination refuses protected system/self PIDs and verifies `(pid, creation_time)` before killing.
- **Atomic Config & Recovery** — Persists state atomically to `%APPDATA%\Ports\config.json` with read-only recovery mode and automatic timestamped backup if malformed JSON is encountered.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+K` | Open Command Palette |
| `Ctrl+Shift+T` | Open new terminal in selected workspace |
| `Ctrl+Shift+B` | Toggle left Workspaces sidebar |
| `Ctrl+Shift+E` | Toggle right Ports Inspector |
| `Ctrl+F` | Search terminal scrollback buffer (`Esc` to close) |
| `Ctrl+W` / `Middle-click` | Close selected terminal |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous visible terminal |
| `Ctrl+1` .. `Ctrl+9` | Switch to visible terminal by position |
| `Ctrl+=` / `Ctrl+-` | Increase / decrease terminal font size |
| `Ctrl+/` | Toggle Keyboard Shortcuts sheet |
| `Ctrl+Shift+C` | Copy terminal screen contents |

---

## Installation

### Windows Installer (`.exe`)
Build or run the Inno Setup 6 installer (`dist\Ports-Setup-0.1.0.exe`):
- Supports **per-user installation** (`%LOCALAPPDATA%\Programs\Ports`, no admin elevation required) or **all-users installation** when elevated.
- Adds a Start Menu shortcut, optional Desktop shortcut, clean Windows **Installed Apps** uninstaller, and automatic upgrade close-handling.

### Build From Source

#### Prerequisites
- **Windows 10 / 11 (x64)** with ConPTY support
- **Rust toolchain** (edition `2024`, tested with `rustc 1.100+`)
- Optional: [**Inno Setup 6**](https://jrsoftware.org/isinfo.php) (`ISCC.exe`) to package the standalone `.exe` installer

#### Run & Verify

```powershell
git clone https://github.com/kenesuino/Ports.git
cd Ports

# Static analysis & strict lints
cargo clippy --all-targets --all-features -- -D warnings

# Run the test suite
cargo test

# Launch release build directly
cargo run --release
```

#### Build Standalone Windows Installer (`.exe`)

```powershell
# Compiles release binary + embeds PORTS.svg icon + packages dist\Ports-Setup-0.1.0.exe
.\installer\build-installer.ps1
```

---

## Configuration

Ports stores user settings, workspace profiles, port labels, and layout geometry in:

```text
%APPDATA%\Ports\config.json
```

All saves use write-sync-rename atomic replacement. If an invalid edit occurs externally, Ports enters read-only recovery mode without overwriting your file and lets you create a timestamped backup from **Preferences**.

---

## Architecture

| Module | Responsibility |
| :--- | :--- |
| [`src/main.rs`](src/main.rs) & [`build.rs`](build.rs) | Centered borderless viewport setup and build-time multi-size `.ico` generation from [`PORTS.svg`](PORTS.svg) |
| [`src/app.rs`](src/app.rs) | Application coordinator, background polling, keyboard shortcuts, and state persistence |
| [`src/ui/`](src/ui/mod.rs) | Modular panels: custom `title_bar`, `sidebar`, `header`, `inspector`, `status_bar`, `empty_state`, `modals`, and `motion` primitives |
| [`src/theme.rs`](src/theme.rs), [`src/icons.rs`](src/icons.rs), [`src/app_icon.rs`](src/app_icon.rs) | Semantic design palettes (`MaterialBlack`, `MaterialGray`, `CrispLight`), pure-Rust vector icons, and HiDPI SVG textures |
| [`src/native.rs`](src/native.rs) | Windows 11 DWM chrome (`DWMWA_USE_IMMERSIVE_DARK_MODE`, corner preference, border color) & path middle-elision |
| [`src/pty_session.rs`](src/pty_session.rs) & [`src/session_manager.rs`](src/session_manager.rs) | ConPTY spawning, Windows Job Object descendant tracking, DSR query handling, and UI wake-up hooks |
| [`src/shell_protocol.rs`](src/shell_protocol.rs) & [`src/terminal_widget.rs`](src/terminal_widget.rs) | Bounded OSC 777 prompt parser, `vt100` screen renderer, keyboard/AltGr/clipboard handling, and scrollback search |
| [`src/port_monitor.rs`](src/port_monitor.rs), [`src/process_control.rs`](src/process_control.rs), [`src/http_probe.rs`](src/http_probe.rs) | `GetExtendedTcpTable` IPv4/IPv6 loopback polling, conflict detection, identity-verified kills, and bounded HTTP probes |
| [`src/profiles.rs`](src/profiles.rs), [`src/config_store.rs`](src/config_store.rs), [`src/workspace_navigation.rs`](src/workspace_navigation.rs) | Workspace/terminal schemas, SHA-256 fingerprints, atomic `config.json` storage, and remembered navigation |
| [`installer/ports.iss`](installer/ports.iss) & [`installer/build-installer.ps1`](installer/build-installer.ps1) | Inno Setup 6 Windows `.exe` installer definition and PowerShell packaging script |

---

<div align="center">

**Repository:** [https://github.com/kenesuino/Ports](https://github.com/kenesuino/Ports)

</div>
