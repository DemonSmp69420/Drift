use crate::{
    Data, Res, bin, library,
    steam::{Entry, WALLPAPER_ENGINE},
};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{BufReader, Read, Write},
    os::windows::{fs::MetadataExt, process::CommandExt},
    path::{Component, Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, State};

pub enum Action {
    Cancel,
    Decide(String, bool),
}
pub type Job = Mutex<Option<mpsc::Sender<Action>>>;

#[tauri::command]
pub fn confirm_download(job: State<Job>, token: String, accept: bool) -> Res<()> {
    job.lock()
        .unwrap()
        .as_ref()
        .ok_or("No active download")?
        .send(Action::Decide(token, accept))
        .map_err(|_| "Download ended".into())
}

#[tauri::command]
pub fn cancel_install(job: State<Job>) -> Res<()> {
    job.lock()
        .unwrap()
        .as_ref()
        .ok_or("No active download")?
        .send(Action::Cancel)
        .map_err(|_| "Download ended".into())
}
#[derive(Serialize, Clone)]
struct Update<'a> {
    message: &'a str,
    percent: Option<f32>,
}
struct Task<'a> {
    app: &'a AppHandle,
    rx: mpsc::Receiver<Action>,
}
impl Task<'_> {
    fn check(&self) -> Res<()> {
        if self.rx.try_iter().any(|v| matches!(v, Action::Cancel)) {
            return Err("Install canceled".into());
        }
        Ok(())
    }
    fn emit(&self, message: &str, percent: Option<f32>) {
        let _ = self
            .app
            .emit_to("main", "progress", Update { message, percent });
    }
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn run_extractor(task: &Task, cmd: &mut Command) -> Res<()> {
    task.check()?;
    let mut process = Process(
        cmd.creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot start RePKG: {e}"))?,
    );
    let child = &mut process.0;
    crate::desktop::watch(child);
    // Keep the inactivity timeout independent of the scene size.
    let (tx, rx) = mpsc::sync_channel(1);
    let drain = |mut pipe: Box<dyn Read + Send>| {
        let tx = tx.clone();
        thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = pipe.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let _ = tx.try_send(());
            }
        });
    };
    drain(Box::new(child.stdout.take().unwrap()));
    drain(Box::new(child.stderr.take().unwrap()));
    let mut last_output = Instant::now();
    loop {
        task.check()?;
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return if status.success() {
                Ok(())
            } else {
                Err(format!("RePKG could not unpack this scene ({status})."))
            };
        }
        if rx.try_recv().is_ok() {
            last_output = Instant::now();
        }
        if last_output.elapsed() > Duration::from_secs(300) {
            return Err("RePKG timed out while unpacking this scene.".into());
        }
        thread::sleep(Duration::from_millis(100));
    }
}
fn safe(path: &str) -> bool {
    !path.is_empty()
        && !path.contains([':', '\0'])
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
        && path.split(['\\', '/']).all(|p| {
            p == "."
                || (!p.is_empty()
                    && !p.ends_with([' ', '.'])
                    && !matches!(
                        p.split('.')
                            .next()
                            .unwrap_or_default()
                            .to_ascii_uppercase()
                            .as_str(),
                        "NUL"
                            | "CON"
                            | "PRN"
                            | "AUX"
                            | "LPT1"
                            | "LPT2"
                            | "LPT3"
                            | "LPT4"
                            | "LPT5"
                            | "LPT6"
                            | "LPT7"
                            | "LPT8"
                            | "LPT9"
                            | "COM1"
                            | "COM2"
                            | "COM3"
                            | "COM4"
                            | "COM5"
                            | "COM6"
                            | "COM7"
                            | "COM8"
                            | "COM9"
                    ))
        })
}
fn check_archive(path: &Path) -> Res<()> {
    fn int(f: &mut impl Read) -> Res<u32> {
        let mut bytes = [0; 4];
        f.read_exact(&mut bytes).map_err(|_| "Truncated scene")?;
        Ok(u32::from_le_bytes(bytes))
    }
    fn string(f: &mut impl Read, max: u32) -> Res<String> {
        let len = int(f)?;
        if len > max {
            return Err("Invalid archive name".into());
        }
        let mut b = vec![0u8; len as usize];
        f.read_exact(&mut b).map_err(|_| "Invalid scene table")?;
        String::from_utf8(b).map_err(|_| "Invalid archive text".into())
    }
    let file = File::open(path).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let mut f = BufReader::new(file);
    if !string(&mut f, 32)?.starts_with("PKG") {
        return Err("Unrecognized PKG format".into());
    }
    let count = int(&mut f)?;
    if count > 100000 {
        return Err("Scene contains too many files".into());
    }
    let mut total = 0u64;
    let mut end = 0u64;
    for _ in 0..count {
        if !safe(&string(&mut f, 255)?) {
            return Err("Unsafe scene entry".into());
        }
        let offset = int(&mut f)? as u64;
        let len = int(&mut f)? as u64;
        if offset > i32::MAX as u64 || len > i32::MAX as u64 {
            return Err("Unsupported scene entry size".into());
        }
        total += len;
        end = end.max(offset + len);
        if offset + len > size || total > size {
            return Err("Invalid scene data size".into());
        }
    }
    if std::io::Seek::stream_position(&mut f).map_err(|e| e.to_string())? + end > size {
        return Err("Truncated scene data.".into());
    }
    Ok(())
}
fn files(dir: &Path, list: &mut Vec<PathBuf>, depth: u32) -> Res<()> {
    if depth > 16 {
        return Err("Workshop folder nested too deeply".into());
    }
    for e in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = e.map_err(|e| e.to_string())?.path();
        if path.file_name().is_some_and(|n| n == ".DepotDownloader") {
            continue;
        }
        let meta = path.symlink_metadata().map_err(|e| e.to_string())?;
        if meta.file_attributes() & 0x400 != 0 {
            return Err("Workshop links are unsupported".into());
        }
        if meta.is_dir() {
            files(&path, list, depth + 1)?
        } else {
            list.push(path)
        }
        if list.len() > MAX_FILES {
            return Err("Too many files".into());
        }
    }
    Ok(())
}
fn media(list: &[PathBuf]) -> Option<PathBuf> {
    list.iter()
        .filter_map(|p| {
            let kind = library::kind(p)?;
            let size = p.metadata().ok()?.len();
            if size == 0 {
                return None;
            }
            let name = p.file_stem()?.to_string_lossy().to_lowercase();
            let preview = ["preview", "thumbnail", "cover"]
                .iter()
                .any(|s| name.starts_with(s));
            let rank = match kind {
                "Video" if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gif")) => 2,
                "Video" => 3,
                "Image" => 1,
                _ => return None,
            };
            let area = if rank == 1 {
                let dimensions = imagesize::size(p).ok()?;
                dimensions.width.saturating_mul(dimensions.height)
            } else {
                0
            };
            Some(((!preview, rank, area, size), p))
        })
        .max_by_key(|v| v.0)
        .map(|v| v.1.clone())
}
struct Project {
    path: PathBuf,
    preview: Option<PathBuf>,
    json: serde_json::Value,
    root: bool,
}
fn identify(dir: &Path) -> Res<Project> {
    let mut list = vec![];
    files(dir, &mut list, 0)?;
    list.sort_by_key(|p| p.components().count());
    let find = |name: &str| {
        list.iter()
            .find(|p| p.file_name().is_some_and(|f| f.eq_ignore_ascii_case(name)))
            .cloned()
    };
    let mut preview = find("preview.jpg")
        .or_else(|| find("preview.png"))
        .or_else(|| find("preview.gif"));
    let mut entry = None;
    let mut json = serde_json::json!({});
    let mut root = false;
    if let Some(project) = find("project.json") {
        root = project.parent() == Some(dir);
        if project.metadata().map_err(|e| e.to_string())?.len() > 4_000_000 {
            return Err("Project metadata too large".into());
        }
        let text = fs::read_to_string(&project).map_err(|e| e.to_string())?;
        json = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|_| "Invalid project.json")?;
        if !json.is_object() {
            return Err("Expected a JSON object in project.json.".into());
        }
        let resolve = |field: &str| -> Res<Option<PathBuf>> {
            if let Some(name) = json[field].as_str().filter(|s| !s.is_empty()) {
                if !safe(name) {
                    return Err("Invalid project path".into());
                }
                let p = project.parent().unwrap().join(name);
                if p.is_file() {
                    return Ok(Some(p));
                }
            }
            Ok(None)
        };
        preview = resolve("preview")?
            .filter(|p| matches!(library::kind(p), Some("Image" | "Video")))
            .or(preview);
        entry = resolve("file")?
            .or(resolve("entryFile")?)
            .filter(|p| library::kind(p).is_some() || pkg(p));
        if json["type"]
            .as_str()
            .is_some_and(|t| t.eq_ignore_ascii_case("scene"))
        {
            entry = entry.or_else(|| find("scene.pkg"))
        }
    }
    let path = entry
        .or_else(|| find("index.html"))
        .or_else(|| find("scene.pkg"))
        .or_else(|| list.iter().find(|p| pkg(p)).cloned())
        .or_else(|| media(&list))
        .ok_or("No playable video, HTML, image or scene package was found.")?;
    Ok(Project {
        path,
        preview,
        json,
        root,
    })
}

