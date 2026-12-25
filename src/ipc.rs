use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tokio::sync::mpsc;

pub fn socket_path() -> PathBuf {
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        let p = PathBuf::from(runtime);
        if p.is_dir() {
            return p.join("idm-rs.sock");
        }
    }
    let user = std::env::var("USER").unwrap_or_else(|_| "default".to_string());
    PathBuf::from(format!("/tmp/idm-rs-{user}.sock"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserDownloadRequest {
    pub url: String,
    #[serde(default)]
    pub filename: Option<String>,
    #[serde(default)]
    pub referrer: Option<String>,
    #[serde(default)]
    pub cookies: Option<String>,
    #[serde(default)]
    pub user_agent: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub total_size: Option<u64>,
    #[serde(default)]
    pub media_format: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum IpcRequest {
    Ping,
    ShowWindow,
    AddDownload(BrowserDownloadRequest),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl IpcResponse {
    pub fn ok() -> Self {
        Self {
            ok: true,
            app: Some("idm-rs".to_string()),
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            error: None,
        }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            app: None,
            version: None,
            error: Some(msg.into()),
        }
    }
}

pub enum IpcEvent {
    ShowWindow,
    Download(BrowserDownloadRequest),
}

/// Starts the Unix domain socket server inside the Tokio runtime.
pub fn start_ipc_server(
    rt: &tokio::runtime::Runtime,
    event_tx: mpsc::UnboundedSender<IpcEvent>,
) -> Result<PathBuf, String> {
    let path = socket_path();
    let _ = fs::remove_file(&path);
    let _guard = rt.enter();
    let listener =
        UnixListener::bind(&path).map_err(|e| format!("Failed to bind IPC socket: {e}"))?;

    // Restrict socket to current user only (0600) since browser cookies pass over it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }

    let bound_path = path.clone();
    rt.spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let tx = event_tx.clone();
            tokio::spawn(async move {
                let (read_half, mut write_half) = stream.into_split();
                let mut reader = BufReader::new(read_half);
                let mut line = String::new();
                if reader.read_line(&mut line).await.is_ok() && !line.trim().is_empty() {
                    let resp = match serde_json::from_str::<IpcRequest>(line.trim()) {
                        Ok(IpcRequest::Ping) => IpcResponse::ok(),
                        Ok(IpcRequest::ShowWindow) => {
                            let _ = tx.send(IpcEvent::ShowWindow);
                            IpcResponse::ok()
                        }
                        Ok(IpcRequest::AddDownload(req)) => {
                            if req.url.starts_with("http://") || req.url.starts_with("https://") {
                                let _ = tx.send(IpcEvent::Download(req));
                                IpcResponse::ok()
                            } else {
                                IpcResponse::err("Only http:// and https:// URLs are supported")
                            }
                        }
                        Err(e) => IpcResponse::err(format!("Invalid IPC payload: {e}")),
                    };
                    if let Ok(mut encoded) = serde_json::to_string(&resp) {
                        encoded.push('\n');
                        let _ = write_half.write_all(encoded.as_bytes()).await;
                    }
                }
            });
        }
        let _ = bound_path;
    });

    Ok(path)
}

pub fn cleanup_socket() {
    let path = socket_path();
    let _ = fs::remove_file(path);
}

#[cfg(test)]
pub fn encode_native_message(json: &[u8]) -> Vec<u8> {
    let len = (json.len() as u32).to_le_bytes();
    let mut out = Vec::with_capacity(4 + json.len());
    out.extend_from_slice(&len);
    out.extend_from_slice(json);
    out
}

#[cfg(test)]
pub fn decode_native_message(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.len() < 4 {
        return None;
    }
    let len = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    if bytes.len() < 4 + len {
        return None;
    }
    Some(&bytes[4..4 + len])
}
