use crate::{Res, bin};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Item {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<PathBuf>,
    pub id: String,
    pub title: String,
    pub author: String,
    pub size: u64,
    pub app: u32,
    pub path: PathBuf,
    pub thumb: Option<String>,
    pub kind: String,
    pub favorite: bool,
}
pub fn kind(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "html" | "htm" => Some("Web"),
        "mp4" | "webm" | "gif" | "m4v" | "mkv" => Some("Video"),
        "jpg" | "jpeg" | "png" | "webp" | "bmp" => Some("Image"),
        _ => None,
    }
}
pub fn unique() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .to_string()
}
fn info(path: &Path) -> Res<u64> {
    let m = path.metadata().map_err(|e| e.to_string())?;
    if !m.is_file() {
        return Err("Choose a file".into());
    }
    Ok(m.len())
}
pub fn local(path: PathBuf) -> Res<Item> {
    let size = info(&path)?;
    let kind = kind(&path)
        .ok_or("Unsupported wallpaper format")?
        .to_owned();
    Ok(Item {
        origin: None,
        id: unique(),
        title: path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        author: "Local file".into(),
        app: 0,
        path,
        size,
        kind,
        thumb: None,
        favorite: false,
    })
}
pub fn thumb(root: &Path, id: &str, source: &Path) -> Option<String> {
    let dir = root.join("thumbs");
    fs::create_dir_all(&dir).ok()?;
    let path = dir.join(format!("{id}.jpg"));
    if !path.exists() {
        let mut c = Command::new(bin("mpv").ok()?)
            .creation_flags(0x08000000)
            .args([
                "--no-config",
                "--no-terminal",
                "--no-audio",
                "--no-sub",
                "--load-scripts=no",
                "--ytdl=no",
                "--frames=1",
                "--vf=scale=720:-2",
                "--ovc=mjpeg",
                "--of=image2",
                "--ofopts=update=1",
            ])
            .arg(format!("--o={}", path.display()))
            .arg("--")
            .arg(source)
            .stdin(Stdio::null())
            .spawn()
            .ok()?;
        crate::desktop::watch(&c);
        for _ in 0..100 {
            if c.try_wait().ok()?.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100))
        }
        if c.try_wait().ok()?.is_none() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
    path.is_file().then(|| path.to_string_lossy().into_owned())
}
pub fn load(root: &Path, resource: &Path) -> Res<Vec<Item>> {
    fs::create_dir_all(root.join("thumbs")).map_err(|e| e.to_string())?;
    let index = root.join("library.json");
    let mut items: Vec<Item> = if index.exists() {
        serde_json::from_slice(&fs::read(&index).map_err(|e| e.to_string())?)
            .map_err(|e| format!("Check library.json: {e}"))?
    } else {
        vec![]
    };
    if !root.join("starter-v1").exists() {
        for (file, title) in [
            ("Chrome.html", "Chrome Drift"),
            ("Lake.mp4", "Cinder Lake"),
            ("Orbit.html", "Blue Hour"),
            ("Grid.html", "Afterglow"),
            ("Waves.html", "Silk Current"),
        ] {
            let path = resource.join("starter").join(file);
            let mut item = local(path)?;
            item.id = file.split('.').next().unwrap().into();
            item.author = "Drift".into();
            item.title = title.into();
            let preview = root.join("thumbs").join(format!("{}.jpg", item.id));
            fs::copy(item.path.with_extension("jpg"), &preview).map_err(|e| e.to_string())?;
            item.thumb = Some(preview.to_string_lossy().into_owned());
            if !items.iter().any(|i| i.id == item.id) {
                if item.id == "Chrome" {
                    items.insert(0, item)
                } else {
                    items.push(item)
                }
            }
        }
        save(root, &items)?;
        fs::write(root.join("starter-v1"), []).map_err(|e| e.to_string())?;
    }
    for item in &mut items {
        if item.app == 0 && item.author == "Drift" {
            if let Some(name) = item.path.file_name() {
                item.path = resource.join("starter").join(name);
                item.size = info(&item.path).unwrap_or(item.size)
            }
        }
    }
    Ok(items)
}
pub fn save(root: &Path, items: &[Item]) -> Res<()> {
    let tmp = root.join("library.tmp");
    fs::write(
        &tmp,
        serde_json::to_vec_pretty(items).map_err(|e| e.to_string())?,
    )
    .and_then(|_| fs::rename(tmp, root.join("library.json")))
    .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        assert_eq!(kind(Path::new("a.WEBM")), Some("Video"));
        assert_eq!(kind(Path::new("b.htm")), Some("Web"));
        assert_eq!(kind(Path::new("a.mp4.exe")), None);
    }
    #[test]
    fn round_trip() {
        let root = std::env::temp_dir().join(unique());
        fs::create_dir(&root).unwrap();
        let file = root.join("a.gif");
        fs::write(&file, b"abc").unwrap();
        let item = local(file).unwrap();
        save(&root, &[item]).unwrap();
        fs::write(root.join("starter-v1"), []).unwrap();
        let items = load(&root, &root).unwrap();
        assert_eq!(items[0].size, 3);
        save(&root, &[]).unwrap();
        assert!(load(&root, &root).unwrap().is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
