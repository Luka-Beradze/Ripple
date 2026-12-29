use std::{env, fs, path::PathBuf, process::Command};

// Render the Ripple mark at each Windows icon size. DIB rows are bottom-up BGRA.
fn icon(size: u32) -> Vec<u8> {
    let mut data = Vec::new();
    let stride = size.div_ceil(32) * 4;
    for n in [
        40,
        size,
        size * 2,
        0x00200001,
        0,
        size * size * 4,
        0,
        0,
        0,
        0,
    ] {
        data.extend(n.to_le_bytes());
    }
    let mut mask = vec![0u8; (stride * size) as usize];
    for row in 0..size {
        for col in 0..size {
            let mut sum = [0u32; 3];
            let mut count = 0;
            for i in 0..64 {
                let x = (col as f64 + ((i % 8) as f64 + 0.5) / 8.) / size as f64 - 0.5;
                let y = 0.5 - (row as f64 + ((i / 8) as f64 + 0.5) / 8.) / size as f64;
                if (x.abs() - 0.235).max(0.).hypot((y.abs() - 0.235).max(0.)) > 0.24 {
                    continue;
                }
                let r = x.hypot(y);
                let t = (x + y + 1.) * 0.5;
                let rgb = if r < 0.082 {
                    [111, 255, 226]
                } else if (r - 0.18).abs() < 0.031
                    || ((r - 0.303).abs() < 0.03 && (x + y * 0.5).abs() > 0.075)
                {
                    [250, 255, 255]
                } else {
                    [
                        (34. + 40. * t) as u32,
                        (157. - 93. * t) as u32,
                        (235. + 12. * t) as u32,
                    ]
                };
                for k in 0..3 {
                    sum[k] += rgb[k]
                }
                count += 1;
            }
            if count == 0 {
                mask[(row * stride + col / 8) as usize] |= 128 >> (col % 8);
            }
            for c in sum.into_iter().rev() {
                data.push((c / count.max(1)) as u8);
            }
            data.push(((count * 255 + 32) / 64) as u8);
        }
    }
    data.extend(mask);
    data
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut body = vec![];
    for size in sizes {
        let img = icon(size);
        ico.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((img.len() as u32).to_le_bytes());
        ico.extend(((6 + 16 * sizes.len() + body.len()) as u32).to_le_bytes());
        body.extend(img);
    }
    ico.extend(body);
    fs::write(dir.join("ripple.ico"), ico).unwrap();
    fs::write(dir.join("ripple.rc"), "101 ICON \"ripple.ico\"\r\n").unwrap();
    let kits = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Windows Kits/10/bin");
    let rc = fs::read_dir(kits)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .unwrap_or_else(|| "rc.exe".into());
    assert!(
        Command::new(rc)
            .current_dir(&dir)
            .args(["/nologo", "ripple.rc"])
            .status()
            .expect("Install the Windows SDK resource compiler")
            .success()
    );
    println!("cargo:rustc-link-arg={}", dir.join("ripple.res").display());
}
