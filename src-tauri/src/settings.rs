use crate::{Data, Res};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
use tauri::State;
use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::*,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::w,
};

#[derive(Serialize, Deserialize, Clone)]
pub struct Preferences {
    #[serde(default)]
    pub mirror: String,
    #[serde(default)]
    pub browser: String,
    pub auto: bool,
    pub eco: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            mirror: String::new(),
            browser: String::new(),
            auto: true,
            eco: false,
        }
    }
}

#[derive(Default)]
pub struct Secrets {
    pub key: String,
    pub remembered: bool,
    pub username: String,
    pub password: String,
    pub remember_login: bool,
    pub mirror: String,
    pub browser: String,
}
#[derive(Serialize)]
pub struct Status {
    configured: bool,
    remembered: bool,
    account: bool,
    remember_login: bool,
    mirror: String,
    browser: String,
    depot: Option<String>,
    repkg: Option<String>,
}
impl Secrets {
    pub fn status(&self) -> Status {
        Status {
            configured: !self.key.is_empty(),
            remembered: self.remembered,
            account: !self.username.is_empty(),
            remember_login: self.remember_login,
            mirror: self.mirror.clone(),
            browser: self.browser.clone(),
            depot: crate::bin("DepotDownloader")
                .ok()
                .map(|p| p.display().to_string()),
            repkg: crate::bin("RePKG").ok().map(|p| p.display().to_string()),
        }
    }
    pub fn load(root: &Path, prefs: &Preferences) -> Self {
        let key = fs::read(root.join("steam.dpapi"))
            .ok()
            .and_then(|b| protect(b, false).ok())
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        let (username, password) = fs::read(root.join("free-login.dpapi"))
            .ok()
            .and_then(|b| protect(b, false).ok())
            .and_then(|b| serde_json::from_slice::<(String, String)>(&b).ok())
            .unwrap_or_default();
        Self {
            mirror: prefs.mirror.clone(),
            browser: prefs.browser.clone(),
            remember_login: !username.is_empty(),
            username,
            password,
            remembered: !key.is_empty(),
            key,
            ..Self::default()
        }
    }
}
// Never send a stored key or password back to the WebView.
fn protect(mut input: Vec<u8>, encrypt: bool) -> Res<Vec<u8>> {
    if input.is_empty() || input.len() > 16384 {
        return Err("Invalid saved key".into());
    }
    let blob = CRYPT_INTEGER_BLOB {
        cbData: input.len() as _,
        pbData: input.as_mut_ptr(),
    };
    let mut result = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &blob,
                w!("Drift Steam API"),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut result,
            )
        } else {
            CryptUnprotectData(
                &blob,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut result,
            )
        };
        ok.map_err(|_| "Windows could not protect or read the Steam key for this user.")?;
        let data = std::slice::from_raw_parts_mut(result.pbData, result.cbData as usize);
        let out = data.to_vec();
        data.fill(0);
        let _ = LocalFree(Some(HLOCAL(result.pbData.cast())));
        Ok(out)
    }
}
pub fn write(root: &Path, name: &str, bytes: &[u8]) -> Res<()> {
    let tmp = root.join(format!("{name}.tmp"));
    fs::write(&tmp, bytes)
        .and_then(|_| fs::rename(tmp, root.join(name)))
        .map_err(|e| e.to_string())
}
fn checked(key: &str) -> Res<&str> {
    let key = key.trim();
    if key.len() != 32 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(
            "Paste the 32-character Web API key from Steam, without the label or domain.".into(),
        );
    }
    Ok(key)
}
#[derive(Deserialize)]
pub struct Form {
    pub key: String,
    pub forget: bool,
    pub remember: bool,
    pub username: String,
    pub password: String,
    pub logout: bool,
    pub remember_login: bool,
    pub mirror: String,
    pub browser: String,
    pub auto: bool,
    pub eco: bool,
}
#[tauri::command]
pub fn save_settings(data: State<Data>, form: Form) -> Res<()> {
    let mut s = data.secrets.lock().unwrap();
    let key = if form.forget {
        String::new()
    } else if form.key.trim().is_empty() {
        s.key.clone()
    } else {
        checked(&form.key)?.to_owned()
    };
    let user = form.username.trim();
    if !form.logout
        && (user.is_empty() != form.password.is_empty()
            || user.starts_with('-')
            || form.password.contains(['\n', '\r']))
    {
        return Err("Provide both account name and password, or leave both blank.".into());
    }
    let remember = form.remember && !key.is_empty();
    let mirror = form.mirror.trim().to_owned();
    let browser = form.browser.trim().to_owned();
    if !mirror.is_empty() {
        crate::install::providers::endpoint(&mirror, "1", 431960, true)?;
    }
    if !browser.is_empty() {
        crate::install::providers::endpoint(&browser, "1", 431960, false)?;
    }
    let prefs = Preferences {
        mirror: mirror.clone(),
        browser: browser.clone(),
        auto: form.auto,
        eco: form.eco,
    };
    write(
        &data.root,
        "settings.json",
        &serde_json::to_vec(&prefs).map_err(|e| e.to_string())?,
    )?;
    if remember {
        write(
            &data.root,
            "steam.dpapi",
            &protect(key.as_bytes().to_vec(), true)?,
        )?;
    } else if data.root.join("steam.dpapi").exists() {
        fs::remove_file(data.root.join("steam.dpapi")).map_err(|e| e.to_string())?;
    }
    s.key = key;
    s.remembered = remember;
    s.browser = browser;
    s.mirror = mirror;
    if form.logout {
        s.username.clear();
        s.password.clear()
    } else if !user.is_empty() {
        s.username = user.into();
        s.password = form.password;
    }
    let login_path = data.root.join("free-login.dpapi");
    let remember_login = form.remember_login && !s.username.is_empty();
    if remember_login {
        let bytes = serde_json::to_vec(&(&s.username, &s.password)).map_err(|e| e.to_string())?;
        write(&data.root, "free-login.dpapi", &protect(bytes, true)?)?;
    } else if login_path.exists() {
        fs::remove_file(login_path).map_err(|e| e.to_string())?;
    }
    s.remember_login = remember_login;
    drop(s);
    let mut e = data.engine.lock().unwrap();
    e.auto = form.auto;
    e.eco = form.eco;
    Ok(())
}
#[tauri::command]
pub async fn test_key(data: State<'_, Data>, key: String) -> Res<()> {
    let value = if key.trim().is_empty() {
        data.secrets.lock().unwrap().key.clone()
    } else {
        key
    };
    crate::steam::probe(checked(&value)?).await
}
#[tauri::command]
pub fn open_steam() -> Res<()> {
    let h = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("https://steamcommunity.com/dev/apikey"),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if h.0 as isize <= 32 {
        return Err("Open https://steamcommunity.com/dev/apikey in your browser.".into());
    }
    Ok(())
}

