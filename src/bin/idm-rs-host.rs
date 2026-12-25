use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::net::UnixStream;
#[cfg(windows)]
use std::net::{SocketAddr, TcpStream};

#[cfg(unix)]
fn socket_path() -> PathBuf {
    if let Ok(runtime) = std::env::var("XDG_RUNTIME_DIR") {
        let p = PathBuf::from(runtime);
        if p.is_dir() {
            return p.join("idm-rs.sock");
        }
    }
    let user = std::env::var("USER").unwrap_or_else(|_| "default".to_string());
    PathBuf::from(format!("/tmp/idm-rs-{user}.sock"))
}

#[cfg(windows)]
fn read_windows_endpoint() -> Option<(u16, String)> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let content = std::fs::read_to_string(base.join("idm-rs").join("ipc.endpoint")).ok()?;
    let mut lines = content.lines();
    let port = lines.next()?.trim().parse::<u16>().ok()?;
    let token = lines.next()?.trim().to_string();
    if token.is_empty() {
        return None;
    }
    Some((port, token))
}

fn find_idm_rs_binary() -> PathBuf {
    #[cfg(windows)]
    let exe_name = "idm-rs.exe";
    #[cfg(not(windows))]
    let exe_name = "idm-rs";

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(exe_name);
            if sibling.is_file() {
                return sibling;
            }
        }
    }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        let installed = local.join("Programs").join("IDM-RS").join(exe_name);
        if installed.is_file() {
            return installed;
        }
    }
    #[cfg(not(windows))]
    if let Ok(home) = std::env::var("HOME") {
        let local = PathBuf::from(home).join(".local/bin/idm-rs");
        if local.is_file() {
            return local;
        }
    }
    PathBuf::from(exe_name)
}

fn read_native_message(reader: &mut impl Read) -> io::Result<Option<String>> {
    let mut len_buf = [0u8; 4];
    match reader.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > 10 * 1024 * 1024 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid native message length",
        ));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    let s = String::from_utf8(buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some(s))
}

fn write_native_message(writer: &mut impl Write, payload: &str) -> io::Result<()> {
    let bytes = payload.as_bytes();
    let len = (bytes.len() as u32).to_le_bytes();
    writer.write_all(&len)?;
    writer.write_all(bytes)?;
    writer.flush()
}

fn launch_background() -> io::Result<()> {
    let bin = find_idm_rs_binary();
    let mut cmd = Command::new(bin);
    cmd.arg("--background")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let _ = cmd.spawn()?;
    Ok(())
}

#[cfg(unix)]
fn send_to_app(msg: &str, is_ping: bool) -> io::Result<String> {
    let sock = socket_path();
    let stream = match UnixStream::connect(&sock) {
        Ok(s) => s,
        Err(_) if is_ping => {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "IDM-RS is not running",
            ))
        }
        Err(_) => {
            launch_background()?;
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut connected = None;
            while Instant::now() < deadline {
                thread::sleep(Duration::from_millis(120));
                if let Ok(s) = UnixStream::connect(&sock) {
                    connected = Some(s);
                    break;
                }
            }
            connected.ok_or_else(|| {
                io::Error::new(io::ErrorKind::TimedOut, "Timed out waiting for IDM-RS to start")
            })?
        }
    };
    exchange_line(stream, format!("{}\n", msg.trim()))
}

#[cfg(windows)]
fn send_to_app(msg: &str, is_ping: bool) -> io::Result<String> {
    let try_connect = || {
        let (port, token) = read_windows_endpoint()?;
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        TcpStream::connect_timeout(&addr, Duration::from_millis(500))
            .ok()
            .map(|s| (s, token))
    };

    let (stream, token) = match try_connect() {
        Some(pair) => pair,
        None if is_ping => {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "IDM-RS is not running",
            ))
        }
        None => {
            launch_background()?;
            let deadline = Instant::now() + Duration::from_secs(6);
            let mut connected = None;
            while Instant::now() < deadline {
                thread::sleep(Duration::from_millis(120));
                if let Some(pair) = try_connect() {
                    connected = Some(pair);
                    break;
                }
            }
            connected.ok_or_else(|| {
                io::Error::new(io::ErrorKind::TimedOut, "Timed out waiting for IDM-RS to start")
            })?
        }
    };
    exchange_line(stream, format!("{token}\n{}\n", msg.trim()))
}

fn exchange_line<S: Read + Write>(mut stream: S, wire: String) -> io::Result<String> {
    stream.write_all(wire.as_bytes())?;
    stream.flush()?;
    let mut line = String::new();
    let mut br = BufReader::new(stream);
    if br.read_line(&mut line).is_ok() && !line.trim().is_empty() {
        Ok(line.trim().to_string())
    } else {
        Ok("{\"ok\":true,\"app\":\"idm-rs\"}".to_string())
    }
}

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut reader = stdin.lock();

    while let Ok(Some(msg)) = read_native_message(&mut reader) {
        let is_ping = msg.contains("\"ping\"");
        let reply = match send_to_app(&msg, is_ping) {
            Ok(line) => line,
            Err(e) => format!(
                "{{\"ok\":false,\"error\":\"{}\"}}",
                escape_json(&e.to_string())
            ),
        };
        if write_native_message(&mut stdout, &reply).is_err() {
            break;
        }
    }
}

fn escape_json(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', " ")
        .replace('\r', " ")
}
