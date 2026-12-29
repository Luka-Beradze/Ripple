use super::{
    Event, Out,
    setup::{self, R},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    process::{Child, Stdio},
    sync::mpsc::{self, Receiver, Sender, SyncSender},
    thread,
    time::Duration,
};
pub fn start(tx: Sender<Event>) -> SyncSender<Out> {
    let (s, r) = mpsc::sync_channel(8);
    thread::spawn(move || {
        if let Err(e) = run(&tx, r) {
            let _ = tx.send(Event::Stopped(e.into()));
        }
    });
    s
}
struct Worker(Child);
impl Drop for Worker {
    fn drop(&mut self) {
        self.0.stdin.take();
        for _ in 0..20 {
            if self.0.try_wait().ok().flatten().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn rpc(out: &mut impl Write, id: u64, method: &str, params: Value) -> R<()> {
    writeln!(
        out,
        "{}",
        json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
    )
    .and_then(|_| out.flush())
    .map_err(|_| "Signal service disconnected.")
}
fn supported(uri: &str) -> bool {
    uri.strip_prefix("sgnl://linkdevice?").is_some_and(|query| {
        query
            .split('&')
            .filter_map(|kv| kv.strip_prefix("capabilities="))
            .any(|s| {
                s.replace("%2C", ",")
                    .replace("%2c", ",")
                    .split(',')
                    .any(|v| v == "nopni2")
            })
    })
}
fn address(v: &Value) -> Option<&str> {
    v["aci"]
        .as_str()
        .or_else(|| v["uuid"].as_str())
        .filter(|s| !s.is_empty())
}
fn account(v: &Value) -> R<&str> {
    address(v).ok_or("No account ID returned. Reconnect to check linking.")
}
fn incoming(v: &Value) -> Option<Event> {
    let p = &v["params"];
    let e = &p.get("result").unwrap_or(p)["envelope"];
    let (msg, id, mine) = if e["dataMessage"].is_object() {
        (
            &e["dataMessage"],
            e["sourceUuid"].as_str().or(e["sourceNumber"].as_str())?,
            false,
        )
    } else {
        let m = &e["syncMessage"]["sentMessage"];
        (
            m,
            m["destinationUuid"]
                .as_str()
                .or(m["destinationNumber"].as_str())?,
            true,
        )
    };
    if id.is_empty() || !msg["groupInfo"].is_null() || !msg["groupV2"].is_null() {
        return None;
    }
    let seconds = msg["expiresInSeconds"].as_u64().unwrap_or_default() as u32;
    if msg["isExpirationUpdate"] == true {
        return Some(Event::Timer(id.into(), seconds));
    }
    if let Some(stamp) = msg["remoteDelete"]["targetTimestamp"].as_u64() {
        return Some(Event::Removed(id.into(), mine, stamp));
    }
    let stamp = msg["timestamp"]
        .as_u64()
        .or_else(|| e["timestamp"].as_u64())
        .unwrap_or_default();
    let mut meta = crate::Meta {
        stamp,
        ..Default::default()
    };
    let mut body = msg["message"].as_str().unwrap_or_default().to_string();
    if msg["viewOnce"] == true || msg["isViewOnce"] == true {
        meta.transient = true;
        body = "View once • open on phone".into();
    } else if let Some(files) = msg["attachments"].as_array().filter(|a| !a.is_empty()) {
        for file in files {
            let Some(key) = file["id"].as_str().filter(|k| !k.is_empty()) else {
                continue;
            };
            let ext = match file["contentType"].as_str().unwrap_or_default() {
                "image/jpeg" => "jpg",
                "image/png" => "png",
                "image/webp" => "webp",
                "image/gif" => "gif",
                "image/heic" => "heic",
                "image/avif" => "avif",
                "video/mp4" => "mp4",
                "video/webm" => "webm",
                "video/quicktime" => "mov",
                "video/x-matroska" => "mkv",
                "video/3gpp" => "3gp",
                _ => continue,
            };
            meta.files.push(crate::Attachment {
                id: key.into(),
                ext,
            });
        }
        if !body.is_empty() {
            body.push(char::from(10));
        }
        if meta.files.is_empty() {
            body.push_str("Attachment • open on phone")
        } else {
            body.push_str(&format!(
                "↓ {} • Right-click to save",
                meta.files
                    .iter()
                    .map(|f| f.ext.to_uppercase())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    if body.is_empty() {
        return None;
    }
    Some(Event::Timed(id.into(), body, mine, seconds, meta))
}
#[derive(Default)]
struct Session {
    lookups: HashMap<u64, String>,
    me: String,
    previews: HashMap<u64, (String, u64, String)>,
    sent_pics: HashMap<u64, crate::media::Preview>,
    sends: HashMap<u64, (String, String)>,
    count: u64,
    linked: bool,
    deletes: HashMap<u64, (String, u64)>,
    downloads: HashMap<u64, std::path::PathBuf>,
    timers: HashMap<u64, (String, u32)>,
}
impl Session {
    fn ready(&mut self, id: &str, tx: &Sender<Event>, out: &mut impl Write) -> R<()> {
        self.me = id.to_owned();
        tx.send(Event::Contact(id.to_owned(), "Note to Self".into()))
            .ok();
        tx.send(Event::Ready(id.into())).ok();
        rpc(out, 4, "listContacts", json!({"account":id}))
    }
    fn event(&mut self, v: Value, tx: &Sender<Event>, out: &mut impl Write) -> R<()> {
        if v["method"] == "receive" {
            if let Some(e) = incoming(&v) {
                if let Event::Timed(peer, _, _, seconds, _) = &e
                    && *seconds > 0
                {
                    tx.send(Event::Timer(peer.clone(), *seconds)).ok();
                }
                if let Event::Timed(peer, _, mine, _, meta) = &e {
                    let sender = if *mine { &self.me } else { peer };
                    for file in meta
                        .files
                        .iter()
                        .filter(|f| matches!(f.ext, "png" | "jpg" | "gif" | "webp"))
                        .take(8)
                    {
                        self.count += 1;
                        let key = 10 + self.count;
                        rpc(
                            out,
                            key,
                            "getAttachment",
                            json!({"account":self.me,"recipient":sender,"id":file.id}),
                        )?;
                        self.previews
                            .insert(key, (peer.clone(), meta.stamp, file.id.clone()));
                    }
                }
                tx.send(e).ok();
            }
            return Ok(());
        }
        let Some(id) = v["id"].as_u64() else {
            return Ok(());
        };
        let value = &v["result"];
        let error = !v["error"].is_null();
        match id {
            1 => {
                let list = value
                    .as_array()
                    .ok_or("Could not read local Signal accounts.")?;
                match list.as_slice() {
                    [] => rpc(out, 2, "startLink", json!({}))?,
                    [one] => self.ready(account(one)?, tx, out)?,
                    _ => return Err("Multiple accounts detected. Cannot select safely."),
                }
            }
            2 => {
                let uri = value["deviceLinkUri"]
                    .as_str()
                    .ok_or("Cannot get QR code. Check internet and retry.")?;
                if !supported(uri) {
                    return Err("Backend lacks numberless linking support.");
                }
                tx.send(Event::Qr(uri.into())).map_err(|_| "Closed")?;
                rpc(
                    out,
                    3,
                    "finishLink",
                    json!({"deviceLinkUri":uri,"deviceName":"Ripple Login"}),
                )?;
            }
            3 => {
                if error {
                    return Err("Link failed or expired. Reconnect for a new QR.");
                }
                self.linked = true;
                self.ready(account(value)?, tx, out)?;
            }
            6 => {
                if !error {
                    self.linked = true;
                }
                tx.send(Event::Notice(
                    if error {
                        "Sync request failed"
                    } else {
                        "Sent • silent phone sync"
                    }
                    .into(),
                ))
                .ok();
            }
            4 | 5 => {
                if let Some(contacts) = value.as_array() {
                    for c in contacts {
                        let Some(peer) = address(c) else { continue };
                        if c["isBlocked"] == true || c["blocked"] == true {
                            continue;
                        }
                        if let Some(seconds) = c["messageExpirationTime"].as_u64() {
                            tx.send(Event::Timer(peer.into(), seconds as u32)).ok();
                        }
                        if peer == self.me {
                            continue;
                        }
                        let name = [
                            &c["name"],
                            &c["profile"]["name"],
                            &c["username"],
                            &c["number"],
                        ]
                        .into_iter()
                        .filter_map(Value::as_str)
                        .find(|s| !s.is_empty())
                        .unwrap_or(peer);
                        tx.send(Event::Contact(peer.into(), name.into())).ok();
                    }
                } else {
                    tx.send(Event::Notice("Contacts unavailable".into())).ok();
                }
            }
            _ if self.lookups.contains_key(&id) => {
                let input = self.lookups.remove(&id).unwrap();
                let result = value
                    .as_array()
                    .and_then(|rows| rows.first())
                    .unwrap_or(value);
                let found = address(result).filter(|_| !error && result["isRegistered"] != false);
                tx.send(if let Some(aci) = found {
                    Event::Found(aci.into(), input)
                } else {
                    Event::Missing
                })
                .ok();
            }
            _ if self.deletes.contains_key(&id) => {
                let (peer, stamp) = self.deletes.remove(&id).unwrap();
                let ok = !error
                    && value["results"]
                        .as_array()
                        .is_none_or(|a| !a.is_empty() && a.iter().all(|v| v["type"] == "SUCCESS"));
                if ok {
                    tx.send(Event::Removed(peer, true, stamp)).ok();
                }
                tx.send(Event::Notice(
                    if ok {
                        "Unsend requested"
                    } else {
                        "Unsend failed"
                    }
                    .into(),
                ))
                .ok();
            }
            _ if self.previews.contains_key(&id) => {
                let (peer, stamp, file) = self.previews.remove(&id).unwrap();
                let pic = value["data"]
                    .as_str()
                    .or(value.as_str())
                    .or(value["base64"].as_str())
                    .and_then(crate::media::preview);
                tx.send(Event::Preview(peer, stamp, file, pic)).ok();
            }
            _ if self.downloads.contains_key(&id) => {
                let path = self.downloads.remove(&id).unwrap();
                let status = if error {
                    "Media unavailable"
                } else {
                    save_file(&path, value).unwrap_or_else(|e| e)
                };
                tx.send(Event::Notice(status.into())).ok();
            }
            _ if self.timers.contains_key(&id) => {
                let (peer, seconds) = self.timers.remove(&id).unwrap();
                if !error {
                    tx.send(Event::Timer(peer, seconds)).ok();
                    self.linked = true;
                }
                tx.send(Event::Notice(
                    if error {
                        "Timer change failed"
                    } else {
                        "Timer updated"
                    }
                    .into(),
                ))
                .ok();
            }
            _ => {
                if let Some((peer, text)) = self.sends.remove(&id) {
                    let ok = !error
                        && value["timestamp"].is_u64()
                        && value["results"].as_array().is_none_or(|a| {
                            !a.is_empty() && a.iter().all(|r| r["type"] == "SUCCESS")
                        });
                    let pic = self.sent_pics.remove(&id);
                    tx.send(if ok {
                        Event::Sent(
                            peer,
                            text,
                            value["timestamp"].as_u64().unwrap_or_default(),
                            pic,
                        )
                    } else {
                        Event::Failed(peer, text)
                    })
                    .ok();
                }
            }
        }
        Ok(())
    }
    fn send(&mut self, msg: Out, out: &mut impl Write) -> R<()> {
        self.count += 1;
        let id = 10 + self.count;
        if let Out::Lookup(q) = msg {
            let mut params = json!({"account":self.me});
            params[if q.starts_with('+') {
                "recipient"
            } else {
                "username"
            }] = json!([q]);
            rpc(out, id, "getUserStatus", params)?;
            self.lookups.insert(id, q);
            return Ok(());
        }
        if let Out::Unsend(peer, stamp) = msg {
            if !crate::recent(stamp) {
                return Err("Unsend window expired");
            }
            let mut params = json!({"account":self.me,"targetTimestamp":stamp});
            if peer == self.me {
                params["noteToSelf"] = true.into()
            } else {
                params["recipient"] = json!([peer])
            }
            rpc(out, id, "remoteDelete", params)?;
            self.deletes.insert(id, (peer, stamp));
            return Ok(());
        }
        if let Out::Save(sender, file, path) = msg {
            rpc(
                out,
                id,
                "getAttachment",
                json!({"account":self.me,"recipient":sender,"id":file.id}),
            )?;
            self.downloads.insert(id, path);
            return Ok(());
        }
        if let Out::Timer(peer, seconds) = msg {
            rpc(
                out,
                id,
                "updateContact",
                json!({"account":self.me,"recipient":peer,"expiration":seconds}),
            )?;
            self.timers.insert(id, (peer, seconds));
            return Ok(());
        }
        let Out::Message(peer, text, media) = msg else {
            return rpc(out, 6, "sendSyncRequest", json!({"account":self.me}));
        };
        let mut params = json!({"account":self.me});
        if !text.is_empty() {
            params["message"] = json!(text);
        }
        if let Some(m) = &media {
            let data = m.data()?;
            if let Some(pic) = data
                .split_once(',')
                .and_then(|(_, raw)| crate::media::preview(raw))
            {
                self.sent_pics.insert(id, pic);
            }
            params["attachments"] = json!([data]);
        }
        if peer == self.me {
            params["noteToSelf"] = true.into()
        } else {
            params["recipient"] = json!([peer])
        }
        rpc(out, id, "send", params)?;
        self.sends
            .insert(id, (peer, crate::describe(&text, media.as_ref())));
        Ok(())
    }
}
fn run(tx: &Sender<Event>, rx: Receiver<Out>) -> R<()> {
    let mut cmd = setup::command(tx)?;
    tx.send(Event::Notice("Starting Signal Login…".into()))
        .map_err(|_| "Closed")?;
    let mut child = Worker(
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Could not start the local Java runtime.")?,
    );
    let stdout = child.0.stdout.take().unwrap();
    let out = child.0.stdin.as_mut().unwrap();
    let (lines, events) = mpsc::sync_channel(128);
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str::<Value>(&line)
                && lines.send(v).is_err()
            {
                break;
            }
        }
    });
    let mut session = Session::default();
    rpc(out, 1, "listAccounts", json!({}))?;
    let started = std::time::Instant::now();
    let mut refresh = None;
    loop {
        match events.recv_timeout(Duration::from_millis(75)) {
            Ok(v) => {
                session.event(v, tx, out)?;
                if session.linked {
                    refresh = Some(std::time::Instant::now());
                    session.linked = false;
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("Signal service stopped. Close other copies and retry.");
            }
            _ => (),
        }
        if session.me.is_empty() && started.elapsed().as_secs() > 180 {
            return Err("Pairing expired. Reconnect for a new code.");
        }
        if refresh.is_some_and(|t| t.elapsed().as_secs() >= 12) {
            rpc(out, 5, "listContacts", json!({"account":session.me}))?;
            refresh = None;
        }
        match rx.try_recv() {
            Ok(msg) => {
                let failure = match &msg {
                    Out::Message(peer, text, m) => {
                        Some((peer.clone(), crate::describe(text, m.as_ref())))
                    }
                    _ => None,
                };
                if let Err(err) = session.send(msg, out) {
                    if let Some((peer, body)) = failure {
                        tx.send(Event::Failed(peer, body)).ok();
                    }
                    tx.send(Event::Notice(err.into())).ok();
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
            _ => (),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn link_without_number() {
        let (tx, rx) = mpsc::channel();
        let mut s = Session::default();
        let mut out = vec![];
        let uri = "sgnl://linkdevice?uuid=test&pub_key=test&capabilities=nopni,nopni2";
        s.event(json!({"id":1,"result":[]}), &tx, &mut out).unwrap();
        s.event(
            json!({"id":2,"result":{"deviceLinkUri":uri}}),
            &tx,
            &mut out,
        )
        .unwrap();
        assert!(matches!(rx.recv().unwrap(),Event::Qr(u) if u==uri));
        s.event(
            json!({"id":3,"result":{"number":null,"aci":"account-id"}}),
            &tx,
            &mut out,
        )
        .unwrap();
        s.send(
            Out::Message("peer".into(), "გამარჯობა".into(), None),
            &mut out,
        )
        .unwrap();
        let calls: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(calls[0]["method"], "startLink");
        assert_eq!(calls[1]["params"]["deviceLinkUri"], uri);
        assert_eq!(calls[2]["params"]["account"], "account-id");
        assert_eq!(calls[3]["params"]["recipient"], json!(["peer"]));
        assert_eq!(calls[3]["params"]["account"], "account-id");
    }
    #[test]
    fn legacy_link_rejected() {
        assert!(!supported("sgnl://linkdevice?capabilities=nopni"));
        assert!(!supported("sgnl://linkdevice?uuid=x&pub_key=y"));
        assert!(supported("sgnl://linkdevice?capabilities=nopni%2Cnopni2"));
    }
    #[test]
    fn resume_and_receive() {
        let (tx, _) = mpsc::channel();
        let mut s = Session::default();
        s.event(
            json!({"id":1,"result":[{"aci":"me","number":null}]}),
            &tx,
            &mut vec![],
        )
        .unwrap();
        assert_eq!(s.me, "me");
        let item = json!({"params":{"envelope":{"sourceUuid":"other","sourceNumber":null,"dataMessage":{"message":"hi"}}}});
        assert!(
            matches!(incoming(&item),Some(Event::Timed(id,body,false,0,_)) if id=="other"&&body=="hi")
        );
    }
}

#[test]
fn outgoing_media_and_sync() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let gif = "R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==";
    let file = std::env::temp_dir().join(format!(
        "ripple-{}-{}.gif",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::File::create_new(&file)
        .unwrap()
        .write_all(&STANDARD.decode(gif).unwrap())
        .unwrap();
    let mut s = Session {
        me: "test-aci".into(),
        ..Default::default()
    };
    let mut out = vec![];
    for caption in ["", "Hello 🥳"] {
        s.send(
            Out::Message(
                "other".into(),
                caption.into(),
                Some(crate::Media::Image(file.to_string_lossy().into_owned())),
            ),
            &mut out,
        )
        .unwrap();
    }
    std::fs::remove_file(file).unwrap();
    s.send(Out::Sync, &mut out).unwrap();
    let lines: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|x| serde_json::from_str(x).unwrap())
        .collect();
    assert!(lines[0]["params"]["message"].is_null());
    assert_eq!(
        lines[0]["params"]["attachments"][0],
        format!("data:image/gif;filename=image.gif;base64,{gif}")
    );
    assert_eq!(lines[1]["params"]["message"], "Hello 🥳");
    assert_eq!(lines[2]["method"], "sendSyncRequest");
    assert_eq!(lines[2]["params"]["account"], "test-aci");
}
#[test]
fn timer_round_trip() {
    let mut s = Session {
        me: "local".into(),
        ..Default::default()
    };
    let (tx, rx) = mpsc::channel();
    let mut buf = vec![];
    s.event(
        json!({"id":4,"result":[{"uuid":"friend","messageExpirationTime":3600,"name":"Alice"}]}),
        &tx,
        &mut buf,
    )
    .unwrap();
    assert!(matches!(rx.recv().unwrap(), Event::Timer(_, 3600)));
    rx.recv().unwrap();
    s.send(Out::Timer("friend".into(), 60), &mut buf).unwrap();
    let request: Value = serde_json::from_slice(&buf).unwrap();
    assert_eq!(request["method"], "updateContact");
    assert_eq!(
        request["params"],
        json!({"recipient":"friend","account":"local","expiration":60})
    );
    s.event(json!({"id":request["id"],"result":{}}), &tx, &mut buf)
        .unwrap();
    assert!(matches!(rx.recv().unwrap(),Event::Timer(id,60) if id=="friend"));
    let event = json!({"params":{"envelope":{"sourceUuid":"friend","dataMessage":{"isExpirationUpdate":true,"expiresInSeconds":0}}}});
    assert!(matches!(incoming(&event), Some(Event::Timer(_, 0))));
}

fn save_file(path: &std::path::Path, value: &Value) -> R<&'static str> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let raw = value
        .as_str()
        .or(value["data"].as_str())
        .or(value["base64"].as_str())
        .ok_or("No attachment data")?;
    let data = STANDARD.decode(raw).map_err(|_| "Invalid attachment")?;
    if data.is_empty() {
        return Err("Empty attachment");
    }
    let mut file = std::fs::File::create_new(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            "Choose a new filename"
        } else {
            "Cannot create file"
        }
    })?;
    file.write_all(&data)
        .and_then(|_| file.sync_all())
        .map_err(|_| "Incomplete save")?;
    Ok("Media saved")
}

#[test]
fn media_and_view_once() {
    let mut event = json!({"params":{"envelope":{"sourceUuid":"friend","dataMessage":{"timestamp":70,"message":"Trip","attachments":[{"contentType":"image/jpeg","id":"a"},{"contentType":"video/mp4","id":"b"}]}}}});
    let Some(Event::Timed(_, text, false, _, meta)) = incoming(&event) else {
        panic!()
    };
    assert!(text.contains("Trip") && text.contains("MP4"));
    assert_eq!(meta.files.len(), 2);
    let mut session = Session {
        me: "me".into(),
        ..Default::default()
    };
    let mut out = Vec::new();
    session
        .send(
            Out::Save("friend".into(), meta.files[1].clone(), "sample.mp4".into()),
            &mut out,
        )
        .unwrap();
    let req: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(req["method"], "getAttachment");
    assert_eq!(
        req["params"],
        json!({"id":"b","recipient":"friend","account":"me"})
    );
    event["params"]["envelope"]["dataMessage"]["viewOnce"] = true.into();
    assert!(matches!(incoming(&event),Some(Event::Timed(_,_,_,_,m)) if m.files.is_empty()));
}
#[test]
fn unsend_ack_and_rejection() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let mut s = Session {
        me: "self".into(),
        ..Default::default()
    };
    let (tx, rx) = mpsc::channel();
    assert!(
        s.send(
            Out::Unsend("friend".into(), stamp - 86_400_001),
            &mut vec![]
        )
        .is_err()
    );
    for ok in [false, true] {
        let mut wire = vec![];
        s.send(Out::Unsend("friend".into(), stamp), &mut wire)
            .unwrap();
        let r: Value = serde_json::from_slice(&wire).unwrap();
        assert_eq!(r["method"], "remoteDelete");
        assert_eq!(r["params"]["targetTimestamp"], stamp);
        let reply = if ok {
            json!({"id":r["id"],"result":{}})
        } else {
            json!({"id":r["id"],"error":{"code":-1}})
        };
        s.event(reply, &tx, &mut wire).unwrap();
        assert_eq!(
            rx.try_iter()
                .any(|ev| matches!(ev,Event::Removed(_,true,t) if t==stamp)),
            ok
        );
    }
}
#[test]
fn save_as_unique_file() {
    let path = std::env::temp_dir().join(format!(
        "ripple-save-{}-{}.mp4",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    assert!(save_file(&path, &json!("%%%")).is_err());
    save_file(&path, &json!("YWJj")).unwrap();
    assert!(save_file(&path, &json!("YQ==")).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"abc");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn incoming_image_to_chat() {
    let mut app = crate::App::default();
    let mut session = Session {
        me: "me".into(),
        ..Default::default()
    };
    let (tx, rx) = mpsc::channel();
    let mut wire = vec![];
    let incoming = json!({"method":"receive","params":{"envelope":{"sourceUuid":"alice","dataMessage":{"timestamp":123,"attachments":[{"contentType":"image/gif","id":"pic"}]}}}});
    session.event(incoming, &tx, &mut wire).unwrap();
    let req: Value = serde_json::from_slice(&wire).unwrap();
    assert_eq!(req["method"], "getAttachment");
    assert_eq!(req["params"]["recipient"], "alice");
    let result = json!({"id":req["id"],"result":{"data":"R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw=="}});
    session.event(result, &tx, &mut wire).unwrap();
    for e in rx.try_iter() {
        app.event(e)
    }
    assert_eq!(app.chats[0].lines[0].3.images.len(), 1);
    app.event(Event::Removed("alice".into(), false, 123));
    assert!(app.chats[0].lines.is_empty());
}

#[test]
fn contact_lookup_only_requests_status() {
    let mut s = Session {
        me: "local".into(),
        ..Default::default()
    };
    let (tx, rx) = mpsc::channel();
    for (query, key, registered) in [
        ("alex.42", "username", true),
        ("+995555123456", "recipient", false),
    ] {
        let mut buf = Vec::new();
        s.send(Out::Lookup(query.into()), &mut buf).unwrap();
        let r: Value = serde_json::from_slice(&buf).unwrap();
        assert_eq!(r["method"], "getUserStatus");
        assert_eq!(r["params"][key], json!([query]));
        buf.clear();
        s.event(
            json!({"id":r["id"],"result":[{"uuid":"peer","isRegistered":registered}]}),
            &tx,
            &mut buf,
        )
        .unwrap();
        assert!(buf.is_empty());
        let event = rx.try_recv().unwrap();
        if registered {
            assert!(matches!(event,Event::Found(id,name) if id=="peer"&&name==query))
        } else {
            assert!(matches!(event, Event::Missing))
        }
    }
}
