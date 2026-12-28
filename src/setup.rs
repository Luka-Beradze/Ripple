use super::Event;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::Sender,
};
pub type R<T> = Result<T, &'static str>;
const HIDDEN: u32 = 0x08000000;

pub(crate) fn tool(name: &str) -> Command {
    let mut cmd = Command::new(
        PathBuf::from(env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
            .join("System32")
            .join(name),
    );
    cmd.creation_flags(HIDDEN);
    cmd
}
fn curl() -> Command {
    let mut c = tool("curl.exe");
    c.args([
        "-q",
        "--fail",
        "--silent",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--retry",
        "2",
        "--connect-timeout",
        "15",
        "--max-time",
        "300",
        "-A",
        "Ripple-Login/0.3",
    ]);
    c
}
fn asset(release: &Value, jre: bool) -> R<(&str, &str)> {
    let repo = if jre {
        "adoptium/temurin25-binaries"
    } else {
        "AsamK/signal-cli"
    };
    let a = release["assets"]
        .as_array()
        .and_then(|items| {
            items.iter().find(|a| {
                let n = a["name"].as_str().unwrap_or("");
                if jre {
                    n.starts_with("OpenJDK25U-jre_x64_windows_hotspot_") && n.ends_with(".zip")
                } else {
                    n == "signal-cli-0.14.11.tar.gz"
                }
            })
        })
        .ok_or("Required Windows release not found on GitHub.")?;
    let url = a["browser_download_url"]
        .as_str()
        .filter(|u| u.starts_with(&format!("https://github.com/{repo}/releases/download/")))
        .ok_or("Unexpected download location.")?;
    let hash = a["digest"]
        .as_str()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("Missing GitHub checksum. Download stopped.")?;
    Ok((url, hash))
}
fn verify(path: &Path, expected: &str) -> R<()> {
    let mut file = fs::File::open(path).map_err(|_| "Could not read package.")?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 32768];
    loop {
        let n = file
            .read(&mut buffer)
            .map_err(|_| "Could not read package.")?;
        if n == 0 {
            break;
        }
        digest.update(&buffer[..n]);
    }
    if format!("{:x}", digest.finalize()) != expected {
        return Err("Checksum mismatch. Download stopped.");
    }
    Ok(())
}
fn install(dir: &Path, jre: bool, tx: &Sender<Event>) -> R<PathBuf> {
    let target = dir.join(if jre { "java25" } else { "signal-cli-0.14.11" });
    let check = if jre {
        "bin/java.exe"
    } else {
        "lib/signal-cli-0.14.11.jar"
    };
    if target.join(check).is_file() {
        return Ok(target);
    }
    let (endpoint, msg) = if jre {
        (
            "adoptium/temurin25-binaries/releases/latest",
            "Downloading private Java 25 runtime…",
        )
    } else {
        (
            "AsamK/signal-cli/releases/tags/v0.14.11",
            "Downloading signal-cli 0.14.11…",
        )
    };
    tx.send(Event::Notice(msg.into())).map_err(|_| "Closed")?;
    let data = curl()
        .arg(format!("https://api.github.com/repos/{endpoint}"))
        .output()
        .map_err(|_| "Windows curl is unavailable.")?;
    if !data.status.success() {
        return Err("GitHub unavailable or rate limited. Retry later.");
    }
    let release: Value =
        serde_json::from_slice(&data.stdout).map_err(|_| "Invalid release metadata.")?;
    let (url, hash) = asset(&release, jre)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = dir.join(format!("stage-{stamp}"));
    fs::create_dir(&temp).map_err(|_| "Cannot create setup folder.")?;
    let archive = temp.join("download");
    let unpack = temp.join("unpacked");
    let result = (|| {
        fs::create_dir(&unpack).map_err(|_| "Cannot create setup folder.")?;
        if !curl()
            .arg("-o")
            .arg(&archive)
            .arg(url)
            .status()
            .is_ok_and(|s| s.success())
        {
            return Err("Package download failed. Check your connection.");
        }
        verify(&archive, hash)?;
        if !tool("tar.exe")
            .arg("-xf")
            .arg(&archive)
            .arg("-C")
            .arg(&unpack)
            .status()
            .is_ok_and(|s| s.success())
        {
            return Err("Windows tar could not extract package.");
        }
        let folder = fs::read_dir(&unpack)
            .map_err(|_| "Cannot read unpacked files.")?
            .flatten()
            .map(|d| d.path())
            .find(|p| p.join(check).is_file())
            .ok_or("Unexpected release layout.")?;
        fs::rename(folder, &target).map_err(|_| "Cannot install component. Close other copies.")?;
        Ok(target)
    })();
    let _ = fs::remove_dir_all(&temp);
    result
}
pub fn command(tx: &Sender<Event>) -> R<Command> {
    let root = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("No Windows profile.")?)
        .join("RippleLogin");
    fs::create_dir_all(root.join("account")).map_err(|_| "Cannot create RippleLogin folder.")?;
    let java = install(&root, true, tx)?;
    let cli = install(&root, false, tx)?;
    let mut c = Command::new(java.join("bin/java.exe"));
    c.creation_flags(HIDDEN)
        .current_dir(&root)
        .args([
            "--enable-native-access=ALL-UNNAMED",
            "-Dfile.encoding=UTF-8",
            "-cp",
        ])
        .arg(cli.join("lib/*"))
        .args([
            "org.asamk.signal.Main",
            "--data-dir",
            "account",
            "jsonRpc",
            "--ignore-attachments",
        ]);
    Ok(c)
}
#[test]
fn metadata_validation() {
    let mut release = serde_json::json!({"assets":[{"name":"signal-cli-0.14.11.tar.gz","browser_download_url":"https://github.com/AsamK/signal-cli/releases/download/v0.14.11/signal-cli-0.14.11.tar.gz","digest":format!("sha256:{}","a".repeat(64))}]});
    assert!(asset(&release, false).is_ok());
    release["assets"][0]["digest"] = Value::Null;
    assert!(asset(&release, false).is_err());
}
#[test]
fn windows_runtime_and_checksums() {
    let release = serde_json::json!({"assets":[{"name":"OpenJDK25U-jre_x64_windows_hotspot_25.0.5_2.zip","browser_download_url":"https://github.com/adoptium/temurin25-binaries/releases/download/jdk-25/example.zip","digest":format!("sha256:{}","b".repeat(64))}]});
    assert!(asset(&release, true).is_ok());
    let path = Path::new("Cargo.toml");
    let real = format!("{:x}", Sha256::digest(fs::read(path).unwrap()));
    assert!(verify(path, &real).is_ok());
    assert!(verify(path, &"0".repeat(64)).is_err());
}
