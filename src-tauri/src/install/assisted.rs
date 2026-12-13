//! An optional, user-operated Workshop ZIP download. This window has no
//! Drift IPC permissions. Verification and file selection stay on the site.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    Url, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    webview::{DownloadEvent, NewWindowResponse},
};

fn provider(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url
            .host_str()
            .is_some_and(|h| h == "manifestdex.com" || h.ends_with(".manifestdex.com"))
}

fn allowed_file(url: &Url, path: &Path) -> bool {
    let origin = if url.scheme() == "blob" {
        Url::parse(url.path()).ok()
    } else {
        Some(url.clone())
    };
    origin.as_ref().is_some_and(provider)
        && path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
}

fn check_id(json: &serde_json::Value, id: &str) -> Res<()> {
    let matches = match &json["workshopid"] {
        serde_json::Value::String(s) => s == id,
        serde_json::Value::Number(n) => n.to_string() == id,
        _ => false,
    };
    if !matches {
        return Err("The ZIP has no matching Workshop ID. Check the item and select all files, or import a trusted copy separately via Library.".into());
    }
    Ok(())
}

fn validate(root: &Path, id: &str) -> Res<()> {
    let p = identify(root)?;
    check_id(&p.json, id)?;
    let file = p.json["file"]
        .as_str()
        .filter(|f| safe(f))
        .ok_or("The project has no usable entry file. Select the entire wallpaper ZIP.")?;
    if !p.path.ends_with(file) || (!pkg(&p.path) && library::kind(&p.path).is_none()) {
        return Err("The ZIP is incomplete. Select all project files and download one ZIP.".into());
    }
    Ok(())
}

pub(super) fn acquire(task: &Task, item: &Entry, stage: &Path) -> Res<PathBuf> {
    if item.app != 431960 {
        return Err("This download option supports Wallpaper Engine items only.".into());
    }
    task.check()?;
    let url = Url::parse(&format!(
        "https://manifestdex.com/workshop/downloader/{}",
        item.id
    ))
    .map_err(|_| "Invalid Workshop URL.")?;
    let zip = stage.join("workshop.zip");
    let target = zip.clone();
    let (tx, rx) = mpsc::channel::<Res<()>>();
    let done = tx.clone();
    let started = AtomicBool::new(false);
    let label = format!("workshop-{}", library::unique());
    task.emit(
        "Complete verification and choose ZIP selected in the download window.",
        None,
        false,
    );
    let receive = move |event: DownloadEvent<'_>| match event {
        DownloadEvent::Requested { url, destination } => {
            if started.load(Ordering::Acquire) {
                return false;
            }
            if !allowed_file(&url, destination) {
                let _ = done.send(Err("Only a full ZIP from ManifestDeX can be received here. For other files, use the browser option.".into()));
                return false;
            }
            if started.swap(true, Ordering::AcqRel) {
                return false;
            }
            *destination = target.clone();
            true
        }
        DownloadEvent::Finished { success, path, .. } => {
            if started.load(Ordering::Acquire) && path.as_ref().is_none_or(|p| p == &target) {
                let result = if success {
                    Ok(())
                } else {
                    Err("ZIP download interrupted. Try again or use your browser.".into())
                };
                let _ = done.send(result);
            }
            true
        }
        _ => false,
    };
    let window = WebviewWindowBuilder::new(task.app, &label, WebviewUrl::External(url))
        .title(format!(
            "ManifestDeX · Workshop {} · Select all files and download as ZIP",
            item.id
        ))
        .inner_size(980., 740.)
        .min_inner_size(680., 480.)
        .incognito(true)
        .disable_drag_drop_handler()
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_navigation(|u| {
            provider(u) && (u.path().starts_with("/workshop/") || u.path().starts_with("/cdn-cgi/"))
        })
        .on_download(move |_, event| receive(event))
        .build()
        .map_err(|_| "Could not open the download window. Try the browser option.")?;
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            let _ = tx.send(Err(
                "Download window closed. If verification failed, use the browser option.".into(),
            ));
        }
    });
    let start = Instant::now();
    let result = loop {
        if let Err(e) = task.check() {
            break Err(e);
        }
        if start.elapsed() > Duration::from_secs(1200) {
            break Err("Download timed out. Please try again.".into());
        }
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(value) => break value,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                break Err("Download window closed.".into());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
        }
    };
    let _ = window.destroy();
    result?;
    task.check()?;
    task.emit("Checking the ZIP and Workshop ID…", None, false);
    let root = normalize::stage_local(&zip, stage, &|| task.check())?;
    validate(&root, &item.id)?;
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restrict_downloads() {
        let path = Path::new("Item.ZIP");
        for s in [
            "https://manifestdex.com/files/123",
            "blob:https://manifestdex.com/abc",
            "https://api.manifestdex.com/file",
        ] {
            let url = Url::parse(s).unwrap();
            assert!(allowed_file(&url, path));
            assert!(!allowed_file(&url, Path::new("foo.zip.exe")));
        }
        for s in [
            "https://manifestdex.com.other.example/foo",
            "blob:https://other.example/a",
            "http://manifestdex.com/d",
            "file:///a.zip",
        ] {
            assert!(!allowed_file(&Url::parse(s).unwrap(), path));
        }
    }
    #[test]
    fn workshop_identity() {
        use serde_json::json;
        assert!(check_id(&json!({"workshopid":123}), "123").is_ok());
        assert!(check_id(&json!({"workshopid":"123"}), "123").is_ok());
        assert!(check_id(&json!({"workshopid":"124"}), "123").is_err());
        assert!(check_id(&json!({}), "123").is_err());
    }
}
