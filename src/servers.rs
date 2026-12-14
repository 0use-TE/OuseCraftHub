use crate::{err, settings::Settings};
use fastnbt::Value;
use std::{collections::HashMap, fs, io::Write, path::Path};

type Compound = HashMap<String, Value>;

fn merge(root: &mut Compound) -> Result<bool, String> {
    let defaults = Settings::default();
    let host = defaults.host;
    let explicit = format!("{host}:{}", defaults.port);
    let Value::List(list) = root
        .entry("servers".into())
        .or_insert_with(|| Value::List(vec![]))
    else {
        return Err("服务器列表格式异常".into());
    };
    let mut hidden = None;
    for (i, item) in list.iter().enumerate() {
        let Value::Compound(entry) = item else {
            return Err("服务器条目格式异常".into());
        };
        let Some(Value::String(ip)) = entry.get("ip") else {
            continue;
        };
        let ip = ip.trim();
        if ip.eq_ignore_ascii_case(&host) || ip.eq_ignore_ascii_case(&explicit) {
            if matches!(entry.get("hidden"),Some(Value::Byte(b)) if *b!=0) {
                hidden = Some(i)
            } else {
                return Ok(false);
            }
        }
    }
    // Quick Play can leave a cached entry that is invisible in Multiplayer.
    let mut entry = match hidden.map(|i| list.remove(i)) {
        Some(Value::Compound(entry)) => entry,
        _ => Compound::new(),
    };
    entry.insert("name".into(), Value::String("OuseCraft".into()));
    entry.insert("ip".into(), Value::String(host));
    entry.insert("hidden".into(), Value::Byte(0));
    list.insert(0, Value::Compound(entry));
    Ok(true)
}

pub fn seed(dir: &Path) -> Result<(), String> {
    let path = dir.join("servers.dat");
    let marker = dir.join(".ousecraft-server-v1");
    if marker.exists() && path.exists() {
        return Ok(());
    }
    let mut root = if path.try_exists().map_err(err)? {
        if path.is_symlink() || fs::metadata(&path).map_err(err)?.len() > 32 * 1024 * 1024 {
            return Err("服务器列表异常，保留原文件".into());
        }
        fastnbt::from_bytes::<Compound>(&fs::read(&path).map_err(err)?)
            .map_err(|_| "无法读取服务器列表，保留原文件")?
    } else {
        Compound::new()
    };
    if merge(&mut root)? {
        let bytes = fastnbt::to_bytes(&root).map_err(err)?;
        let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
        temp.write_all(&bytes).map_err(err)?;
        temp.as_file().sync_all().map_err(err)?;
        temp.persist(path).map_err(err)?;
        crate::diagnostics::log("已添加 OuseCraft 到多人游戏服务器列表");
    }
    tempfile::NamedTempFile::new_in(dir)
        .map_err(err)?
        .persist(marker)
        .map_err(err)?;
    Ok(())
}
