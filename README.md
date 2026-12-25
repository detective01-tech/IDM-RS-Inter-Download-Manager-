# IDM-RS — Classic Internet Download Manager for Linux

A pure-Rust recreation of the classic Windows **Internet Download Manager (IDM)** desktop experience for Linux, built with `egui` / `eframe`, `tokio`, and `reqwest`.

## Features (v0.2)
- **Classic Windows IDM UI/UX**
  - Silver/gray Win32-style chrome, top menu bar (`Tasks`, `File`, `Downloads`, `View`, `Help`), and iconic graphic toolbar (`Add URL`, `Resume`, `Stop`, `Stop All`, `Delete`, `Delete Done`, `Options`, `Scheduler`, `Start Queue`, `Stop Queue`, `Grabber`, `Speed Limit`).
  - Left `Categories` tree (`All Downloads` -> `Compressed`, `Documents`, `Music`, `Programs`, `Video`; `Unfinished`; `Finished`; `Grabber projects`; `Queues`) with live counts and folder icons.
  - Dense sortable multi-column downloads table (`File Name`, `Size`, `Status`, `Time left`, `Transfer rate`, `Last Try Date`, `Description`) with double-click and right-click context menu.
  - Classic **Download Progress Window** (`Download status`, `Speed Limiter`, `Options on completion` tabs) with the **signature multi-segment blue/green progress bar**, live per-connection table (`N.`, `Downloaded`, `Info`), and `<< Hide details` / `Show details >>` toggle.
  - Classic **`Enter new address to download`**, **`Download File Info` / `Download Video / Audio Info`**, **`Options`** (now with **Browser** tab), and **`Speed Limiter Settings`** dialogs.
- **Browser Extension + Native Messaging (`idm-rs-host`)**
  - Supports **Google Chrome, Chromium, Brave, Microsoft Edge, Vivaldi, and Firefox**.
  - Intercepts browser downloads and forwards **URL, filename, cookies, `Referer`, and `User-Agent`** to IDM-RS (cancelling the browser download only after IDM-RS confirms receipt).
  - Auto-launches IDM-RS if it isn't running yet.
  - Right-click **"Download with IDM-RS"** context menu + passive media stream detector in the extension popup.
  - Classic floating **"Download this video"** panel on YouTube (and Vimeo/TikTok/Dailymotion/Twitch/SoundCloud) + HTML5 `<video>` / `<audio>` hover bar.
- **YouTube & Streaming Video / Audio Downloads**
  - Pick **Video (Best / 1080p / 720p / 480p / 360p MP4)** or **Audio only (MP3 / M4A)** from either the browser floating button or by pasting a video URL into **Add URL**.
  - Powered by `yt-dlp` and `ffmpeg` with live progress, speed, ETA, Pause/Resume, and speed limit forwarding.
- **Multi-Connection Segmented HTTP/HTTPS Engine**
  - Dynamic `Range`-based segmentation (up to 32 parallel connections) with work-stealing.
  - Lock-free positional writes (`FileExt::write_all_at`) into `<file>.idmpart`, renamed atomically on completion.
  - Graceful fallback to single-stream download when servers lack `Accept-Ranges: bytes`.
  - Atomic pause/resume persistence (`~/.local/share/idm-rs/state.json`).
- **Global & Per-Download Speed Limiter + Clipboard Monitor**

## Prerequisites (Ubuntu / Debian)
```bash
sudo apt install -y build-essential pkg-config
# Optional, for YouTube video/audio + MP3 conversion:
sudo apt install -y yt-dlp ffmpeg
```

## Build & Install (No `sudo` Needed)
```bash
cargo test
cargo build --release
./install.sh
```

### Connect the Browser Extension
1. **Chrome / Brave / Edge / Chromium / Vivaldi**
   - Open `chrome://extensions` (or `brave://extensions` / `edge://extensions`)
   - Enable **Developer mode** → click **Load unpacked** → select the `extension/` folder.
   - Copy the shown **Extension ID** and register it:
     ```bash
     ./install.sh --chrome-ext-id <YOUR_EXTENSION_ID>
     ```
2. **Firefox**
   - Open `about:debugging` → **This Firefox** → **Load Temporary Add-on** → select `extension/manifest.firefox.json`.

## Uninstall
```bash
./uninstall.sh
```
# IDM-RS-Inter-Download-Manager-
