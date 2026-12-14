use crate::{err, settings};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    os::windows::ffi::OsStrExt,
    path::{Component, Path, PathBuf, Prefix},
    sync::RwLock,
};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

static CURRENT: RwLock<Option<PathBuf>> = RwLock::new(None);
const MARK: &str = ".ousecraft";
const COMPLETE: &str = "OuseCraft 1.21.1";
const WORKING: &str = "OuseCraft installing 1.21.1";
pub fn home() -> Result<PathBuf, String> {
    CURRENT
        .read()
        .map_err(err)?
        .clone()
        .ok_or_else(|| "请先选择安装位置".into())
}
pub fn legacy() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("OuseCraft/1.21.1");
    dir.join("launch.json").is_file().then_some(dir)
}
fn beside() -> Result<PathBuf, String> {
    Ok(std::env::current_exe()
        .map_err(err)?
        .parent()
        .ok_or("无法定位启动器")?
        .to_owned())
}
fn marker(dir: &Path) -> String {
    fs::read_to_string(dir.join(".minecraft").join(MARK)).unwrap_or_default()
}
fn folder(text: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(text.trim());
    if !p.is_absolute()
        || !matches!(p.components().next(),Some(Component::Prefix(prefix)) if matches!(prefix.kind(),Prefix::Disk(_)))
        || p.components().any(|c| matches!(c, Component::ParentDir))
        || text.contains([';', '\n', '\r', '\0', '"', '*', '?', '<', '>', '|'])
        || text.trim().chars().skip(2).any(|ch| ch == ':')
    {
        return Err("请指定本地磁盘上的完整目录，如 D:\\Games\\OuseCraft".into());
    }
    let path: PathBuf = p.components().collect();
    if path
        .file_name()
        .is_some_and(|s| s.eq_ignore_ascii_case(".minecraft"))
    {
        return Err("请选择 .minecraft 的上一级目录".into());
    }
    if path.as_os_str().encode_wide().count() > 88 {
        return Err("路径过长，请选择更短的安装目录".into());
    }
    Ok(path)
}
fn space(dir: &Path) -> Option<u64> {
    let existing = dir.ancestors().find(|p| p.is_dir())?;
    let wide = existing
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let mut bytes = 0;
    // The input is nul-terminated and bytes remains writable for the duration of the call.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut bytes,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(bytes)
}
fn inspect(base: &Path) -> Result<(), String> {
    let game = base.join(".minecraft");
    if base.is_file() {
        return Err("请选择文件夹".into());
    }
    if game.is_symlink() {
        return Err("请使用独立游戏目录".into());
    }
    let tag = marker(base);
    if tag != COMPLETE && tag != WORKING {
        if game.exists() && (!game.is_dir() || fs::read_dir(&game).map_err(err)?.next().is_some()) {
            return Err("已有其他 .minecraft，请选择独立文件夹".into());
        }
        if base.join("settings.json").exists() {
            return Err("已有其他 settings.json，请选择独立文件夹".into());
        }
    }
    Ok(())
}
#[tauri::command]
pub fn location(saved: Option<String>) -> Result<Value, String> {
    let exe = beside()?;
    let mut base = exe.clone();
    if marker(&exe).is_empty() {
        if let Some(p) = saved
            .and_then(|s| folder(&s).ok())
            .filter(|p| matches!(marker(p).as_str(), COMPLETE | WORKING))
        {
            base = p
        }
    }
    let installed = marker(&base) == COMPLETE;
    Ok(json!({"base":base,"beside":exe,"installed":installed,"legacy":legacy().is_some()}))
}
#[tauri::command]
pub fn capacity(path: String) -> Result<Option<u64>, String> {
    let base = folder(&path)?;
    inspect(&base)?;
    Ok(space(&base))
}
#[tauri::command]
pub async fn browse(window: tauri::WebviewWindow, path: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new()
            .set_title("选择 OuseCraft 安装目录")
            .set_parent(&window);
        if let Ok(dir) = folder(&path) {
            if dir.is_dir() {
                dialog = dialog.set_directory(dir);
            }
        }
        dialog.pick_folder().map(|p| p.display().to_string())
    })
    .await
    .map_err(err)
}
fn put_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(err)?;
    f.write_all(bytes).map_err(err)
}
pub fn begin(text: &str) -> Result<PathBuf, String> {
    let base = folder(text)?;
    inspect(&base)?;
    let game = base.join(".minecraft");
    let fresh = marker(&base) != COMPLETE && marker(&base) != WORKING;
    if fresh && space(&base).is_some_and(|s| s < 1_600_000_000) {
        return Err("剩余空间不足，请至少留出 1.6 GB".into());
    }
    let src = std::env::current_exe().map_err(err)?;
    let dest = base.join("OuseCraft.exe");
    let same = beside()?.canonicalize().map_err(err)?
        == base.canonicalize().unwrap_or_else(|_| base.clone());
    if !same && dest.exists() && (fresh || dest.is_symlink()) {
        return Err("目标目录已有其他 OuseCraft.exe，请换一个目录".into());
    }
    fs::create_dir_all(&game).map_err(|e| format!("无法创建游戏目录，{e}"))?;
    let probe = game.join(format!(".write-{}", std::process::id()));
    put_new(&probe, b"").map_err(|_| "目录不可写，请更换位置")?;
    fs::remove_file(probe).map_err(err)?;
    if fresh {
        put_new(&game.join(MARK), WORKING.as_bytes())?;
    }
    if !same {
        let data = fs::read(&src).map_err(err)?;
        if !dest.exists() {
            put_new(&dest, &data)?;
        } else if fs::read(&dest).map_err(err)? != data {
            // Older portable copies are never overwritten during environment checks.
            // Use the current signed release for this session, keeping any unrelated file intact.
            if !fresh && marker(&base) == COMPLETE {
                crate::diagnostics::log("检测到安装目录中的其他启动器版本，保留原文件");
            } else {
                return Err("目录中已有其他版本，请先用新版替换原启动器".into());
            }
        }
    }
    let prefs = base.join("settings.json");
    if !prefs.exists() {
        let old = legacy()
            .and_then(|p| fs::read(p.with_file_name("settings.json")).ok())
            .and_then(|data| settings::decode(&data).ok())
            .and_then(|s| s.check().ok())
            .unwrap_or_default();
        put_new(&prefs, &serde_json::to_vec_pretty(&old).map_err(err)?)?;
    }
    Ok(game)
}
pub fn finish(game: PathBuf) -> Result<(), String> {
    if fs::read_to_string(game.join(MARK)).map_err(err)? == WORKING {
        fs::write(game.join(MARK), COMPLETE).map_err(err)?;
    }
    *CURRENT.write().map_err(err)? = Some(game);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths() {
        for bad in [
            "",
            r"C:rel",
            r"..\bad",
            r"C:\Mods;test",
            r"D:\.minecraft",
            r"D:\Game\..\foo",
            r"\\host\games",
        ] {
            assert!(folder(bad).is_err(), "{bad}");
        }
        assert!(folder(r"D:\游戏\Ouse Craft").is_ok());
    }
    #[test]
    fn protect_other_games() {
        let base = std::env::current_dir()
            .unwrap()
            .join("work")
            .join(format!("guard-{}", std::process::id()));
        fs::create_dir_all(base.join(".minecraft")).unwrap();
        let file = base.join(".minecraft/options.txt");
        put_new(&file, b"existing").unwrap();
        assert!(inspect(&base).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"existing");
        fs::remove_file(file).unwrap();
        fs::remove_dir(base.join(".minecraft")).unwrap();
        fs::remove_dir(base).unwrap();
    }
}
