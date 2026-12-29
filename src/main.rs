#![windows_subsystem = "windows"]

mod history;
mod media;
mod names;
mod setup;
use media::Media;
mod signal;
mod ui;
use std::sync::mpsc;
#[derive(Clone, Debug, PartialEq)]
struct Attachment {
    id: String,
    ext: &'static str,
}
#[derive(Clone, Debug, PartialEq, Default)]
struct Meta {
    transient: bool,
    stamp: u64,
    images: Vec<media::Preview>,
    files: Vec<Attachment>,
}
type Line = (String, bool, Option<Expiry>, Meta, u64);
fn recent(stamp: u64) -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    stamp != 0 && stamp <= now && now - stamp < 86_400_000
}
enum Out {
    Lookup(String),
    Unsend(String, u64),
    Save(String, Attachment, std::path::PathBuf),
    Message(String, String, Option<Media>),
    Sync,
    Timer(String, u32),
}
fn describe(text: &str, media: Option<&Media>) -> String {
    match media {
        Some(m) => format!("[{}] {}", m.title(), text),
        None => text.to_owned(),
    }
}
enum Event {
    Found(String, String),
    Missing,
    Qr(String),
    Contact(String, String),
    Ready(String),
    Text(String, String, bool),
    Failed(String, String),
    Timer(String, u32),
    Timed(String, String, bool, u32, Meta),
    Sent(String, String, u64, Option<media::Preview>),
    Preview(String, u64, String, Option<media::Preview>),
    Removed(String, bool, u64),
    Notice(String),
    Stopped(String),
}
use std::time::{Duration, Instant};
#[derive(Debug, PartialEq)]
struct Expiry {
    seconds: u32,
    start: Option<Instant>,
}
#[derive(Default)]
struct Chat {
    dirty: bool,
    id: String,
    name: String,
    lines: Vec<Line>,
    timer: Option<u32>,
    draft: String,
    attachment: Option<Media>,
    unread: usize,
}
struct App {
    history: Option<history::Store>,
    history_error: Option<&'static str>,
    blocked: std::collections::HashSet<std::path::PathBuf>,
    chats: Vec<Chat>,
    serial: u64,
    emoji: bool,
    settings: bool,
    appearance: bool,
    adding: bool,
    waiting: bool,
    query: String,
    open_peer: Option<usize>,
    me: String,
    names: names::Names,
    names_ok: bool,
    sel: usize,
    top: usize,
    scroll: usize,
    demo: bool,
    ready: bool,
    status: String,
    qr: Option<qrcode::QrCode>,
    rx: Option<mpsc::Receiver<Event>>,

