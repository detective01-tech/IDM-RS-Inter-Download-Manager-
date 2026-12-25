use crate::engine::build_client;
use crate::model::AppSettings;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;

#[cfg(not(windows))]
pub const YTDLP_LINUX_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp";
#[cfg(windows)]
pub const YTDLP_WINDOWS_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";

/// Normalizes a pasted Extension ID or `chrome-extension://<id>/...` URL to just the ID.
pub fn normalize_extension_id(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if let Some(rest) = s
        .strip_prefix("chrome-extension://")
        .or_else(|| s.strip_prefix("extension://"))
    {
        s = rest.to_string();
    }
    if let Some((head, _)) = s.split_once('/') {
        s = head.to_string();
    }
    s.trim().to_ascii_lowercase()
}

/// Validates a Chromium native messaging manifest JSON string and verifies the host binary exists.
pub fn is_chromium_host_manifest_valid(raw_json: &str) -> bool {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw_json) else {
        return false;
    };
    let Some(host_path) = val.get("path").and_then(|v| v.as_str()) else {
        return false;
    };
    if host_path.trim().is_empty() || !std::path::Path::new(host_path).is_file() {
        return false;
    }
    val.get("allowed_origins")
        .and_then(|v| v.as_array())
        .is_some_and(|arr| {
            arr.iter().any(|item| {
                item.as_str()
                    .is_some_and(|s| s.starts_with("chrome-extension://") && s.len() > 25)
            })
        })
}

/// Returns true if a valid Chromium native messaging host manifest exists on disk
/// pointing to an existing `idm-rs-host` binary with a registered Extension ID.
pub fn is_browser_host_registered() -> bool {
    #[cfg(not(windows))]
    {
        let Some(home) = dirs::home_dir() else {
            return false;
        };
        let chrome_dirs = [
            ".config/google-chrome/NativeMessagingHosts",
            ".config/chromium/NativeMessagingHosts",
            ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts",
            ".config/microsoft-edge/NativeMessagingHosts",
            ".config/vivaldi/NativeMessagingHosts",
        ];
        chrome_dirs.iter().any(|rel| {
            let p = home.join(rel).join("com.idmrs.host.json");
            fs::read_to_string(p)
                .ok()
                .is_some_and(|s| is_chromium_host_manifest_valid(&s))
        })
    }
    #[cfg(windows)]
    {
        let Some(data_dir) = dirs::data_local_dir() else {
            return false;
        };
        let p = data_dir.join("idm-rs").join("com.idmrs.host.chrome.json");
        fs::read_to_string(p)
            .ok()
            .is_some_and(|s| is_chromium_host_manifest_valid(&s))
    }
}

/// Finds the unpacked browser extension folder regardless of how IDM-RS was installed.
pub fn detect_extension_dir() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // Portable Windows ZIP, Inno Setup {app}\extension, or unpacked Linux tarball
            let direct = dir.join("extension");
            if direct.join("manifest.json").is_file() {
                return Some(direct);
            }
            // /usr/bin/idm-rs -> /usr/share/idm-rs/extension  OR  ~/.local/bin -> ~/.local/share/idm-rs/extension
            if let Some(parent) = dir.parent() {
                let share = parent.join("share").join("idm-rs").join("extension");
                if share.join("manifest.json").is_file() {
                    return Some(share);
                }
            }
        }
    }

    if let Some(data_dir) = dirs::data_local_dir() {
        let local = data_dir.join("idm-rs").join("extension");
        if local.join("manifest.json").is_file() {
            return Some(local);
        }
    }

    #[cfg(not(windows))]
    {
        let sys = PathBuf::from("/usr/share/idm-rs/extension");
        if sys.join("manifest.json").is_file() {
            return Some(sys);
        }
    }

    let cwd_ext = PathBuf::from("extension");
    if cwd_ext.join("manifest.json").is_file() {
        return std::fs::canonicalize(&cwd_ext).ok().or(Some(cwd_ext));
    }

    None
}

pub fn detect_host_binary() -> PathBuf {
    #[cfg(windows)]
    let name = "idm-rs-host.exe";
    #[cfg(not(windows))]
    let name = "idm-rs-host";

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(name);
            if sibling.is_file() {
                return sibling;
            }
        }
    }

    #[cfg(windows)]
    if let Some(local) = dirs::data_local_dir() {
        let installed = local.join("Programs").join("IDM-RS").join(name);
        if installed.is_file() {
            return installed;
        }
    }
    #[cfg(not(windows))]
    if let Some(home) = dirs::home_dir() {
        let local = home.join(".local/bin").join(name);
        if local.is_file() {
            return local;
        }
    }

    PathBuf::from(name)
}

