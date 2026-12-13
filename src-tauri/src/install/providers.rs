//! Acquisition only. Every provider hands a private staging directory to the same importer.
use super::*;
use reqwest::{Url, blocking::Client, redirect::Policy};

const PLACEHOLDER: &str = "{publishedfileid}";
pub(crate) fn endpoint(template: &str, id: &str, app: u32, mirror: bool) -> Res<Url> {
    let template = template.trim();
    if template.len() > 3072 || template.chars().any(|c| c.is_control() || c == '\\') {
        return Err("Invalid endpoint URL.".into());
    }
    if mirror && !template.contains(PLACEHOLDER) {
        return Err(
            "The download source must include {publishedfileid} in its path or query.".into(),
        );
    }
    let (scheme, rest) = template
        .split_once("://")
        .ok_or("Use an HTTP or HTTPS URL.")?;
    if !matches!(scheme, "https" | "http")
        || rest
            .split(['/', '?', '#'])
            .next()
            .is_none_or(|s| s.is_empty() || s.contains(['{', '}', '@']))
    {
        return Err("Use a fixed HTTP or HTTPS host without login details.".into());
    }
    let text = template
        .replace(PLACEHOLDER, id)
        .replace("{appid}", &app.to_string());
    if text.contains(['{', '}']) {
        return Err("Only {publishedfileid} and {appid} are supported.".into());
    }
    let u = Url::parse(&text).map_err(|_| "Invalid provider URL.")?;
    if u.host_str().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || mirror && u.fragment().is_some()
    {
        return Err("Invalid provider URL or embedded login details.".into());
    }
    Ok(u)
}
pub(crate) fn validate_entry(item: &Entry) -> Res<()> {
    if !APPS.contains(&item.app)
        || item
            .id
            .parse::<u64>()
            .ok()
            .filter(|v| *v != 0)
            .map(|v| v.to_string())
            .as_ref()
            != Some(&item.id)
    {
        return Err("Invalid Workshop item.".into());
    }
    Ok(())
}
enum Strategy {
    Depot,
    Mirror,
}
fn strategy(app: u32) -> Res<Strategy> {
    match app {
        2003310 | 672870 => Ok(Strategy::Depot),
        431960 => Ok(Strategy::Mirror),
        _ => Err("Unknown Workshop source.".into()),
    }
}
fn access_failure(e: &str) -> bool {
    e.starts_with("Access denied")
        || e.starts_with("No accessible Workshop")
        || e.starts_with("Anonymous download failed")
}
fn free_attempts<F>(credentials: Option<(String, String)>, mut try_once: F) -> Res<()>
where
    F: FnMut(Option<(&str, &str)>) -> Res<()>,
{
    match try_once(None) {
        Err(reason) if access_failure(&reason) => {
            let Some((user, password)) = credentials else {
                return Err("Steam refused anonymous access or did not return a manifest. Add a free Steam login in Settings and retry, or import a file.".into());
            };
            try_once(Some((&user, &password)))
        }
        result => result,
    }
}
pub(super) fn acquire(task: &Task, i: &Entry, staging: &Path) -> Res<PathBuf> {
    let data = task.app.state::<Data>();
    let public_error = match public::acquire(task, i, staging) {
        Ok(Some(dir)) => return Ok(dir),
        Ok(None) => None,
        Err(e) if e.contains("canceled") => return Err(e),
        Err(e) => Some(e),
    };
    task.check()?;
    match strategy(i.app)? {
        Strategy::Depot => {
            let creds = {
                let s = data.secrets.lock().unwrap();
                (!s.username.is_empty() && !s.password.is_empty())
                    .then(|| (s.username.clone(), s.password.clone()))
            };
            let exe = bin("DepotDownloader")?;
            let mut payload = PathBuf::new();
            free_attempts(creds, |login| {
                task.check()?;
                let dir = staging.join(if login.is_some() {
                    "account"
                } else {
                    "anonymous"
                });
                fs::create_dir(&dir).map_err(|e| e.to_string())?;
                let mut cmd = Command::new(&exe);
                cmd.current_dir(&data.root)
                    .arg("-app")
                    .arg(i.app.to_string())
                    .arg("-pubfile")
                    .arg(&i.id)
                    .arg("-dir")
                    .arg(&dir);
                // In DepotDownloader 3.4 omitting -username selects anonymous mode.
                let password = if let Some((user, password)) = login {
                    task.emit("Retrying with your Steam account…", None, false);
                    cmd.arg("-username").arg(user);
                    password
                } else {
                    task.emit("Connecting anonymously to Steam…", None, false);
                    ""
                };
                run(task, &mut cmd, password, false)?;
                let mut downloaded = Vec::new();
                files(&dir, &mut downloaded, 0)?;
                if downloaded.is_empty() {
                    return Err(
                        "No accessible Workshop files. Check the item and your login.".into(),
                    );
                }
                payload = dir;
                Ok(())
            })?;
            Ok(payload)
        }
        Strategy::Mirror => {
            let template = data.secrets.lock().unwrap().mirror.clone();
            if template.is_empty() {
                return Err(public_error.unwrap_or_else(||"No direct file or matching creator project was found. Try an assisted download or import a local copy.".into()));
            }
            let url = endpoint(&template, &i.id, i.app, true)?;
            let dir = staging.join("mirror");
            fs::create_dir(&dir).map_err(|e| e.to_string())?;
            task.emit("Contacting your mirror…", None, false);
            receive(url, &dir, false, |progress| {
                task.check()?;
                task.emit("Receiving wallpaper…", progress, false);
                Ok(())
            })?;
            Ok(dir)
        }
    }
}
fn format(bytes: &[u8]) -> Res<&'static str> {
    if bytes.starts_with(b"PK\x03\x04") {
        Ok("zip")
    } else if bytes.get(4..7) == Some(b"PKG") {
        Ok("pkg")
    } else if bytes.get(4..8) == Some(b"ftyp") {
        Ok("mp4")
    } else if bytes.starts_with(&[26, 69, 223, 163]) {
        Ok("webm")
    } else if bytes.starts_with(b"GIF8") {
        Ok("gif")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok("png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Ok("jpg")
    } else {
        Err(
            "The source returned an unsupported file. A ZIP, scene or media file is required."
                .into(),
        )
    }
}
pub(super) fn receive(
    url: Url,
    dir: &Path,
    public: bool,
    mut progress: impl FnMut(Option<f32>) -> Res<()>,
) -> Res<()> {
    // A dedicated client never carries Steam keys, cookies, or account credentials.
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(if public { 600 } else { 120 }))
        .redirect(Policy::custom(move |a| {
            if public
                || a.previous().len() >= 5
                || !matches!(a.url().scheme(), "http" | "https")
                || a.url().password().is_some()
                || !a.url().username().is_empty()
                || a.previous()
                    .last()
                    .is_some_and(|u| u.scheme() == "https" && a.url().scheme() == "http")
            {
                a.stop()
            } else {
                a.follow()
            }
        }))
        .build()
        .map_err(|_| "Cannot initialize the download client.")?;
    let mut res = client.get(url).send().map_err(|e| {
        if e.is_timeout() {
            "The download source timed out."
        } else {
            "The download source is unreachable. Check the address or your connection."
        }
    })?;
    match res.status().as_u16() {
        200 => (),
        429 => {
            let wait = res
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok());
            return Err(wait.map_or_else(
                || "Download rate limit reached. Try again later.".into(),
                |n| format!("Download rate limit reached. Try again in {n} seconds."),
            ));
        }
        401 | 403 => return Err("The download source denied access to this file.".into()),
        404 => return Err("This item is unavailable from this source.".into()),
        code => return Err(format!("The download source returned HTTP {code}.")),
    }
    let total = res.content_length();
    if total.is_some_and(|v| v > MAX_BYTES) {
        return Err("Download exceeds the import limit.".into());
    }
    let path = dir.join("incoming.part");
    let mut file = File::create_new(&path).map_err(|e| e.to_string())?;
    let mut n = 0u64;
    let mut buf = vec![0; 128 * 1024];
    let mut last = None;
    loop {
        let count = res
            .read(&mut buf)
            .map_err(|_| "The transfer timed out or was interrupted.")?;
        if count == 0 {
            break;
        }
        n += count as u64;
        if n > MAX_BYTES {
            return Err("Download exceeds the import limit.".into());
        }
        file.write_all(&buf[..count]).map_err(|e| e.to_string())?;
        let step = total.filter(|v| *v > 0).map(|v| (n * 100 / v).min(100));
        if step != last || step.is_none() && n % (1024 * 1024) < count as u64 {
            progress(step.map(|v| v as f32))?;
            last = step
        }
    }
    if total.is_some_and(|v| v != n) || n == 0 {
        return Err("The download source returned an empty or incomplete file.".into());
    }
    drop(file);
    let mut file = File::open(&path).map_err(|e| e.to_string())?;
    let mut head = [0; 16];
    let count = file.read(&mut head).map_err(|e| e.to_string())?;
    let ext = format(&head[..count])?;
    drop(file);
    fs::rename(path, dir.join(format!("wallpaper.{ext}"))).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes_and_fallback() {
        assert!(matches!(strategy(431960), Ok(Strategy::Mirror)));
        for app in [2003310, 672870] {
            assert!(matches!(strategy(app), Ok(Strategy::Depot)))
        }
        let mut order = vec![];
        free_attempts(Some(("user".into(), "test".into())), |login| {
            order.push(login.is_some());
            if login.is_none() {
                Err("Access denied".into())
            } else {
                Ok(())
            }
        })
        .unwrap();
        assert_eq!(order, [false, true]);
        let mut n = 0;
        assert!(
            free_attempts(Some(("user".into(), "test".into())), |_| {
                n += 1;
                Err("Install canceled".into())
            })
            .is_err()
        );
        assert_eq!(n, 1);
    }
    #[test]
    fn templates() {
        assert_eq!(
            endpoint(
                "https://example.org/files/{appid}?id={publishedfileid}",
                "42",
                431960,
                true
            )
            .unwrap()
            .as_str(),
            "https://example.org/files/431960?id=42"
        );
        for bad in [
            "file:///C:/media",
            "https://{publishedfileid}.example/",
            "https://example.org/no-id",
            "https://u:p@example.org/?f={publishedfileid}",
        ] {
            assert!(endpoint(bad, "44", 431960, true).is_err())
        }
    }
    #[test]
    fn local_http() {
        use std::net::TcpListener;
        for (status, body, expected) in [
            ("200 OK", "PK\x03\x04example", ""),
            ("200 OK", "<html>", "unsupported"),
            ("429 Too Many Requests", "", "rate limit"),
            ("404 Not Found", "", "unavailable"),
        ] {
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let url =
                Url::parse(&format!("http://{}/download", server.local_addr().unwrap())).unwrap();
            let worker = thread::spawn(move || {
                let (mut stream, _) = server.accept().unwrap();
                let mut buf = [0; 4096];
                let _ = stream.read(&mut buf).unwrap();
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            });
            let dir = tempfile::tempdir().unwrap();
            let result = receive(url, dir.path(), false, |_| Ok(()));
            worker.join().unwrap();
            if expected.is_empty() {
                result.unwrap();
                assert_eq!(
                    fs::read(dir.path().join("wallpaper.zip")).unwrap(),
                    body.as_bytes()
                );
            } else {
                assert!(result.unwrap_err().contains(expected))
            }
        }
    }
}