    tx: Option<mpsc::SyncSender<Out>>,
}
impl Default for App {
    fn default() -> Self {
        Self {
            history: None,
            history_error: None,
            blocked: Default::default(),
            chats: vec![],
            serial: 0,
            emoji: false,
            settings: false,
            appearance: false,
            adding: false,
            waiting: false,
            query: String::new(),
            open_peer: None,
            me: String::new(),
            names: names::Names::new(),
            names_ok: true,
            sel: 0,
            top: 0,
            scroll: 0,
            demo: false,
            ready: false,
            status: "Link without a phone number".into(),
            qr: None,
            rx: None,

            tx: None,
        }
    }
}
impl App {
    fn display<'a>(&'a self, c: &'a Chat) -> &'a str {
        self.names.get(&c.id).unwrap_or(&c.name)
    }
    fn filtered(&self) -> Vec<usize> {
        let q = self.query.trim().to_lowercase();
        self.chats
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                q.is_empty()
                    || [self.display(c), &c.name, &c.id]
                        .iter()
                        .any(|s| s.to_lowercase().contains(&q))
                    || self
                        .names
                        .get(&format!("added:{}", c.id))
                        .is_some_and(|s| s.to_lowercase().contains(&q))
                    || c.lines
                        .iter()
                        .any(|l| l.2.is_none() && l.0.to_lowercase().contains(&q))
            })
            .map(|(i, _)| i)
            .collect()
    }
    fn lookup(&mut self, input: &str) {
        if self.waiting {
            return;
        }
        let q = input.trim().trim_start_matches('@');
        let q = if q.starts_with('+') {
            q.replace([' ', '-', '(', ')'], "")
        } else {
            q.to_string()
        };
        let valid = if let Some(n) = q.strip_prefix('+') {
            (5..=15).contains(&n.len())
                && !n.starts_with('0')
                && n.bytes().all(|b| b.is_ascii_digit())
        } else {
            q.len() <= 128
                && q.rsplit_once('.').is_some_and(|(n, d)| {
                    !n.is_empty()
                        && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                        && d.len() >= 2
                        && d.bytes().all(|b| b.is_ascii_digit())
                })
        };
        if !valid {
            self.status = "Enter name.42 or a number with country code".into();
            return;
        }
        if self.demo {
            self.event(Event::Found(format!("demo-{}", q.to_lowercase()), q));
            return;
        }
        if self
            .tx
            .as_ref()
            .is_some_and(|t| t.try_send(Out::Lookup(q)).is_ok())
        {
            self.waiting = true;
            self.status = "Looking up contact…".into();
        } else {
            self.status = "Lookup unavailable".into()
        }
    }
    fn open_chat(&mut self, i: usize) {
        self.sel = i;
        self.scroll = 0;
        self.chats[i].unread = 0;
        self.emoji = false;
    }
    fn rename(&mut self, value: &str) {
        if !self.names_ok {
            self.status = "Cannot read nicknames".into();
            return;
        }
        let name = value.trim();
        if name.chars().count() > 45 {
            self.status = "Max 45 characters".into();
            return;
        }
        let mut next = self.names.clone();
        let id = &self.chats[self.sel].id;
        if name.is_empty() {
            next.remove(id);
        } else {
            next.insert(id.clone(), name.into());
        }
        if !self.demo
            && let Err(e) = names::save(&self.me, &next)
        {
            self.status = e.into();
            return;
        }
        self.names = next;
        self.status = "Nickname saved".into();
    }
    fn sync(&mut self) {
        self.status = if self.demo {
            "Offline demo"
        } else if self
            .tx
            .as_ref()
            .is_some_and(|t| t.try_send(Out::Sync).is_ok())
        {
            "Requesting sync…"
        } else {
            "Unable to sync"
        }
        .into();
    }
    fn preview(&mut self) {
        *self = Self::default();
        self.demo = true;
        self.ready = true;
        self.status = "Offline demo".into();
        for (id, name) in [("echo", "Local echo"), ("notes", "My notes")] {
            self.event(Event::Contact(id.into(), name.into()))
        }
        self.event(Event::Text(
            "echo".into(),
            "Welcome to Ripple. Try sending a message here.".into(),
            false,
        ));
        self.event(Event::Text(
            "echo".into(),
            "This conversation stays on your computer.".into(),
            false,
        ));
    }
    fn connect(&mut self) {
        *self = Self::default();

        {
            let (tx, rx) = mpsc::channel();
            self.rx = Some(rx);
            self.tx = Some(signal::start(tx));
            self.status = "Checking local components…".into();
        }
    }
    fn index(&mut self, id: &str) -> usize {
        if let Some(i) = self.chats.iter().position(|c| c.id == id) {
            return i;
        }
        self.chats.push(Chat {
            id: id.into(),
            name: id.into(),
            ..Default::default()
        });
        self.chats.len() - 1
    }
    fn expire(&mut self, now: Instant, viewing: bool) -> bool {
        let mut dirty = false;
        for (i, c) in self.chats.iter_mut().enumerate() {
            c.lines.retain_mut(|(_, _, expiry, _, _)| {
                let Some(e) = expiry else { return true };
                if viewing && i == self.sel && !self.settings && !self.adding && e.start.is_none() {
                    e.start = Some(now)
                }
                let gone = e.start.is_some_and(|t| {
                    now.saturating_duration_since(t) >= Duration::from_secs(e.seconds as u64)
                });
                dirty |= gone;
                !gone
            });
        }
        dirty
    }
    fn set_timer(&mut self, seconds: u32) {
        let c = &mut self.chats[self.sel];
        if self.demo {
            c.timer = Some(seconds);
            return;
        }
        if self
            .tx
            .as_ref()
            .is_some_and(|tx| tx.try_send(Out::Timer(c.id.clone(), seconds)).is_ok())
        {
            self.status = "Updating timer…".into()
        } else {
            self.status = "Timer unavailable".into()
        }
    }
    fn event(&mut self, e: Event) {
        match e {
            Event::Missing => {
                self.waiting = false;
                self.status = "No match. Check the exact username or phone visibility.".into();
            }
            Event::Found(id, name) => {
                self.waiting = false;
                if !self.adding {
                    return;
                }
                let i = self.index(&id);
                if self.chats[i].name == id {
                    self.chats[i].name = name.clone()
                }
                self.names.insert(format!("added:{id}"), name);
                self.status = if self.demo {
                    "Offline demo"
                } else if !self.names_ok || names::save(&self.me, &self.names).is_err() {
                    "Added for this session"
                } else {
                    "Chat ready"
                }
                .into();
                self.open_peer = Some(i);
            }
            Event::Ready(me) => {
                self.me = me;
                self.start_history();
                match names::load(&self.me) {
                    Ok(map) => self.names = map,
                    Err(_) => self.names_ok = false,
                }
                let added: Vec<_> = self
                    .names
                    .iter()
                    .filter_map(|(id, n)| Some((id.strip_prefix("added:")?.to_owned(), n.clone())))
                    .collect();
                for (id, name) in added {
                    let i = self.index(&id);
                    if self.chats[i].name == id {
                        self.chats[i].name = name
                    }
                }
                self.ready = true;
                self.qr = None;
                self.status = "Connected".into()
            }
            Event::Contact(id, name) => {
                let i = self.index(&id);
                self.chats[i].name = if name == id {
                    self.names
                        .get(&format!("added:{id}"))
                        .cloned()
                        .unwrap_or(name)
                } else {
                    name
                };
                self.qr = None;
            }
            Event::Timer(id, seconds) => {
                let i = self.index(&id);
                if !self.chats[i].lines.is_empty() && self.chats[i].timer != Some(seconds) {
                    self.chats[i].dirty = true;
                }
                self.chats[i].timer = Some(seconds);
            }
            Event::Text(id, body, mine) => {
                let i = self.index(&id);
                let seconds = self.chats[i].timer.unwrap_or_default();
                self.event(Event::Timed(id, body, mine, seconds, Meta::default()));
            }
            Event::Removed(id, mine, stamp) => {
                if stamp > 0
                    && let Some(c) = self.chats.iter_mut().find(|c| c.id == id)
                {
                    c.dirty = true;
                    c.lines
                        .retain(|line| line.1 != mine || line.3.stamp != stamp);
                }
            }
            Event::Preview(id, stamp, file, image) => {
                if let Some(line) = self.chats.iter_mut().find(|c| c.id == id).and_then(|c| {
                    c.dirty = true;
                    c.lines
                        .iter_mut()
                        .find(|l| l.3.stamp == stamp && l.3.files.iter().any(|f| f.id == file))
                }) {
                    if let Some(img) = image {
                        line.3.images.push(img)
                    } else {
                        self.status = "Preview unavailable".into()
                    }
                }
            }
            Event::Sent(id, body, stamp, image) => {
                let i = self.index(&id);
                self.event(Event::Timed(
                    id,
                    body,
                    true,
                    self.chats[i].timer.unwrap_or_default(),
                    Meta {
                        stamp,
                        images: image.into_iter().collect(),
                        ..Default::default()
                    },
                ))
            }
            Event::Timed(id, body, mine, seconds, meta) => {
                self.serial += 1;
                let i = self.index(&id);
                let c = &mut self.chats[i];
                if meta.stamp != 0
                    && c.lines
                        .iter()
                        .any(|l| l.1 == mine && l.3.stamp == meta.stamp)
                {
                    return;
                }
                c.dirty = true;
                if c.lines.len() >= 200 {
                    c.lines.remove(0);
                }
                let expiry = (seconds > 0).then(|| Expiry {
                    seconds,
                    start: mine.then(Instant::now),
                });
                c.lines.push((body, mine, expiry, meta, self.serial));
                if i != self.sel && !mine {
                    c.unread += 1
                }
                if mine {
                    self.status = if self.demo { "Offline demo" } else { "Sent" }.into();
                }
            }
            Event::Failed(id, _body) => {
                self.serial += 1;
                let i = self.index(&id);
                self.chats[i].lines.push((
                    "Send unconfirmed".to_owned(),
                    true,
                    None,
                    Meta {
                        transient: true,
                        ..Default::default()
                    },
                    self.serial,
                ));
                self.status = "Send unconfirmed".into();
            }
            Event::Notice(s) => self.status = s,
            Event::Stopped(s) => {
                self.ready = false;
                self.settings = false;
                self.adding = false;
                self.waiting = false;
                self.open_peer = None;
                self.qr = None;
                self.rx = None;
                self.status = s;
            }
            Event::Qr(s) => {
                self.qr = qrcode::QrCode::new(s.as_bytes()).ok();
                self.status = "Waiting for phone".into()
            }
        }
    }
    fn submit(&mut self, text: String) -> bool {
        let text = text.trim().to_owned();
        if !self.ready
            || self.chats.is_empty()
            || (text.is_empty() && self.chats[self.sel].attachment.is_none())
        {
            return false;
        }
        let id = self.chats[self.sel].id.clone();
        let media = self.chats[self.sel].attachment.clone();
        if self.demo {
            let text = describe(&text, media.as_ref());
            let pic = media
                .as_ref()
                .filter(|m| !matches!(m, Media::Tenor(_)))
                .and_then(|m| m.data().ok())
                .and_then(|d| media::preview(d.split_once(',')?.1));
            self.event(Event::Sent(id.clone(), text.clone(), 0, pic.clone()));
            if id == "echo" {
                let secs = self.chats[self.sel].timer.unwrap_or_default();
                self.event(Event::Timed(
                    id,
                    text,
                    false,
                    secs,
                    Meta {
                        images: pic.into_iter().collect(),
                        ..Default::default()
                    },
                ));
            }
        } else {
            if self
                .tx
                .as_ref()
                .is_none_or(|t| t.try_send(Out::Message(id, text, media)).is_err())
            {
                self.status = "Unable to queue".into();
                return false;
            }
            self.status = "Sending…".into();
        }
        self.chats[self.sel].attachment = None;
        self.scroll = 0;
        true
    }
}
fn main() {
    ui::run()
}
#[test]
fn routing() {
    let mut a = App::default();
    a.preview();
    assert!(!a.submit("  ".into()));
    assert!(a.submit("hello".into()));
    assert_eq!(
        a.chats[0].lines.last().unwrap(),
        &("hello".to_owned(), false, None, Meta::default(), 4)
    );
    a.event(Event::Text("notes".into(), "new".into(), false));
    assert_eq!(a.chats[1].unread, 1);
    a.event(Event::Stopped("offline".into()));
    assert!(!a.submit("no".into()));
}

