use crate::{Data, Res, steam::WALLPAPER_ENGINE};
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
    pub mirror: String,
    pub browser: String,
}
#[derive(Serialize)]
pub struct Status {
    configured: bool,
    remembered: bool,
    mirror: String,
    browser: String,
    repkg: Option<String>,
}
impl Secrets {
    pub fn status(&self) -> Status {
        Status {
            configured: !self.key.is_empty(),
            remembered: self.remembered,
            mirror: self.mirror.clone(),
            browser: self.browser.clone(),
            repkg: crate::bin("RePKG").ok().map(|p| p.display().to_string()),
        }
    }
    pub fn load(root: &Path, prefs: &Preferences) -> Self {
        let key = fs::read(root.join("steam.dpapi"))
            .ok()
            .and_then(|b| protect(b, false).ok())
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        Self {
            mirror: prefs.mirror.clone(),
            browser: prefs.browser.clone(),
            remembered: !key.is_empty(),
            key,
        }
    }
}
// Never send a stored key back to the WebView.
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
    pub(crate) choices: crate::features::Choices,
    pub key: String,
    pub forget: bool,
    pub remember: bool,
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
    let remember = form.remember && !key.is_empty();
    let mirror = form.mirror.trim().to_owned();
    let browser = form.browser.trim().to_owned();
    if !mirror.is_empty() {
        crate::install::providers::endpoint(&mirror, "1", WALLPAPER_ENGINE, true)?;
    }
    if !browser.is_empty() {
        crate::install::providers::endpoint(&browser, "1", WALLPAPER_ENGINE, false)?;
    }
    let accent = form.choices.accent;
    let was_accent = data.profile.lock().unwrap().choices.accent;
    crate::features::save_choices(&data, form.choices)?;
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
    drop(s);
    let mut e = data.engine.lock().unwrap();
    e.auto = form.auto;
    e.eco = form.eco;
    let id = e.active.get(&e.last).map(|r| r.id.clone());
    drop(e);
    if was_accent != accent {
        let thumb = data
            .items
            .lock()
            .unwrap()
            .iter()
            .find(|i| Some(&i.id) == id.as_ref())
            .and_then(|i| i.thumb.clone());
        if !accent || thumb.is_some() {
            crate::platform::accent(&data, if accent { thumb.as_deref() } else { None })?;
        }
    }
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

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Workshop,
    Downloader,
    Custom,
}

fn provider_url(item: &crate::steam::Entry, provider: Provider, custom: &str) -> Res<String> {
    crate::install::providers::validate_entry(item)?;
    match provider {
        Provider::Workshop => Ok(format!(
            "https://steamcommunity.com/sharedfiles/filedetails/?id={}",
            item.id
        )),
        // Human-operated website. Never send an item, a key or a session token.
        Provider::Downloader => Ok("https://steamworkshopdownloader.net/".into()),
        Provider::Custom => {
            Ok(crate::install::providers::endpoint(custom, &item.id, item.app, false)?.to_string())
        }
    }
}

#[tauri::command]
pub fn open_provider(data: State<Data>, item: crate::steam::Entry, provider: Provider) -> Res<()> {
    let url = provider_url(&item, provider, &data.secrets.lock().unwrap().browser)?;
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
    fn browser_handoff() {
        let mut item = crate::steam::Entry {
            id: "3567295052".into(),
            app: WALLPAPER_ENGINE,
            title: String::new(),
            author: String::new(),
            size: 0,
            tags: vec![],
            preview: String::new(),
            thumb: String::new(),
        };
        let custom = "https://example.org/{publishedfileid}";
        assert_eq!(
            provider_url(&item, Provider::Downloader, custom).unwrap(),
            "https://steamworkshopdownloader.net/"
        );
        assert_eq!(
            provider_url(&item, Provider::Workshop, custom).unwrap(),
            "https://steamcommunity.com/sharedfiles/filedetails/?id=3567295052"
        );
        assert_eq!(
            provider_url(&item, Provider::Custom, custom).unwrap(),
            "https://example.org/3567295052"
        );
        item.app = 999;
        assert!(provider_url(&item, Provider::Downloader, custom).is_err());
    }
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
