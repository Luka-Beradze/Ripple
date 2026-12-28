use crate::setup::R;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
fn crypt(input: &mut [u8], protect: bool) -> R<Vec<u8>> {
    let blob = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_mut_ptr(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &blob,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &blob,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err("Windows protection failed");
        }
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(data)
    }
}
fn path(me: &str) -> R<PathBuf> {
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Profile missing")?)
        .join("RippleLogin");
    Ok(base.join(format!("names-{:x}.bin", Sha256::digest(me.as_bytes()))))
}
pub type Names = HashMap<String, String>;
pub fn load(me: &str) -> R<Names> {
    let p = path(me)?;
    if !p.exists() {
        return Ok(Names::new());
    }
    let mut b = fs::read(p).map_err(|_| "Cannot open nicknames")?;
    serde_json::from_slice(&crypt(&mut b, false)?).map_err(|_| "Invalid nicknames file")
}
pub fn save(me: &str, names: &Names) -> R<()> {
    let p = path(me)?;
    let tmp = p.with_extension("tmp");
    let mut bytes = serde_json::to_vec(names).map_err(|_| "Cannot save nickname")?;
    fs::write(&tmp, crypt(&mut bytes, true)?)
        .and_then(|_| fs::rename(tmp, p))
        .map_err(|_| "Cannot save nickname")
}
#[test]
fn protected_alias_round_trip() {
    let mut clear = "ლუკა".as_bytes().to_vec();
    let mut sealed = crypt(&mut clear, true).unwrap();
    assert_ne!(clear, sealed);
    assert_eq!(crypt(&mut sealed, false).unwrap(), clear);
}
