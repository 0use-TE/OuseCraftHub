use crate::*;
use regex::Regex;
use std::{
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    sync::{LazyLock, Mutex, OnceLock},
    thread,
};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static WRITER: Mutex<()> = Mutex::new(());
static LONG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)[a-z0-9_+/=-]{32,}|[\w.+-]+@[\w.-]+\.[a-z]{2,}").unwrap());
static PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)(?:\b[a-z]:[\\/]|\\\\)[^\r\n"]+"#).unwrap());
static SENSITIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)password|passwd|token|bearer|authorization|sessionid|username|setting user|clientid|secret|cookie|credentials|--uuid|launcher running: args|picked up .*options|\[chat\]|https?://.*\?").unwrap()
});
fn root() -> &'static PathBuf {
    ROOT.get_or_init(|| {
        let temp = std::env::temp_dir().join("OuseCraft").join("logs");
        let dir = std::env::var_os("LOCALAPPDATA")
            .map(|x| PathBuf::from(x).join("OuseCraft/logs"))
            .unwrap_or_else(|| temp.clone());
        if fs::create_dir_all(&dir).is_ok()
            && fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join("launcher.log"))
                .is_ok()
        {
            dir
        } else {
            let _ = fs::create_dir_all(&temp);
            temp
        }
    })
}
fn sanitize(text: &str) -> String {
    if SENSITIVE.is_match(text) {
        return "[已隐藏敏感内容]".to_string();
    }
    let clean = PATH.replace_all(text, "<path>");
    LONG.replace_all(&clean, "<redacted>")
        .chars()
        .filter(|c| !c.is_control())
        .take(650)
        .collect()
}
fn stamp() -> String {
    OffsetDateTime::now_utc()
        .format(&Rfc3339)
        .unwrap_or_default()
}
fn write(file: &str, msg: &str) {
    let Ok(_guard) = WRITER.lock() else { return };
    let path = root().join(file);
    if path.metadata().is_ok_and(|m| m.len() > 1024 * 1024) {
        let _ = fs::rename(&path, path.with_extension("previous.log"));
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{} {}", stamp(), sanitize(msg));
    }
}
pub fn log(msg: &str) {
    write("launcher.log", msg)
}
pub fn startup() {
    std::panic::set_hook(Box::new(|p| {
        let line = p
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        log(&format!("panic {line}"));
    }));
    log(&format!(
        "OuseCraft {} Windows {} startup pid={}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::ARCH,
        std::process::id()
    ));
    log(&format!(
        "WebView2 {} | tar.exe={}",
        tauri::webview_version().unwrap_or_else(|_| "unavailable".into()),
        PathBuf::from(std::env::var_os("SYSTEMROOT").unwrap_or_default())
            .join("System32/tar.exe")
            .exists()
    ));
}
pub fn fatal(e: &str) {
    log(&format!("启动器初始化失败 {e}"));
    rfd::MessageDialog::new()
        .set_title("OuseCraft")
        .set_level(rfd::MessageLevel::Error)
        .set_description(format!(
            "启动失败，请检查 WebView2 运行时。\n日志目录：{}",
            root().display()
        ))
        .show();
}
pub fn launch_start() {
    let _guard = WRITER.lock().ok();
    let path = root().join("game-launch.log");
    if path.is_file() {
        let _ = fs::rename(&path, path.with_extension("previous.log"));
    }
    drop(_guard);
    write(
        "game-launch.log",
        &format!(
            "OuseCraft {} | Minecraft 1.21.1 | NeoForge 21.1.268",
            env!("CARGO_PKG_VERSION")
        ),
    );
    log("启动游戏：开始认证");
}
pub fn game(msg: &str) {
    write("game-launch.log", msg);
    log(msg)
}
fn hint(text: &str) -> Option<&'static str> {
    let s = text.to_ascii_lowercase();
    if [
        "could not reserve enough space",
        "outofmemoryerror",
        "insufficient memory",
        "paging file",
        "os::commit_memory",
        "native memory allocation",
        "error=1455",
        "errno=1455",
    ]
    .iter()
    .any(|p| s.contains(p))
    {
        Some("内存分配失败，请关闭其他程序或调整最大内存")
    } else if [
        "glfw error",
        "failed to create window",
        "failed to create context",
        "wgl:",
        "opengl is not supported",
        "driver does not appear to support",
    ]
    .iter()
    .any(|p| s.contains(p))
    {
        Some("图形初始化失败，请检查显卡驱动与 OpenGL 支持")
    } else if s.contains("java.lang.module.findexception")
        || s.contains("could not find or load main class")
        || s.contains("zip header not found")
        || s.contains("error opening zip file")
    {
        Some("游戏库加载失败，请重新检查安装文件")
    } else if s.contains("missing or unsupported mandatory") || s.contains("modloadingexception") {
        Some("模组或依赖加载失败")
    } else if s.contains("accessdeniedexception") || s.contains("access is denied") {
        Some("文件访问被拒绝，请检查目录权限")
    } else if s.contains("failed to fetch metadata") || s.contains("failed to get metadata") {
        Some(if s.contains("timed out") {
            "Java 连接皮肤站超时"
        } else {
            "无法读取皮肤站认证信息"
        })
    } else {
        None
    }
}
pub fn capture(
    reader: impl Read + Send + 'static,
    channel: &'static str,
    mask: [String; 3],
) -> thread::JoinHandle<Option<&'static str>> {
    thread::spawn(move || {
        let mut cause = None;
        let mut rd = BufReader::new(reader);
        let mut buf = Vec::new();
        let mut lines = 0;
        loop {
            buf.clear();
            if !matches!(rd.by_ref().take(32768).read_until(b'\n', &mut buf), Ok(1..)) {
                break;
            }
            if buf.len() >= 32768 {
                while buf.last() != Some(&b'\n') {
                    buf.clear();
                    if !matches!(rd.by_ref().take(32768).read_until(b'\n', &mut buf), Ok(1..)) {
                        break;
                    }
                }
                continue;
            }
            let mut line = String::from_utf8_lossy(&buf).into_owned();
            if SENSITIVE.is_match(&line) {
                continue;
            }
            for v in &mask {
                if !v.is_empty() {
                    line = line.replace(v, "<private>");
                }
            }
            let reason = hint(&line);
            if reason.is_some() {
                cause = reason
            }
            let important = reason.is_some()
                || [
                    "ERROR",
                    "FATAL",
                    "Exception",
                    "Error:",
                    "Caused by:",
                    "GL info:",
                    "GL version",
                    "failed",
                    "crash",
                    "JVM identified",
                    "OS Windows",
                    "Could not",
                    "Invalid ",
                    "Unsupported",
                    "Unrecognized",
                    "VM initialization",
                ]
                .iter()
                .any(|x| line.contains(x));
            if important || (channel == "stderr" && lines < 60) || (lines < 12) {
                write("game-launch.log", &format!("{channel} {}", line.trim()))
            }
            lines += 1;
        }
        cause
    })
}
fn tail(file: &Path) -> String {
    let Ok(mut f) = fs::File::open(file) else {
        return String::new();
    };
    let size = f.metadata().map_or(0, |m| m.len());
    let _ = f.seek(SeekFrom::Start(size.saturating_sub(98304)));
    let mut bytes = Vec::new();
    let _ = f.take(98304).read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes)
        .lines()
        .map(sanitize)
        .collect::<Vec<_>>()
        .join("\r\n")
}
fn report() -> String {
    let mut data = format!(
        "OuseCraft {} | {} | Windows x64\r\n",
        env!("CARGO_PKG_VERSION"),
        stamp()
    );
    for file in ["launcher.log", "game-launch.log"] {
        data.push_str(&format!(
            "\r\n--- {file} ---\r\n{}\r\n",
            tail(&root().join(file))
        ));
    }
    if let Ok(path) = home() {
        for file in [
            "runtime/bin/java.exe",
            "agent.jar",
            "launch.json",
            "logs/latest.log",
        ] {
            data.push_str(&format!("{file} present={}\r\n", path.join(file).is_file()));
        }
    }
    data
}
#[tauri::command]
pub fn diagnostic_view() -> Value {
    let text = report();
    let start = text.lines().count().saturating_sub(120);
    json!({"text":text.lines().skip(start).collect::<Vec<_>>().join("\n"),"folder":root(),"version":env!("CARGO_PKG_VERSION")})
}
#[tauri::command]
pub fn open_logs() -> Result<(), String> {
    Command::new("explorer.exe")
        .arg(root())
        .spawn()
        .map_err(err)?;
    Ok(())
}
#[tauri::command]
pub async fn export_logs(window: tauri::WebviewWindow) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = rfd::FileDialog::new()
            .set_parent(&window)
            .set_title("保存诊断报告")
            .set_file_name("OuseCraft-diagnostic.txt")
            .add_filter("文本", &["txt"])
            .save_file()
        else {
            return Ok(false);
        };
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
        {
            return Err("请选择 .txt 文件".into());
        }
        fs::write(path, format!("\u{feff}{}", report())).map_err(err)?;
        Ok(true)
    })
    .await
    .map_err(err)?
}
#[tauri::command]
pub fn frontend_error(stage: String) {
    if matches!(
        stage.as_str(),
        "UI" | "prepare" | "settings" | "install" | "play" | "boot"
    ) {
        log(&format!("前端错误 {stage}"));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters() {
        for s in [
            "--accessToken pretend",
            "Setting user: pretend",
            "Cookie: pretend",
            "123456789abcdef0123456789abcdef0123456789",
            "x@y.com",
            r"C:\Users\pretend\x",
        ] {
            let t = sanitize(s);
            assert!(!t.contains("pretend") && !t.contains("@") && !t.contains("123456789"))
        }
        assert!(hint("Could not reserve enough space for object heap").is_some());
        assert!(hint("GLFW error 65542").is_some());
    }
}
#[cfg(test)]
#[test]
fn before_minecraft_log() {
    let temp = tempfile::tempdir().unwrap();
    ROOT.set(temp.path().to_owned()).unwrap();
    launch_start();
    let mut cmd = Command::new(
        std::env::current_dir()
            .unwrap()
            .join("work/test/runtime/bin/java.exe"),
    );
    let mut child = cmd
        .current_dir(temp.path())
        .arg("-XmxBadValue")
        .creation_flags(HIDDEN)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let t = capture(
        child.stderr.take().unwrap(),
        "stderr",
        ["test-name".into(), "test-id".into(), "private-code".into()],
    );
    assert!(!child.wait().unwrap().success());
    t.join().unwrap();
    let fake = "ERROR test-name private-code test-id\n--accessToken other\n".as_bytes();
    capture(
        fake,
        "stdout",
        ["test-name".into(), "test-id".into(), "private-code".into()],
    )
    .join()
    .unwrap();
    let data = report();
    assert!(!temp.path().join("logs/latest.log").exists());
    assert!(
        data.contains("BadValue")
            && !data.contains("private-code")
            && !data.contains("test-name")
            && !data.contains("other"),
        "{data}"
    );
}
