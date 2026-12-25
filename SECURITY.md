# Security Policy

## Supported Versions

| Version | Supported |
| :---: | :---: |
| `0.8.x` | Yes (latest release receives fixes) |
| `< 0.8.0` | No — please upgrade to the latest release |

## Reporting a Vulnerability

**Please do not report security vulnerabilities through public GitHub issues.**

Instead, report them privately using **GitHub Security Advisories**:
- Open the [Security Advisories](https://github.com/detective01-tech/IDM-RS-Inter-Download-Manager-/security/advisories/new) page and submit a draft report.

Include as much detail as possible:
- IDM-RS version and OS (e.g., Windows 11 x64, Ubuntu 24.04, Arch Linux)
- Steps to reproduce or proof of concept
- Affected component (download engine, native messaging host, browser extension, installer, etc.)
- Impact (e.g., unauthorized file write, IPC access, cookie exposure)

### Response Expectations
- This project is maintained independently by **detective01-tech**. You can expect an initial acknowledgment as soon as possible (typically within 3–7 days).
- Valid reports will be fixed, tagged as a new release with updated checksums, and credited to the reporter (if desired).

## Security Design Highlights

- **Local-only IPC:**
  - **Linux:** Unix domain socket restricted to the current user (`chmod 0600`).
  - **Windows:** Ephemeral loopback TCP (`127.0.0.1:0`) protected by a per-session random UUID token written inside the user's `%LOCALAPPDATA%\idm-rs\ipc.endpoint` file.
- **Scoped browser messaging:** The Native Messaging Host (`idm-rs-host`) only accepts messages from the explicit Extension ID registered by the user (or `idm-rs@local` for Firefox).
- **No telemetry or tracking:** IDM-RS makes zero analytics or background reporting requests. It only connects to URLs you choose to download (plus GitHub Releases when you explicitly click **Update yt-dlp**).
- **Modern TLS:** HTTPS connections use `rustls` rather than bundling legacy OpenSSL binaries.
- **Verifiable downloads:** Every GitHub Release includes `SHA256SUMS.txt` (Linux) and `SHA256SUMS-windows.txt` (Windows) so you can verify artifact integrity before installing.
- **No hardcoded credentials:** Saved download history and settings are stored strictly locally in `~/.local/share/idm-rs/state.json` (Linux) or `%LOCALAPPDATA%\idm-rs\state.json` (Windows).
