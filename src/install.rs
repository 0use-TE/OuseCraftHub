use crate::*;
use reqwest::blocking::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::time::Duration;
const BASE: &str = "https://0usecraft.cn:18446/packages/";
const PIN: &str = include_str!("../manifest.sha256");
#[derive(Deserialize)]
struct Pack {
    url: String,
    sha: String,
    size: u64,
    files: Vec<(String, u64, String)>,
}
pub fn http(lan: bool) -> Result<Client, String> {
    let mut b = Client::builder()
        .user_agent(concat!("OuseCraft/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(480));
    if lan {
        b = b.resolve("0usecraft.cn", "192.168.1.80:0".parse().unwrap());
    }
    b.build().map_err(err)
}
fn hash(p: &Path) -> Result<String, String> {
    let mut f = fs::File::open(p).map_err(err)?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h).map_err(err)?;
    Ok(format!("{:x}", h.finalize()))
}
fn valid(root: &Path, p: &Pack) -> bool {
    p.files.iter().all(|(name, size, sha)| {
        let f = root.join(name);
        f.metadata().is_ok_and(|m| m.len() == *size) && hash(&f).is_ok_and(|x| x == *sha)
    })
}
fn manifest() -> Result<(Client, Vec<Pack>), String> {
    for lan in [false, true] {
        let client = http(lan)?;
        let Ok(res) = client
            .get(format!("{BASE}manifest.json"))
            .timeout(Duration::from_secs(12))
            .send()
            .and_then(|r| r.error_for_status())
        else {
            continue;
        };
        let bytes = res.bytes().map_err(err)?;
        if format!("{:x}", Sha256::digest(&bytes)) != PIN.trim() {
            return Err("资源清单与版本不匹配，请从下载站更新启动器。".into());
        }
        return Ok((client, serde_json::from_slice(&bytes).map_err(err)?));
    }
    Err("无法连接下载站 0usecraft.cn:18446，请检查网络、端口映射或证书。".into())
}
fn download(c: &Client, p: &Pack, file: &Path, report: &impl Fn(u64)) -> Result<(), String> {
    for _ in 0..3 {
        let mut offset = file.metadata().map(|m| m.len()).unwrap_or(0);
        if offset >= p.size {
            offset = 0
        }
        let mut req = c.get(format!("{BASE}{}", p.url));
        if offset > 0 {
            req = req.header("Range", format!("bytes={offset}-"))
        }
        let mut r = match req.send().and_then(|r| r.error_for_status()) {
            Ok(r) => r,
            Err(e) => {
                diagnostics::log(&format!("资源 {} 请求失败 {e}", p.url));
                continue;
            }
        };
        if r.status() != 206 {
            offset = 0
        }
        let mut out = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(offset > 0)
            .truncate(offset == 0)
            .open(file)
            .map_err(err)?;
        let mut buf = vec![0; 262144];
        let mut last = 0;
        while let Ok(n) = r.read(&mut buf) {
            if n == 0 {
                break;
            }
            offset += n as u64;
            if offset > p.size {
                return Err("下载长度异常".into());
            }
            out.write_all(&buf[..n]).map_err(err)?;
            if offset - last > 524288 {
                report(offset);
                last = offset
            }
        }
        drop(out);
        if offset == p.size && hash(file)? == p.sha {
            return Ok(());
        }
    }
    Err(format!("下载或校验失败：{}，请重试", p.url))
}
pub fn setup(root: &Path, report: impl Fn(&str, u64, u64)) -> Result<(), String> {
    fs::create_dir_all(root).map_err(err)?;
    report("正在检查下载站", 0, 0);
    let (c, packs) = manifest()?;
    let total = packs.iter().map(|p| p.size).sum::<u64>();
    let mut done = 0;
    let legacy = location::legacy();
    for p in packs {
        let label = match p.url.split('-').next().unwrap() {
            "java" => "Java 21",
            "game" => "Minecraft 与 NeoForge",
            "mods" => "AutoModpack 与认证组件",
            _ => "声音与游戏资源",
        };
        report(&format!("检查 {label}"), done, total);
        if !valid(root, &p) {
            let stage = root.join("unpack").join(&p.sha[..8]);
            fs::create_dir_all(&stage).map_err(err)?;
            let reusable = legacy.as_ref().filter(|src| valid(src, &p));
            if let Some(source) = reusable {
                report(&format!("复用 {label}"), done, total);
                for (rel, _, _) in &p.files {
                    let dest = stage.join(rel);
                    fs::create_dir_all(dest.parent().unwrap()).map_err(err)?;
                    fs::copy(source.join(rel), dest).map_err(err)?;
                }
                if !valid(&stage, &p) {
                    return Err("旧版文件复制校验失败，请重试".into());
                }
            } else {
                let file = root.join(format!("{}.part", p.url));
                download(&c, &p, &file, &|n| {
                    report(&format!("下载 {label}"), done + n, total)
                })?;
                report(&format!("安装 {label}"), done + p.size, total);
                let tar =
                    PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows 系统路径异常")?)
                        .join("System32/tar.exe");
                if !tar.is_file() {
                    return Err("Windows 缺少 tar.exe，无法解压游戏资源".into());
                }
                let result = Command::new(tar)
                    .creation_flags(HIDDEN)
                    .arg("-xf")
                    .arg(&file)
                    .arg("-C")
                    .arg(&stage)
                    .output()
                    .map_err(err)?;
                if !result.status.success() || !valid(&stage, &p) {
                    return Err(format!("{label} 解压校验失败，请检查磁盘空间"));
                }
                fs::remove_file(file).map_err(err)?;
            }
            for (rel, _, _) in &p.files {
                let to = root.join(rel);
                fs::create_dir_all(to.parent().unwrap()).map_err(err)?;
                fs::rename(stage.join(rel), &to)
                    .map_err(|e| format!("无法安装 {rel}，请关闭游戏后重试。{e}"))?;
            }
        }
        done += p.size;
    }
    report("检查 Java 运行环境", total, total);
    let result = Command::new(root.join("runtime/bin/java.exe"))
        .creation_flags(HIDDEN)
        .arg("-version")
        .output()
        .map_err(err)?;
    if !result.status.success()
        || !String::from_utf8_lossy(&result.stderr).contains("version \"21.")
    {
        diagnostics::log(&format!(
            "Java 21 检查失败 {} {}",
            result.status,
            String::from_utf8_lossy(&result.stderr)
        ));
        return Err("Java 21 运行检查失败".into());
    }
    Ok(())
}
