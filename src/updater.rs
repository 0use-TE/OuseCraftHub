use crate::*;
use diagnostics::log;
use ring::signature;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
const SITE: &str = "https://0usecraft.cn:18446";
const PUBLIC: &[u8; 32] = include_bytes!("../update.pub");
const LIMIT: u64 = 70 * 1024 * 1024;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    version: String,
    size: u64,
    sha256: String,
    signature: String,
}
impl Release {
    fn check(&self, key: &[u8]) -> Result<Version, String> {
        let bad = "更新签名无效";
        if self.size == 0
            || self.size > LIMIT
            || self.sha256.len() != 64
            || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            || self.signature.len() != 128
            || !self.signature.is_ascii()
        {
            return Err(bad.into());
        }
        let msg = format!(
            "OuseCraft-win64\n{}\n{}\n{}",
            self.version, self.size, self.sha256
        );
        let sig = (0..128)
            .step_by(2)
            .map(|i| u8::from_str_radix(&self.signature[i..i + 2], 16))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| bad)?;
        signature::UnparsedPublicKey::new(&signature::ED25519, key)
            .verify(msg.as_bytes(), &sig)
            .map_err(|_| bad)?;
        Version::parse(&self.version).map_err(err)
    }
    fn matches(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.size
            && bytes.starts_with(b"MZ")
            && format!("{:x}", Sha256::digest(bytes)) == self.sha256
    }
}
fn receive(
    mut r: reqwest::blocking::Response,
    limit: u64,
    progress: Option<&Channel<Value>>,
) -> Result<Vec<u8>, String> {
    if r.status() != 200 {
        return Err(format!("更新站 HTTP {}", r.status().as_u16()));
    }
    let mut data = Vec::new();
    let mut buf = [0u8; 65536];
    let mut last = 0;
    while data.len() as u64 <= limit {
        let n = r.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        if let Some(ch) = progress {
            let p = (data.len() as u64 * 100 / limit.max(1)).min(100);
            if p > last {
                last = p;
                let _ = ch.send(json!(format!("更新 {p}%")));
            }
        }
    }
    if data.len() as u64 > limit {
        return Err("更新包大小异常".into());
    }
    Ok(data)
}
fn replace(path: &Path, bytes: &[u8], rel: &Release) -> Result<PathBuf, String> {
    if !rel.matches(bytes) {
        return Err("更新文件校验失败".into());
    }
    let parent = path.parent().ok_or("未找到启动器目录")?;
    let mut stage = tempfile::Builder::new()
        .prefix(".ousecraft-")
        .suffix(".tmp")
        .tempfile_in(parent)
        .map_err(err)?;
    stage.write_all(bytes).map_err(err)?;
    stage.as_file().sync_all().map_err(err)?;
    let stage = stage.into_temp_path();
    if !rel.matches(&fs::read(&stage).map_err(err)?) {
        return Err("更新写入校验失败".into());
    }
    let backup = path.with_extension("exe.ousecraft-backup");
    if backup.is_symlink() || backup.is_dir() {
        return Err("请检查更新备份路径".into());
    }
    fs::rename(path, &backup).map_err(|e| format!("无法备份旧版，{e}"))?;
    if let Err(e) = stage.persist_noclobber(path) {
        fs::rename(&backup, path).map_err(|_| "还原失败，请用旁边的 .ousecraft-backup 文件恢复")?;
        return Err(format!("更新失败，已恢复旧版。{e}"));
    }
    Ok(backup)
}
fn run(progress: Channel<Value>) -> Result<bool, String> {
    let client = install::http(false)?;
    let data = client
        .get(format!("{SITE}/latest.json"))
        .header("Cache-Control", "no-cache")
        .timeout(Duration::from_secs(5))
        .send()
        .map_err(|e| format!("检查更新失败，{e}"))?;
    let rel: Release =
        serde_json::from_slice(&receive(data, 4096, None)?).map_err(|_| "更新清单格式错误")?;
    let v = rel.check(PUBLIC)?;
    let current = Version::parse(env!("CARGO_PKG_VERSION")).map_err(err)?;
    if v <= current {
        log("已验证更新清单，当前版本无需更新");
        return Ok(false);
    }
    log(&format!("下载签名更新 {v}"));
    let _ = progress.send(json!(format!("更新 v{v}")));
    let response = client
        .get(format!("{SITE}/OuseCraft.exe?v={v}"))
        .timeout(Duration::from_secs(90))
        .send()
        .map_err(err)?;
    let bytes = receive(response, rel.size, Some(&progress))?;
    let exe = std::env::current_exe().map_err(err)?;
    let backup = replace(&exe, &bytes, &rel)?;
    // The child waits for the original single-instance lock to be released.
    if let Err(e) = Command::new(&exe)
        .arg("--after-update")
        .arg(std::process::id().to_string())
        .spawn()
    {
        fs::rename(backup, &exe).map_err(|_| "启动更新失败，请恢复备份")?;
        return Err(format!("无法运行新版，已还原。{e}"));
    }
    log(&format!("启动器已更新至 {v}"));
    Ok(true)
}
pub fn wait_for_old() {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--after-update")) {
        return;
    }
    let Some(pid) = args
        .next()
        .and_then(|x| x.to_string_lossy().parse::<u32>().ok())
    else {
        return;
    };
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    };
    // Only wait for termination. No write or control rights are requested.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !process.is_null() {
            WaitForSingleObject(process, 10000);
            CloseHandle(process);
        }
    }
}
#[tauri::command]
pub async fn check_update(app: tauri::AppHandle, progress: Channel<Value>) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = Lock::acquire()?;
        match run(progress) {
            Ok(true) => {
                app.exit(0);
                Ok(true)
            }
            Ok(false) => Ok(false),
            Err(e) => {
                log(&format!("更新未完成：{e}"));
                Err(e)
            }
        }
    })
    .await
    .map_err(err)?
}
#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    #[test]
    fn rejects_tampering() {
        let signer = Ed25519KeyPair::from_seed_unchecked(&[42; 32]).unwrap();
        let bytes = b"MZtest";
        let sha256 = format!("{:x}", Sha256::digest(bytes));
        let sig = signer.sign(format!("OuseCraft-win64\n0.5.0\n6\n{sha256}").as_bytes());
        let mut r = Release {
            version: "0.5.0".into(),
            size: 6,
            sha256,
            signature: sig.as_ref().iter().map(|b| format!("{b:02x}")).collect(),
        };
        assert!(r.check(PUBLIC).is_err());
        assert!(r.check(signer.public_key().as_ref()).is_ok());
        assert!(r.matches(bytes));
        assert!(!r.matches(b"MZfail"));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.exe");
        fs::write(&path, "original").unwrap();
        assert!(replace(&path, b"MZfail", &r).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"original");
        let backup = replace(&path, bytes, &r).unwrap();
        assert_eq!(fs::read(backup).unwrap(), b"original");
        assert_eq!(fs::read(path).unwrap(), bytes);
        r.version = "9.0.0".into();
        assert!(r.check(signer.public_key().as_ref()).is_err());
    }
}
