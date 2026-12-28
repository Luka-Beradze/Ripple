use crate::setup::{R, tool};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{io::Read, path::Path};
const LIMIT: usize = 16 * 1024 * 1024;
#[derive(Clone)]
pub enum Media {
    Image(String),
    Clipboard(std::sync::Arc<Vec<u8>>),
    Tenor(String),
}
impl Media {
    pub fn title(&self) -> &str {
        match self {
            Self::Image(path) => Path::new(path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Image"),
            Self::Clipboard(b) => {
                if gif(b) {
                    "Pasted GIF"
                } else {
                    "Pasted image"
                }
            }
            Self::Tenor(_) => "Tenor GIF",
        }
    }
    pub fn data(&self) -> R<String> {
        let bytes = match self {
            Self::Clipboard(b) => return encode(b),
            Self::Image(path) => {
                let f = std::fs::File::open(path).map_err(|_| "Cannot open image")?;
                let mut buf = vec![];
                f.take((LIMIT + 1) as u64)
                    .read_to_end(&mut buf)
                    .map_err(|_| "Cannot read image")?;
                buf
            }
            Self::Tenor(link) => {
                if !is_tenor(link) {
                    return Err("Invalid Tenor URL");
                }
                let file = tool("curl.exe")
                    .args([
                        "-q",
                        "-fs",
                        "--proto",
                        "=https",
                        "--max-time",
                        "25",
                        "--max-filesize",
                        "16777216",
                        "--",
                        link,
                    ])
                    .output()
                    .map_err(|_| "Cannot download GIF")?;
                if !file.status.success() || !gif(&file.stdout) {
                    return Err("Save GIF and attach it");
                }
                file.stdout
            }
        };
        encode(&bytes)
    }
}
pub fn is_tenor(link: &str) -> bool {
    link.strip_prefix("https://media.tenor.com/")
        .is_some_and(|s| {
            s.ends_with(".gif")
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._/=".contains(&b))
                && !s.contains("..")
        })
}
fn gif(b: &[u8]) -> bool {
    b.starts_with(b"GIF89a") || b.starts_with(b"GIF87a")
}
fn encode(b: &[u8]) -> R<String> {
    if b.len() > LIMIT {
        return Err("Image exceeds 16 MB");
    }
    let kind = if gif(b) {
        "gif"
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if b.starts_with(&[255, 216, 255]) {
        "jpeg"
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        "webp"
    } else {
        return Err("Unsupported image");
    };
    Ok(format!(
        "data:image/{kind};filename=image.{kind};base64,{}",
        STANDARD.encode(b)
    ))
}
#[test]
fn tenor_and_image_types() {
    assert!(is_tenor("https://media.tenor.com/a_b-AAAAC/cat.gif"));
    assert!(!is_tenor("https://media.tenor.com.evil.test/cat.gif"));
    assert!(!is_tenor("https://tenor.com/view/page"));
    assert!(encode(b"GIF89a").unwrap().starts_with("data:image/gif;"));
    assert!(encode(b"<html>").is_err());
}
