//! Resolve public downloads from Steam's own item details. Never accept a
//! URL from a listing as a trusted download or use a preview as the project.
use super::*;
use reqwest::{Url, blocking::Client, redirect::Policy};
use serde_json::Value;

const DETAILS: &str =
    "https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/";
// Known working snapshots. The current Steam description must still link to
// this repository. Additional projects are discovered on demand.
const PICKS: [(&str, &str, &str); 4] = [
    (
        "1748506393",
        "Delivator/WebGL-Fluid-Simulation",
        "3273172af182fe51664faad66a09f7af5e5310e3",
    ),
    (
        "1418165087",
        "unknownbyte/thematrixrain-wallpaper",
        "799d06d035cd94b08e8eac11fa5dbd26a47fb00a",
    ),
    (
        "2119347960",
        "jmdajm7/living-worlds",
        "8e5be5ac7e1de1ac1e63f373bfa892908e717ede",
    ),
    (
        "921617616",
        "programmer-Jie/4K-Circle-Audio-Visualizer",
        "a8f8d8bd4834eb9b7665c1d868d2639c19de1ad7",
    ),
];

fn client() -> Res<Client> {
    Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(Policy::none())
        .user_agent("Drift/0.7")
        .build()
        .map_err(|_| "Cannot start public lookup.".into())
}
fn json(response: reqwest::blocking::Response, limit: u64) -> Res<Value> {
    if response.status().as_u16() == 429 {
        return Err("Public lookup rate limited. Try again later.".into());
    }
    if !response.status().is_success() {
        return Err(format!(
            "Public lookup failed (HTTP {}).",
            response.status()
        ));
    }
    let mut bytes = Vec::new();
    response
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Public lookup interrupted.")?;
    if bytes.len() as u64 > limit {
        return Err("Metadata too large.".into());
    }
    serde_json::from_slice(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(&bytes))
        .map_err(|_| "Invalid public metadata.".into())
}
fn details(client: &Client, ids: &[&str]) -> Res<Vec<Value>> {
    if ids.is_empty() || ids.len() > 100 || ids.iter().any(|s| s.parse::<u64>().is_err()) {
        return Err("Invalid Workshop lookup.".into());
    }
    let mut body = format!("itemcount={}", ids.len());
    for (n, id) in ids.iter().enumerate() {
        body.push_str(&format!("&publishedfileids%5B{n}%5D={id}"));
    }
    let response = client
        .post(DETAILS)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .map_err(|_| "Could not check public Workshop files.")?;
    let mut doc = json(response, 8 * 1024 * 1024)?;
    let list = doc["response"]["publishedfiledetails"]
        .as_array_mut()
        .ok_or("Steam returned no file details.")?;
    list.retain(|v| {
        v["result"] == 1
            && v["visibility"] == 0
            && (v["banned"] == 0 || v["banned"] == false)
            && v["publishedfileid"]
                .as_str()
                .is_some_and(|s| ids.contains(&s))
    });
    Ok(std::mem::take(list))
}
pub(super) const WRONG_APP: &str =
    "This item belongs to a different Workshop. Paste a Wallpaper Engine link or ID.";
fn matches_item(v: &Value, i: &Entry) -> bool {
    v["publishedfileid"] == i.id && v["consumer_app_id"] == i.app
}
fn cdn(v: &Value) -> Option<Url> {
    let url = Url::parse(v["file_url"].as_str()?).ok()?;
    let host = url.host_str()?;
    (url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && (host.ends_with(".steamusercontent.com")
            || host.ends_with(".steamcontent.com")
            || host == "steamuserimages-a.akamaihd.net")
        && Some(url.as_str()) != v["preview_url"].as_str())
    .then_some(url)
}
// A pasted URL is scoped to one import and never saved in settings.
pub(super) fn archive_url(link: &str) -> Res<Url> {
    let link = link.trim();
    const ERROR: &str = "Paste a direct HTTPS ZIP link without login details.";
    if link.len() > 8192 || link.chars().any(|c| c.is_control() || c == '\\') {
        return Err(ERROR.into());
    }
    let mut url = Url::parse(link).map_err(|_| ERROR)?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || !url.domain().is_some_and(|h| {
            h.contains('.') && !h.ends_with(".local") && !h.ends_with(".localhost")
        })
    {
        return Err(ERROR.into());
    }
    url.set_fragment(None);
    Ok(url)
}

