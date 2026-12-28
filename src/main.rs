#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browser_setup;
mod checksum;
mod classify;
mod clipboard;
mod engine;
mod icons;
mod ipc;
mod limiter;
mod manager;
mod media;
mod model;
mod storage;
mod theme;
mod ui;

#[cfg(test)]
mod tests;

use eframe::egui;
use manager::DownloadManager;
use std::io::Write;
use std::sync::Arc;
use tokio::sync::mpsc;
use ui::IdmApp;

struct CliArgs {
    initial_url: Option<String>,
    start_hidden: bool,
}

fn parse_cli_args() -> CliArgs {
    let mut initial_url = None;
    let mut start_hidden = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--background" || arg == "--hidden" {
            start_hidden = true;
        } else if arg == "--add-url" {
            initial_url = args
                .next()
                .filter(|u| u.starts_with("http://") || u.starts_with("https://"));
        } else if arg.starts_with("http://") || arg.starts_with("https://") {
            initial_url = Some(arg);
        }
    }
    CliArgs {
        initial_url,
        start_hidden,
    }
}

/// If another IDM-RS instance is already running (e.g. in --background mode),
/// ask it to show its main window (or open the passed URL) and exit cleanly.
fn try_notify_existing_instance(args: &CliArgs) -> bool {
    let payload = if let Some(url) = &args.initial_url {
        serde_json::json!({
            "action": "add_download",
            "url": url
        })
    } else if args.start_hidden {
        serde_json::json!({ "action": "ping" })
    } else {
        serde_json::json!({ "action": "show_window" })
    };

    #[cfg(unix)]
    {
        use std::os::unix::net::UnixStream;
        let sock = ipc::socket_path();
        let Ok(mut stream) = UnixStream::connect(&sock) else {
            return false;
        };
        let line = format!("{payload}\n");
        stream.write_all(line.as_bytes()).is_ok() && stream.flush().is_ok()
    }
    #[cfg(windows)]
    {
        use std::net::{SocketAddr, TcpStream};
        use std::time::Duration;
        let Some((port, token)) = ipc::read_windows_endpoint() else {
            return false;
        };
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
            return false;
        };
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let msg = format!("{token}\n{payload}\n");
        stream.write_all(msg.as_bytes()).is_ok() && stream.flush().is_ok()
    }
}

fn main() -> eframe::Result<()> {
    let cli = parse_cli_args();
    if try_notify_existing_instance(&cli) {
        return Ok(());
    }

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("Failed to initialize Tokio runtime"),
    );

    let (ipc_tx, ipc_rx) = mpsc::unbounded_channel();
    let ipc_online = ipc::start_ipc_server(&rt, ipc_tx).is_ok();

    let manager = DownloadManager::new(rt);
    let main_visible = !cli.start_hidden;
    let init_size = if main_visible {
        [980.0, 580.0]
    } else {
        [536.0, 400.0]
    };
    let min_size = if main_visible {
        [640.0, 380.0]
    } else {
        [320.0, 44.0]
    };
    let options = eframe::NativeOptions {
        // VSync OFF on Linux Wayland prevents multi-viewport eglSwapBuffers deadlocks;
        // VSync ON + opaque swapchain on Windows avoids DWM layered-window GPU lag & freezes.
        vsync: cfg!(windows),
        viewport: egui::ViewportBuilder::default()
            .with_title("Internet Download Manager (IDM-RS)")
            .with_app_id("idm-rs")
            .with_icon(Arc::new(egui::IconData {
                rgba: icons::APP_LOGO_RGBA.to_vec(),
                width: icons::APP_LOGO_SIZE as u32,
                height: icons::APP_LOGO_SIZE as u32,
            }))
            .with_decorations(false)
            .with_transparent(!cfg!(windows))
            .with_resizable(true)
            .with_inner_size(init_size)
            .with_min_inner_size(min_size),
        ..Default::default()
    };

    eframe::run_native(
        "Internet Download Manager (IDM-RS)",
        options,
        Box::new(move |_cc| {
            Ok(Box::new(IdmApp::new(
                manager,
                Some(ipc_rx),
                ipc_online,
                cli.initial_url,
                main_visible,
            )))
        }),
    )
}
