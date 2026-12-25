<p align="center">
  <img src="assets/idm-rs.png" alt="IDM-RS Logo" width="110" />
</p>

<h1 align="center">IDM-RS — Internet Download Manager for Linux</h1>

<p align="center">
  A fast, pure-Rust recreation of the classic Windows <strong>Internet Download Manager (IDM)</strong> experience for Linux — featuring multi-connection segmented downloads, YouTube &amp; streaming video/audio capture, smart browser integration, Queue Scheduler, Site Grabber, and authentic IDM UI/UX.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-v0.8.1-blue?style=flat-square" alt="Version" />
  <img src="https://img.shields.io/badge/built%20with-Rust-orange?style=flat-square&logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/UI-egui%20%2F%20eframe-2b8a3e?style=flat-square" alt="egui/eframe" />
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20x64-informational?style=flat-square" alt="Linux & Windows" />
  <img src="https://img.shields.io/badge/browsers-Chrome%20%7C%20Brave%20%7C%20Edge%20%7C%20Firefox-5c7cfa?style=flat-square" alt="Browsers" />
</p>

<p align="center">
  <img src="docs/screenshots/home.png" alt="IDM-RS Main Window" width="900" />
</p>

---

## Screenshots

### Main Window &amp; Queue Scheduler
| Main Downloads Window | Queue Scheduler |
| :---: | :---: |
| <img src="docs/screenshots/home.png" alt="IDM-RS Home" width="460" /> | <img src="docs/screenshots/scheduler.jpg" alt="IDM-RS Scheduler" width="460" /> |
| Classic IDM 6.37 toolbar, category tree, grid lines, integrated `Ctrl+F` search, multi-select, and custom icons. | Multiple queues, one-time &amp; periodic schedules, weekday selector, retry counts, and per-queue file lists. |

### Browser Video Capture &amp; Download Popup Flow
| Floating Quality Selector | Download Video / Audio Info Popup |
| :---: | :---: |
| <img src="docs/screenshots/browser-overlay.png" alt="Floating Download Video Button" width="380" /> | <img src="docs/screenshots/video-info-popup.png" alt="Download Video Info Popup" width="460" /> |
| Smart floating pill on YouTube, Facebook, Instagram, TikTok, X, Reddit, Vimeo, Twitch, SoundCloud, and HTML5 players (`2160p 4K` to `360p MP4`, `MP3 320k`, `M4A`). | Opens only the standalone popup dialog (never interrupting you with the full home window), with automatic category &amp; path memory. |

### Real-Time Multi-Segment Progress Window
| Expanded View (8 Parallel Connections) | Compact View |
| :---: | :---: |
| <img src="docs/screenshots/progress-expanded.png" alt="Multi-Segment Download Progress" width="430" /> | <img src="docs/screenshots/progress-compact.png" alt="Compact Progress Window" width="430" /> |
| Signature glossy green overall bar, segmented blue/red connection map, live per-connection speeds, Speed Limiter tab, and completion options. | Toggle between compact and detailed views anytime with `<< Hide details` / `Show details >>`. |

---

## Key Features (`v0.8.1`)

| Area | Highlights |
| :--- | :--- |
| **Multi-Connection Engine** | Dynamic HTTP/HTTPS `Range` segmentation with work-stealing, automatic `HTTP 429` / `503` adaptive concurrency backoff, response &amp; stall timeouts, lock-free positional writes (`FileExt::write_all_at`), and atomic `.idmpart` finalization. |
| **Pause &amp; Resume Persistence** | Saves exact segment boundaries &amp; progress to `~/.local/share/idm-rs/state.json` so interrupted or paused downloads resume right where they stopped. |
| **Video &amp; Audio Streaming** | Direct multi-connection segmented downloads when supported, with automatic `yt-dlp` fallback featuring live multi-stream progress tracking (`video` + `audio` + `ffmpeg` merge) and quality picker (`Best`, `2160p`, `1440p`, `1080p`, `720p`, `480p`, `360p`, `MP3 320k`, `M4A`). |
| **Browser Integration** | Native messaging host (`idm-rs-host`) + MV3 extension for **Google Chrome, Chromium, Brave, Microsoft Edge, Vivaldi, and Firefox**. Intercepts downloads with cookies, `Referer`, and `User-Agent`, plus right-click **"Download with IDM-RS"**. |
| **Classic IDM UI/UX** | Rounded desktop chrome, IDM 6.37 thin-line outlined toolbar icons, light floating scrollbars, table grid lines, queue clock badge (shown only on active/queued items), `Shift+Click` / `Shift+Right-Click` / `Ctrl+Click` / `Ctrl+A` multi-select, and Menu Bar search (`Ctrl+F`). |
| **Smart Popups** | Standalone **Download File Info**, **Live Progress**, **Download Complete**, and **Duplicate Download Link Detected** dialogs — running independently without forcing the main window to open. |
| **Power Tools** | **Queue Scheduler**, **Site Grabber**, **Batch Download** (wildcards), **Global &amp; Per-Download Speed Limiter**, **Task Properties**, and background **Clipboard Monitor** (non-blocking on Wayland). |

