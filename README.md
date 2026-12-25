<p align="center">
  <img src="assets/idm-rs.png" alt="IDM-RS Logo" width="110" />
</p>

<h1 align="center">IDM-RS — Internet Download Manager for Linux</h1>

<p align="center">
  A fast, pure-Rust recreation of the classic Windows <strong>Internet Download Manager (IDM)</strong> experience for Linux — featuring multi-connection segmented downloads, YouTube &amp; streaming video/audio capture, smart browser integration, Queue Scheduler, Site Grabber, and authentic IDM UI/UX.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-v0.8.3-blue?style=flat-square" alt="Version" />
  <img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="MIT License" />
  <img src="https://img.shields.io/badge/built%20with-Rust-orange?style=flat-square&logo=rust" alt="Rust" />
  <img src="https://img.shields.io/badge/UI-egui%20%2F%20eframe-2b8a3e?style=flat-square" alt="egui/eframe" />
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20x64-informational?style=flat-square" alt="Linux & Windows" />
  <img src="https://img.shields.io/badge/browsers-Chrome%20%7C%20Brave%20%7C%20Edge%20%7C%20Firefox-5c7cfa?style=flat-square" alt="Browsers" />
  <img src="https://img.shields.io/github/downloads/detective01-tech/IDM-RS-Inter-Download-Manager-/total?style=flat-square&color=purple" alt="Downloads" />
</p>

<p align="center">
  <strong><a href="https://detective01-tech.github.io/IDM-RS-Inter-Download-Manager-/">🌐 Official Website</a></strong> •
  <strong><a href="https://github.com/detective01-tech/IDM-RS-Inter-Download-Manager-/releases/latest">⬇ Download Latest (v0.8.3)</a></strong> •
  <a href="CONTRIBUTING.md">Contributing</a> •
  <a href="SECURITY.md">Security</a>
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

## Key Features (`v0.8.3`)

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

## Download &amp; Install (All-in-One — No Extra Setup Needed)