/// Registers the Native Messaging Host manifest for Chrome, Chromium, Brave, Edge, Vivaldi & Firefox.
pub fn register_browser_extension(raw_ext_id: &str) -> Result<String, String> {
    let ext_id = normalize_extension_id(raw_ext_id);
    if !ext_id.is_empty() && !ext_id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Extension ID should contain only letters and numbers.".to_string());
    }
    if ext_id.is_empty() {
        return Err("Paste the Extension ID shown in chrome://extensions first.".to_string());
    }

    let host_path = detect_host_binary();
    let origins = vec![format!("chrome-extension://{ext_id}/")];
    let chrome_manifest = serde_json::json!({
        "name": "com.idmrs.host",
        "description": "IDM-RS Native Messaging Host",
        "path": host_path.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": origins,
    });
    let ff_manifest = serde_json::json!({
        "name": "com.idmrs.host",
        "description": "IDM-RS Native Messaging Host",
        "path": host_path.to_string_lossy(),
        "type": "stdio",
        "allowed_extensions": ["idm-rs@local"],
    });
    let chrome_json = serde_json::to_string_pretty(&chrome_manifest)
        .map_err(|e| format!("Failed to encode manifest: {e}"))?;
    let ff_json = serde_json::to_string_pretty(&ff_manifest)
        .map_err(|e| format!("Failed to encode Firefox manifest: {e}"))?;

    #[cfg(not(windows))]
    {
        let home = dirs::home_dir().ok_or("Could not determine home directory")?;
        let chrome_dirs = [
            ".config/google-chrome/NativeMessagingHosts",
            ".config/chromium/NativeMessagingHosts",
            ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts",
            ".config/microsoft-edge/NativeMessagingHosts",
            ".config/vivaldi/NativeMessagingHosts",
        ];
        for rel in chrome_dirs {
            let dir = home.join(rel);
            fs::create_dir_all(&dir)
                .map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
            fs::write(dir.join("com.idmrs.host.json"), &chrome_json)
                .map_err(|e| format!("Cannot write manifest in {}: {e}", dir.display()))?;
        }
        let ff_dir = home.join(".mozilla/native-messaging-hosts");
        fs::create_dir_all(&ff_dir)
            .map_err(|e| format!("Cannot create {}: {e}", ff_dir.display()))?;
        fs::write(ff_dir.join("com.idmrs.host.json"), &ff_json)
            .map_err(|e| format!("Cannot write Firefox manifest: {e}"))?;
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let data_dir = dirs::data_local_dir()
            .ok_or("Could not determine LOCALAPPDATA directory")?
            .join("idm-rs");
        fs::create_dir_all(&data_dir)
            .map_err(|e| format!("Cannot create {}: {e}", data_dir.display()))?;
        let chrome_path = data_dir.join("com.idmrs.host.chrome.json");
        let ff_path = data_dir.join("com.idmrs.host.firefox.json");
        fs::write(&chrome_path, &chrome_json)
            .map_err(|e| format!("Cannot write Chrome manifest: {e}"))?;
        fs::write(&ff_path, &ff_json)
            .map_err(|e| format!("Cannot write Firefox manifest: {e}"))?;

        let chrome_keys = [
            r"HKCU\SOFTWARE\Google\Chrome\NativeMessagingHosts\com.idmrs.host",
            r"HKCU\SOFTWARE\Chromium\NativeMessagingHosts\com.idmrs.host",
            r"HKCU\SOFTWARE\BraveSoftware\Brave-Browser\NativeMessagingHosts\com.idmrs.host",
            r"HKCU\SOFTWARE\Microsoft\Edge\NativeMessagingHosts\com.idmrs.host",
            r"HKCU\SOFTWARE\Vivaldi\NativeMessagingHosts\com.idmrs.host",
        ];
        for key in chrome_keys {
            let status = std::process::Command::new("reg.exe")
                .args([
                    "add",
                    key,
                    "/ve",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &chrome_path.to_string_lossy(),
                    "/f",
                ])
                .creation_flags(0x0800_0000)
                .status()
                .map_err(|e| format!("Failed to run reg.exe: {e}"))?;
            if !status.success() {
                return Err(format!("Registry update failed for {key}"));
            }
        }
        let status = std::process::Command::new("reg.exe")
            .args([
                "add",
                r"HKCU\SOFTWARE\Mozilla\NativeMessagingHosts\com.idmrs.host",
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                &ff_path.to_string_lossy(),
                "/f",
            ])
            .creation_flags(0x0800_0000)
            .status()
            .map_err(|e| format!("Failed to run reg.exe: {e}"))?;
        if !status.success() {
            return Err("Registry update failed for Firefox".to_string());
        }
    }

    Ok(format!(
        "Connected extension ID '{ext_id}'! Reload the extension in your browser."
    ))
}

/// Downloads the latest official `yt-dlp` binary into the user override folder
/// so it automatically takes priority over the bundled copy.
pub fn spawn_ytdlp_update(
    rt: &Arc<tokio::runtime::Runtime>,
    settings: AppSettings,
) -> mpsc::UnboundedReceiver<Result<String, String>> {
    let (tx, rx) = mpsc::unbounded_channel();
    rt.spawn(async move {
        let res = download_latest_ytdlp(settings).await;
        let _ = tx.send(res);
    });
    rx
}

async fn download_latest_ytdlp(settings: AppSettings) -> Result<String, String> {
    #[cfg(windows)]
    let (url, dest) = {
        let base = dirs::data_local_dir().ok_or("Could not find LOCALAPPDATA")?;
        (YTDLP_WINDOWS_URL, base.join("idm-rs").join("bin").join("yt-dlp.exe"))
    };
    #[cfg(not(windows))]
    let (url, dest) = {
        let home = dirs::home_dir().ok_or("Could not find home directory")?;
        (YTDLP_LINUX_URL, home.join(".local").join("bin").join("yt-dlp"))
    };

    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
    }

    let client = build_client(&settings)?;
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Server returned HTTP {}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading yt-dlp download: {e}"))?;
    if bytes.len() < 100_000 {
        return Err("Downloaded file looked too small — cancelled.".to_string());
    }

    let tmp = dest.with_extension("tmp");
    fs::write(&tmp, &bytes).map_err(|e| format!("Cannot write {}: {e}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755));
    }
    #[cfg(windows)]
    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&tmp, &dest).map_err(|e| format!("Cannot replace {}: {e}", dest.display()))?;

    let mut ver_cmd = tokio::process::Command::new(&dest);
    ver_cmd.arg("--version");
    #[cfg(windows)]
    ver_cmd.creation_flags(0x0800_0000);
    let version = match ver_cmd.output().await {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        _ => "latest".to_string(),
    };
    Ok(format!("yt-dlp updated to {version} ({})", dest.display()))
}