#[tauri::command]
pub fn open_provider(
    data: State<Data>,
    item: crate::steam::Entry,
    custom: bool,
    assisted: Option<bool>,
) -> Res<()> {
    crate::install::providers::validate_entry(&item)?;
    let url = if assisted == Some(true) && item.app == 431960 {
        "https://manifestdex.com/workshop/431960".to_string()
    } else if custom {
        let template = data.secrets.lock().unwrap().browser.clone();
        crate::install::providers::endpoint(&template, &item.id, item.app, false)?.to_string()
    } else {
        format!(
            "https://steamcommunity.com/sharedfiles/filedetails/?id={}",
            item.id
        )
    };
    let url = windows::core::HSTRING::from(url);
    let result = unsafe { ShellExecuteW(None, w!("open"), &url, None, None, SW_SHOWNORMAL) };
    if result.0 as isize <= 32 {
        return Err("Cannot open the default browser.".into());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn key_format() {
        assert!(checked("not a key").is_err());
        assert!(checked(&"a".repeat(32)).is_ok())
    }
    #[test]
    fn protected_roundtrip() {
        let plain = b"private test data".to_vec();
        let sealed = protect(plain.clone(), true).unwrap();
        assert_ne!(sealed, plain);
        assert_eq!(protect(sealed, false).unwrap(), plain)
    }
}
