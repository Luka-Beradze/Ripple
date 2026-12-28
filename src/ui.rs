#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
    },
    core::w,
};
const fn rgb(hex: u32) -> u32 {
    (hex & 255) << 16 | (hex & 0xff00) | (hex >> 16)
}
const BG: u32 = rgb(0x10151f);
const SIDE: u32 = rgb(0x171e2b);
const PANEL: u32 = rgb(0x242f41);
const BLUE: u32 = rgb(0x3968e6);
const WHITE: u32 = rgb(0xf2f6ff);
const MUTED: u32 = rgb(0xa2b1c7);
const MINT: u32 = rgb(0x65ddc2);
const LEFT: i32 = 256;
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe fn fill(dc: HDC, r: RECT, color: u32, radius: i32) {
    let b = CreateSolidBrush(color);
    if radius == 0 {
        FillRect(dc, &r, b);
    } else {
        let old = SelectObject(dc, b);
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(dc, pen);
        SelectObject(dc, old);
    }
    DeleteObject(b);
}
unsafe fn font(size: i32) -> HFONT {
    CreateFontW(
        -size,
        0,
        0,
        0,
        if size >= 18 { 600 } else { 400 },
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        w!("Segoe UI"),
    )
}
unsafe fn label(dc: HDC, mut r: RECT, s: &str, size: i32, color: u32, align: u32) {
    let f = font(size);
    let prev = SelectObject(dc, f);
    SetTextColor(dc, color);
    let text = wide(s);
    DrawTextW(
        dc,
        text.as_ptr(),
        -1,
        &mut r,
        DT_NOPREFIX | DT_END_ELLIPSIS | DT_SINGLELINE | DT_VCENTER | align,
    );
    SelectObject(dc, prev);
    DeleteObject(f);
}
unsafe fn button(dc: HDC, r: RECT, s: &str, primary: bool) {
    fill(dc, r, if primary { BLUE } else { PANEL }, 18);
    label(dc, r, s, 16, WHITE, DT_CENTER);
}
fn active(a: &App) -> bool {
    a.ready && !a.chats.is_empty()
}
fn rows(h: i32) -> usize {
    ((h - 176) / 68).max(1) as usize
}
const EMOJI: [&str; 32] = [
    "😀", "😂", "🥹", "😍", "😎", "😭", "🥳", "😅", "❤️", "🔥", "✨", "💯", "👍", "👎", "🙏", "👏",
    "👀", "🤔", "😬", "🙃", "😴", "🤯", "😏", "😘", "😡", "😁", "😢", "🤝", "🎉", "🚀", "✅", "🤣",
];
unsafe fn open_url(hwnd: HWND, site: &str) {
    windows_sys::Win32::UI::Shell::ShellExecuteW(
        hwnd,
        w!("open"),
        wide(site).as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    );
}
unsafe fn choose(hwnd: HWND) -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut buf = vec![0u16; 32768];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: w!("Images and GIFs\0*.jpg;*.jpeg;*.gif;*.png;*.webp\0"),
        lpstrFile: buf.as_mut_ptr(),
        nMaxFile: buf.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    if GetOpenFileNameW(&mut ofn) == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(
        &buf[..buf.iter().position(|b| *b == 0)?],
    ))
}
unsafe fn preferences(dc: HDC, a: &App, w: i32) {
    let x = LEFT + 24;
    let width = w - x - 24;
    let c = &a.chats[a.sel];
    label(dc, rect(x, 20, width - 108, 44), "Settings", 26, WHITE, 0);
    button(dc, rect(w - 120, 22, 98, 40), "Back", false);
    label(
        dc,
        rect(x, 80, width, 28),
        &format!("Local nickname   /   {}", c.name),
        18,
        WHITE,
        0,
    );
    fill(dc, rect(x, 118, width - 105, 44), PANEL, 14);
    button(dc, rect(w - 119, 118, 95, 44), "Save", true);
    label(
        dc,
        rect(x, 165, width, 26),
        "Only visible in Ripple. Clear and save to use the original name.",
        14,
        MUTED,
        0,
    );
    label(dc, rect(x, 211, width, 31), "Sync from phone", 19, WHITE, 0);
    label(
        dc,
        rect(x, 243, width, 26),
        "Silent phone request for contacts and groups. No chat history.",
        14,
        MUTED,
        0,
    );
    button(dc, rect(x, 280, 164, 42), "Request sync", false);
    label(
        dc,
        rect(x, 345, width, 30),
        "Signal Secure Backups",
        19,
        WHITE,
        0,
    );
    label(
        dc,
        rect(x, 378, width, 25),
        "Restore during Signal setup on your phone. Keep your key there.",
        14,
        MUTED,
        0,
    );
    button(
        dc,
        rect(x, 415, 225, 42),
        "Open Signal recovery guide",
        false,
    );
    button(
        dc,
        rect(x + 234, 415, 188, 42),
        "Desktop transfer guide",
        false,
    );
    label(dc, rect(x, 470, width, 30), &a.status, 16, MINT, 0);
}
const TIMES: &[(u32, &str)] = &[
    (0, "Off"),
    (5, "5 seconds"),
    (10, "10 seconds"),
    (30, "30 seconds"),
    (60, "1 minute"),
    (300, "5 minutes"),
    (1800, "30 minutes"),
    (3600, "1 hour"),
    (28800, "8 hours"),
    (86400, "1 day"),
    (604800, "1 week"),
    (2419200, "4 weeks"),
];
fn duration(t: Option<u32>) -> String {
    match t {
        None => "Unknown".into(),
        Some(n) => TIMES
            .iter()
            .find(|v| v.0 == n)
            .map(|v| v.1.to_owned())
            .unwrap_or_else(|| format!("{n}s")),
    }
}
unsafe fn timer_menu(hwnd: HWND, x: i32, y: i32) {
    let (id, t) = STATE.with_borrow(|a| (a.chats[a.sel].id.clone(), a.chats[a.sel].timer));
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    AppendMenuW(menu, MF_DISABLED, 0, w!("Disappearing messages"));
    for (i, (n, title)) in TIMES.iter().enumerate() {
        let flags = if t == Some(*n) { MF_CHECKED } else { MF_STRING };
        AppendMenuW(menu, flags, i + 1, wide(title).as_ptr());
    }
    let mut p = POINT { x, y };
    ClientToScreen(hwnd, &mut p);
    let choice = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY,
        p.x,
        p.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
    if choice > 0
        && let Some(&(n, _)) = TIMES.get(choice as usize - 1)
    {
        STATE.with_borrow_mut(|a| {
            if active(a) && a.chats[a.sel].id == id {
                a.set_timer(n)
            }
        });
    }
}
unsafe extern "system" fn paste_proc(
    edit: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    _: usize,
    parent: usize,
) -> isize {
    if msg == WM_PASTE && STATE.with_borrow(|a| active(a) && !a.settings) {
        let hwnd = parent as HWND;
        let clip = crate::clipboard::read(hwnd);
        if !matches!(clip, Ok(None)) {
            STATE.with_borrow_mut(|a| {
                if !active(a) || a.settings {
                    return;
                }
                match clip {
                    Ok(Some(m)) => {
                        a.chats[a.sel].attachment = Some(m);
                        a.emoji = false;
                    }
                    Err(e) => a.status = e.into(),
                    _ => {}
                }
            });
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
    }
    windows_sys::Win32::UI::Shell::DefSubclassProc(edit, msg, wp, lp)
}
unsafe fn icon(dc: HDC, x: i32, y: i32, s: &str) {
    let f = CreateFontW(
        -21,
        0,
        0,
        0,
        400,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        w!("Segoe UI Emoji"),
    );
    let prev = SelectObject(dc, f);
    SetTextColor(dc, WHITE);
    DrawTextW(
        dc,
        wide(s).as_ptr(),
        -1,
        &mut rect(x, y, 36, 42),
        DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
    );
    SelectObject(dc, prev);
    DeleteObject(f);
}

unsafe fn toolbar(dc: HDC, a: &App, w: i32, h: i32) {
    let x = LEFT + 20;
    for (i, glyph) in ["🖼", "🎞", "😀"].iter().enumerate() {
        icon(dc, w - 190 + i as i32 * 39, h - 68, glyph);
    }
    if let Some(m) = &a.chats[a.sel].attachment {
        fill(dc, rect(x, h - 114, w - x - 20, 34), SIDE, 14);
        label(
            dc,
            rect(x + 12, h - 114, w - x - 85, 34),
            m.title(),
            15,
            MINT,
            0,
        );
        button(dc, rect(w - 52, h - 114, 32, 32), "×", false);
    }
    if a.emoji {
        fill(dc, rect(x, h - 306, 370, 184), SIDE, 18);
        for (i, s) in EMOJI.iter().enumerate() {
            let r = rect(
                x + 8 + i as i32 % 8 * 44,
                h - 302 + i as i32 / 8 * 44,
                44,
                44,
            );
            let f = CreateFontW(
                -24,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                w!("Segoe UI Emoji"),
            );
            let prev = SelectObject(dc, f);
            SetTextColor(dc, WHITE);
            DrawTextW(
                dc,
                wide(s).as_ptr(),
                -1,
                &mut { r },
                DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
            );
            SelectObject(dc, prev);
            DeleteObject(f);
        }
    }
}
unsafe fn action(hwnd: HWND, edit: HWND, w: i32, h: i32, x: i32, y: i32) -> bool {
    let hit = |x0: i32, y0: i32, width: i32, height: i32| {
        x >= x0 && x < x0 + width && y >= y0 && y < y0 + height
    };
    let (online, settings, emoji) = STATE.with_borrow(|a| (active(a), a.settings, a.emoji));
    if !online {
        return false;
    }
    let text = read(edit);
    let left = LEFT + 20;
    if settings {
        if hit(w - 120, 22, 98, 40) {
            let draft = STATE.with_borrow_mut(|a| {
                a.settings = false;
                std::mem::take(&mut a.chats[a.sel].draft)
            });
            SetWindowTextW(edit, wide(&draft).as_ptr());
        } else if hit(w - 119, 118, 95, 44) {
            STATE.with_borrow_mut(|a| a.rename(&text));
        } else if hit(LEFT + 24, 280, 164, 42) {
            STATE.with_borrow_mut(App::sync);
        } else if hit(LEFT + 258, 415, 188, 42) {
            open_url(
                hwnd,
                "https://support.signal.org/hc/en-us/articles/360007320551-Linked-Devices",
            );
        } else if hit(LEFT + 24, 415, 225, 42) {
            open_url(
                hwnd,
                "https://support.signal.org/hc/en-us/articles/10075139325850-Troubleshooting-Signal-Secure-Backups",
            );
        }
        return true;
    }
    if emoji {
        STATE.with_borrow_mut(|a| a.emoji = false);
        if hit(left + 8, h - 302, 352, 176) {
            let i = ((y - h + 302) / 44) * 8 + (x - left - 8) / 44;
            SendMessageW(edit, 0x00c2, 1, wide(EMOJI[i as usize]).as_ptr() as isize);
        }
        return true;
    }
    if hit(w - 292, 19, 158, 40) {
        timer_menu(hwnd, w - 292, 60);
    } else if hit(w - 124, 19, 104, 40) {
        let name = STATE.with_borrow_mut(|a| {
            a.settings = true;
            a.chats[a.sel].draft = text;
            a.names.get(&a.chats[a.sel].id).cloned().unwrap_or_default()
        });
        SetWindowTextW(edit, wide(&name).as_ptr());
    } else if hit(w - 190, h - 68, 36, 42) {
        let peer = STATE.with_borrow(|a| a.chats[a.sel].id.clone());
        if let Some(path) = choose(hwnd) {
            STATE.with_borrow_mut(|a| {
                if active(a) && a.chats[a.sel].id == peer {
                    a.chats[a.sel].attachment = Some(Media::Image(path))
                }
            });
        }
    } else if hit(w - 151, h - 68, 36, 42) {
        if media::is_tenor(text.trim()) {
            STATE.with_borrow_mut(|a| {
                a.chats[a.sel].attachment = Some(Media::Tenor(text.trim().to_owned()))
            });
            SetWindowTextW(edit, w!(""));
        } else {
            let choice = MessageBoxW(
                hwnd,
                w!(
                    "Find a GIF on Tenor. Save it and click 🖼, or paste a direct media.tenor.com GIF link to attach it.\n\nOpen Tenor in your browser?"
                ),
                w!("Tenor GIFs"),
                MB_YESNO | MB_ICONINFORMATION,
            );
            if choice == IDYES {
                open_url(hwnd, "https://tenor.com/");
            }
        }
    } else if hit(w - 112, h - 68, 36, 42) {
        STATE.with_borrow_mut(|a| a.emoji = true);
    } else if hit(w - 52, h - 114, 32, 32) {
        STATE.with_borrow_mut(|a| a.chats[a.sel].attachment = None);
    } else {
        return false;
    }
    true
}

thread_local! {static BUBBLES:RefCell<Vec<(RECT,u64)>>=const{RefCell::new(Vec::new())};}
unsafe fn destination(hwnd: HWND, ext: &str) -> Option<std::path::PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut buffer = wide(&format!(
        "Ripple-{}.{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis(),
        ext
    ));
    buffer.resize(32768, 0);
    let suffix = wide(ext);
    let filter = wide(&format!("{} media\0*.{}\0", ext.to_uppercase(), ext));
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFile: buffer.as_mut_ptr(),
        nMaxFile: 32768,
        lpstrDefExt: suffix.as_ptr(),
        lpstrFilter: filter.as_ptr(),
        lpstrTitle: w!("Save media with a new filename"),
        Flags: OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_EXPLORER,
        ..Default::default()
    };
    if GetSaveFileNameW(&mut dialog) == 0 {
        return None;
    }
    let mut path = std::path::PathBuf::from(String::from_utf16_lossy(
        &buffer[..buffer.iter().position(|v| *v == 0)?],
    ));
    path.set_extension(ext);
    Some(path)
}
unsafe fn bubble_menu(hwnd: HWND, x: i32, y: i32) {
    let Some(key) = BUBBLES.with_borrow(|b| {
        b.iter()
            .find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
            .map(|e| e.1)
    }) else {
        return;
    };
    let Some((peer, mine, meta)) = STATE.with_borrow(|a| {
        if !active(a) || a.settings || a.emoji {
            return None;
        }
        let c = &a.chats[a.sel];
        let l = c.lines.iter().find(|l| l.4 == key)?;
        Some((c.id.clone(), l.1, l.3.clone()))
    }) else {
        return;
    };
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    for (i, f) in meta.files.iter().enumerate() {
        AppendMenuW(
            menu,
            MF_STRING,
            i + 10,
            wide(&format!("Save {} #{} as…", f.ext.to_uppercase(), i + 1)).as_ptr(),
        );
    }
    AppendMenuW(menu, MF_STRING, 1, w!("Delete from Ripple"));
    if mine && recent(meta.stamp) {
        AppendMenuW(menu, MF_STRING, 2, w!("Delete for everyone…"));
    }
    let mut pt = POINT { x, y };
    ClientToScreen(hwnd, &mut pt);
    let pick = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY,
        pt.x,
        pt.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
    let action = match pick {
        1 => None,
        2 if mine && recent(meta.stamp) => {
            if MessageBoxW(
                hwnd,
                w!(
                    "Ask Signal to delete this message for everyone? Other devices may retain copies."
                ),
                w!("Unsend message"),
                MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
            ) != IDYES
            {
                return;
            }
            Some(Out::Unsend(peer.clone(), meta.stamp))
        }
        n if n >= 10 => {
            let Some(file) = meta.files.get(n as usize - 10) else {
                return;
            };
            let Some(path) = destination(hwnd, file.ext) else {
                return;
            };
            let sender = if mine {
                STATE.with_borrow(|a| a.me.clone())
            } else {
                peer.clone()
            };
            Some(Out::Save(sender, file.clone(), path))
        }
        _ => return,
    };
    STATE.with_borrow_mut(|a| {
        if !active(a) {
            return;
        }
        let c = &mut a.chats[a.sel];
        if c.id != peer || !c.lines.iter().any(|l| l.4 == key) {
            return;
        }
        if let Some(op) = action {
            a.status = if a.tx.as_ref().is_some_and(|tx| tx.try_send(op).is_ok()) {
                if pick == 2 {
                    "Requesting unsend…"
                } else {
                    "Saving media…"
                }
            } else {
                "Service unavailable"
            }
            .into();
        } else {
            c.lines.retain(|l| l.4 != key);
            a.scroll = 0;
            a.status = "Removed locally".into();
        }
    });
    InvalidateRect(hwnd, null(), 0);
}