---

## Download &amp; Install (Pre-Built — No Source Clone Needed)

Grab the ready-to-install packages from **[GitHub Releases](https://github.com/detective01-tech/IDM-RS-Inter-Download-Manager-/releases/latest)**.

Release binaries built via GitHub Actions target **`ubuntu-22.04` (`glibc 2.35`)**, supporting **Debian 12+, Ubuntu 22.04+, Zorin OS 17+, Linux Mint 21+, Pop!_OS, Kali, Arch Linux, Manjaro, EndeavourOS, CachyOS, Fedora, and openSUSE**.

### Windows 10 / 11 (x64)
- **One-click Installer (`.exe`):** Download and run **`IDM-RS-0.8.1-Setup-x64.exe`** (installs to `%LOCALAPPDATA%\Programs\IDM-RS` — no administrator prompt required, creates Desktop + Start Menu shortcuts, registers Firefox host manifest, and includes an uninstaller).
- **Portable ZIP:** Extract **`idm-rs-0.8.1-windows-x64.zip`** and double-click `idm-rs.exe` (no black console window!).
- **Connect Chrome / Brave / Edge / Vivaldi:**
  1. Open `chrome://extensions` → enable **Developer mode** → **Load unpacked** → select the `extension\` folder inside your install folder.
  2. Run:
     ```powershell
     powershell -ExecutionPolicy Bypass -File setup-browser.ps1 -ChromeExtId <YOUR_EXTENSION_ID>
     ```
     *(This also downloads the latest `yt-dlp.exe` into `%LOCALAPPDATA%\idm-rs\bin\yt-dlp.exe`.)*
- **Debug Build:** Download **`idm-rs-0.8.1-windows-x64-debug.zip`** (keeps the console open and includes `.pdb` symbols for bug reports).

### Debian / Ubuntu / Zorin OS / Linux Mint / Pop!_OS / Kali (`.deb`)
```bash
sudo apt install ./idm-rs_0.8.1_amd64.deb
```
To connect Chrome / Brave / Edge / Chromium / Vivaldi:
1. Open `chrome://extensions` (or `brave://extensions` / `edge://extensions`).
2. Enable **Developer mode** → click **Load unpacked** → select `/usr/share/idm-rs/extension`.
3. Copy the shown **Extension ID** and run:
   ```bash
   idm-rs-setup-browser --chrome-ext-id <YOUR_EXTENSION_ID>
   ```
For **Firefox**, open `about:debugging` → **This Firefox** → **Load Temporary Add-on** → select `/usr/share/idm-rs/extension/manifest.firefox.json` (the system native messaging manifest is already registered automatically).

### Arch Linux / Manjaro / EndeavourOS / CachyOS
Option A — using the attached `PKGBUILD`:
```bash
makepkg -si
```
Option B — universal pre-built tarball (no Rust required):
```bash
tar -xzf idm-rs-0.8.1-linux-x86_64.tar.gz
cd idm-rs-0.8.1-linux-x86_64
./install.sh
```

### Fedora / openSUSE / All Other Linux Distributions
```bash
tar -xzf idm-rs-0.8.1-linux-x86_64.tar.gz
cd idm-rs-0.8.1-linux-x86_64
./install.sh
```
After loading the `extension/` folder in Chrome/Brave/Edge, register your ID with:
```bash
./install.sh --chrome-ext-id <YOUR_EXTENSION_ID>
```

### Linux Debug Build (For Bug Reports &amp; Stack Traces)
Download `idm-rs-0.8.1-linux-x86_64-debug.tar.gz` from Releases:
```bash
tar -xzf idm-rs-0.8.1-linux-x86_64-debug.tar.gz
cd idm-rs-0.8.1-linux-x86_64-debug
RUST_BACKTRACE=1 ./bin/idm-rs
```

### Verify Downloads (Optional)
```bash
sha256sum -c SHA256SUMS.txt
```

---

## Optional Runtime Dependencies (Video / Audio)
- **`ffmpeg`** — required for merging separate high-resolution video+audio streams (720p/1080p/2K/4K) and MP3 conversion:
  - Debian / Ubuntu / Zorin / Mint: `sudo apt install -y ffmpeg`
  - Arch / Manjaro: `sudo pacman -S ffmpeg`
  - Fedora: `sudo dnf install ffmpeg`
- **`yt-dlp`** — `./install.sh` and `idm-rs-setup-browser` automatically install/update the latest official `yt-dlp` binary into `~/.local/bin/yt-dlp` (distro repository versions are often outdated and cause HTTP 403 errors on YouTube).

---

## Project Structure
```text
├── src/
│   ├── main.rs              # App entrypoint, Wayland/X11 setup, window icon
│   ├── engine.rs            # Multi-connection segmented HTTP/HTTPS engine & 429 backoff
│   ├── media.rs             # Direct stream resolver + yt-dlp/ffmpeg fallback & live progress
│   ├── manager.rs           # Download lifecycle, queues, persistence & event loop
│   ├── ipc.rs               # Native messaging Unix socket bridge
│   ├── limiter.rs           # Token-bucket global & per-task speed limiter
│   ├── clipboard.rs         # Background Wayland/X11 clipboard monitor
│   ├── icons.rs             # IDM 6.37 vector toolbar icons & embedded RGBA assets
│   ├── theme.rs             # Classic IDM styling, colors & subtle scrollbars
│   ├── model.rs             # Tasks, settings, categories, duplicate rules & media formats
│   ├── bin/idm-rs-host.rs   # Browser Native Messaging Host binary
│   └── ui/                  # Home window + File Info, Progress, Complete, Scheduler,
│                            # Grabber, Batch, Options, Duplicate & Properties dialogs
├── extension/               # Chromium (MV3) & Firefox browser extension
├── assets/                  # App icon (PNG/SVG/ICO/RGBA), folder icons, video/queue icons
├── scripts/
│   ├── build-release.sh     # Builds Linux .deb, .tar.gz, debug .tar.gz, PKGBUILD & checksums
│   ├── build-windows.ps1    # Builds Windows Setup .exe, portable .zip, debug .zip & checksums
│   ├── idm-rs.iss           # Inno Setup script for the Windows installer
│   └── setup-browser.ps1    # Windows browser host registration & yt-dlp.exe updater
├── .github/workflows/       # Automated Linux (ubuntu-22.04) & Windows (windows-latest) CI
├── docs/screenshots/        # README screenshots
├── install.sh               # User-local installer (works with both pre-built & source)
└── uninstall.sh             # Clean uninstaller
```

---

## Build from Source
```bash
# Ubuntu / Debian / Zorin / Mint prerequisites:
sudo apt install -y build-essential pkg-config dpkg-dev curl ffmpeg

cargo test
cargo build --release
./install.sh
```

### Build Release Packages Locally
```bash
bash scripts/build-release.sh --with-debug
```
Generates `dist/` containing `.deb`, universal `.tar.gz`, debug `.tar.gz`, Arch `PKGBUILD`, and `SHA256SUMS.txt`.

### Automated GitHub Releases (Linux &amp; Windows)
Pushing any version tag matching `v*` triggers `.github/workflows/release.yml`, which builds **both** `ubuntu-22.04` (glibc 2.35) and `windows-latest` (native MSVC `.exe` + Inno Setup installer) and publishes all assets to GitHub Releases:
```bash
git tag v0.8.1
git push origin main v0.8.1
```

---

## Troubleshooting
- **YouTube `HTTP 403` error:** Run `idm-rs-setup-browser` (`.deb`) or `./install.sh` (tarball) to update `~/.local/bin/yt-dlp` to the latest release.
- **Browser extension shows disconnected:** Confirm you ran `--chrome-ext-id <YOUR_ID>` with the exact ID shown in `chrome://extensions` and reload the extension.
- **Missing audio/high resolutions or MP3 conversion:** Install `ffmpeg`.
- **Saved state &amp; settings location:** `~/.local/share/idm-rs/state.json`.

## Uninstall
- Installed via `.deb`:
  ```bash
  sudo apt remove idm-rs
  ```
- Installed via `./install.sh`:
  ```bash
  ./uninstall.sh
  ```
*(Your download history and settings remain at `~/.local/share/idm-rs/state.json` unless you remove them manually.)*
