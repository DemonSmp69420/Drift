//! A single browser handoff. Subscribe before opening the browser, ignore
//! existing names and never move or delete anything in the user's Downloads.
use super::*;
use std::{
    collections::{HashMap, HashSet},
    os::windows::fs::OpenOptionsExt,
};
use windows::{
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Storage::FileSystem::{
            FILE_NOTIFY_CHANGE_FILE_NAME, FindCloseChangeNotification,
            FindFirstChangeNotificationW, FindNextChangeNotification,
        },
        System::Threading::WaitForSingleObject,
    },
    core::HSTRING,
};

const LIMIT: Duration = Duration::from_secs(30 * 60);
const SETTLE: Duration = Duration::from_secs(3);
const CANCELLED: &str = "Install canceled";
const UNAVAILABLE: &str = "Cannot watch Windows Downloads. Choose the downloaded file manually.";

struct Notifications(HANDLE);
impl Notifications {
    fn new(folder: &Path) -> Res<Self> {
        let name = HSTRING::from(folder.as_os_str());
        unsafe { FindFirstChangeNotificationW(&name, false, FILE_NOTIFY_CHANGE_FILE_NAME) }
            .map(Self)
            .map_err(|_| UNAVAILABLE.into())
    }
    fn changed(&self) -> Res<bool> {
        match unsafe { WaitForSingleObject(self.0, 0) } {
            WAIT_OBJECT_0 => {
                // Rearm first so renames during enumeration are not lost.
                unsafe { FindNextChangeNotification(self.0) }.map_err(|_| UNAVAILABLE)?;
                Ok(true)
            }
            WAIT_TIMEOUT => Ok(false),
            _ => Err(UNAVAILABLE.into()),
        }
    }
}
impl Drop for Notifications {
    fn drop(&mut self) {
        unsafe {
            let _ = FindCloseChangeNotification(self.0);
        }
    }
}

fn is_zip(p: &Path) -> bool {
    p.extension().is_some_and(|s| s.eq_ignore_ascii_case("zip"))
}
fn supported(p: &Path) -> bool {
    is_zip(p) || pkg(p) || matches!(library::kind(p), Some("Image" | "Video"))
}
fn names(folder: &Path) -> Res<HashSet<PathBuf>> {
    let mut paths = HashSet::<PathBuf>::new();
    for e in fs::read_dir(folder).map_err(|_| UNAVAILABLE)? {
        let path = e.map_err(|_| UNAVAILABLE)?.path();
        if supported(&path) {
            paths.insert(path);
        }
    }
    Ok(paths)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp(u64, u64, u64);
fn stamp(meta: &fs::Metadata) -> Option<Stamp> {
    (meta.is_file() && meta.file_attributes() & 0x400 == 0)
        .then(|| Stamp(meta.len(), meta.last_write_time(), meta.creation_time()))
}
fn locked(path: &Path, expected: Stamp) -> Option<File> {
    // Deny writes and replacement from inspection through the managed copy.
    let file = File::options()
        .read(true)
        .share_mode(1)
        .custom_flags(0x00200000)
        .open(path)
        .ok()?;
    (stamp(&file.metadata().ok()?)? == expected).then_some(file)
}

#[derive(Debug, PartialEq, Eq)]
enum Match {
    Exact,
    Ask,
    Skip,
}
fn inspect(file: &File, id: &str) -> Match {
    let Ok(mut zip) = zip::ZipArchive::new(file) else {
        return Match::Skip;
    };
    if zip.len() > MAX_FILES {
        return Match::Skip;
    }
    let mut metadata = None;
    let mut playable = false;
    for (idx, name) in zip.file_names().enumerate() {
        let Ok(name) = name else { return Match::Skip };
        let path = Path::new(&*name);
        if path
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("project.json"))
        {
            if metadata.is_some() {
                return Match::Skip;
            }
            metadata = Some(idx);
        }
        playable |= pkg(path) || library::kind(path).is_some();
    }
    if !playable {
        return Match::Skip;
    }
    let Some(idx) = metadata else {
        return Match::Ask;
    };
    let Ok(entry) = zip.by_index(idx) else {
        return Match::Skip;
    };
    if entry.is_symlink() || entry.encrypted() || entry.size() > 4_000_000 {
        return Match::Skip;
    }
    let mut text = String::new();
    if entry.take(4_000_001).read_to_string(&mut text).is_err() || text.len() > 4_000_000 {
        return Match::Skip;
    }
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}'))
    else {
        return Match::Skip;
    };
    if !doc.is_object() || normalize::check_workshop_id(&doc, id).is_err() {
        return Match::Skip;
    }
    if doc.get("workshopid").is_none() || doc.get("file").is_none() {
        return Match::Ask;
    }
    Match::Exact
}

struct Pending {
    stamp: Stamp,
    since: Instant,
    prompt: Option<String>,
}
fn update(
    pending: &mut HashMap<PathBuf, Pending>,
    path: &Path,
    current: Stamp,
    now: Instant,
) -> bool {
    let entry = pending.entry(path.to_path_buf()).or_insert(Pending {
        stamp: current,
        since: now,
        prompt: None,
    });
    if entry.stamp != current {
        *entry = Pending {
            stamp: current,
            since: now,
            prompt: None,
        };
    }
    current.0 > 0
        && current.0 <= MAX_BYTES
        && now.duration_since(entry.since) >= SETTLE
        && entry.prompt.is_none()
}

