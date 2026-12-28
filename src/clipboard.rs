#![allow(unsafe_op_in_unsafe_fn)]
use crate::media::Media;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, GdiPlus::*},
        System::{Com::StructuredStorage::*, DataExchange::*, Memory::*},
        UI::Shell::DragQueryFileW,
    },
    core::{GUID, w},
};
const LIMIT: usize = 16 * 1024 * 1024;
struct Open;
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}
unsafe fn bytes(h: HGLOBAL) -> Option<Vec<u8>> {
    if h.is_null() {
        return None;
    }
    let n = GlobalSize(h);
    if !(1..=LIMIT).contains(&n) {
        return None;
    }
    let p = GlobalLock(h);
    if p.is_null() {
        return None;
    }
    let b = std::slice::from_raw_parts(p.cast::<u8>(), n).to_vec();
    GlobalUnlock(h);
    Some(b)
}
unsafe fn png(bitmap: HBITMAP) -> Option<Vec<u8>> {
    let mut info = BITMAP::default();
    if GetObjectW(
        bitmap,
        size_of::<BITMAP>() as i32,
        (&mut info as *mut BITMAP).cast(),
    ) == 0
        || i64::from(info.bmWidth) * i64::from(info.bmHeight) > 32_000_000
    {
        return None;
    }
    let mut token = 0;
    let config = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    if GdiplusStartup(&mut token, &config, null_mut()) != 0 {
        return None;
    }
    let mut image = null_mut();
    let mut stream = null_mut();
    let mut data = None;
    if GdipCreateBitmapFromHBITMAP(bitmap, null_mut(), &mut image) == 0 {
        if CreateStreamOnHGlobal(null_mut(), 1, &mut stream) == 0 {
            let codec = GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
            let mut h = null_mut();
            if GdipSaveImageToStream(image.cast(), stream, &codec, null()) == 0
                && GetHGlobalFromStream(stream, &mut h) == 0
            {
                data = bytes(h);
            }
            // IStream inherits IUnknown. Release the single reference and its HGLOBAL.
            let table = *(stream as *const *const *const c_void);
            let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                std::mem::transmute(*table.add(2));
            release(stream);
        }
        GdipDisposeImage(image.cast());
    }
    GdiplusShutdown(token);
    data
}
fn clean(mut b: Vec<u8>) -> Option<Media> {
    // HGLOBAL can be larger than the image; omit allocator padding.
    if b.starts_with(b"GIF89a") || b.starts_with(b"GIF87a") {
        b.truncate(b.iter().rposition(|&x| x == 0x3b)? + 1);
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        b.truncate(b.windows(8).position(|w| w == b"IEND\xaeB\x60\x82")? + 8);
    } else {
        return None;
    }
    Some(Media::Clipboard(b.into()))
}
pub unsafe fn read(hwnd: HWND) -> Result<Option<Media>, &'static str> {
    if OpenClipboard(hwnd) == 0 {
        return Result::Ok(None);
    }
    let _close = Open;
    if IsClipboardFormatAvailable(15) != 0 {
        let drop = GetClipboardData(15);
        if !drop.is_null() {
            let mut name = vec![0u16; 32768];
            let n = DragQueryFileW(drop, 0, name.as_mut_ptr(), 32768);
            let path = String::from_utf16_lossy(&name[..n.min(32767) as usize]);
            if [".png", ".gif", ".jpg", ".jpeg", ".webp"]
                .iter()
                .any(|s| path.to_lowercase().ends_with(s))
            {
                return Result::Ok(Some(Media::Image(path)));
            }
        }
    }
    if IsClipboardFormatAvailable(13) != 0
        && let Some(raw) = bytes(GetClipboardData(13))
        && raw.len() <= 8192
    {
        let link = String::from_utf16_lossy(
            &raw.as_chunks::<2>()
                .0
                .iter()
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .take_while(|c| *c != 0)
                .collect::<Vec<_>>(),
        );
        if crate::media::is_tenor(link.trim()) {
            return Result::Ok(Some(Media::Tenor(link.trim().to_owned())));
        }
    }
    for format in [w!("image/gif"), w!("GIF"), w!("PNG"), w!("image/png")] {
        let id = RegisterClipboardFormatW(format);
        if id != 0
            && IsClipboardFormatAvailable(id) != 0
            && let Some(media) = bytes(GetClipboardData(id)).and_then(clean)
        {
            return Result::Ok(Some(media));
        }
    }
    if IsClipboardFormatAvailable(2) != 0 {
        return png(GetClipboardData(2))
            .and_then(clean)
            .map(Some)
            .ok_or("Paste failed • try a smaller file");
    }
    Result::Ok(None)
}
#[test]
fn bitmap_conversion() {
    unsafe {
        let b = CreateBitmap(2, 2, 1, 32, [0xff112233u32; 4].as_ptr().cast());
        let png = png(b);
        DeleteObject(b);
        assert!(
            png.and_then(clean)
                .unwrap()
                .data()
                .unwrap()
                .starts_with("data:image/png;")
        );
    }
}
#[test]
fn gif_clipboard_retains_frames() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut image = STANDARD
        .decode("R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==")
        .unwrap();
    let frame = image[19..image.len() - 1].to_vec();
    image.pop();
    image.extend(frame);
    image.push(0x3b);
    let mut padded = image.clone();
    padded.extend([0, 0]);
    let data = clean(padded).unwrap().data().unwrap();
    assert_eq!(
        STANDARD.decode(data.split_once(',').unwrap().1).unwrap(),
        image
    );
}