fn pkg(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pkg"))
}
fn extract_cmd(path: &Path, out: &Path) -> Res<Command> {
    check_archive(path)?;
    let mut cmd = Command::new(bin("RePKG")?);
    cmd.arg("extract").arg(path).arg("-o").arg(out);
    Ok(cmd)
}
const MAX_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_FILES: usize = 50_000;
mod normalize;
pub(crate) mod public;
mod watch;

#[tauri::command]
pub(crate) async fn workshop_files(items: Option<Vec<Entry>>) -> Res<Vec<public::Listing>> {
    tauri::async_runtime::spawn_blocking(move || public::lookup(items))
        .await
        .map_err(|_| "Workshop lookup interrupted.")?
}
pub(crate) mod providers;

fn process(
    task: &Task,
    item: Option<Entry>,
    path: Option<PathBuf>,
    archive: Option<String>,
    watch_browser: bool,
) -> Res<String> {
    let data = task.app.state::<Data>();
    if let Some(i) = &item {
        providers::validate_entry(i)?;
        if data.items.lock().unwrap().iter().any(|x| x.id == i.id) {
            return Err("Already installed.".into());
        }
    }
    if let Some(path) = &path {
        if !path.is_absolute() {
            return Err("Select an absolute file path.".into());
        }
        if item.is_none()
            && let Some(existing) = data.items.lock().unwrap().iter().find(|x| {
                x.path == *path
                    || (x.origin.as_ref() == Some(path)
                        && x.path.is_file()
                        && !matches!(library::kind(path), Some("Video" | "Image")))
            })
        {
            return Ok(existing.id.clone());
        }
        // A loose HTML file needs its original sibling assets. For a managed
        // offline copy, import the containing project folder instead.
        if library::kind(path) == Some("Web") && path.is_file() {
            if item.is_some() {
                return Err("Import the complete HTML project folder.".into());
            }
            let entry = library::local(path.clone())?;
            let id = entry.id.clone();
            data.edit(|v| {
                v.insert(0, entry);
                Ok(())
            })?;
            return Ok(id);
        }
    }
    let base = crate::features::storage(&data);
    fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    if base
        .symlink_metadata()
        .map_err(|e| e.to_string())?
        .file_attributes()
        & 0x400
        != 0
    {
        return Err("Library links are unsupported.".into());
    }
    let stage = tempfile::Builder::new()
        .prefix(".import-")
        .tempdir_in(&base)
        .map_err(|e| e.to_string())?;
    let dir = match (&path, &item, archive) {
        (Some(source), _, None) => {
            task.emit("Preparing your files…", None);
            normalize::stage_local(source, stage.path(), &|| task.check())?
        }
        (None, Some(i), Some(link)) => {
            public::archive(task, i, stage.path(), public::archive_url(&link)?)?
        }
        (None, Some(i), None) if watch_browser => watch::acquire(task, i, stage.path())?,
        (None, Some(i), None) => providers::acquire(task, i, stage.path())?,
        _ => return Err("Choose an item to import.".into()),
    };
    normalize::register(task, stage.path(), &dir, item.as_ref(), path.as_deref())
}
#[tauri::command]
pub async fn import_local(app: AppHandle, path: PathBuf) -> Res<String> {
    job(app, None, Some(path), None, false).await
}
#[tauri::command]
pub async fn install(
    app: AppHandle,
    item: Entry,
    path: Option<PathBuf>,
    archive: Option<String>,
) -> Res<String> {
    job(app, Some(item), path, archive, false).await
}
#[tauri::command]
pub async fn watch_download(app: AppHandle, item: Entry) -> Res<String> {
    job(app, Some(item), None, None, true).await
}
async fn job(
    app: AppHandle,
    item: Option<Entry>,
    path: Option<PathBuf>,
    archive: Option<String>,
    watch_browser: bool,
) -> Res<String> {
    let (tx, rx) = mpsc::channel();
    {
        let job = app.state::<Job>();
        let mut guard = job.lock().unwrap();
        if guard.is_some() {
            return Err("Another import is running.".into());
        }
        app.state::<Data>()
            .pending_transfers
            .store(true, std::sync::atomic::Ordering::Release);
        *guard = Some(tx);
    }
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        process(
            &Task { app: &handle, rx },
            item,
            path,
            archive,
            watch_browser,
        )
    })
    .await;
    *app.state::<Job>().lock().unwrap() = None;
    result.map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn transfers_finished(app: AppHandle, message: String) {
    app.state::<Data>()
        .pending_transfers
        .store(false, std::sync::atomic::Ordering::Release);
    if app.state::<Job>().lock().unwrap().is_none()
        && let Some(w) = app.get_webview_window("main")
        && matches!(w.is_visible(), Ok(false))
    {
        *app.state::<Data>().notice.lock().unwrap() = Some(message);
        let _ = w.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tmp() -> PathBuf {
        let p = std::env::temp_dir().join(library::unique());
        fs::create_dir(&p).unwrap();
        p
    }
    #[test]
    fn paths() {
        for bad in [
            r"C:\Windows\a",
            r"..\a.mp4",
            "/file",
            "file:stream",
            "folder/../x",
            "../Bad",
            ".. /x",
        ] {
            assert!(!safe(bad), "{bad}")
        }
        assert!(safe("materials/a.mp4"));
    }
    #[test]
    fn project_selection() {
        let root = tmp();
        for file in ["index.html", "preview.jpg", "scene.pkg", "video.webm"] {
            fs::write(root.join(file), b"x").unwrap()
        }
        assert!(identify(&root).unwrap().path.ends_with("index.html"));
        let project = root.join("project.json");
        fs::write(&project, r#"{"file":"scene.pkg"}"#).unwrap();
        assert!(identify(&root).unwrap().path.ends_with("scene.pkg"));
        fs::write(&project, r#"{"file":"video.webm"}"#).unwrap();
        assert!(identify(&root).unwrap().path.ends_with("video.webm"));
        fs::write(&project, r#"{"file":"../oops"}"#).unwrap();
        assert!(identify(&root).is_err());
        assert!(
            media(&[root.join("video.webm"), root.join("preview.jpg")])
                .unwrap()
                .ends_with("video.webm")
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn real_scene() {
        let root = tmp();
        let pkg = root.join("scene.pkg");
        let out = root.join("output");
        let asset = fs::read("starter/Lake.mp4").unwrap();
        for name in ["../movie.mp4", "assets/movie.mp4"] {
            let mut bytes = vec![];
            let string = |s: &str| {
                [
                    (s.len() as u32).to_le_bytes().to_vec(),
                    s.as_bytes().to_vec(),
                ]
                .concat()
            };
            bytes.extend(string("PKGV0013"));
            bytes.extend(1u32.to_le_bytes());
            bytes.extend(string(name));
            bytes.extend(0u32.to_le_bytes());
            bytes.extend((asset.len() as u32).to_le_bytes());
            bytes.extend(&asset);
            fs::write(&pkg, bytes).unwrap();
            if !safe(name) {
                assert!(check_archive(&pkg).is_err())
            }
        }
        check_archive(&pkg).unwrap();
        let exe = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("RePKG.exe");
        assert!(
            Command::new(exe)
                .arg("extract")
                .arg(&pkg)
                .arg("-o")
                .arg(&out)
                .status()
                .unwrap()
                .success()
        );
        let mut list = vec![];
        files(&out, &mut list, 0).unwrap();
        assert_eq!(fs::read(media(&list).unwrap()).unwrap(), asset);
        fs::remove_dir_all(root).unwrap()
    }
}
