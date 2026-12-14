use std::{fs, io::Write, path::PathBuf, ptr};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

fn file() -> Result<PathBuf, String> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("无法定位本地账户目录")?)
            .join("OuseCraft")
            .join("account.dat"),
    )
}

fn protect(bytes: &mut [u8], save: bool) -> Result<Vec<u8>, String> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_mut_ptr(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if save {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err("本机账号数据加解密失败".into());
        }
        let data = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let result = data.to_vec();
        data.fill(0);
        LocalFree(out.pbData.cast());
        Ok(result)
    }
}
type Accounts = Vec<(String, String)>;
pub fn save(user: &str, password: &str) -> Result<(), String> {
    let mut list = read()?;
    list.retain(|(name, _)| name != user);
    list.insert(0, (user.to_owned(), password.to_owned()));
    write(&list)
}
fn write(list: &Accounts) -> Result<(), String> {
    let path = file()?;
    let dir = path.parent().unwrap();
    let mut raw = serde_json::to_vec(list).map_err(|_| "无法保存账号")?;
    let encrypted = protect(&mut raw, true);
    raw.fill(0);
    let bytes = encrypted?;
    fs::create_dir_all(dir).map_err(|_| "无法创建账号目录")?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "账号目录不可写")?;
    tmp.write_all(&bytes).map_err(|_| "账号写入失败")?;
    tmp.persist(path).map_err(|_| "账号保存失败")?;
    Ok(())
}
fn read() -> Result<Accounts, String> {
    let path = file()?;
    if !path.try_exists().map_err(|_| "无法检查账号文件")? {
        return Ok(Vec::new());
    }
    let mut bytes = fs::read(path).map_err(|_| "无法读取账号文件")?;
    let mut raw = protect(&mut bytes, false)?;
    let list = serde_json::from_slice::<Accounts>(&raw)
        .or_else(|_| serde_json::from_slice::<(String, String)>(&raw).map(|legacy| vec![legacy]))
        .map_err(|_| "账号文件损坏，无法加载账号列表");
    raw.fill(0);
    Ok(list?)
}
pub fn password(user: &str) -> Result<String, String> {
    read()?
        .into_iter()
        .find(|(name, _)| name == user)
        .map(|(_, pass)| pass)
        .ok_or_else(|| "请重新输入密码".into())
}
#[tauri::command]
pub fn saved_users() -> Result<Vec<String>, String> {
    Ok(read()?.into_iter().map(|(user, _)| user).collect())
}
#[tauri::command]
pub fn forget_user(user: String) -> Result<(), String> {
    let mut list = read()?;
    let count = list.len();
    list.retain(|(name, _)| name != &user);
    if count == list.len() {
        return Ok(());
    }
    if !list.is_empty() {
        return write(&list);
    }
    match fs::remove_file(file()?) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("删除账号文件失败".into()),
    }
}