fn progress(task: &Task, prompt: Option<(&str, &Path)>) {
    let candidate = prompt.map(|(token, path)| {
        serde_json::json!({
            "token": token,"name":path.file_name().unwrap_or_default().to_string_lossy()
        })
    });
    let message = if prompt.is_some() {
        "No confirmed project ID. Import this file for the selected wallpaper?"
    } else {
        "Waiting for a matching file in Windows Downloads…"
    };
    let _ = task.app.emit_to(
        "main",
        "progress",
        serde_json::json!({
            "watching":true,"candidate":candidate,"percent":null,"message":message
        }),
    );
}

pub(super) fn acquire(task: &Task, item: &Entry, stage: &Path) -> Res<PathBuf> {
    let folder = task.app.path().download_dir().map_err(|_| UNAVAILABLE)?;
    let events = Notifications::new(&folder)?;
    let mut ignored = names(&folder)?;
    let mut pending = HashMap::<PathBuf, Pending>::new();
    let session = library::unique();
    let mut sequence = 0u64;
    let mut previous_prompt: Option<String> = None;
    let mut paths = HashSet::<PathBuf>::new();
    task.check()?;
    crate::settings::open_provider(
        task.app.state(),
        item.clone(),
        crate::settings::Provider::Downloader,
    )?;
    progress(task, None);
    let start = Instant::now();
    while start.elapsed() < LIMIT {
        let mut approved: Option<(PathBuf, Stamp)> = None;
        match task.rx.recv_timeout(Duration::from_millis(750)) {
            Ok(Action::Cancel) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(CANCELLED.into());
            }
            Ok(Action::Decide(token, yes)) => {
                if let Some((path, entry)) = pending
                    .iter()
                    .find(|(_, e)| e.prompt.as_ref() == Some(&token))
                {
                    if yes {
                        approved = Some((path.clone(), entry.stamp));
                    } else {
                        ignored.insert(path.clone());
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if events.changed()? {
            paths = names(&folder)?.difference(&ignored).cloned().collect();
        }
        paths.retain(|p| !ignored.contains(p));
        pending.retain(|p, _| paths.contains(p));
        for path in &paths {
            let Some(current) = path.symlink_metadata().ok().and_then(|m| stamp(&m)) else {
                pending.remove(path);
                continue;
            };
            let accepted = approved
                .as_ref()
                .is_some_and(|(p, s)| p == path && *s == current);
            if !update(&mut pending, path, current, Instant::now()) && !accepted {
                continue;
            }
            let Some(file) = locked(path, current) else {
                if accepted {
                    pending.remove(path);
                }
                continue;
            };
            let result = if is_zip(path) {
                inspect(&file, &item.id)
            } else {
                Match::Ask
            };
            match result {
                Match::Skip => {
                    ignored.insert(path.clone());
                }
                Match::Ask if !accepted => {
                    if let Some(entry) = pending.get_mut(path) {
                        sequence += 1;
                        entry.prompt = Some(format!("{session}-{sequence}"));
                    }
                }
                _ => {
                    task.check()?;
                    task.emit("Importing browser download…", None);
                    let root = normalize::stage_local(path, stage, &|| task.check())?;
                    drop(file);
                    return if result == Match::Exact {
                        public::verified_root(&root, &item.id)
                    } else {
                        Ok(root)
                    };
                }
            }
        }
        let prompt = pending
            .iter()
            .filter_map(|(path, p)| p.prompt.as_deref().map(|token| (token, path.as_path())))
            .min_by(|a, b| a.0.cmp(b.0));
        let key = prompt.map(|(token, _)| token.to_owned());
        if previous_prompt != key {
            progress(task, prompt);
            previous_prompt = key;
        }
    }
    Err(
        "Stopped watching Downloads after 30 minutes. Choose the completed file to import it."
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_final_names() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        for name in [
            "old.zip",
            "sample.zip.crdownload",
            "file.webm.part",
            "test.exe",
        ] {
            fs::write(dir.join(name), b"x").unwrap();
        }
        let before = names(dir).unwrap();
        assert_eq!(before.len(), 1);
        fs::rename(dir.join("sample.zip.crdownload"), dir.join("new.ZIP")).unwrap();
        let added: Vec<_> = names(dir).unwrap().difference(&before).cloned().collect();
        assert_eq!(added, vec![dir.join("new.ZIP")]);
    }

    #[test]
    fn writing_restarts_the_wait_and_invalidates_approval() {
        let now = Instant::now();
        let mut files = HashMap::new();
        let path = Path::new("wallpaper.mp4");
        assert!(!update(&mut files, path, Stamp(1, 1, 1), now));
        assert!(!update(&mut files, path, Stamp(2, 2, 1), now + SETTLE));
        assert!(update(
            &mut files,
            path,
            Stamp(2, 2, 1),
            now + SETTLE + SETTLE
        ));
        files.get_mut(path).unwrap().prompt = Some("old".into());
        assert!(!update(
            &mut files,
            path,
            Stamp(3, 3, 1),
            now + SETTLE + SETTLE
        ));
        assert!(files[path].prompt.is_none());
    }

    #[test]
    fn only_an_exact_project_can_be_added_silently() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("received.zip");
        for (metadata, expected) in [
            (r#"{"workshopid":"42","file":"a.mp4"}"#, Match::Exact),
            (r#"{"workshopid":43,"file":"a.mp4"}"#, Match::Skip),
            (r#"{"file":"a.mp4"}"#, Match::Ask),
        ] {
            let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
            for (name, content) in [
                ("project/project.json", metadata),
                ("project/a.mp4", "sample"),
            ] {
                writer
                    .start_file(name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                writer.write_all(content.as_bytes()).unwrap();
            }
            drop(writer.finish().unwrap());
            assert_eq!(inspect(&File::open(&path).unwrap(), "42"), expected);
        }
    }
}
