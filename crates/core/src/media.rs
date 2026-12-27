use std::ops::Range;
use std::path::Path;

pub const MAX_BYTES: u64 = 20 * 1024 * 1024; // Gemini's inline request limit, the tightest wire.
const OPEN: &str = "[[wick-media ";
const CLOSE: &str = "]]";

pub fn mime(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "aif" | "aiff" => "audio/aiff",
        "aac" => "audio/aac",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "mp4" | "m4v" => "video/mp4",
        "mpeg" | "mpg" => "video/mpeg",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "flv" => "video/x-flv",
        "webm" => "video/webm",
        "wmv" => "video/x-ms-wmv",
        "3gp" => "video/3gpp",
        _ => return None,
    })
}

pub fn marker(mime: &str, path: &Path) -> String {
    format!("{OPEN}{mime} {}{CLOSE}", path.display())
}

pub fn has_marker(text: &str) -> bool {
    text.contains(OPEN)
}

pub fn markers(text: &str) -> Vec<(Range<usize>, &str, &str)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(start) = text[from..].find(OPEN).map(|at| from + at) {
        let body = start + OPEN.len();
        let Some(end) = text[body..].find(CLOSE).map(|at| body + at) else {
            break;
        };
        if let Some((mime, path)) = text[body..end].split_once(' ') {
            out.push((start..end + CLOSE.len(), mime, path));
        }
        from = end + CLOSE.len();
    }
    out
}

pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_pads() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b""), "");
    }

    #[test]
    fn markers_round_trip_paths_with_spaces() {
        let text = format!(
            "a {} b {}",
            marker("video/mp4", Path::new("/x/my clip.mp4")),
            marker("audio/mpeg", Path::new("/y.mp3"))
        );
        let found = markers(&text);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].1, found[0].2), ("video/mp4", "/x/my clip.mp4"));
        assert_eq!((found[1].1, found[1].2), ("audio/mpeg", "/y.mp3"));
        assert_eq!(
            &text[found[1].0.clone()],
            marker("audio/mpeg", Path::new("/y.mp3"))
        );
        assert_eq!(mime(Path::new("a.MOV")), Some("video/quicktime"));
        assert_eq!(mime(Path::new("a.txt")), None);
    }
}
