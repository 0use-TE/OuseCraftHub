#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod account;
mod diagnostics;
mod install;
mod location;
mod servers;
mod settings;
mod updater;
use location::home;
use serde_json::{json, Value};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::{ipc::Channel, Manager};
const HIDDEN: u32 = 0x08000000;
const AUTH: &str = "https://0usecraft.cn:18445/api/yggdrasil";

static BUSY: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
struct Lock;
impl Lock {
    fn acquire() -> Result<Self, String> {
        if BUSY.swap(true, Ordering::SeqCst) {
            Err("已有任务正在执行".into())
        } else {
            Ok(Self)
        }
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst)
    }
}
#[tauri::command]
async fn prepare(base: String, progress: Channel<Value>) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = Lock::acquire()?;

        diagnostics::log("开始检查安装目录");
        let result = (|| -> Result<String, String> {
            let dir = location::begin(&base)?;
            let stage = std::cell::RefCell::new(String::new());
            install::setup(&dir, |label, current, total| {
                if stage.borrow().as_str() != label {
                    diagnostics::log(label);
                    *stage.borrow_mut() = label.to_owned();
                }
                let _ = progress.send(json!({"label":label,"current":current,"total":total}));
            })?;
            if let Err(e) = servers::seed(&dir) {
                diagnostics::log(&format!("预设服务器写入失败 {e}"));
            }
            location::finish(dir.clone())?;
            READY.store(true, Ordering::SeqCst);
            Ok(dir.display().to_string())
        })();
        match &result {
            Ok(_) => diagnostics::log("安装校验完成"),
            Err(e) => diagnostics::log(&format!("安装检查失败 {e}")),
        }
        result
    })
    .await
    .map_err(err)?
}
fn login(
    client: &reqwest::blocking::Client,
    user: &str,
    password: &str,
) -> Result<(String, String, String), String> {
    if user.trim().is_empty() || password.is_empty() {
        return Err("请输入皮肤站账号和密码".into());
    }

    let request = |method: &str, body: Value| -> Result<Value, String> {
        let res = client
            .post(format!("{AUTH}/authserver/{method}"))
            .timeout(Duration::from_secs(20))
            .json(&body)
            .send()
            .map_err(|_| "无法连接皮肤站，请检查 18445 端口和网络")?;
        diagnostics::log(&format!("认证 {method} HTTP {}", res.status().as_u16()));
        match res.status().as_u16() {
            200 => res.json().map_err(|_| "皮肤站响应格式异常".into()),
            401 | 403 => Err("登录失败，请检查皮肤站账号、密码和角色。".into()),
            429 => Err("登录过于频繁，请稍后再试。".into()),
            code => Err(format!("皮肤站暂时无法登录 (HTTP {code})")),
        }
    };
    let mut session = request(
        "authenticate",
        json!({"agent":{"name":"Minecraft","version":1},"username":user.trim(),"password":password,"requestUser":true}),
    )?;
    if !session["selectedProfile"].is_object() {
        let profiles = session["availableProfiles"]
            .as_array()
            .filter(|v| !v.is_empty())
            .ok_or("请先在皮肤站创建游戏角色。")?;
        let profile = if profiles.len() == 1 {
            &profiles[0]
        } else {
            profiles
                .iter()
                .find(|p| p["name"].as_str() == Some(user.trim()))
                .ok_or("账号有多个角色，请使用要进入的角色名登录。")?
        };
        session = request(
            "refresh",
            json!({"accessToken":session["accessToken"],"clientToken":session["clientToken"],"selectedProfile":profile}),
        )?;
    }
    let get = |v: &Value| {
        v.as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or("登录结果缺少角色或会话信息")
    };
    let p = &session["selectedProfile"];
    Ok((
        get(&p["name"])?,
        get(&p["id"])?.replace('-', ""),
        get(&session["accessToken"])?,
    ))
}
fn metadata(client: &reqwest::blocking::Client) -> Result<String, String> {
    use base64::Engine;
    use std::io::Read;
    let res = client
        .get(AUTH)
        .timeout(Duration::from_secs(10))
        .send()
        .map_err(|e| {
            if e.is_timeout() {
                "皮肤站认证信息请求超时，请重试"
            } else {
                "无法连接皮肤站获取认证信息"
            }
        })?;
    diagnostics::game(&format!("皮肤站认证信息 HTTP {}", res.status().as_u16()));
    if !res.status().is_success() {
        return Err(format!(
            "读取皮肤站认证信息失败 (HTTP {})",
            res.status().as_u16()
        ));
    }
    let mut buf = Vec::new();
    res.take(8193)
        .read_to_end(&mut buf)
        .map_err(|_| "皮肤站响应中断")?;
    let data: Value = serde_json::from_slice(&buf).map_err(|_| "认证信息格式异常")?;
    if buf.len() > 8192 || !data["meta"].is_object() || !data["signaturePublickey"].is_string() {
        return Err("皮肤站认证信息不完整".into());
    }
    Ok(base64::engine::general_purpose::STANDARD.encode(buf))
}
fn command(
    dir: &Path,
    settings: &settings::Settings,
    profile: (String, String, String),
    metadata: &str,
) -> Result<Command, String> {
    let (name, uuid, token) = profile;
    let d: Value =
        serde_json::from_slice(&fs::read(dir.join("launch.json")).map_err(err)?).map_err(err)?;
    let libs = dir.join("libraries");
    let cp = d["cp"]
        .as_array()
        .ok_or("缺少游戏依赖")?
        .iter()
        .filter_map(Value::as_str)
        // These four files are discovered by NeoForge in the game layer.
        .filter(|p| {
            !p.starts_with("libraries/net/neoforged/neoforge/")
                && !p.starts_with("libraries/net/minecraft/client/")
        })
        .map(|p| dir.join(p).display().to_string().replace('/', "\\"))
        .collect::<Vec<_>>()
        .join(";");
    let mut cmd = Command::new(dir.join("runtime/bin/java.exe"));
    cmd.arg(format!(
        "-Dautomodpack.data.root={}",
        dir.join("pack-data").display()
    ));
    cmd.current_dir(dir)
        .creation_flags(HIDDEN)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd.args([
        "-Xms512M",
        "-Djava.net.preferIPv4Stack=true",
        &format!("-Xmx{}G", settings.memory),
        "-Dminecraft.launcher.brand=OuseCraft",
        concat!("-Dminecraft.launcher.version=", env!("CARGO_PKG_VERSION")),
    ])
    .arg(format!("-Dauthlibinjector.yggdrasil.prefetched={metadata}"))
    .arg(format!("-javaagent:agent.jar={AUTH}"));
    for a in d["args"]["jvm"].as_array().ok_or("JVM 配置缺失")? {
        cmd.arg(
            a.as_str()
                .ok_or("JVM 参数错误")?
                .replace("${version_name}", "neoforge-21.1.268")
                .replace("${library_directory}", &libs.to_string_lossy())
                .replace("${classpath_separator}", ";"),
        );
    }
    cmd.arg("-cp")
        .arg(cp)
        .arg(d["main"].as_str().ok_or("入口缺失")?);
    for a in d["args"]["game"].as_array().ok_or("游戏配置缺失")? {
        cmd.arg(a.as_str().ok_or("游戏参数错误")?);
    }
    cmd.args([
        "--username",
        &name,
        "--uuid",
        &uuid,
        "--version",
        "neoforge-21.1.268",
        "--gameDir",
        ".",
        "--assetsDir",
        "assets",
        "--assetIndex",
        "17",
        "--userType",
        "msa",
        "--versionType",
        "release",
        "--accessToken",
        &token,
    ]);
    if settings.join {
        cmd.arg("--quickPlayMultiplayer").arg(settings.address());
    }
    if settings.fullscreen {
        cmd.arg("--fullscreen");
    }
    Ok(cmd)
}
#[tauri::command]
async fn play(
    user: String,
    password: String,
    remember: bool,
    progress: Channel<Value>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = Lock::acquire()?;
        diagnostics::launch_start();
        let result = (|| -> Result<(), String> {
            if !READY.load(Ordering::SeqCst) {
                return Err("请先完成环境检查".into());
            }
            let dir = home()?;
            let settings = settings::read()?;
            let password = if password.is_empty() && remember {
                account::password(&user)?
            } else {
                password
            };
            let client = install::http(false)?;
            let profile = login(&client, &user, &password)?;
            if remember {
                match account::save(&user, &password) {
                    Ok(()) => {
                        let _ = progress.send(json!("saved"));
                    }
                    Err(e) => {
                        diagnostics::log(&e);
                        let _ = progress.send(json!("unsaved"));
                    }
                }
            }
            drop(password);
            let metadata = metadata(&client)?;
            diagnostics::game("已预取皮肤站认证信息，交给 Java 加载");
            diagnostics::game(&format!(
                "认证成功，启动 Java 21 | IPv4 | 最大堆 {} GB | 自动进服 {} | 路径长度 {}",
                settings.memory,
                settings.join,
                dir.as_os_str().len()
            ));
            let mask = [profile.0.clone(), profile.1.clone(), profile.2.clone()];
            let mut game = command(&dir, &settings, profile, &metadata)?
                .spawn()
                .map_err(|e| format!("无法启动 Java，{e}"))?;
            diagnostics::game(&format!("Java PID={}", game.id()));
            let out = diagnostics::capture(
                game.stdout.take().ok_or("无法读取 Java 输出")?,
                "stdout",
                mask.clone(),
            );
            let stderr = diagnostics::capture(
                game.stderr.take().ok_or("无法读取 Java 错误")?,
                "stderr",
                mask,
            );
            let _ = progress.send(json!("游戏已启动，正在加载模组"));
            let status = game.wait().map_err(err)?;
            let cause = stderr.join().ok().flatten().or(out.join().ok().flatten());
            diagnostics::game(&format!(
                "Java 退出 {status}，游戏日志存在={}",
                dir.join("logs/latest.log").is_file()
            ));
            if status.success() {
                Ok(())
            } else {
                let reason = cause.unwrap_or("游戏异常退出");
                Err(format!("{reason}（{}）", status.code().unwrap_or(-1)))
            }
        })();
        if let Err(e) = &result {
            diagnostics::game(&format!("启动失败：{e}"))
        }
        result
    })
    .await
    .map_err(err)?
}
#[tauri::command]
fn open(kind: String) -> Result<(), String> {
    let path = match kind.as_str() {
        "folder" => home()?,
        "skin" => PathBuf::from("https://0usecraft.cn:18445/"),
        "register" => PathBuf::from("https://0usecraft.cn:18445/auth/register"),
        "forgot" => PathBuf::from("https://0usecraft.cn:18445/auth/forgot"),
        _ => return Err("无效入口".into()),
    };
    Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map_err(err)?;
    Ok(())
}
fn main() {
    updater::wait_for_old();
    diagnostics::startup();
    let result = tauri::Builder::default()
        .setup(|_| {
            diagnostics::log("窗口已初始化");
            Ok(())
        })
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .invoke_handler(tauri::generate_handler![
            account::saved_users,
            account::forget_user,
            prepare,
            play,
            open,
            diagnostics::open_logs,
            diagnostics::diagnostic_view,
            diagnostics::export_logs,
            diagnostics::frontend_error,
            updater::check_update,
            location::browse,
            location::capacity,
            location::location,
            settings::preferences,
            settings::save_preferences
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        diagnostics::fatal(&e.to_string());
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check_args() {
        let dir = std::env::current_dir().unwrap().join("work/test");
        let c = command(
            &dir,
            &settings::Settings::default(),
            ("Player".into(), "0".repeat(32), "test".into()),
            "",
        )
        .unwrap();
        let a = c
            .get_args()
            .map(|x| x.to_string_lossy().to_string())
            .collect::<Vec<_>>();
        assert!(!a.iter().any(|p| p == "--quickPlayMultiplayer"));
        assert!(a.iter().any(|p| p == "-Djava.net.preferIPv4Stack=true"));
        assert!(a.iter().any(|x| x == "-Xmx4G"));
        let mut opt = settings::Settings {
            memory: 6,
            join: false,
            fullscreen: true,
            ..Default::default()
        };
        let sample = || ("Player".into(), "0".repeat(32), "test".into());
        let custom = command(&dir, &opt, sample(), "").unwrap();
        assert!(!custom.get_args().any(|x| x == "--quickPlayMultiplayer"));
        assert!(custom.get_args().any(|x| x == "--fullscreen"));
        assert!(custom.get_args().any(|x| x == "-Xmx6G"));
        opt.join = true;
        opt.port = 25580;
        opt.host = "127.0.0.1".into();
        assert!(command(&dir, &opt, sample(), "")
            .unwrap()
            .get_args()
            .any(|x| x == "127.0.0.1:25580"));
        assert!(!a.iter().any(|x| x.contains("${")));
        assert!(!a[a.iter().position(|x| x == "-cp").unwrap() + 1].contains("-universal.jar"));
    }
    #[test]
    #[ignore]
    fn install_test() {
        install::setup(
            &std::env::current_dir().unwrap().join("work/clean"),
            |_, _, _| {},
        )
        .unwrap()
    }
}