#[test]
fn nickname_survives_contact_sync() {
    let mut a = App::default();
    a.preview();
    a.rename("Friend");
    a.event(Event::Contact("echo".into(), "Original".into()));
    assert_eq!(a.display(&a.chats[0]), "Friend");
    a.rename("");
    assert_eq!(a.display(&a.chats[0]), "Original");
}
mod clipboard;

#[test]
fn timer_only_affects_new_messages() {
    let mut app = App::default();
    app.preview();
    let before = app.chats[0].lines.len();
    app.set_timer(5);
    app.submit("expires".into());
    app.set_timer(0);
    app.submit("stays".into());
    let now = Instant::now();
    assert!(app.expire(now + Duration::from_secs(6), false));
    assert_eq!(app.chats[0].lines.len(), before + 3);
    app.expire(now + Duration::from_secs(8), true);
    assert!(!app.expire(now + Duration::from_secs(12), true));
    assert!(app.expire(now + Duration::from_secs(13), true));
    assert_eq!(app.chats[0].lines.len(), before + 2);
    assert!(!app.chats[0].lines.iter().any(|v| v.0 == "expires"));
}
#[test]
fn deletion_scope() {
    let mut a = App::default();
    for (id, mine) in [("friend", true), ("friend", false), ("other", true)] {
        a.event(Event::Timed(
            id.into(),
            "example".into(),
            mine,
            0,
            Meta {
                stamp: 123,
                ..Default::default()
            },
        ));
    }
    a.event(Event::Removed("friend".into(), true, 123));
    assert_eq!(a.chats[0].lines.len(), 1);
    assert!(!a.chats[0].lines[0].1);
    assert_eq!(a.chats[1].lines.len(), 1);
}

#[test]
fn new_conversation_validation_and_cancel() {
    let mut app = App::default();
    app.preview();
    app.adding = true;
    app.lookup("alex");
    assert!(app.open_peer.is_none());
    app.lookup("+995 555-123-456");
    let first = app.open_peer.take().unwrap();
    app.lookup("+995555123456");
    assert_eq!(app.open_peer.take(), Some(first));
    app.adding = false;
    app.waiting = true;
    app.event(Event::Found("late".into(), "late.42".into()));
    assert!(!app.waiting && app.open_peer.is_none());
    app.query = "late".into();
    assert!(app.filtered().is_empty());
}