// Only consider explicit GitHub release ZIPs in public descriptions. Never
// request arbitrary URLs found in a Workshop item's text.
fn release_zip(v: &Value) -> Option<Url> {
    let text = v["description"].as_str()?;
    text.split("https://github.com/").skip(1).find_map(|tail| {
        let path = tail
            .split(|c: char| c.is_whitespace() || "[]()<>\"'?#".contains(c))
            .next()?
            .trim_end_matches(['.', ',']);
        let parts: Vec<_> = path.split('/').collect();
        if parts.len() != 6
            || parts[2] != "releases"
            || !matches!(
                (parts[3], parts[4]),
                ("download", _) | ("latest", "download")
            )
            || !parts[5].to_ascii_lowercase().ends_with(".zip")
            || parts.iter().any(|p| {
                p.is_empty()
                    || p.starts_with('.')
                    || !p
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.+".contains(&c))
            })
        {
            return None;
        }
        Url::parse(&format!("https://github.com/{path}")).ok()
    })
}
fn repositories(v: &Value) -> Vec<String> {
    let mut out = vec![];
    for tail in v["description"]
        .as_str()
        .unwrap_or("")
        .split("https://github.com/")
        .skip(1)
    {
        let Some((owner, tail)) = tail.split_once('/') else {
            continue;
        };
        let repo = tail
            .split(|c: char| !c.is_ascii_alphanumeric() && !"-_.".contains(c))
            .next()
            .unwrap_or("")
            .trim_end_matches('.');
        let repo = repo.strip_suffix(".git").unwrap_or(repo);
        if owner.is_empty()
            || owner.len() > 39
            || !owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || repo.is_empty()
            || repo.len() > 100
            || repo.starts_with('.')
        {
            continue;
        }
        let name = format!("{owner}/{repo}");
        if !out.contains(&name) {
            out.push(name)
        }
        if out.len() == 4 {
            break;
        }
    }
    out
}
fn pin<'a>(id: &str, repos: &'a [String]) -> Option<(&'a str, &'static str)> {
    let (_, name, sha) = PICKS.iter().find(|p| p.0 == id)?;
    repos
        .iter()
        .find(|repo| repo.eq_ignore_ascii_case(name))
        .map(|r| (r.as_str(), *sha))
}
fn project(v: &Value, id: &str) -> bool {
    let same = v["workshopid"] == id
        || v["workshopid"]
            .as_u64()
            .is_some_and(|n| n.to_string() == id);
    same && v["file"]
        .as_str()
        .is_some_and(|s| safe(s) && (library::kind(Path::new(s)).is_some() || pkg(Path::new(s))))
}
#[derive(Serialize)]
pub(crate) struct Listing {
    item: Entry,
    availability: &'static str,
}
pub(crate) fn lookup(items: Option<Vec<Entry>>) -> Res<Vec<Listing>> {
    let picks = items.is_none();
    let ids = if let Some(list) = &items {
        for i in list {
            providers::validate_entry(i)?;
        }
        list.iter().map(|i| i.id.as_str()).collect::<Vec<_>>()
    } else {
        PICKS.iter().map(|x| x.0).collect()
    };
    let mut out = vec![];
    for v in details(&client()?, &ids)? {
        let id = v["publishedfileid"].as_str().unwrap();
        let repos = repositories(&v);
        let known = pin(id, &repos).is_some();
        let item = if let Some(list) = &items {
            let Some(i) = list.iter().find(|i| matches_item(&v, i)) else {
                continue;
            };
            i.clone()
        } else {
            if !known || v["consumer_app_id"] != WALLPAPER_ENGINE {
                continue;
            }
            Entry {
                id: id.into(),
                app: WALLPAPER_ENGINE,
                title: v["title"].as_str().unwrap_or("Workshop wallpaper").into(),
                author: pin(id, &repos).unwrap().0.split('/').next().unwrap().into(),
                tags: crate::steam::tags(&v),
                preview: String::new(),
                thumb: v["preview_url"]
                    .as_str()
                    .filter(|s| s.starts_with("https://"))
                    .unwrap_or("")
                    .into(),
                size: v["file_size"]
                    .as_u64()
                    .or_else(|| v["file_size"].as_str()?.parse().ok())
                    .unwrap_or(0),
            }
        };
        let availability = if cdn(&v).is_some() {
            "steam"
        } else if known {
            "creator"
        } else if !repos.is_empty() || release_zip(&v).is_some() {
            "candidate"
        } else {
            "none"
        };
        out.push(Listing { item, availability })
    }
    if picks && out.is_empty() {
        return Err("No creator releases are available from Steam right now.".into());
    }
    Ok(out)
}
fn download(task: &Task, dir: &Path, url: Url) -> Res<()> {
    task.check()?;
    fs::create_dir(dir).map_err(|e| e.to_string())?;
    providers::receive(url, dir, true, |p| {
        task.check()?;
        task.emit("Downloading wallpaper…", p);
        Ok(())
    })
}
pub(super) fn acquire(task: &Task, item: &Entry, stage: &Path) -> Res<Option<PathBuf>> {
    task.emit("Checking public Workshop files…", None);
    let c = client()?;
    let list = details(&c, &[&item.id])?;
    task.check()?;
    // A pasted item ID carries no app ID. Verify Steam's response before
    // considering any other provider for it.
    if list
        .iter()
        .any(|v| v["publishedfileid"] == item.id && v["consumer_app_id"] != WALLPAPER_ENGINE)
    {
        return Err(WRONG_APP.into());
    }
    let Some(v) = list.iter().find(|v| matches_item(v, item)) else {
        return Ok(None);
    };
    let dir = stage.join("public");
    if let Some(url) = cdn(v) {
        download(task, &dir, url)?;
        return Ok(Some(dir));
    }
    let repos = repositories(v);
    let mut selected = pin(&item.id, &repos);
    if selected.is_none() {
        for repo in &repos {
            task.check()?;
            task.emit("Matching the creator’s project to this Workshop ID…", None);
            let Ok(response) = c
                .get(format!(
                    "https://raw.githubusercontent.com/{repo}/HEAD/project.json"
                ))
                .send()
            else {
                continue;
            };
            if let Ok(doc) = json(response, 4_000_000)
                && project(&doc, &item.id)
            {
                selected = Some((repo.as_str(), "HEAD"));
                break;
            }
        }
    }
    // Prefer an ID-matched source tree over links to dependencies in credits.
    let Some((repo, rev)) = selected else {
        if let Some(url) = release_zip(v) {
            return archive(task, item, stage, url).map(Some);
        }
        return Ok(None);
    };
    let url = Url::parse(&format!("https://codeload.github.com/{repo}/zip/{rev}"))
        .map_err(|_| "Invalid creator link.")?;
    archive(task, item, stage, url).map(Some)
}
pub(super) fn archive(task: &Task, item: &Entry, stage: &Path, url: Url) -> Res<PathBuf> {
    let dir = stage.join("creator");
    task.emit("Downloading creator ZIP…", None);
    download(task, &dir, url)?;
    let zip = dir.join("wallpaper.zip");
    if !zip.is_file() {
        return Err("This link did not return a ZIP archive.".into());
    }
    task.emit("Verifying Workshop ID and project files…", None);
    let root = normalize::stage_local(&zip, stage, &|| task.check())?;
    verified_root(&root, &item.id)
}
pub(super) fn verified_root(root: &Path, id: &str) -> Res<PathBuf> {
    let folder = if root.join("project.json").is_file() {
        root.to_path_buf()
    } else {
        let mut paths = fs::read_dir(root).map_err(|e| e.to_string())?;
        let folder = paths
            .next()
            .and_then(Result::ok)
            .ok_or("Empty creator archive.")?
            .path();
        if paths.next().is_some() || !folder.is_dir() {
            return Err("Unexpected project layout.".into());
        }
        folder
    };
    let found = identify(&folder)?;
    if !found.root
        || !project(&found.json, id)
        || found.path != folder.join(found.json["file"].as_str().unwrap())
    {
        return Err("This creator archive does not match the selected Workshop project.".into());
    }
    Ok(folder)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn creator_zip_sources() {
        for bad in [
            "http://example.com/file.zip",
            "https://localhost/x",
            "https://127.0.0.1/a",
            "https://u:p@example.com/x",
            "file:///C:/x",
        ] {
            assert!(archive_url(bad).is_err());
        }
        assert!(archive_url("https://example.com/wallpaper.zip").is_ok());
        for path in [
            "releases/download/v2/project.zip",
            "releases/latest/download/assets.ZIP",
        ] {
            let url = format!("https://github.com/user/repo/{path}");
            let data = json!({"description":format!("[url={url}]project[/url]")});
            assert_eq!(release_zip(&data).unwrap().as_str(), url.as_str());
        }
        for link in [
            "https://github.com.invalid/a/b/releases/download/v1/x.zip",
            "https://github.com/a/b/releases/download/v1/x.zip.exe",
            "https://example.com/a.zip",
        ] {
            assert!(release_zip(&json!({"description":link})).is_none());
        }
    }
    #[test]
    fn archive_layouts_and_wrong_item() {
        for nested in [false, true] {
            let temp = tempfile::tempdir().unwrap();
            let dir = if nested {
                temp.path().join("creator")
            } else {
                temp.path().to_path_buf()
            };
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join("project.json"),
                r#"{"workshopid":"42","file":"index.html"}"#,
            )
            .unwrap();
            fs::write(dir.join("index.html"), "test").unwrap();
            assert_eq!(verified_root(temp.path(), "42").unwrap(), dir);
            assert!(verified_root(temp.path(), "43").is_err());
        }
    }
    #[test]
    fn exact_matches_only() {
        assert!(project(&json!({"workshopid":42,"file":"index.html"}), "42"));
        assert!(!project(
            &json!({"workshopid":"41","file":"index.html"}),
            "42"
        ));
        assert!(!project(
            &json!({"workshopid":"42","file":"../index.html"}),
            "42"
        ));
        assert!(
            cdn(&json!({"file_url":"https://images.steamusercontent.com.evil.invalid/a"}))
                .is_none()
        );
        assert!(cdn(&json!({"preview_url":"https://images.steamusercontent.com/a","file_url":"https://images.steamusercontent.com/a"})).is_none());
        let repos = repositories(
            &json!({"description":"[url=https://github.com/owner/proj]Source[/url] https://github.com/bad/../bad"}),
        );
        assert_eq!(repos, ["owner/proj"]);
    }
}