Grab the ready-to-install packages from **[GitHub Releases](https://github.com/detective01-tech/IDM-RS-Inter-Download-Manager-/releases/latest)**.

**Every release installer bundles `ffmpeg` and `yt-dlp` directly inside** — high-resolution YouTube/streaming merging (`1080p`/`2K`/`4K`) and `MP3 320k` conversion work right out of the box with zero extra commands! Only the browser extension requires one quick **manual** step (and IDM-RS opens a guided **Connect Browser Extension** popup right on first launch where you copy the folder path and paste your Extension ID).

Release binaries built via GitHub Actions target **`ubuntu-22.04` (`glibc 2.35`)** and **`windows-latest` (`x64`)**, supporting **Windows 10/11, Debian 12+, Ubuntu 22.04+, Zorin OS 17+, Linux Mint 21+, Pop!_OS, Kali, Arch Linux, Manjaro, EndeavourOS, CachyOS, Fedora, and openSUSE**.

### Windows 10 / 11 (x64)
- **All-in-One Installer (recommended):** Download and run **`IDM-RS-0.8.3-Setup-x64.exe`** (bundles `ffmpeg.exe` + `yt-dlp.exe`; installs to `%LOCALAPPDATA%\Programs\IDM-RS` — no admin prompt required; creates Desktop + Start Menu shortcuts, registers Firefox manifest, and includes an uninstaller).
- **Portable ZIP:** Extract **`idm-rs-0.8.3-windows-x64.zip`** and double-click `idm-rs.exe` (includes `bin\ffmpeg.exe` &amp; `bin\yt-dlp.exe`, no black console window).
- **Browser Extension (Manual Setup — prompted automatically on first launch):**
  1. Open `chrome://extensions` (or `brave://extensions` / `edge://extensions`) → enable **Developer mode** → click **Load unpacked** → select the `extension\` folder shown in the popup.
  2. Copy the shown **Extension ID**, paste it into IDM-RS's **Connect Browser Extension** popup, and click **Connect Browser** *(no PowerShell command needed!)*.
  3. For **Firefox**, open `about:debugging` → **This Firefox** → **Load Temporary Add-on** → select `extension\manifest.firefox.json`.
- **Debug Build:** Download **`idm-rs-0.8.3-windows-x64-debug.zip`** (keeps the console open and includes `.pdb` symbols for bug reports).

### Debian / Ubuntu / Zorin OS / Linux Mint / Pop!_OS / Kali (`.deb`)
```bash
sudo apt install ./idm-rs_0.8.3_amd64.deb
```
Bundled `ffmpeg` and `yt-dlp` install cleanly into `/usr/lib/idm-rs/bin/` without conflicting with system packages. Launch **IDM-RS** and follow the automatic **Connect Browser Extension** popup: load `/usr/share/idm-rs/extension` manually, then paste the Extension ID into the popup and click **Connect Browser**.

### Arch Linux / Manjaro / EndeavourOS / CachyOS
Option A — using the attached `PKGBUILD`:
```bash
makepkg -si
```
Option B — all-in-one universal tarball (no Rust required):
```bash
tar -xzf idm-rs-0.8.3-linux-x86_64.tar.gz
cd idm-rs-0.8.3-linux-x86_64
./install.sh
```

### Fedora / openSUSE / All Other Linux Distributions
```bash
tar -xzf idm-rs-0.8.3-linux-x86_64.tar.gz
cd idm-rs-0.8.3-linux-x86_64
./install.sh
```
Launch **IDM-RS** and follow the **Connect Browser Extension** popup (or run `./install.sh --chrome-ext-id <YOUR_EXTENSION_ID>`).

### Linux Debug Build (For Bug Reports &amp; Stack Traces)
Download `idm-rs-0.8.3-linux-x86_64-debug.tar.gz` from Releases:
```bash
tar -xzf idm-rs-0.8.3-linux-x86_64-debug.tar.gz
cd idm-rs-0.8.3-linux-x86_64-debug
RUST_BACKTRACE=1 ./bin/idm-rs
```

### Verify Downloads (Optional)
```bash
sha256sum -c SHA256SUMS.txt
```

---

## Bundled Media Tools &amp; Updates (`ffmpeg` + `yt-dlp`)
- Both **`ffmpeg`** and **`yt-dlp`** are **bundled right inside the all-in-one installers** (`THIRD_PARTY_NOTICES.txt` documents upstream licenses: FFmpeg GPLv3 static builds, `yt-dlp` Unlicense).
- Because YouTube changes its player rules frequently, you can click **Options → Browser → Open Browser Setup &amp; Update yt-dlp... → Update yt-dlp** anytime inside IDM-RS. Updated copies are saved to `~/.local/bin/yt-dlp` (Linux) or `%LOCALAPPDATA%\idm-rs\bin\yt-dlp.exe` (Windows) and automatically take priority over the bundled copy.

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
git tag v0.8.3
git push origin main v0.8.3
```

---

## Troubleshooting
- **YouTube `HTTP 403` error:** Open **Options → Browser → Open Browser Setup &amp; Update yt-dlp...** and click **Update yt-dlp** (or run `./install.sh` / `idm-rs-setup-browser`).
- **Browser extension shows disconnected:** Open **Options → Browser → Open Browser Setup &amp; Update yt-dlp...**, paste the exact Extension ID from `chrome://extensions`, click **Connect Browser**, and reload the extension.
- **Saved state &amp; settings location:** `~/.local/share/idm-rs/state.json` (Linux) or `%LOCALAPPDATA%\idm-rs\state.json` (Windows).

## Uninstall
- Installed via `.deb`:
  ```bash
  sudo apt remove idm-rs
  ```
- Installed via `./install.sh`:
  ```bash
  ./uninstall.sh
  ```
- Installed on Windows via `Setup-x64.exe`: uninstall cleanly from **Windows Settings → Apps → IDM-RS**.

*(Your download history and settings remain at `~/.local/share/idm-rs/state.json` on Linux or `%LOCALAPPDATA%\idm-rs\state.json` on Windows unless you remove them manually.)*

---

## Author &amp; Contributing

Created and maintained by **[detective01-tech](https://github.com/detective01-tech)**.

Contributions, bug reports, feature requests, and distro packaging improvements are welcome!
- Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a Pull Request.
- Use the issue templates for [Bug Reports](.github/ISSUE_TEMPLATE/bug_report.yml) and [Feature Requests](.github/ISSUE_TEMPLATE/feature_request.yml).

## Security

- Please **do not** report security vulnerabilities in public issues — follow [SECURITY.md](SECURITY.md) to submit a private GitHub Security Advisory.
- Always verify pre-built downloads with `SHA256SUMS.txt` (Linux) or `SHA256SUMS-windows.txt` (Windows).
- Zero telemetry, zero tracking, modern TLS via `rustls`, user-scoped IPC (`0600` Unix socket on Linux, token-authenticated loopback TCP on Windows).

## License

- **IDM-RS source code:** [MIT License](LICENSE) — © 2026 [detective01-tech](https://github.com/detective01-tech).
- **Bundled third-party binaries** (in all-in-one release packages): unmodified standalone `ffmpeg` (GPLv3 static build via BtbN/FFmpeg-Builds) and `yt-dlp` (The Unlicense). See [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt).

## Official Repository Metadata &amp; Topics

- **Description:** *Fast, pure-Rust recreation of classic Windows Internet Download Manager (IDM) for Linux &amp; Windows — multi-connection segmented downloads, YouTube/streaming video &amp; audio (4K/MP3), browser extension, scheduler, site grabber, and all-in-one installers with bundled ffmpeg &amp; yt-dlp.*
- **Topics:** `rust`, `download-manager`, `idm`, `internet-download-manager`, `linux`, `windows`, `egui`, `eframe`, `tokio`, `yt-dlp`, `ffmpeg`, `browser-extension`, `chrome-extension`, `firefox-extension`, `multi-connection`, `downloader`, `cross-platform`, `open-source`
