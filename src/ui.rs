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
const PRESETS: [[u32; 10]; 4] = [
    [
        0x0e1421, 0x141d2e, 0x213048, 0x4266dc, 0xf2f6ff, 0xa6b7cf, 0x50dcc0, 0x334fc0, 0x202d43,
        0x1a273b,
    ],
    [
        0xf7f8fc, 0xffffff, 0xe7edfa, 0x315dc4, 0x172340, 0x526480, 0x08796c, 0x315dc4, 0xe4ebf6,
        0xeaf0fb,
    ],
    [
        0x0d1919, 0x112423, 0x1b3935, 0x198571, 0xe4f9ef, 0xa5c9bc, 0x8be4ba, 0x126657, 0x1b3533,
        0x192f2e,
    ],
    [
        0x1a1425, 0x251c35, 0x392953, 0x9868ef, 0xf6efff, 0xc7b4db, 0xffb68b, 0x7445b2, 0x37284b,
        0x30233e,
    ],
];
const TITLES: [&str; 10] = [
    "Background",
    "Sidebar",
    "Selection",
    "Accent",
    "Main text",
    "Secondary text",
    "Unread",
    "Sent bubbles",
    "Received bubbles",
    "Composer",
];
#[derive(Clone, Copy)]
struct Style {
    zoom: i32,
    colors: [u32; 10],
}
thread_local! {
    static STYLE:std::cell::Cell<Style>=const{std::cell::Cell::new(Style{zoom:100,colors:PRESETS[0]})};
    static SCALE:std::cell::Cell<i32>=const{std::cell::Cell::new(100)};
    static EDIT_FONT:std::cell::Cell<HFONT>=const{std::cell::Cell::new(null_mut())};
}
fn style_path() -> Option<std::path::PathBuf> {
    Some(
        std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("RippleLogin")
            .join("appearance.json"),
    )
}
fn load_style() {
    if cfg!(test) {
        return;
    }
    if let Some(path) = style_path()
        && let Ok(bytes) = std::fs::read(path)
        && let Ok((zoom, colors)) = serde_json::from_slice::<(i32, [u32; 10])>(&bytes)
        && (80..=150).contains(&zoom)
        && colors.iter().all(|c| *c <= 0xffffff)
    {
        STYLE.set(Style { zoom, colors });
    }
}
fn save_style(s: Style) {
    STYLE.set(s);
    if cfg!(test) {
        return;
    }
    if let Some(p) = style_path()
        && std::fs::create_dir_all(p.parent().unwrap())
            .and_then(|_| std::fs::write(p, serde_json::to_vec(&(s.zoom, s.colors)).unwrap()))
            .is_err()
    {
        STATE.with_borrow_mut(|a| a.status = "Appearance not saved".into());
    }
}
fn color(i: usize) -> u32 {
    rgb(STYLE.get().colors[i])
}
fn contrast(c: u32) -> u32 {
    if (c & 255) * 299 + ((c >> 8) & 255) * 587 + (c >> 16) * 114 > 147000 {
        rgb(0x101522)
    } else {
        0xffffff
    }
}
fn px(x: i32) -> i32 {
    (x * SCALE.get() + 50) / 100
}
fn logical(x: i32) -> i32 {
    x * 100 / SCALE.get()
}
fn dimensions(r: RECT) -> (i32, i32) {
    let z = STYLE
        .get()
        .zoom
        .min((r.right * 100 / 738).min(r.bottom * 100 / 526).max(70));
    SCALE.set(z);
    (logical(r.right), logical(r.bottom))
}
unsafe fn style_view(dc: HDC, w: i32) {
    let x = LEFT + 24;
    let width = w - x - 24;
    let s = STYLE.get();
    label(dc, rect(x, 84, 170, 32), "Interface zoom", 18, color(4), 0);
    button(dc, rect(w - 204, 80, 40, 38), "−", false);
    label(
        dc,
        rect(w - 164, 80, 96, 38),
        &format!("{}%", s.zoom),
        17,
        color(4),
        DT_CENTER,
    );
    button(dc, rect(w - 68, 80, 40, 38), "+", false);
    label(
        dc,
        rect(x, 122, width, 22),
        if SCALE.get() < s.zoom {
            "Enlarge the window to use the full zoom."
        } else {
            "Ctrl + / Ctrl − to zoom   ·   Ctrl 0 to reset"
        },
        14,
        color(5),
        0,
    );
    let card = width / 4;
    for (i, name) in ["Night", "Day", "Forest", "Plum"].iter().enumerate() {
        let left = x + i as i32 * card;
        fill(
            dc,
            rect(left, 158, card - 7, 50),
            if s.colors == PRESETS[i] {
                color(3)
            } else {
                color(2)
            },
            14,
        );
        fill(
            dc,
            rect(left + 3, 161, card - 13, 44),
            rgb(PRESETS[i][1]),
            12,
        );
        fill(dc, rect(left + 11, 177, 12, 12), rgb(PRESETS[i][3]), 12);
        label(
            dc,
            rect(left + 28, 161, card - 37, 44),
            name,
            15,
            rgb(PRESETS[i][4]),
            0,
        );
    }
    label(
        dc,
        rect(x, 219, width, 32),
        "Customize colors",
        18,
        color(4),
        0,
    );
    let col = width / 2;
    for (i, name) in TITLES.iter().enumerate() {
        let left = x + i as i32 % 2 * col;
        let y = 259 + i as i32 / 2 * 41;
        fill(dc, rect(left, y, col - 7, 35), color(2), 12);
        fill(dc, rect(left + 9, y + 6, 23, 23), color(i), 8);
        label(
            dc,
            rect(left + 42, y, col - 52, 35),
            name,
            15,
            contrast(color(2)),
            0,
        );
    }
    button(dc, rect(x, 472, 152, 36), "Reset defaults", false);
    label(
        dc,
        rect(x + 163, 472, width - 165, 36),
        "Saved on this PC",
        14,
        color(5),
        0,
    );
}
unsafe fn adjust(hwnd: HWND, w: i32, x: i32, y: i32) {
    let mut s = STYLE.get();
    let left = LEFT + 24;
    let width = w - left - 24;
    if (80..118).contains(&y) && (w - 204..w - 164).contains(&x) {
        s.zoom = (s.zoom - 10).max(80)
    } else if (80..118).contains(&y) && (w - 68..w - 28).contains(&x) {
        s.zoom = (s.zoom + 10).min(150)
    } else if (158..208).contains(&y) && (left..left + width / 4 * 4).contains(&x) {
        s.colors = PRESETS[((x - left) / (width / 4)) as usize]
    } else if (259..464).contains(&y)
        && (left..left + width / 2 * 2).contains(&x)
        && (y - 259) % 41 < 35
    {
        use windows_sys::Win32::UI::Controls::Dialogs::*;
        let i = ((y - 259) / 41 * 2 + (x - left) / (width / 2)) as usize;
        let mut palette = [0u32; 16];
        for (k, v) in s.colors.iter().enumerate() {
            palette[k] = rgb(*v);
        }
        let mut picker = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: hwnd,
            rgbResult: color(i),
            lpCustColors: palette.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_FULLOPEN,
            ..Default::default()
        };
        if ChooseColorW(&mut picker) == 0 {
            return;
        }
        s.colors[i] = rgb(picker.rgbResult);
    } else if (472..508).contains(&y) && (left..left + 152).contains(&x) {
        s = Style {
            zoom: 100,
            colors: PRESETS[0],
        }
    } else {
        return;
    }
    save_style(s);
}
unsafe fn new_view(dc: HDC, a: &App, w: i32) {
    let x = LEFT + 28;
    let width = w - x - 28;
    label(
        dc,
        rect(x, 21, width - 105, 44),
        "New conversation",
        25,
        color(4),
        0,
    );
    button(dc, rect(w - 120, 22, 98, 40), "Cancel", false);
    label(
        dc,
        rect(x, 100, width, 30),
        "Signal username or phone number",
        18,
        color(4),
        0,
    );
    fill(dc, rect(x, 145, width, 50), color(9), 16);
    label(
        dc,
        rect(x, 203, width, 28),
        "Use the full username (alex.42) or a number starting with +.",
        14,
        color(5),
        0,
    );
    button(
        dc,
        rect(x, 251, 184, 44),
        if a.waiting {
            "Looking up…"
        } else {
            "Open chat"
        },
        true,
    );
    label(dc, rect(x, 312, width, 28), &a.status, 15, color(6), 0);
    label(
        dc,
        rect(x, 368, width, 32),
        "Opening a chat does not send a message.",
        15,
        color(5),
        0,
    );
}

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
    fill(dc, r, if primary { color(3) } else { color(2) }, 18);
    label(
        dc,
        r,
        s,
        16,
        contrast(if primary { color(3) } else { color(2) }),
        DT_CENTER,
    );
}
fn active(a: &App) -> bool {
    a.ready && !a.chats.is_empty()
}
fn rows(h: i32) -> usize {
    ((h - 216) / 68).max(1) as usize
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
    label(
        dc,
        rect(x, 20, width - 108, 44),
        "Settings",
        26,
        color(4),
        0,
    );
    button(dc, rect(w - 120, 22, 98, 40), "Back", false);
    button(
        dc,
        rect(w - 276, 22, 144, 40),
        if a.appearance {
            "Conversation"
        } else {
            "Appearance"
        },
        false,
    );
    if a.appearance {
        style_view(dc, w);
        return;
    }
    label(
        dc,
        rect(x, 80, width, 28),
        &format!("Local nickname   /   {}", c.name),
        18,
        color(4),
        0,
    );
    fill(dc, rect(x, 118, width - 105, 44), color(9), 14);
    button(dc, rect(w - 119, 118, 95, 44), "Save", true);
    label(
        dc,
        rect(x, 165, width, 26),
        "Only visible in Ripple. Clear and save to use the original name.",
        14,
        color(5),
        0,
    );
    label(
        dc,
        rect(x, 211, width, 31),
        "Sync from phone",
        19,
        color(4),
        0,
    );
    label(
        dc,
        rect(x, 243, width, 26),
        "Silent phone request for contacts and groups. No chat history.",
        14,
        color(5),
        0,
    );
    button(dc, rect(x, 280, 164, 42), "Request sync", false);
    label(
        dc,
        rect(x, 345, width, 30),
        "Signal Secure Backups",
        19,
        color(4),
        0,
    );
    label(
        dc,
        rect(x, 378, width, 25),
        "Restore during Signal setup on your phone. Keep your key there.",
        14,
        color(5),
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
    label(dc, rect(x, 470, width, 30), &a.status, 16, color(6), 0);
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
    let mut p = POINT { x: px(x), y: px(y) };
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
    if msg == WM_PASTE && STATE.with_borrow(|a| active(a) && !a.settings && !a.adding) {
        let hwnd = parent as HWND;
        let clip = crate::clipboard::read(hwnd);
        if !matches!(clip, Ok(None)) {
            STATE.with_borrow_mut(|a| {
                if !active(a) || a.settings || a.adding {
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
    SetTextColor(dc, color(4));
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
        fill(dc, rect(x, h - 114, w - x - 20, 34), color(1), 14);
        label(
            dc,
            rect(x + 12, h - 114, w - x - 85, 34),
            m.title(),
            15,
            color(6),
            0,
        );
        button(dc, rect(w - 52, h - 114, 32, 32), "×", false);
    }
    if a.emoji {
        fill(dc, rect(x, h - 306, 370, 184), color(1), 18);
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
            SetTextColor(dc, color(4));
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
    if STATE.with_borrow(|a| a.adding) {
        if hit(w - 120, 22, 98, 40) {
            let draft = STATE.with_borrow_mut(|a| {
                a.adding = false;
                a.open_peer = None;
                a.status.clear();
                std::mem::take(&mut a.chats[a.sel].draft)
            });
            SetWindowTextW(edit, wide(&draft).as_ptr());
        } else if hit(LEFT + 28, 251, 184, 44) {
            STATE.with_borrow_mut(|a| a.lookup(&text))
        }
        return true;
    }
    if !settings && hit(161, 19, 78, 40) {
        if STATE.with_borrow(|a| !a.waiting) {
            STATE.with_borrow_mut(|a| {
                a.adding = true;
                a.emoji = false;
                a.chats[a.sel].draft = text;
                a.status.clear()
            });
            SetWindowTextW(edit, w!(""));
        }
        return true;
    }
    if settings && hit(w - 276, 22, 144, 40) {
        STATE.with_borrow_mut(|a| a.appearance = !a.appearance);
        return true;
    }
    if settings && STATE.with_borrow(|a| a.appearance) && !hit(w - 120, 22, 98, 40) {
        adjust(hwnd, w, x, y);
        return true;
    }

    if settings {
        if hit(w - 120, 22, 98, 40) {
            let draft = STATE.with_borrow_mut(|a| {
                a.settings = false;
                a.appearance = false;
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
        if !active(a) || a.settings || a.adding || a.emoji {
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
    let mut pt = POINT { x: px(x), y: px(y) };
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
            c.dirty = true;
            a.flush_history();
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
    fill(dc, rect(0, 0, w, h), color(0), 0);
    fill(dc, rect(0, 0, LEFT, h), color(1), 0);
    fill(dc, rect(22, 23, 34, 34), color(3), 34);
    for d in [8, 13] {
        fill(
            dc,
            rect(22 + d, 23 + d, 34 - 2 * d, 34 - 2 * d),
            if d == 8 { color(4) } else { color(3) },
            34,
        );
    }
    label(dc, rect(68, 17, 170, 44), "Ripple", 25, color(4), 0);

    if active(a) && !a.settings && !a.adding {
        button(dc, rect(161, 19, 78, 40), "+ New", true);
        fill(dc, rect(14, 74, 228, 38), color(9), 16);
        label(
            dc,
            rect(20, 74, 56, 38),
            "Search",
            14,
            contrast(color(9)),
            DT_CENTER,
        );
        if !a.query.is_empty() {
            label(
                dc,
                rect(209, 74, 30, 38),
                "×",
                20,
                contrast(color(9)),
                DT_CENTER,
            );
        }
    }
    let indices = a.filtered();
    label(
        dc,
        rect(23, 120, 207, 24),
        &format!("CONVERSATIONS    {}", indices.len()),
        13,
        color(5),
        0,
    );
    if indices.is_empty() && active(a) {
        label(
            dc,
            rect(16, 160, 224, 40),
            "No matches",
            16,
            color(5),
            DT_CENTER,
        );
    }
    for (n, &idx) in indices.iter().skip(a.top).take(rows(h)).enumerate() {
        let c = &a.chats[idx];
        let y = 150 + n as i32 * 68;
        if a.sel == idx {
            fill(dc, rect(4, y + 12, 4, 38), color(3), 4);

            fill(dc, rect(10, y, LEFT - 20, 62), color(2), 20);
        }
        fill(
            dc,
            rect(22, y + 12, 38, 38),
            if idx % 2 == 0 { color(3) } else { color(6) },
            38,
        );
        label(
            dc,
            rect(22, y + 12, 38, 38),
            &a.display(c).chars().take(1).collect::<String>(),
            18,
            contrast(if idx % 2 == 0 { color(3) } else { color(6) }),
            DT_CENTER,
        );
        label(dc, rect(71, y + 7, 142, 24), a.display(c), 16, color(4), 0);
        let query = a.query.trim().to_lowercase();
        let matched = if query.is_empty() {
            None
        } else {
            c.lines
                .iter()
                .rev()
                .find(|line| line.2.is_none() && line.0.to_lowercase().contains(&query))
        };
        let preview = if let Some(line) = matched {
            line.0.as_str()
        } else if c.lines.last().is_some_and(|v| v.2.is_some()) {
            "Disappearing message"
        } else {
            c.lines
                .last()
                .map(|x| x.0.as_str())
                .unwrap_or("Start a conversation")
        };
        label(dc, rect(71, y + 31, 159, 22), preview, 14, color(5), 0);
        if c.unread > 0 {
            let badge = rect(208, y + 10, 30, 22);
            fill(dc, badge, color(6), 20);
            label(
                dc,
                badge,
                &c.unread.min(99).to_string(),
                13,
                contrast(color(6)),
                DT_CENTER,
            );
        }
    }
    let cx = (LEFT + w) / 2;
    let cy = h / 2;
    if active(a) {
        if a.adding {
            new_view(dc, a, w);
            return;
        }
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
            color(4),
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
            color(5),
            0,
        );
        fill(dc, rect(LEFT, 78, w - LEFT, 1), color(2), 0);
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
                color(if *mine { 7 } else { 8 }),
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
            SetTextColor(dc, contrast(color(if *mine { 7 } else { 8 })));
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
                color(5),
                DT_CENTER,
            );
        }
        toolbar(dc, a, w, h);
        fill(
            dc,
            rect(LEFT + 20, h - 72, w - LEFT - 218, 50),
            color(9),
            20,
        );
        button(dc, rect(w - 68, h - 69, 46, 44), "➤", true);
        if a.demo {
            button(dc, rect(16, h - 60, 224, 42), "Connect Signal Login", true);
        } else {
            label(
                dc,
                rect(19, h - 60, 220, 42),
                a.history_error.unwrap_or(&a.status),
                15,
                color(6),
                0,
            );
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
            color(4),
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
            color(5),
            DT_CENTER,
        );
    } else {
        label(
            dc,
            rect(LEFT, cy - 126, w - LEFT, 60),
            "Ripple  /  Signal Login",
            32,
            color(4),
            DT_CENTER,
        );
        label(
            dc,
            rect(LEFT + 8, cy - 66, w - LEFT - 16, 38),
            &a.status,
            16,
            color(5),
            DT_CENTER,
        );
        if a.rx.is_none() {
            label(
                dc,
                rect(LEFT, cy + 130, w - LEFT, 32),
                "First connection downloads Java 25 and signal-cli.",
                14,
                color(5),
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
            color(5),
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

unsafe fn layout(hwnd: HWND, edit: HWND, _w: i32, _h: i32) {
    if edit.is_null() {
        return;
    }
    let mut r = RECT::default();
    GetClientRect(hwnd, &mut r);
    let (w, h) = dimensions(r);
    let search = GetDlgItem(hwnd, 2);
    let (show, settings, appearance, adding, waiting) =
        STATE.with_borrow(|a| (active(a), a.settings, a.appearance, a.adding, a.waiting));
    let f = font(px(17));
    for child in [edit, search] {
        SendMessageW(child, WM_SETFONT, f as usize, 1);
    }
    let old = EDIT_FONT.replace(f);
    if !old.is_null() {
        DeleteObject(old);
    }
    MoveWindow(search, px(80), px(82), px(128), px(23), 1);
    ShowWindow(
        search,
        if show && !settings && !adding {
            SW_SHOW
        } else {
            SW_HIDE
        },
    );
    let (x, y, width) = if adding {
        (LEFT + 40, 158, w - LEFT - 80)
    } else if settings {
        (LEFT + 34, 128, w - LEFT - 176)
    } else {
        (LEFT + 34, h - 58, w - LEFT - 246)
    };
    MoveWindow(edit, px(x), px(y), px(width), px(26), 1);
    SendMessageW(edit, 0xcf, (adding && waiting) as usize, 0);
    ShowWindow(
        edit,
        if show && !appearance {
            SW_SHOW
        } else {
            SW_HIDE
        },
    );
    if show && !appearance && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() != search
    {
        SetFocus(edit);
    }
    InvalidateRect(hwnd, null(), 0);
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    let mut r = RECT::default();
    GetClientRect(hwnd, &mut r);
    let (w, h) = dimensions(r);
    let edit = GetDlgItem(hwnd, 1);
    match msg {
        WM_COMMAND if wp & 65535 == 2 && wp >> 16 == 0x300 => {
            let q = read(GetDlgItem(hwnd, 2));
            STATE.with_borrow_mut(|a| {
                a.query = q;
                a.top = 0;
            });
            InvalidateRect(hwnd, null(), 0);
        }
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
            let buf = CreateCompatibleBitmap(dest, r.right, r.bottom);
            let old = SelectObject(dc, buf);
            SetMapMode(dc, MM_ANISOTROPIC);
            SetWindowExtEx(dc, 100, 100, null_mut());
            SetViewportExtEx(dc, SCALE.get(), SCALE.get(), null_mut());
            STATE.with_borrow(|a| paint(dc, a, w, h));
            SetMapMode(dc, MM_TEXT);
            BitBlt(dest, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old);
            DeleteObject(buf);
            DeleteDC(dc);
            EndPaint(hwnd, &ps);
        }
        WM_CTLCOLOREDIT => {
            let dc = wp as HDC;
            SetTextColor(dc, contrast(color(9)));
            SetBkColor(dc, color(9));
            SetDCBrushColor(dc, color(9));
            return GetStockObject(DC_BRUSH) as isize;
        }
        WM_TIMER => {
            let waiting = STATE.with_borrow(|a| a.waiting);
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
                if dirty {
                    a.flush_history();
                }
                (dirty, before != active(a))
            });
            let opened = STATE.with_borrow_mut(|a| {
                let i = a.open_peer.take()?;
                a.open_chat(i);
                a.adding = false;
                Some((i, std::mem::take(&mut a.chats[i].draft)))
            });
            if let Some((i, draft)) = opened {
                SetWindowTextW(GetDlgItem(hwnd, 2), w!(""));
                STATE.with_borrow_mut(|a| a.top = i.saturating_sub(rows(h) - 1));
                SetWindowTextW(edit, wide(&draft).as_ptr());
                layout(hwnd, edit, w, h);
            } else if waiting != STATE.with_borrow(|a| a.waiting) {
                layout(hwnd, edit, w, h);
            } else if changed {
                SetWindowTextW(GetDlgItem(hwnd, 2), w!(""));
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
                if logical(pos.x) < LEFT {
                    a.top = if up {
                        a.top.saturating_sub(1)
                    } else {
                        (a.top + 1).min(a.filtered().len().saturating_sub(rows(h)))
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
            bubble_menu(
                hwnd,
                logical(lp as i16 as i32),
                logical((lp >> 16) as i16 as i32),
            );
        }
        WM_LBUTTONUP => {
            let x = logical(lp as i16 as i32);
            let y = logical((lp >> 16) as i16 as i32);
            let hit = |r: RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
            if action(hwnd, edit, w, h, x, y) {
                layout(hwnd, edit, w, h);
                return 0;
            }
            if hit(rect(14, 74, 228, 38)) && STATE.with_borrow(active) {
                let search = GetDlgItem(hwnd, 2);
                if x >= 209 {
                    SetWindowTextW(search, w!(""));
                }
                SetFocus(search);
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
                } else if x < LEFT && y >= 150 {
                    let n = ((y - 150) / 68) as usize;
                    let idx = *a.filtered().get(a.top + n)?;
                    if n < rows(h) && idx < a.chats.len() {
                        a.chats[a.sel].draft = draft;
                        a.open_chat(idx);
                        return Some(std::mem::take(&mut a.chats[idx].draft));
                    }
                }
                None
            });
            if let Some(s) = replacement {
                SetFocus(edit);
                SetWindowTextW(edit, wide(&s).as_ptr());
            }
            layout(hwnd, edit, w, h);
        }
        SUBMIT => {
            let s = read(edit);
            if STATE.with_borrow(|a| a.adding) {
                STATE.with_borrow_mut(|a| a.lookup(&s));
                layout(hwnd, edit, w, h);
            } else if STATE.with_borrow(|a| a.settings) {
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
            STATE.with_borrow_mut(|a| {
                while let Some(ev) = a.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
                    a.event(ev);
                }
                a.flush_history();
            });
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}
pub fn run() {
    load_style();
    // All HWNDs, GDI resources and UI state stay on this thread.
    unsafe {
        let instance = GetModuleHandleW(null());
        let cls = w!("RippleNativeWindow");
        let wc = WNDCLASSW {
            hIcon: LoadIconW(instance, 101usize as _),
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
            w!("Ripple  •  Signal Login 0.9"),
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

        let search = CreateWindowExW(
            0,
            w!("EDIT"),
            w!(""),
            WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            0,
            1,
            1,
            hwnd,
            2 as _,
            instance,
            null(),
        );

        SendMessageW(search, 0xc5, 100, 0);
        layout(hwnd, edit, 0, 0);

        SendMessageW(edit, 0x00c5, 2000, 0);
        SetTimer(hwnd, 1, 100, None);
        #[cfg(test)]
        if TEST_UI.with(|flag| flag.get()) {
            assert!(!edit.is_null());
            assert!(!wc.hIcon.is_null());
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
            click(50, 239);
            assert_eq!(read(edit), "");
            click(50, 164);
            assert_eq!(read(edit), "draft");
            let w = area.right;
            let h = area.bottom;
            click(w - 90, 35);
            assert!(STATE.with_borrow(|a| a.settings));
            click(w - 210, 38);
            click(LEFT + 34 + (w - LEFT - 48) / 4, 172);
            assert_eq!(STYLE.get().colors, PRESETS[1]);
            click(w - 42, 93);
            assert_eq!(SCALE.get(), 110);
            click(px(LEFT + 50), px(482));
            assert_eq!(SCALE.get(), 100);
            click(w - 210, 38);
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
            assert_eq!(GetPixel(mem, 6, 6), color(1));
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
            SetWindowTextW(search, w!("გამარჯობა"));
            STATE.with_borrow(|a| assert_eq!(a.filtered(), vec![0]));
            SetWindowTextW(search, w!("xyz_not_here"));
            STATE.with_borrow(|a| assert!(a.filtered().is_empty()));
            SetWindowTextW(edit, w!("hold"));
            click(183, 33);
            SetWindowTextW(edit, w!("alex.42"));
            SendMessageW(hwnd, SUBMIT, 0, 0);
            SendMessageW(hwnd, WM_TIMER, 1, 0);
            STATE.with_borrow(|a| {
                assert_eq!(a.display(&a.chats[a.sel]), "alex.42");
                assert!(a.chats[a.sel].lines.is_empty());
                assert!(a.query.is_empty());
            });
            click(50, 164);
            assert_eq!(read(edit), "hold");
            DestroyWindow(hwnd);
            DeleteObject(EDIT_FONT.replace(null_mut()));
            return;
        }
        ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_KEYDOWN {
                let ctrl = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(17) < 0;
                if ctrl && matches!(msg.wParam, 187 | 107 | 189 | 109 | 48) {
                    let mut s = STYLE.get();
                    s.zoom = match msg.wParam {
                        48 => 100,
                        187 | 107 => (s.zoom + 10).min(150),
                        _ => (s.zoom - 10).max(80),
                    };
                    save_style(s);
                    layout(hwnd, edit, 0, 0);
                    continue;
                }
                if ctrl && msg.wParam == 70 && IsWindowVisible(search) != 0 {
                    SetFocus(search);
                    SendMessageW(search, 0xb1, 0, -1);
                    continue;
                }
                if msg.hwnd == search && matches!(msg.wParam, 13 | 27) {
                    if msg.wParam == 27 {
                        SetWindowTextW(search, w!(""));
                        SetFocus(edit);
                    } else {
                        SendMessageW(hwnd, WM_LBUTTONUP, 0, ((px(166) << 16) | px(50)) as isize);
                    }
                    continue;
                }
            }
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
        DeleteObject(EDIT_FONT.replace(null_mut()));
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
