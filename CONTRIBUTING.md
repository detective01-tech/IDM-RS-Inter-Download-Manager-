# Contributing to IDM-RS

Thank you for checking out **IDM-RS**! This project was created and is maintained by **detective01-tech** to bring a fast, faithful, open-source **Internet Download Manager (IDM)** experience to Linux and Windows in pure Rust.

Contributions, bug reports, feature suggestions, translations, and packaging improvements are all welcome!

---

## Ways to Contribute

- **Report bugs:** Use the [Bug Report template](.github/ISSUE_TEMPLATE/bug_report.yml) and attach logs from the **debug build** (`RUST_BACKTRACE=1`) when possible.
- **Suggest features:** Use the [Feature Request template](.github/ISSUE_TEMPLATE/feature_request.yml) and explain how it improves the IDM workflow.
- **Submit code or docs:** Fork the repo, create a focused branch, test locally, and open a Pull Request.
- **Report security issues privately:** See [SECURITY.md](SECURITY.md) — never post vulnerabilities publicly.

---

## Local Development Setup

### Prerequisites
- **Rust** stable toolchain ([rustup.rs](https://rustup.rs/))
- **Linux (Debian / Ubuntu / Zorin / Mint):**
  ```bash
  sudo apt install -y build-essential pkg-config dpkg-dev curl xz-utils ffmpeg
  ```
- **Windows 10 / 11:**
  - Rust stable (`x86_64-pc-windows-msvc`) + Visual Studio Build Tools (C++ workload)
  - Optional: Inno Setup 6 (for building `IDM-RS-*-Setup-x64.exe`)

### Build & Test
```bash
git clone https://github.com/detective01-tech/IDM-RS-Inter-Download-Manager-.git
cd IDM-RS-Inter-Download-Manager-

# Run all unit tests
cargo test

# Build optimized release binaries (idm-rs & idm-rs-host)
cargo build --release

# Install locally on Linux
./install.sh
```

### Packaging Scripts
- **Linux packages (`.deb`, `.tar.gz`, debug `.tar.gz`, Arch `PKGBUILD`, checksums):**
  ```bash
  bash scripts/build-release.sh --with-debug --bundle-media
  ```
- **Windows packages (`Setup-x64.exe`, portable `.zip`, debug `.zip`, checksums):**
  ```powershell
  ./scripts/build-windows.ps1 -WithDebug -BundleMedia
  ```

---

## Guidelines & Conventions

1. **Keep it cross-platform:** Use `#[cfg(unix)]` / `#[cfg(windows)]` cleanly for OS-specific code (IPC, file positional writes, hidden child processes, browser registry/paths).
2. **Zero warnings:** Ensure `cargo test` and `cargo build --release` compile with zero warnings.
3. **Add unit tests:** New parsing, download engine, duplicate-detection, or media logic should include unit tests in `src/tests.rs`.
4. **Sync version numbers:** When bumping versions, update `Cargo.toml`, `Cargo.lock`, `extension/manifest.json`, `extension/manifest.firefox.json`, and `README.md` together.
5. **Validate extension manifests:**
   ```bash
   python3 -m json.tool extension/manifest.json > /dev/null
   python3 -m json.tool extension/manifest.firefox.json > /dev/null
   ```
6. **Never commit build artifacts:** Keep `target/` and `dist/` out of git (they are already in `.gitignore`).
7. **Be respectful:** Keep discussions constructive, clear, and focused on solving user problems.

---

## Pull Request Checklist

- [ ] Changes are focused and clearly described
- [ ] `cargo test` passes with zero failures and zero warnings
- [ ] Both `extension/manifest.json` and `extension/manifest.firefox.json` are valid JSON (if modified)
- [ ] Windows and Linux compatibility considered
- [ ] Screenshots included for UI/UX changes

---

## Maintainer & Creator

- **Author:** [detective01-tech](https://github.com/detective01-tech)
- **Repository:** [IDM-RS-Inter-Download-Manager-](https://github.com/detective01-tech/IDM-RS-Inter-Download-Manager-)
- **License:** [MIT License](LICENSE)
