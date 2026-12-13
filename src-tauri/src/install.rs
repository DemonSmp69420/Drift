use crate::{
    Data, Res, bin, library,
    steam::{APPS, Entry},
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

pub type Job = Mutex<Option<mpsc::Sender<String>>>;
#[tauri::command]
pub fn answer(job: State<Job>, code: String) -> Res<()> {
    if !code.is_empty()
        && (!(4..=10).contains(&code.len()) || !code.bytes().all(|x| x.is_ascii_alphanumeric()))
    {
        return Err("Check the Steam Guard code.".into());
    }
    job.lock()
        .unwrap()
        .as_ref()
        .ok_or("No active download")?
        .send(code)
        .map_err(|_| "Download ended".into())
}
#[derive(Serialize, Clone)]
struct Update<'a> {
    message: &'a str,
    percent: Option<f32>,
    guard: bool,
}
struct Task<'a> {
    app: &'a AppHandle,
    rx: mpsc::Receiver<String>,
}
impl Task<'_> {
    fn check(&self) -> Res<()> {
        if let Ok(v) = self.rx.try_recv()
            && v.is_empty()
        {
            return Err("Install canceled".into());
        }
        Ok(())
    }
    fn emit(&self, message: &str, percent: Option<f32>, guard: bool) {
        let _ = self.app.emit_to(
            "main",
            "progress",
            Update {
                message,
                percent,
                guard,
            },
        );
    }
}
fn percentage(s: &str) -> Option<f32> {
    let v = s
        .trim_start()
        .split_once('%')?
        .0
        .replace(',', ".")
        .parse::<f32>()
        .ok()?;
    (0.0..=100.0).contains(&v).then_some(v)
}
// Read prompts even when the CLI waits for input without printing a newline.
fn stream(mut f: impl Read + Send + 'static, tx: mpsc::SyncSender<String>) {
    thread::spawn(move || {
        let mut buf = [0u8; 2048];
        let mut line = Vec::new();
        while let Ok(n) = f.read(&mut buf) {
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                line.push(b);
                if b == b'\n' || b == b'\r' || line.ends_with(b": ") || line.len() > 4096 {
                    if line.len() > 1
                        && tx
                            .send(String::from_utf8_lossy(&line).trim().to_string())
                            .is_err()
                    {
                        return;
                    }
                    line.clear()
                }
            }
        }
        if !line.is_empty() {
            let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
        }
    });
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn send(child: &mut Child, data: &str) -> Res<()> {
    writeln!(
        child.stdin.as_mut().ok_or("Steam input unavailable")?,
        "{data}"
    )
    .map_err(|_| "Steam login closed".into())
}
fn run(task: &Task, cmd: &mut Command, password: &str, extract: bool) -> Res<()> {
    let mut process = Process(
        cmd.creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot start sidecar: {e}"))?,
    );
    let child = &mut process.0;
    crate::desktop::watch(child);
    let (tx, rx) = mpsc::sync_channel(256);
    stream(child.stdout.take().unwrap(), tx.clone());
    stream(child.stderr.take().unwrap(), tx);
    if !password.is_empty() {
        send(child, password)?
    }
    let mut last = Instant::now();
    let mut guard = false;
    let mut failure = None;
    let mut previous = -1i32;
    loop {
        if let Ok(input) = task.rx.try_recv() {
            if input.is_empty() {
                return Err("Install canceled".into());
            }
            if guard {
                send(child, &input)?;
                guard = false;
                task.emit("Checking Steam Guard…", None, false)
            }
        }
        if last.elapsed() > Duration::from_secs(300) {
            return Err(
                "No output for five minutes. Check Steam connectivity and try again.".into(),
            );
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => {
                last = Instant::now();
                let s = line.to_ascii_lowercase();
                // Never forward raw sign-in output (which can include email addresses).
                if !extract && s.contains("please enter") && s.contains("code") {
                    guard = true;
                    task.emit("Enter your Steam Guard code", None, true)
                } else if s.contains("confirm your sign in") {
                    task.emit("Approve sign-in in the Steam mobile app", None, false)
                } else if s.contains("invalidpassword") || s.contains("invalid password") {
                    failure = Some("Steam sign-in failed. Check your credentials in Settings.")
                } else if s.contains("accessdenied")
                    || s.contains("access denied")
                    || s.contains("no subscription")
                    || s.contains("no license")
                    || s.contains("requires a subscription")
                    || s.contains("not logged on")
                    || s.contains("missing license")
                    || s.contains("not available from this account")
                {
                    failure = Some(
                        "Access denied. Sign in with an account that owns this app in Settings.",
                    )
                } else if s.contains("unable to locate manifest")
                    || s.contains("not available from")
                    || s.contains("unable to get published file")
                {
                    failure = Some(
                        "No accessible Workshop manifest. Check the item and sign in under Settings if required.",
                    )
                } else if s.contains("not enough disk space") {
                    failure = Some("Check free disk space and retry.")
                } else if !guard {
                    if let Some(n) = percentage(&line) {
                        if n as i32 != previous {
                            previous = n as i32;
                            task.emit("Downloading files", Some(n), false)
                        }
                    } else if s.contains("manifest") && previous < 0 {
                        task.emit("Reading Workshop manifest…", None, false)
                    } else if s.contains("logged on") || s.contains("logged in") {
                        task.emit("Connected to Steam", None, false)
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                    if status.success() && failure.is_none() {
                        return Ok(());
                    }
                    let reason=failure.unwrap_or(if extract{"RePKG could not unpack this scene."}else if password.is_empty(){"Anonymous download failed. Check the item, then try signing in under Settings."}else{"Download failed. Check your Steam login, ownership and connection."});
                    return Err(format!("{reason} ({status})"));
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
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
mod assisted;
mod normalize;
pub(crate) mod public;

#[tauri::command]
pub(crate) async fn workshop_files(items: Option<Vec<Entry>>) -> Res<Vec<public::Listing>> {
    tauri::async_runtime::spawn_blocking(move || public::lookup(items))
        .await
        .map_err(|_| "Workshop lookup interrupted.")?
}
pub(crate) mod providers;

fn process(task: &Task, item: Option<Entry>, path: Option<PathBuf>, assisted: bool) -> Res<String> {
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
            && data
                .items
                .lock()
                .unwrap()
                .iter()
                .any(|x| x.path == *path || x.origin.as_ref() == Some(path))
        {
            return Err("Already in your library".into());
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
    let base = data.root.join("library");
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
    let dir = match (&path, &item) {
        (Some(source), _) => {
            task.emit("Preparing your files…", None, false);
            normalize::stage_local(source, stage.path(), &|| task.check())?
        }
        (None, Some(i)) if assisted => assisted::acquire(task, i, stage.path())?,
        (None, Some(i)) => providers::acquire(task, i, stage.path())?,
        _ => return Err("Choose an item to import.".into()),
    };
    normalize::register(task, stage.path(), &dir, item.as_ref(), path.as_deref())
}
#[tauri::command]
pub async fn import_local(app: AppHandle, path: PathBuf) -> Res<String> {
    job(app, None, Some(path), false).await
}
#[tauri::command]
pub async fn install(app: AppHandle, item: Entry, path: Option<PathBuf>) -> Res<String> {
    job(app, Some(item), path, false).await
}
#[tauri::command]
pub async fn assisted_install(app: AppHandle, item: Entry) -> Res<String> {
    job(app, Some(item), None, true).await
}
async fn job(
    app: AppHandle,
    item: Option<Entry>,
    path: Option<PathBuf>,
    assisted: bool,
) -> Res<String> {
    let (tx, rx) = mpsc::channel();
    {
        let job = app.state::<Job>();
        let mut guard = job.lock().unwrap();
        if guard.is_some() {
            return Err("Another import is running.".into());
        }
        *guard = Some(tx);
    }
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        process(&Task { app: &handle, rx }, item, path, assisted)
    })
    .await;
    *app.state::<Job>().lock().unwrap() = None;
    if let Some(w) = app.get_webview_window("main")
        && matches!(w.is_visible(), Ok(false))
    {
        let message = match &result {
            Ok(Ok(_)) => "Wallpaper installed and ready in your library.".to_owned(),
            Ok(Err(issue)) => issue.clone(),
            Err(_) => "Installation interrupted.".to_owned(),
        };
        *app.state::<Data>().notice.lock().unwrap() = Some(message);
        let _ = w.destroy();
    }
    result.map_err(|e| e.to_string())?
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
    fn progress() {
        assert_eq!(percentage(" 32.91% file"), Some(32.91));
        assert_eq!(percentage("07,85% filename"), Some(7.85));
        assert_eq!(percentage("1000%"), None);
        let (tx, rx) = mpsc::sync_channel(4);
        stream(&b"12.30% x\rSTEAM GUARD! Please enter code: "[..], tx);
        assert_eq!(rx.recv().unwrap(), "12.30% x");
        assert!(rx.recv().unwrap().ends_with("code:"))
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
