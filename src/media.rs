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

#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub width: i32,
    pub height: i32,
    pub pixels: std::sync::Arc<Vec<u32>>,
}
pub fn preview(raw: &str) -> Option<Preview> {
    if raw.len() > 32 * 1024 * 1024 {
        return None;
    }
    let bytes = STANDARD.decode(raw).ok()?;
    if !(bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || gif(&bytes)
        || bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
    {
        return None;
    }
    use std::{ffi::c_void, ptr::null_mut};
    use windows_sys::Win32::{Graphics::GdiPlus::*, UI::Shell::SHCreateMemStream};
    // Decode into a bounded, top-down BGRA buffer. No GDI objects cross threads.
    unsafe {
        let mut token = 0;
        let startup = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        if GdiplusStartup(&mut token, &startup, null_mut()) != 0 {
            return None;
        }
        let stream = SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32);
        let mut src = null_mut();
        let mut dst = null_mut();
        let mut g = null_mut();
        let mut buf = Vec::<u32>::new();
        let dims = (|| {
            if stream.is_null() || GdipLoadImageFromStream(stream, &mut src) != 0 {
                return None;
            }
            let (mut w, mut h) = (0, 0);
            if GdipGetImageWidth(src, &mut w) != 0
                || GdipGetImageHeight(src, &mut h) != 0
                || w == 0
                || h == 0
                || u64::from(w) * u64::from(h) > 48_000_000
            {
                return None;
            }
            let scale = (320.0 / w as f64).min(224.0 / h as f64).min(1.0);
            let width = ((w as f64 * scale).round() as i32).max(1);
            let height = ((h as f64 * scale).round() as i32).max(1);
            buf.resize((width * height) as usize, 0xff202a38);
            if GdipCreateBitmapFromScan0(
                width,
                height,
                width * 4,
                0x26200a,
                buf.as_mut_ptr().cast(),
                &mut dst,
            ) != 0
                || GdipGetImageGraphicsContext(dst.cast(), &mut g) != 0
            {
                return None;
            }
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            if GdipDrawImageRectI(g, src, 0, 0, width, height) != 0 {
                return None;
            }
            Some((width, height))
        })();
        if !g.is_null() {
            GdipDeleteGraphics(g);
        }
        if !dst.is_null() {
            GdipDisposeImage(dst.cast());
        }
        if !src.is_null() {
            GdipDisposeImage(src);
        }
        if !stream.is_null() {
            let table = *(stream as *const *const *const c_void);
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*table.add(2));
            release(stream);
        }
        GdiplusShutdown(token);
        dims.map(|(width, height)| Preview {
            width,
            height,
            pixels: buf.into(),
        })
    }
}
