use super::{App, Attachment, Chat, Meta, media::Preview, names::crypt, setup::R};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub struct Store {
    root: PathBuf,
    _lock: fs::File,
}
fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
type Picture = (i32, i32, String);
type Record = (String, bool, u64, Vec<(String, String)>, Vec<Picture>);
type Snapshot = (String, String, String, Option<u32>, Vec<Record>);
const BAD: &str = "History unreadable";
const ERROR: &str = "History save failed";
fn picture(p: &Preview) -> Picture {
    let bytes: Vec<u8> = p.pixels.iter().flat_map(|v| v.to_le_bytes()).collect();
    (p.width, p.height, STANDARD.encode(bytes))
}
fn decode((w, h, p): Picture) -> R<Preview> {
    if !(1..=320).contains(&w) || !(1..=224).contains(&h) {
        return Err(BAD);
    }
    let raw = STANDARD.decode(p).map_err(|_| BAD)?;
    if raw.len() != (w * h * 4) as usize {
        return Err(BAD);
    }
    let pixels = raw
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| u32::from_le_bytes(*v))
        .collect::<Vec<_>>()
        .into();
    Ok(Preview {
        width: w,
        height: h,
        pixels,
    })
}
impl Store {
    fn open(base: &Path, me: &str) -> R<Self> {
        let root = base.join("history-v1").join(hash(me));
        fs::create_dir_all(&root).map_err(|_| ERROR)?;
        let lock = fs::File::create(root.join("writer.lock")).map_err(|_| ERROR)?;
        lock.try_lock().map_err(|_| "History in use")?;
        Ok(Self { root, _lock: lock })
    }
    fn file(&self, id: &str) -> PathBuf {
        self.root.join(format!("{}.bin", hash(id)))
    }
    fn save(&self, me: &str, c: &Chat) -> R<()> {
        let path = self.file(&c.id);
        let mut budget = 12;
        let mut rows = vec![];
        for (body, mine, expiry, meta, _) in c.lines.iter().rev() {
            if expiry.is_some() || meta.transient {
                continue;
            }
            let images: Vec<_> = meta.images.iter().take(budget).map(picture).collect();
            budget -= images.len();
            let files: Vec<_> = meta.files.iter().map(|f| (&f.id, f.ext)).collect();
            rows.push((body, mine, meta.stamp, files, images));
        }
        if rows.is_empty() {
            return match fs::remove_file(path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(ERROR),
            };
        }
        rows.reverse();
        let mut clear =
            serde_json::to_vec(&(me, &c.id, &c.name, c.timer, rows)).map_err(|_| ERROR)?;
        let bytes = crypt(&mut clear, true)?;
        let tmp = path.with_extension("tmp");
        let mut f = fs::File::create(&tmp).map_err(|_| ERROR)?;
        f.write_all(&bytes)
            .and_then(|_| f.sync_all())
            .map_err(|_| ERROR)?;
        drop(f);
        fs::rename(tmp, path).map_err(|_| ERROR)
    }
    fn read(&self, me: &str, path: &Path) -> R<Chat> {
        let mut data = fs::read(path).map_err(|_| BAD)?;
        let (account, id, name, timer, rows): Snapshot =
            serde_json::from_slice(&crypt(&mut data, false)?).map_err(|_| BAD)?;
        if me != account || path != self.file(&id) || rows.len() > 200 {
            return Err(BAD);
        }
        let mut c = Chat {
            id,
            name,
            timer,
            ..Default::default()
        };
        for (body, mine, stamp, refs, pics) in rows {
            let mut meta = Meta {
                stamp,
                ..Default::default()
            };
            for (id, kind) in refs {
                let ext = [
                    "jpg", "png", "webp", "gif", "heic", "avif", "mp4", "webm", "mov", "mkv", "3gp",
                ]
                .into_iter()
                .find(|&v| v == kind)
                .ok_or(BAD)?;
                meta.files.push(Attachment { id, ext });
            }
            for p in pics {
                meta.images.push(decode(p)?)
            }
            c.lines.push((body, mine, None, meta, 0));
        }
        Ok(c)
    }
}
impl App {
    pub fn start_history(&mut self) {
        if self.demo || self.me.is_empty() {
            return;
        }
        let Some(base) = std::env::var_os("LOCALAPPDATA") else {
            self.history_error = Some(ERROR);
            return;
        };
        self.load_history(&PathBuf::from(base).join("RippleLogin"));
    }
    fn load_history(&mut self, base: &Path) {
        let store = match Store::open(base, &self.me) {
            Ok(s) => s,
            Err(e) => {
                self.history_error = Some(e);
                return;
            }
        };
        let Ok(entries) = fs::read_dir(&store.root) else {
            self.history_error = Some(BAD);
            return;
        };
        for item in entries {
            let Ok(item) = item else {
                self.history_error = Some(BAD);
                continue;
            };
            let path = item.path();
            if path.extension().is_none_or(|s| s != "bin") {
                continue;
            }
            let Ok(mut saved) = store.read(&self.me, &path) else {
                self.history_error = Some(BAD);
                self.blocked.insert(path);
                continue;
            };
            let i = self.index(&saved.id);
            let chat = &mut self.chats[i];
            if chat.name == chat.id {
                chat.name = saved.name
            }
            chat.timer = chat.timer.or(saved.timer);
            for line in &mut saved.lines {
                self.serial += 1;
                line.4 = self.serial
            }
            saved.lines.retain(|old| {
                old.3.stamp == 0
                    || !chat
                        .lines
                        .iter()
                        .any(|live| live.1 == old.1 && live.3.stamp == old.3.stamp)
            });
            saved.lines.append(&mut chat.lines);
            saved.lines.drain(..saved.lines.len().saturating_sub(200));
            chat.lines = saved.lines;
        }
        self.history = Some(store);
    }
    pub fn flush_history(&mut self) {
        let Some(store) = &self.history else { return };
        let mut failed = false;
        for c in self.chats.iter_mut().filter(|c| c.dirty) {
            if self.blocked.contains(&store.file(&c.id)) {
                continue;
            }
            if store.save(&self.me, c).is_err() {
                failed = true
            } else {
                c.dirty = false
            }
        }
        self.history_error = if failed {
            Some(ERROR)
        } else if self.blocked.is_empty() {
            None
        } else {
            Some(BAD)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Event;
    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn temp() -> Temp {
        let path = std::env::temp_dir().join(format!(
            "ripple-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Temp(path)
    }
    fn restart(dir: &Temp, me: &str) -> App {
        let mut a = App {
            me: me.into(),
            ready: true,
            ..Default::default()
        };
        a.load_history(&dir.0);
        a
    }
    #[test]
    fn encrypted_history_restart_and_deletion() {
        let dir = temp();
        let mut a = restart(&dir, "account1");
        let img = Preview {
            width: 1,
            height: 1,
            pixels: vec![0xffabc123].into(),
        };
        a.event(Event::Sent(
            "peer".into(),
            "sent from Ripple".into(),
            11,
            Some(img.clone()),
        ));
        let m = Meta {
            stamp: 12,
            files: vec![Attachment {
                id: "file".into(),
                ext: "jpg",
            }],
            ..Default::default()
        };
        a.event(Event::Timed(
            "peer".into(),
            "გამარჯობა".into(),
            false,
            0,
            m.clone(),
        ));
        a.event(Event::Preview(
            "peer".into(),
            12,
            "file".into(),
            Some(img.clone()),
        ));
        a.event(Event::Timed(
            "peer".into(),
            "expires".into(),
            false,
            60,
            Meta::default(),
        ));
        a.event(Event::Timed(
            "peer".into(),
            "once".into(),
            false,
            0,
            Meta {
                transient: true,
                ..Default::default()
            },
        ));
        a.event(Event::Failed("peer".into(), "failed".into()));
        a.flush_history();
        assert!(a.history_error.is_none());
        let path = a.history.as_ref().unwrap().file("peer");
        let raw = fs::read(&path).unwrap();
        assert!(!raw.windows(16).any(|v| v == b"sent from Ripple"));
        assert!(restart(&dir, "account1").history_error.is_some());
        assert!(restart(&dir, "account2").chats.is_empty());
        drop(a);
        let mut b = restart(&dir, "account1");
        assert!(b.history_error.is_none());
        b.event(Event::Timed(
            "peer".into(),
            "duplicate".into(),
            false,
            0,
            m.clone(),
        ));
        let lines = &b.chats[0].lines;
        assert_eq!(lines.len(), 2);
        assert!(lines[0].1);
        assert_eq!(lines[0].0, "sent from Ripple");
        assert_eq!(lines[0].3.images[0], img);
        assert!(!lines[1].1);
        assert_eq!(lines[1].0, "გამარჯობა");
        assert_eq!(lines[1].3.files, m.files);
        assert_eq!(lines[1].3.images[0], img);
        b.event(Event::Removed("peer".into(), true, 11));
        b.flush_history();
        drop(b);
        let mut c = restart(&dir, "account1");
        assert_eq!(c.chats[0].lines.len(), 1);
        c.chats[0].lines.clear();
        c.chats[0].dirty = true;
        c.flush_history();
        drop(c);
        assert!(restart(&dir, "account1").chats.is_empty());
        assert!(!path.exists());
    }
    #[test]
    fn preserve_damaged_history() {
        let dir = temp();
        let a = restart(&dir, "me");
        let file = a.history.as_ref().unwrap().file("friend");
        drop(a);
        fs::write(&file, b"unreadable").unwrap();
        let mut b = restart(&dir, "me");
        b.event(Event::Sent("friend".into(), "test".into(), 3, None));
        b.flush_history();
        assert!(b.history_error.is_some());
        assert_eq!(fs::read(file).unwrap(), b"unreadable");
    }
}
