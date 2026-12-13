//! All paths here are private to a single job. The original source is read-only.
use super::*;

fn ext(path: &Path, kind: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(kind))
}
fn path_error(e: std::io::Error) -> String {
    format!("Could not process wallpaper files. {e}")
}
fn transfer(from: &mut impl Read, to: &Path, limit: u64, check: &impl Fn() -> Res<()>) -> Res<u64> {
    let mut output = File::create_new(to).map_err(path_error)?;
    let mut buf = vec![0; 128 * 1024];
    let mut count = 0u64;
    loop {
        check()?;
        let n = from.read(&mut buf).map_err(path_error)?;
        if n == 0 {
            break;
        }
        count += n as u64;
        if count > limit {
            return Err("Import exceeds the file size limit.".into());
        }
        output.write_all(&buf[..n]).map_err(path_error)?;
    }
    Ok(count)
}
fn unzip(path: &Path, out: &Path, check: &impl Fn() -> Res<()>) -> Res<()> {
    let f = File::open(path).map_err(path_error)?;
    if f.metadata().map_err(path_error)?.len() > MAX_BYTES {
        return Err("ZIP exceeds the import limit.".into());
    }
    let mut zip = zip::ZipArchive::new(f)
        .map_err(|_| "Invalid ZIP archive. Download a complete ZIP and try again.")?;
    if zip.len() > MAX_FILES {
        return Err("ZIP contains too many entries.".into());
    }
    let mut remaining = MAX_BYTES;
    for index in 0..zip.len() {
        check()?;
        let mut entry=zip.by_index(index).map_err(|_|"Cannot open ZIP entry. Check that the ZIP is unencrypted and uses a supported compression method.")?;
        if entry.encrypted() || entry.is_symlink() || entry.enclosed_name().is_none() {
            return Err("Unsafe or encrypted ZIP entry.".into());
        }
        let name = entry
            .name()
            .map_err(|_| "Invalid ZIP filename.")?
            .into_owned();
        let name = name.trim_end_matches(['/', '\\']);
        if name == "." && entry.is_dir() {
            continue;
        }
        if !safe(name) {
            return Err("Unsafe ZIP entry path.".into());
        }
        let dest = out.join(name);
        if entry.is_dir() {
            fs::create_dir_all(&dest).map_err(path_error)?;
            continue;
        }
        let size = entry.size();
        if size > remaining {
            return Err("Expanded ZIP is larger than 8 GiB.".into());
        }
        fs::create_dir_all(dest.parent().unwrap()).map_err(path_error)?;
        let n = transfer(&mut entry, &dest, size, check)?;
        if n != size {
            return Err("ZIP entry ended unexpectedly.".into());
        }
        remaining -= n;
    }
    Ok(())
}
pub(super) fn stage_local(
    source: &Path,
    stage: &Path,
    check: &impl Fn() -> Res<()>,
) -> Res<PathBuf> {
    let meta = source.symlink_metadata().map_err(path_error)?;
    if meta.file_attributes() & 0x400 != 0 {
        return Err("Choose an original file or folder instead of a link.".into());
    }
    let target = stage.join("local");
    fs::create_dir(&target).map_err(path_error)?;
    if meta.is_dir() {
        if stage
            .canonicalize()
            .map_err(path_error)?
            .starts_with(source.canonicalize().map_err(path_error)?)
        {
            return Err("Choose a single wallpaper folder outside Drift’s data directory.".into());
        }
        let mut list = vec![];
        files(source, &mut list, 0)?;
        let mut remaining = MAX_BYTES;
        for p in list {
            let relative = p.strip_prefix(source).map_err(|_| "Invalid source path")?;
            if !safe(&relative.to_string_lossy()) {
                return Err("Unsupported path in wallpaper folder.".into());
            }
            let dest = target.join(relative);
            fs::create_dir_all(dest.parent().unwrap()).map_err(path_error)?;
            remaining -= transfer(
                &mut File::open(p).map_err(path_error)?,
                &dest,
                remaining,
                check,
            )?;
        }
    } else if ext(source, "zip") {
        unzip(source, &target, check)?;
    } else {
        if !pkg(source) && library::kind(source).is_none() {
            return Err("Choose a ZIP, PKG, media file, or wallpaper folder.".into());
        }
        let dest = target.join(source.file_name().ok_or("Invalid filename")?);
        transfer(
            &mut File::open(source).map_err(path_error)?,
            &dest,
            MAX_BYTES,
            check,
        )?;
    }
    Ok(target)
}
fn expand(dir: &Path, stage: &Path, task: &Task) -> Res<PathBuf> {
    let mut list = vec![];
    files(dir, &mut list, 0)?;
    let zips: Vec<_> = list.iter().filter(|p| ext(p, "zip")).collect();
    if zips.len() == 1
        && !list
            .iter()
            .any(|p| pkg(p) || library::kind(p) == Some("Video") || p.ends_with("index.html"))
    {
        task.emit("Unpacking ZIP…", None);
        let out = stage.join("unpacked");
        fs::create_dir(&out).map_err(path_error)?;
        unzip(zips[0], &out, &|| task.check())?;
        Ok(out)
    } else {
        Ok(dir.to_owned())
    }
}
fn relative(dir: &Path, p: &Path) -> Res<String> {
    let name = p
        .strip_prefix(dir)
        .map_err(|_| "The entry is outside the wallpaper folder.")?
        .to_str()
        .ok_or("Unsupported filename.")?
        .replace('\\', "/");
    if !safe(&name) {
        return Err("Unsupported wallpaper entry path.".into());
    }
    Ok(name)
}
fn title(json: &serde_json::Value) -> Option<String> {
    let value = &json["title"];
    value
        .as_str()
        .or_else(|| value["en"].as_str())
        .or_else(|| value.as_object()?.values().find_map(|s| s.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(300).collect())
}
// A browser download may lack Workshop metadata (e.g. a loose video).
// Reject conflicting IDs before unpacking a scene or linking it to the listing.
pub(super) fn check_workshop_id(json: &serde_json::Value, expected: &str) -> Res<()> {
    let Some(value) = json.get("workshopid") else {
        return Ok(());
    };
    if value.as_str() == Some(expected)
        || value.as_u64().is_some_and(|id| id.to_string() == expected)
    {
        return Ok(());
    }
    Err("This project has a different Workshop ID. Check the selected file or import it separately from Library.".into())
}
fn same_file(a: &Path, b: &Path, check: &impl Fn() -> Res<()>) -> Res<bool> {
    let Ok(mut right) = File::open(b) else {
        return Ok(false);
    };
    let mut left = File::open(a).map_err(path_error)?;
    let size = left.metadata().map_err(path_error)?.len();
    if size == 0 || right.metadata().map(|m| m.len()).ok() != Some(size) {
        return Ok(false);
    }
    let mut x = vec![0; 128 * 1024];
    let mut y = vec![0; x.len()];
    loop {
        check()?;
        let n = left.read(&mut x).map_err(path_error)?;
        if n == 0 {
            return Ok(true);
        }
        if right.read_exact(&mut y[..n]).is_err() || x[..n] != y[..n] {
            return Ok(false);
        }
    }
}
pub(super) fn register(
    task: &Task,
    stage: &Path,
    dir: &Path,
    entry: Option<&Entry>,
    original: Option<&Path>,
) -> Res<String> {
    let data = task.app.state::<Data>();
    task.check()?;
    task.emit("Reading project metadata…", None);
    let dir = expand(dir, stage, task)?;
    let mut project = identify(&dir)?;
    if let Some(item) = entry {
        check_workshop_id(&project.json, &item.id)?;
    }
    let was_scene = pkg(&project.path);
    if was_scene {
        let out = dir.join(format!("drift-assets-{}", library::unique()));
        fs::create_dir(&out).map_err(path_error)?;
        task.emit("Extracting scene assets…", None);
        run_extractor(task, &mut extract_cmd(&project.path, &out)?)?;
        let mut candidates = vec![];
        files(&out, &mut candidates, 0)?;
        project.path = media(&candidates)
            .or_else(|| project.preview.clone())
            .ok_or("No playable video or image was found inside this scene.")?;
    }
    task.check()?;
    let mut item = library::local(project.path.clone())?;
    if matches!(item.kind.as_str(), "Video" | "Image") && !was_scene && entry.is_none() {
        let existing = data.items.lock().unwrap().clone();
        for other in existing.iter().filter(|i| i.kind == item.kind) {
            if same_file(&project.path, &other.path, &|| task.check())? {
                return Ok(other.id.clone());
            }
        }
    }
    if item.size == 0 {
        return Err("The wallpaper entry is empty.".into());
    }
    let source_name = original
        .and_then(|p| p.file_stem())
        .map(|n| n.to_string_lossy().into_owned());
    item.title = title(&project.json)
        .or_else(|| {
            entry
                .map(|i| i.title.trim().to_owned())
                .filter(|s| !s.is_empty())
        })
        .or(source_name)
        .unwrap_or(item.title);
    if let Some(e) = entry {
        item.id = e.id.clone();
        item.app = e.app;
        item.author = e.author.clone();
        if item.author.is_empty() {
            item.author = "Steam Workshop".into()
        }
    }
    item.origin = original.map(Path::to_path_buf);
    let name = relative(&dir, &project.path)?;
    let kind = match item.kind.as_str() {
        "Video" => "video",
        "Image" => "image",
        "Web" => "web",
        _ => return Err("Unknown wallpaper type.".into()),
    };
    let mut json = if project.root {
        project.json
    } else {
        serde_json::json!({})
    };
    json["title"] = serde_json::json!(item.title);
    json["type"] = serde_json::json!(kind);
    json["file"] = serde_json::json!(name);
    if was_scene {
        json["driftOriginalType"] = serde_json::json!("scene")
    }
    if let Some(preview) = &project.preview {
        json["preview"] = serde_json::json!(relative(&dir, preview)?)
    }
    fs::write(
        dir.join("project.json"),
        serde_json::to_vec_pretty(&json).map_err(|e| e.to_string())?,
    )
    .map_err(path_error)?;
    let mut list = vec![];
    files(&dir, &mut list, 0)?;
    item.size = 0;
    for p in list {
        task.check()?;
        item.size += p.metadata().map_err(path_error)?.len();
        if item.size > MAX_BYTES {
            return Err("Wallpaper exceeds the 8 GiB library limit.".into());
        }
    }
    let library = stage.parent().ok_or("Missing library folder")?;
    let mut dest = library.join(&item.id);
    if dest.exists() {
        dest = library.join(format!("{}-{}", item.id, library::unique()))
    }
    item.path = dest.join(name);
    task.emit("Adding to library…", None);
    let thumb_id = library::unique();
    item.thumb = project
        .preview
        .as_ref()
        .and_then(|p| library::thumb(&data.root, &thumb_id, p))
        .or_else(|| {
            (kind != "web")
                .then(|| library::thumb(&data.root, &thumb_id, &project.path))
                .flatten()
        });
    let id = item.id.clone();
    let thumb = item.thumb.clone();
    let result = (|| {
        task.check()?;
        fs::rename(&dir, &dest).map_err(path_error)?;
        if let Err(e) = data.edit(|items| {
            if items.iter().any(|x| x.id == id) {
                return Err("Already installed.".into());
            }
            items.insert(0, item);
            Ok(())
        }) {
            fs::rename(&dest, &dir)
                .map_err(|_| format!("{e}. Could not roll back {}", dest.display()))?;
            return Err(e);
        }
        Ok(())
    })();
    if result.is_err()
        && let Some(path) = thumb
    {
        let _ = fs::remove_file(path);
    }
    result?;
    task.emit("Installed", Some(100.));
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn archive(root: &Path, name: &str) -> PathBuf {
        let path = root.join("fixture.zip");
        let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"test").unwrap();
        writer.finish().unwrap();
        path
    }
    #[test]
    fn duplicate_media_requires_identical_contents() {
        let temp = tempfile::tempdir().unwrap();
        let a = temp.path().join("a.mp4");
        let b = temp.path().join("b.mp4");
        fs::write(&a, b"video").unwrap();
        fs::write(&b, b"other").unwrap();
        assert!(!same_file(&a, &b, &|| Ok(())).unwrap());
        fs::copy(&a, &b).unwrap();
        assert!(same_file(&a, &b, &|| Ok(())).unwrap());
        assert!(same_file(&a, &b, &|| Err("Install canceled".into())).is_err());
    }
    #[test]
    fn browser_import_checks_declared_ids() {
        use serde_json::json;
        for doc in [
            json!({}),
            json!({"workshopid":"123"}),
            json!({"workshopid":123}),
        ] {
            assert!(check_workshop_id(&doc, "123").is_ok());
        }
        assert!(check_workshop_id(&json!({"workshopid":"321"}), "123").is_err());
    }
    #[test]
    fn nested_zip() {
        let root = tempfile::tempdir().unwrap();
        let a = archive(root.path(), "nested/index.html");
        let out = stage_local(&a, root.path(), &|| Ok(())).unwrap();
        assert_eq!(fs::read(out.join("nested/index.html")).unwrap(), b"test")
    }
    #[test]
    fn unsafe_zip() {
        let root = tempfile::tempdir().unwrap();
        let a = archive(root.path(), "../outside.txt");
        assert!(stage_local(&a, root.path(), &|| Ok(())).is_err());
        assert!(!root.path().join("outside.txt").exists())
    }
    #[test]
    fn ranking() {
        let root = tempfile::tempdir().unwrap();
        let big = root.path().join("big.jpg");
        let small = root.path().join("small.jpg");
        fs::copy("starter/Lake.jpg", &big).unwrap();
        fs::copy("starter/Grid.jpg", &small).unwrap();
        let mut s = fs::OpenOptions::new().append(true).open(&small).unwrap();
        s.write_all(&vec![0u8; 500000]).unwrap();
        assert_eq!(media(&[small, big.clone()]), Some(big));
    }
}