fn image_height(meta: &Meta) -> i32 {
    meta.images.iter().map(|p| p.height + 8).sum()
}
unsafe fn paint(dc: HDC, a: &App, w: i32, h: i32) {
    BUBBLES.with_borrow_mut(|v| v.clear());
    SetBkMode(dc, TRANSPARENT as i32);
    fill(dc, rect(0, 0, w, h), BG, 0);
    fill(dc, rect(0, 0, LEFT, h), SIDE, 0);
    fill(dc, rect(22, 23, 34, 34), BLUE, 34);
    for d in [8, 13] {
        fill(
            dc,
            rect(22 + d, 23 + d, 34 - 2 * d, 34 - 2 * d),
            if d == 8 { WHITE } else { BLUE },
            34,
        );
    }
    label(dc, rect(68, 17, 170, 44), "Ripple", 25, WHITE, 0);
    label(dc, rect(23, 78, 200, 23), "CONVERSATIONS", 13, MUTED, 0);
    for (n, c) in a.chats.iter().skip(a.top).take(rows(h)).enumerate() {
        let y = 110 + n as i32 * 68;
        if a.sel == n + a.top {
            fill(dc, rect(10, y, LEFT - 20, 62), PANEL, 20);
        }
        fill(
            dc,
            rect(22, y + 12, 38, 38),
            if n % 2 == 0 { BLUE } else { rgb(0x267d73) },
            38,
        );
        label(
            dc,
            rect(22, y + 12, 38, 38),
            &a.display(c).chars().take(1).collect::<String>(),
            18,
            WHITE,
            DT_CENTER,
        );
        label(dc, rect(71, y + 7, 142, 24), a.display(c), 16, WHITE, 0);
        let preview = if c.lines.last().is_some_and(|v| v.2.is_some()) {
            "Disappearing message"
        } else {
            c.lines
                .last()
                .map(|x| x.0.as_str())
                .unwrap_or("Start a conversation")
        };
        label(dc, rect(71, y + 31, 159, 22), preview, 14, MUTED, 0);
        if c.unread > 0 {
            fill(dc, rect(221, y + 16, 9, 9), MINT, 9);
        }
    }
    let cx = (LEFT + w) / 2;
    let cy = h / 2;
    if active(a) {
        if a.settings {
            preferences(dc, a, w);
            return;
        }
        button(dc, rect(w - 124, 19, 104, 40), "Settings", false);
        let c = &a.chats[a.sel];
        button(
            dc,
            rect(w - 292, 19, 158, 40),
            &format!(
                "Timer · {}",
                duration(c.timer.or(if a.demo { Some(0) } else { None }))
            ),
            false,
        );
        label(
            dc,
            rect(LEFT + 26, 13, w - LEFT - 328, 30),
            a.display(c),
            21,
            WHITE,
            0,
        );
        label(
            dc,
            rect(LEFT + 26, 44, w - LEFT - 328, 20),
            if a.demo {
                "Right-click a message for options"
            } else {
                &c.id
            },
            14,
            MUTED,
            0,
        );
        fill(dc, rect(LEFT, 78, w - LEFT, 1), PANEL, 0);
        let saved = SaveDC(dc);
        let inset = if c.attachment.is_some() { 122 } else { 82 };
        IntersectClipRect(dc, LEFT, 80, w, h - inset);
        let mut bottom = h - inset - 12 + a.scroll as i32;
        let f = font(17);
        let old = SelectObject(dc, f);
        for (s, mine, expiry, meta, key) in c.lines.iter().rev() {
            let t = if let Some(e) = expiry {
                wide(&format!("⏱ {}  ·  {}", duration(Some(e.seconds)), s))
            } else {
                wide(s)
            };
            let max = (w - LEFT - 94).min(540);
            let mut r = rect(0, 0, max, 0);
            let flags = DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL;
            DrawTextW(dc, t.as_ptr(), -1, &mut r, flags | DT_CALCRECT);
            let width = r
                .right
                .min(max)
                .max(meta.images.iter().map(|p| p.width).max().unwrap_or(0))
                + 32;
            let height = r.bottom + 24 + image_height(meta);
            let x = if *mine { w - 24 - width } else { LEFT + 24 };
            bottom -= height;
            if bottom >= h - inset {
                bottom -= 10;
                continue;
            }
            let mut hit = rect(x, bottom, width, height);
            hit.top = hit.top.max(80);
            hit.bottom = hit.bottom.min(h - inset);
            BUBBLES.with_borrow_mut(|b| b.push((hit, *key)));
            fill(
                dc,
                rect(x, bottom, width, height),
                if *mine { BLUE } else { PANEL },
                24,
            );
            let mut y = bottom + 12;
            for pic in &meta.images {
                let info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: pic.width,
                        biHeight: -pic.height,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                StretchDIBits(
                    dc,
                    x + 16,
                    y,
                    pic.width,
                    pic.height,
                    0,
                    0,
                    pic.width,
                    pic.height,
                    pic.pixels.as_ptr().cast(),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                y += pic.height + 8;
            }
            SetTextColor(dc, WHITE);
            DrawTextW(
                dc,
                t.as_ptr(),
                -1,
                &mut rect(x + 16, y, width - 30, r.bottom + 5),
                flags,
            );
            bottom -= 10;
            if bottom < 80 {
                break;
            }
        }
        SelectObject(dc, old);
        DeleteObject(f);
        RestoreDC(dc, saved);
        if c.lines.is_empty() {
            label(
                dc,
                rect(LEFT, cy - 24, w - LEFT, 48),
                "Send the first message",
                18,
                MUTED,
                DT_CENTER,
            );
        }
        toolbar(dc, a, w, h);
        fill(dc, rect(LEFT + 20, h - 72, w - LEFT - 218, 50), PANEL, 20);
        button(dc, rect(w - 68, h - 69, 46, 44), "➤", true);
        if a.demo {
            button(dc, rect(16, h - 60, 224, 42), "Connect Signal Login", true);
        } else {
            label(dc, rect(19, h - 60, 220, 42), &a.status, 15, MINT, 0);
        }
    } else if let Some(q) = &a.qr {
        let n = q.width() as i32;
        let scale = ((h - 190).min(w - LEFT - 50) / (n + 8)).clamp(1, 7);
        let side = (n + 8) * scale;
        let x = cx - side / 2;
        let y = cy - side / 2;
        label(
            dc,
            rect(LEFT, y - 71, w - LEFT, 50),
            "Link your phone",
            26,
            WHITE,
            DT_CENTER,
        );
        fill(dc, rect(x, y, side, side), 0xffffff, 0);
        for i in 0..n {
            for j in 0..n {
                if q[(i as usize, j as usize)] == qrcode::Color::Dark {
                    fill(
                        dc,
                        rect(x + (i + 4) * scale, y + (j + 4) * scale, scale, scale),
                        0,
                        0,
                    );
                }
            }
        }
        label(
            dc,
            rect(LEFT, y + side + 12, w - LEFT, 42),
            "Signal   /   Settings   /   Linked devices   /   +",
            16,
            MUTED,
            DT_CENTER,
        );
    } else {
        label(
            dc,
            rect(LEFT, cy - 126, w - LEFT, 60),
            "Ripple  /  Signal Login",
            32,
            WHITE,
            DT_CENTER,
        );
        label(
            dc,
            rect(LEFT + 8, cy - 66, w - LEFT - 16, 38),
            &a.status,
            16,
            MUTED,
            DT_CENTER,
        );
        if a.rx.is_none() {
            label(
                dc,
                rect(LEFT, cy + 130, w - LEFT, 32),
                "First connection downloads Java 25 and signal-cli.",
                14,
                MUTED,
                DT_CENTER,
            );
            button(
                dc,
                rect(cx - 125, cy, 250, 50),
                "Connect Signal Login",
                true,
            );
            button(
                dc,
                rect(cx - 125, cy + 62, 250, 50),
                "Try offline demo",
                false,
            );
        }
    }
    if !active(a) {
        label(
            dc,
            rect(22, h - 60, 210, 42),
            "Unofficial client",
            15,
            MUTED,
            0,
        );
    }
}
thread_local! {
    static STATE:RefCell<App>=RefCell::new(App::default());
}
const SUBMIT: u32 = WM_APP + 1;
unsafe fn read(edit: HWND) -> String {
    let mut buf = vec![0; GetWindowTextLengthW(edit) as usize + 1];
    let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n as usize])
}
unsafe fn layout(hwnd: HWND, edit: HWND, w: i32, h: i32) {
    let show = STATE.with_borrow(active);
    if !edit.is_null() {
        if STATE.with_borrow(|a| a.settings) {
            MoveWindow(edit, LEFT + 34, 128, w - LEFT - 176, 26, 1);
        } else {
            MoveWindow(edit, LEFT + 34, h - 58, w - LEFT - 246, 26, 1);
        }
        ShowWindow(edit, if show { SW_SHOW } else { SW_HIDE });
        if show {
            SetFocus(edit);
        }
    }
    InvalidateRect(hwnd, null(), 0);
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let mut r = RECT::default();
    GetClientRect(hwnd, &mut r);
    let (w, h) = (r.right, r.bottom);
    let edit = GetDlgItem(hwnd, 1);
    match msg {
        WM_GETMINMAXINFO => {
            (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 780, y: 580 };
        }
        WM_SIZE => {
            if wp != SIZE_MINIMIZED as usize {
                layout(hwnd, edit, w, h);
            }
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dest = BeginPaint(hwnd, &mut ps);
            let dc = CreateCompatibleDC(dest);
            let buf = CreateCompatibleBitmap(dest, w, h);
            let old = SelectObject(dc, buf);
            STATE.with_borrow(|a| paint(dc, a, w, h));
            BitBlt(dest, 0, 0, w, h, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            DeleteObject(buf);
            DeleteDC(dc);
            EndPaint(hwnd, &ps);
        }
        WM_CTLCOLOREDIT => {
            let dc = wp as HDC;
            SetTextColor(dc, WHITE);
            SetBkColor(dc, PANEL);
            SetDCBrushColor(dc, PANEL);
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_TIMER => {
            let (dirty, changed) = STATE.with_borrow_mut(|a| {
                let before = active(a);
                let mut dirty = a.expire(
                    Instant::now(),
                    GetForegroundWindow() == hwnd && IsIconic(hwnd) == 0,
                );
                for _ in 0..64 {
                    let Some(rx) = &a.rx else { break };
                    match rx.try_recv() {
                        Ok(ev) => a.event(ev),
                        Err(mpsc::TryRecvError::Disconnected) => {
                            a.event(Event::Stopped("Connection closed".into()))
                        }
                        _ => break,
                    }
                    dirty = true;
                }
                (dirty, before != active(a))
            });
            if changed {
                SetWindowTextW(edit, w!(""));
                layout(hwnd, edit, w, h);
            } else if dirty {
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_MOUSEWHEEL => {
            let mut pos = POINT {
                x: lp as i16 as i32,
                y: (lp >> 16) as i16 as i32,
            };
            ScreenToClient(hwnd, &mut pos);
            let up = (wp >> 16) as i16 > 0;
            STATE.with_borrow_mut(|a| {
                if pos.x < LEFT {
                    a.top = if up {
                        a.top.saturating_sub(1)
                    } else {
                        (a.top + 1).min(a.chats.len().saturating_sub(rows(h)))
                    };
                } else if let Some(chat) = a.chats.get(a.sel) {
                    a.scroll = if up {
                        let dc = GetDC(hwnd);
                        let f = font(17);
                        let old = SelectObject(dc, f);
                        let mut height = 0;
                        for (s, _, _, meta, _) in &chat.lines {
                            let mut r = rect(0, 0, (w - LEFT - 94).min(540), 0);
                            DrawTextW(
                                dc,
                                wide(s).as_ptr(),
                                -1,
                                &mut r,
                                DT_NOPREFIX | DT_WORDBREAK | DT_EDITCONTROL | DT_CALCRECT,
                            );
                            height += r.bottom + 34 + image_height(meta);
                        }
                        SelectObject(dc, old);
                        DeleteObject(f);
                        ReleaseDC(hwnd, dc);
                        (a.scroll + 72).min((height - h + 216).max(0) as usize)
                    } else {
                        a.scroll.saturating_sub(72)
                    };
                }
            });
            InvalidateRect(hwnd, null(), 0);
        }
        WM_RBUTTONUP => {
            bubble_menu(hwnd, lp as i16 as i32, (lp >> 16) as i16 as i32);
        }
        WM_LBUTTONUP => {
            let x = lp as i16 as i32;
            let y = (lp >> 16) as i16 as i32;
            let hit = |r: RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
            if action(hwnd, edit, w, h, x, y) {
                layout(hwnd, edit, w, h);
                return 0;
            }
            let draft = read(edit);
            let replacement = STATE.with_borrow_mut(|a| {
                if !active(a) {
                    if a.rx.is_none() {
                        if hit(rect((LEFT + w) / 2 - 125, h / 2, 250, 50)) {
                            a.connect();
                        }
                        if hit(rect((LEFT + w) / 2 - 125, h / 2 + 62, 250, 50)) {
                            a.preview();
                        }
                    }
                } else if hit(rect(w - 68, h - 69, 46, 44)) {
                    PostMessageW(hwnd, SUBMIT, 0, 0);
                } else if a.demo && hit(rect(16, h - 60, 224, 42)) {
                    a.connect();
                    return Some(String::new());
                } else if x < LEFT && y >= 110 {
                    let n = ((y - 110) / 68) as usize;
                    let idx = a.top + n;
                    if n < rows(h) && idx < a.chats.len() {
                        a.chats[a.sel].draft = draft;
                        a.sel = idx;
                        a.scroll = 0;
                        a.chats[idx].unread = 0;
                        return Some(std::mem::take(&mut a.chats[idx].draft));
                    }
                }
                None
            });
            if let Some(s) = replacement {
                SetWindowTextW(edit, wide(&s).as_ptr());
            }
            layout(hwnd, edit, w, h);
        }
        SUBMIT => {
            let s = read(edit);
            if STATE.with_borrow(|a| a.settings) {
                STATE.with_borrow_mut(|a| a.rename(&s));
            } else if STATE.with_borrow_mut(|a| {
                a.emoji = false;
                a.submit(s)
            }) {
                SetWindowTextW(edit, w!(""));
            }
            InvalidateRect(hwnd, null(), 0);
        }
        WM_DESTROY => {
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}
pub fn run() {
    // All HWNDs, GDI resources and UI state stay on this thread.
    unsafe {
        let instance = GetModuleHandleW(null());
        let cls = w!("RippleNativeWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: cls,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let hwnd = CreateWindowExW(
            0,
            cls,
            w!("Ripple  •  Signal Login 0.7"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1000,
            690,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let edit = CreateWindowExW(
            0,
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            0,
            1,
            1,
            hwnd,
            1 as _,
            instance,
            null(),
        );
        windows_sys::Win32::UI::Shell::SetWindowSubclass(edit, Some(paste_proc), 1, hwnd as usize);
        let f = font(17);
        SendMessageW(edit, WM_SETFONT, f as usize, 1);
        SendMessageW(edit, 0x00c5, 2000, 0);
        SetTimer(hwnd, 1, 100, None);
        #[cfg(test)]
        if TEST_UI.with(|flag| flag.get()) {
            assert!(!edit.is_null());
            let mut area = RECT::default();
            GetClientRect(hwnd, &mut area);
            let click = |x: i32, y: i32| {
                SendMessageW(hwnd, WM_LBUTTONUP, 0, ((y << 16) | x) as isize);
            };
            click((area.right + LEFT) / 2, area.bottom / 2 + 81);
            assert!(STATE.with_borrow(|a| a.demo));
            SetWindowTextW(edit, w!("გამარჯობა"));
            SendMessageW(hwnd, SUBMIT, 0, 0);
            STATE.with_borrow(|a| assert_eq!(a.chats[0].lines.last().unwrap().0, "გამარჯობა"));
            SetWindowTextW(edit, w!("draft"));
            click(50, 199);
            assert_eq!(read(edit), "");
            click(50, 124);
            assert_eq!(read(edit), "draft");
            let w = area.right;
            let h = area.bottom;
            click(w - 90, 35);
            assert!(STATE.with_borrow(|a| a.settings));
            SetWindowTextW(edit, w!("My buddy"));
            SendMessageW(hwnd, SUBMIT, 0, 0);
            STATE.with_borrow(|a| assert_eq!(a.display(&a.chats[0]), "My buddy"));
            click(w - 90, 35);
            assert_eq!(read(edit), "draft");
            click(w - 96, h - 48);
            click(LEFT + 43, h - 280);
            assert!(read(edit).contains("😀"));
            SetWindowTextW(edit, w!("https://media.tenor.com/demo/a.gif"));
            click(w - 136, h - 48);
            assert!(STATE.with_borrow(|a| a.chats[0].attachment.is_some()));
            click(w - 36, h - 98);
            assert!(STATE.with_borrow(|a| a.chats[0].attachment.is_none()));
            let dc = GetDC(hwnd);
            let mem = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, 1000, 690);
            let previous = SelectObject(mem, bmp);
            STATE.with_borrow(|a| paint(mem, a, 1000, 690));
            assert_eq!(GetPixel(mem, 6, 6), SIDE);
            let red = media::preview("R0lGODlhAQABAIAAAP8AAP8AACwAAAAAAQABAAACAUwAOw==").unwrap();
            assert_eq!(red.pixels[0] & 0xffffff, 0xff0000);
            STATE.with_borrow_mut(|a| {
                a.event(Event::Timed(
                    "echo".into(),
                    "test".into(),
                    false,
                    0,
                    Meta {
                        images: vec![red],
                        ..Default::default()
                    },
                ))
            });
            STATE.with_borrow(|a| paint(mem, a, 1000, 690));
            let r = BUBBLES.with_borrow(|b| b[0].0);
            assert_eq!(GetPixel(mem, r.left + 16, r.top + 12), rgb(0xff0000));
            let mut link = App::default();
            link.event(Event::Qr("local-test-data".into()));
            paint(mem, &link, 1000, 690);
            assert!(link.qr.is_some());
            SelectObject(mem, previous);
            DeleteObject(bmp);
            DeleteDC(mem);
            ReleaseDC(hwnd, dc);
            DestroyWindow(hwnd);
            DeleteObject(f);
            return;
        }
        ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.hwnd == edit
                && msg.message == WM_KEYDOWN
                && ((msg.wParam == 86
                    && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(17) < 0)
                    || (msg.wParam == 45
                        && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(16) < 0))
            {
                SendMessageW(edit, WM_PASTE, 0, 0);
                continue;
            }
            if msg.hwnd == edit && msg.message == WM_KEYDOWN && msg.wParam == 13 {
                if msg.lParam & (1 << 30) == 0 {
                    SendMessageW(hwnd, SUBMIT, 0, 0);
                }
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        DeleteObject(f);
    }
}

#[cfg(test)]
thread_local! {static TEST_UI:std::cell::Cell<bool>=const{std::cell::Cell::new(false)};}
#[test]
fn desktop_interaction() {
    TEST_UI.with(|flag| flag.set(true));
    run();
    assert!(STATE.with_borrow(|a| a.demo));
}
