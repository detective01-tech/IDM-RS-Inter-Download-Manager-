use crate::model::Category;
use percent_encoding::percent_decode_str;
use std::path::Path;
use url::Url;

pub fn classify_filename(file_name: &str, mime_type: Option<&str>) -> Category {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "zst" | "cab" | "arj"
        | "lzh" | "ace" | "r00" | "r01" => return Category::Compressed,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
        | "rtf" | "txt" | "csv" | "epub" | "djvu" | "ps" | "md" => return Category::Documents,
        "mp3" | "wav" | "flac" | "ogg" | "opus" | "m4a" | "aac" | "wma" | "aiff" | "mid"
        | "midi" => return Category::Music,
        "exe" | "msi" | "msu" | "deb" | "rpm" | "appimage" | "sh" | "bin" | "run" | "dmg"
        | "pkg" | "apk" | "iso" | "img" | "flatpak" | "snap" | "jar" => {
            return Category::Programs
        }
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "wmv" | "flv" | "m4v" | "mpg" | "mpeg"
        | "3gp" | "ts" | "ogv" => return Category::Video,
        _ => {}
    }

    if let Some(mime) = mime_type {
        let m = mime.to_ascii_lowercase();
        if m.starts_with("video/") {
            return Category::Video;
        }
        if m.starts_with("audio/") {
            return Category::Music;
        }
        if m.contains("zip")
            || m.contains("x-rar")
            || m.contains("x-7z")
            || m.contains("x-tar")
            || m.contains("gzip")
            || m.contains("x-xz")
            || m.contains("x-bzip")
        {
            return Category::Compressed;
        }
        if m.contains("pdf")
            || m.contains("word")
            || m.contains("excel")
            || m.contains("powerpoint")
            || m.contains("officedocument")
            || m.contains("text/plain")
        {
            return Category::Documents;
        }
        if m.contains("x-executable")
            || m.contains("x-debian-package")
            || m.contains("x-iso9660")
            || m.contains("x-msdownload")
            || m.contains("vnd.android.package-archive")
        {
            return Category::Programs;
        }
    }

    Category::General
}

pub fn extract_filename_from_content_disposition(header_val: &str) -> Option<String> {
    // Prefer RFC 5987 filename*=UTF-8''...
    for part in header_val.split(';') {
        let trimmed = part.trim();
        if let Some(rest) = trimmed
            .strip_prefix("filename*=")
            .or_else(|| trimmed.strip_prefix("FILENAME*="))
        {
            let value = rest.trim().trim_matches('"');
            let encoded = if let Some((_, after)) = value.split_once("''") {
                after
            } else {
                value
            };
            let decoded = percent_decode_str(encoded).decode_utf8_lossy().to_string();
            let cleaned = sanitize_filename(&decoded);
            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
    }

    // Fallback to classic filename="..."
    for part in header_val.split(';') {
        let trimmed = part.trim();
        if let Some(rest) = trimmed
            .strip_prefix("filename=")
            .or_else(|| trimmed.strip_prefix("FILENAME="))
        {
            let unquoted = rest.trim().trim_matches('"').trim_matches('\'');
            let decoded = percent_decode_str(unquoted).decode_utf8_lossy().to_string();
            let cleaned = sanitize_filename(&decoded);
            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
    }

    None
}

/// Returns true when a filename looks like a placeholder or an opaque UUID/hash token
/// (e.g. GitHub/S3 redirect blob `9b592107-2b22-49de-ad6a-fb1148aadd19`) rather than a real filename.
pub fn looks_like_opaque_filename(name: &str) -> bool {
    let n = name.trim();
    if n.is_empty() {
        return true;
    }
    let lower = n.to_ascii_lowercase();
    if matches!(lower.as_str(), "download.bin" | "download" | "watch" | "video" | "index.html") {
        return true;
    }
    // Classic 8-4-4-4-12 UUID with no file extension
    let is_uuid = n.len() == 36
        && n.chars().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        });
    if is_uuid {
        return true;
    }
    // Extensionless long hex/token ID (e.g. SHA/MD5/random object key)
    let has_ext = Path::new(n).extension().and_then(|e| e.to_str()).is_some();
    if !has_ext && n.len() >= 20 && n.chars().all(|c| c.is_ascii_hexdigit() || c == '-' || c == '_') {
        return true;
    }
    false
}

pub fn extract_filename_from_url(raw_url: &str) -> String {
    if let Ok(parsed) = Url::parse(raw_url) {
        // 1. Prefer signed CDN query headers (GitHub Releases, S3, Azure, Cloudflare R2, Gofile)
        for (k, v) in parsed.query_pairs() {
            let key = k.to_ascii_lowercase();
            if key == "response-content-disposition" || key == "content-disposition" {
                if let Some(cd_name) = extract_filename_from_content_disposition(&v) {
                    return cd_name;
                }
            }
        }
        for (k, v) in parsed.query_pairs() {
            let key = k.to_ascii_lowercase();
            if matches!(key.as_str(), "filename" | "file") {
                let cleaned = sanitize_filename(&v);
                if !cleaned.is_empty() && !looks_like_opaque_filename(&cleaned) {
                    return cleaned;
                }
            }
        }

        // 2. Fall back to the final URL path segment
        if let Some(segments) = parsed.path_segments() {
            if let Some(last) = segments.rev().find(|s| !s.is_empty()) {
                let decoded = percent_decode_str(last).decode_utf8_lossy().to_string();
                let cleaned = sanitize_filename(&decoded);
                if !cleaned.is_empty() {
                    return cleaned;
                }
            }
        }
    }
    "download.bin".to_string()
}

pub fn sanitize_filename(name: &str) -> String {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .trim();
    let cleaned: String = base
        .chars()
        .filter(|c| !matches!(c, '\0'..='\x1f' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    if trimmed.is_empty() {
        String::new()
    } else {
        trimmed
    }
}

pub fn is_valid_http_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    match Url::parse(trimmed) {
        Ok(u) => matches!(u.scheme(), "http" | "https") && u.host_str().is_some(),
        Err(_) => false,
    }
}

pub fn url_matches_capture_extensions(raw: &str, exts: &[String]) -> bool {
    if !is_valid_http_url(raw) {
        return false;
    }
    let filename = extract_filename_from_url(raw);
    let ext = Path::new(&filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if ext.is_empty() {
        return false;
    }
    exts.iter().any(|allowed| allowed.eq_ignore_ascii_case(&ext))
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const TB: f64 = 1024.0 * 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= TB {
        format!("{:.2} TB", b / TB)
    } else if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{bytes} Bytes")
    }
}

pub fn format_speed(bytes_per_sec: u64) -> String {
    if bytes_per_sec == 0 {
        return String::new();
    }
    format!("{}/sec", format_bytes(bytes_per_sec))
}

pub fn format_eta(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds} sec")
    } else if seconds < 3600 {
        let m = seconds / 60;
        let s = seconds % 60;
        format!("{m} min {s} sec")
    } else {
        let h = seconds / 3600;
        let m = (seconds % 3600) / 60;
        format!("{h} hr {m} min")
    }
}
