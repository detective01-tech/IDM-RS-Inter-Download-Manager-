use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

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

fn find_idm_rs_binary() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("idm-rs");
            if sibling.is_file() {
                return sibling;
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let local = PathBuf::from(home).join(".local/bin/idm-rs");
        if local.is_file() {
            return local;
        }
    }
    PathBuf::from("idm-rs")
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
    let s = String::from_utf8(buf)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some(s))
}

fn write_native_message(writer: &mut impl Write, payload: &str) -> io::Result<()> {
    let bytes = payload.as_bytes();
    let len = (bytes.len() as u32).to_le_bytes();
    writer.write_all(&len)?;
    writer.write_all(bytes)?;
    writer.flush()
}

fn connect_or_launch(is_ping: bool) -> io::Result<UnixStream> {
    let sock = socket_path();
    if let Ok(stream) = UnixStream::connect(&sock) {
        return Ok(stream);
    }
    if is_ping {
        return Err(io::Error::new(
            io::ErrorKind::NotConnected,
            "IDM-RS is not running",
        ));
    }

    // Auto-launch IDM-RS detached in --background mode so ONLY the popup dialog appears
    // (not the full IDM Home window), matching real Windows IDM.
    let bin = find_idm_rs_binary();
    let _ = Command::new(bin)
        .arg("--background")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;

    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        thread::sleep(Duration::from_millis(120));
        if let Ok(stream) = UnixStream::connect(&sock) {
            return Ok(stream);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "Timed out waiting for IDM-RS to start",
    ))
}

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut reader = stdin.lock();

    while let Ok(Some(msg)) = read_native_message(&mut reader) {
        let is_ping = msg.contains("\"ping\"");
        let reply = match connect_or_launch(is_ping) {
            Ok(mut stream) => {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
                let send_res = stream
                    .write_all(format!("{}\n", msg.trim()).as_bytes())
                    .and_then(|()| stream.flush());
                match send_res {
                    Ok(()) => {
                        let mut line = String::new();
                        let mut br = BufReader::new(stream);
                        if br.read_line(&mut line).is_ok() && !line.trim().is_empty() {
                            line.trim().to_string()
                        } else {
                            "{\"ok\":true,\"app\":\"idm-rs\"}".to_string()
                        }
                    }
                    Err(e) => format!("{{\"ok\":false,\"error\":\"{}\"}}", escape_json(&e.to_string())),
                }
            }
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
