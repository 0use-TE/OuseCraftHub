use crate::{err, home};
use serde::{Deserialize, Serialize};
use std::{fs, net::IpAddr, path::PathBuf};

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub(crate) struct Settings {
    pub host: String,
    pub port: u16,
    pub memory: u8,
    pub join: bool,
    pub fullscreen: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            host: "0usecraft.cn".into(),
            port: 25565,
            memory: 4,
            join: false,
            fullscreen: false,
        }
    }
}
impl Settings {
    pub(crate) fn check(mut self) -> Result<Self, String> {
        self.host = self.host.trim().to_ascii_lowercase();
        let host = &self.host;
        let ip = host.parse::<IpAddr>().is_ok();
        let dns = host.len() <= 253
            && host.split('.').all(|s| {
                !s.is_empty()
                    && s.len() <= 63
                    && !s.starts_with('-')
                    && !s.ends_with('-')
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            });
        if !ip && !dns {
            return Err("请填写域名或 IP，端口单独填写".into());
        }
        if self.port == 0 {
            return Err("端口须在 1–65535 之间".into());
        }
        if ![2, 3, 4, 6, 8, 10, 12, 16].contains(&self.memory) {
            return Err("请选择可用内存".into());
        }
        Ok(self)
    }
    pub fn address(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        if self.port == 25565 {
            host
        } else {
            format!("{}:{}", host, self.port)
        }
    }
}
fn path() -> Result<PathBuf, String> {
    Ok(home()?.with_file_name("settings.json"))
}
pub(crate) fn decode(data: &[u8]) -> Result<Settings, String> {
    let value: serde_json::Value =
        serde_json::from_slice(data).map_err(|_| "设置文件无效，请恢复默认")?;
    let explicit = value
        .get("joinConfigured")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let mut settings = serde_json::from_value::<Settings>(value)
        .map_err(|_| "设置文件无效，请恢复默认")?
        .check()?;
    // Old launchers always persisted join=true during setup.
    if !explicit && settings.address() == Settings::default().address() {
        settings.join = false
    }
    Ok(settings)
}
pub(crate) fn read() -> Result<Settings, String> {
    match fs::read(path()?) {
        Ok(data) => decode(&data),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(err(e)),
    }
}
#[tauri::command]
pub(crate) fn preferences(reset: bool) -> Result<Settings, String> {
    if reset {
        Ok(Settings::default())
    } else {
        read()
    }
}
#[tauri::command]
pub(crate) fn save_preferences(settings: Settings) -> Result<(), String> {
    let mut settings = serde_json::to_value(settings.check()?).map_err(err)?;
    settings["joinConfigured"] = true.into();
    let dest = path()?;
    fs::create_dir_all(dest.parent().unwrap()).map_err(err)?;
    let temp = dest.with_extension("json.tmp");
    fs::write(&temp, serde_json::to_vec_pretty(&settings).map_err(err)?).map_err(err)?;
    fs::rename(temp, dest).map_err(err)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validation() {
        let s = Settings::default();
        assert_eq!(s.address(), "0usecraft.cn");
        assert_eq!(s.port, 25565);
        for bad in ["", "-Dtest", "http://address", "abc:80", "a b", "foo..net"] {
            assert!(Settings {
                host: bad.into(),
                ..s.clone()
            }
            .check()
            .is_err());
        }
        assert_eq!(
            Settings {
                host: "::1".into(),
                port: 1234,
                ..s.clone()
            }
            .check()
            .unwrap()
            .address(),
            "[::1]:1234"
        );
        assert!(Settings {
            memory: 0,
            ..s.clone()
        }
        .check()
        .is_err());
        assert!(Settings { port: 0, ..s }.check().is_err());
    }
}
