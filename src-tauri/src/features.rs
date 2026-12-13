use super::*;
use serde::Deserialize;
use std::{fs, path::Path, time::Instant};

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub(crate) struct Labs {
    pub shortcuts: bool,
    pub schedule: bool,
    pub creator: bool,
    pub stats: bool,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub(crate) struct Look {
    pub speed: f64,
    pub brightness: i32,
    pub saturation: i32,
    pub fit: String,
    pub volume: u8,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            speed: 1.,
            brightness: 0,
            saturation: 0,
            fit: "cover".into(),
            volume: 100,
        }
    }
}
impl Look {
    fn validate(&self) -> Res<()> {
        if !(0.25..=3.).contains(&self.speed)
            || !(-100..=100).contains(&self.brightness)
            || !(-100..=100).contains(&self.saturation)
            || self.volume > 100
            || !matches!(self.fit.as_str(), "cover" | "contain" | "stretch")
        {
            return Err("Invalid wallpaper adjustments.".into());
        }
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub(crate) struct Rotation {
    pub name: String,
    pub scheduled: bool,
    pub target: String,
    pub ids: Vec<String>,
    pub minutes: u32,
    pub enabled: bool,
    pub times: Vec<(u16, String)>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Choices {
    pub startup: bool,
    pub restore: bool,
    pub storage: String,
    pub updates: bool,
    pub previews: bool,
    pub duck: bool,
    pub smart: bool,
    pub fade: bool,
    pub accent: bool,
    pub labs: Labs,
}
impl Default for Choices {
    fn default() -> Self {
        Self {
            startup: false,
            restore: false,
            storage: String::new(),
            updates: true,
            previews: true,
            duck: false,
            smart: true,
            fade: true,
            accent: false,
            labs: Labs::default(),
        }
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Profile {
    pub choices: Choices,
    pub looks: HashMap<String, Look>,
    pub history: Vec<String>,
    pub rotation: Rotation,
    pub playlists: std::collections::BTreeMap<String, Rotation>,
    pub displays: HashMap<String, String>,
    #[serde(skip)]
    pub updated: Option<Instant>,
    #[serde(skip)]
    pub slot: Option<u16>,
}
impl Profile {
    pub fn load(root: &Path) -> Self {
        fs::read(root.join("profile.json"))
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, root: &Path) -> Res<()> {
        settings::write(
            root,
            "profile.json",
            &serde_json::to_vec(self).map_err(|e| e.to_string())?,
        )
    }
    pub fn remember(&mut self, id: &str, target: &str) {
        if target == "span" {
            self.displays.clear();
        } else {
            self.displays.remove("span");
        }
        self.displays.insert(target.into(), id.into());
        self.history.retain(|i| i != id);
        self.history.insert(0, id.into());
        self.history.truncate(40);
        if self.rotation.target == target {
            self.updated = Some(Instant::now());
        }
    }
    pub fn forget(&mut self, id: &str) {
        self.history.retain(|i| i != id);
        self.displays.retain(|_, i| i != id);
        self.looks.remove(id);
        for list in self.playlists.values_mut() {
            list.ids.retain(|i| i != id);
            list.times.retain(|(_, i)| i != id);
            if list.ids.len() < 2 {
                list.enabled = false;
            }
        }
        self.rotation.ids.retain(|i| i != id);
        self.rotation.times.retain(|(_, i)| i != id);
        if self.rotation.times.is_empty() {
            self.rotation.scheduled = false;
        }
        for r in self.playlists.values_mut() {
            if r.times.is_empty() {
                r.scheduled = false;
            }
        }
        if self.rotation.ids.len() < 2 {
            self.rotation.enabled = false;
        }
    }
    pub fn stopped(&mut self, target: Option<&str>) {
        if let Some(t) = target {
            self.displays.remove(t);
        } else {
            self.displays.clear();
        }
        if target.is_none_or(|t| t == self.rotation.target) {
            self.rotation.enabled = false;
            self.rotation.scheduled = false;
        }
    }
}
pub fn safe_auto(i: &Item) -> bool {
    i.kind != "Web"
        || (i.app == 0
            && i.author == "Drift"
            && matches!(i.id.as_str(), "Chrome" | "Grid" | "Orbit" | "Waves"))
}
pub fn storage(data: &Data) -> PathBuf {
    let path = data.profile.lock().unwrap().choices.storage.clone();
    if path.is_empty() {
        data.root.join("library")
    } else {
        PathBuf::from(path).join("Drift Library")
    }
}
pub fn save_choices(data: &Data, choices: Choices) -> Res<()> {
    let mut profile = data.profile.lock().unwrap();
    let old = &profile.choices;
    if choices.storage != old.storage && !choices.storage.is_empty() {
        let base = PathBuf::from(&choices.storage);
        if !base.is_absolute() || !base.is_dir() {
            return Err("Choose an existing storage folder.".into());
        }
        let dir = base.join("Drift Library");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        tempfile::tempfile_in(&dir).map_err(|e| format!("Cannot write to this folder. {e}"))?;
    }
    if choices.startup != old.startup {
        platform::startup(choices.startup)?;
    }
    let schedule_changed = old.labs.schedule != choices.labs.schedule;
    let previous = std::mem::replace(&mut profile.choices, choices);
    if schedule_changed {
        profile.slot = None;
    }
    if let Err(e) = profile.save(&data.root) {
        if previous.startup != profile.choices.startup {
            let _ = platform::startup(previous.startup);
        }
        profile.choices = previous;
        return Err(e);
    }
    drop(profile);
    data.wake.notify_all();
    data.key_wake.notify_all();
    Ok(())
}
#[tauri::command]
pub(crate) fn rotation(data: State<Data>, mut value: Rotation) -> Res<()> {
    if !desktop::screens().iter().any(|s| s.id == value.target) {
        return Err("Choose a connected display.".into());
    }
    if !(1..=1440).contains(&value.minutes) || (value.enabled && value.ids.len() < 2) {
        return Err("Choose two wallpapers and a 1–1440 minute interval.".into());
    }
    value.name = value.name.trim().to_string();
    if value.name.is_empty() || value.name.chars().count() > 64 {
        return Err("Enter a playlist name.".into());
    }
    value.times.sort_by_key(|t| t.0);
    if value.times.iter().any(|t| t.0 >= 1440) || value.times.windows(2).any(|t| t[0].0 == t[1].0) {
        return Err("Each schedule entry needs a distinct time.".into());
    }
    let items = data.items.lock().unwrap();
    for id in value.ids.iter().chain(value.times.iter().map(|t| &t.1)) {
        if !items.iter().any(|i| i.id == *id && safe_auto(i)) {
            return Err("Choose a supported library item.".into());
        }
    }
    let mut profile = data.profile.lock().unwrap();
    if value.scheduled && (!profile.choices.labs.schedule || value.times.is_empty()) {
        return Err("Enable time-based wallpapers and choose at least one time.".into());
    }
    profile.playlists.insert(value.name.clone(), value.clone());
    profile.rotation = value;
    profile.slot = None;
    profile.updated = None;
    profile.save(&data.root)?;
    drop(profile);
    drop(items);
    data.wake.notify_all();
    Ok(())
}

#[tauri::command]
pub(crate) fn delete_playlist(data: State<Data>, name: String) -> Res<()> {
    let mut p = data.profile.lock().unwrap();
    if p.playlists.remove(&name).is_none() {
        return Err("Unknown playlist.".into());
    }
    if p.rotation.name == name {
        p.rotation = Rotation::default();
        p.slot = None;
        p.updated = None;
    }
    p.save(&data.root)
}

#[tauri::command]
pub(crate) fn adjust(data: State<Data>, id: String, look: Look) -> Res<()> {
    look.validate()?;
    if !data
        .items
        .lock()
        .unwrap()
        .iter()
        .any(|i| i.id == id && i.kind != "Web")
    {
        return Err("Choose a video or image.".into());
    }
    {
        let mut p = data.profile.lock().unwrap();
        p.looks.insert(id.clone(), look.clone());
        p.save(&data.root)?;
    }
    let mut e = data.engine.lock().unwrap();
    for r in e.active.values_mut().filter(|r| r.id == id) {
        if let View::Video(v) = &r.view {
            v.adjust(look.speed, look.brightness, look.saturation, &look.fit)
                .map_err(|err| err.to_string())?;
        }
        r.gain = look.volume;
    }
    e.sync_audio()
}
#[tauri::command]
pub(crate) fn preview(app: AppHandle, id: String) -> Res<String> {
    let d = app.state::<Data>();
    let items = d.items.lock().unwrap();
    let item = items
        .iter()
        .find(|i| i.id == id && i.kind == "Video")
        .ok_or("No video preview")?;
    app.asset_protocol_scope()
        .allow_file(&item.path)
        .map_err(|e| e.to_string())?;
    Ok(item.path.to_string_lossy().into_owned())
}
#[tauri::command]
pub(crate) fn create_variant(
    data: State<Data>,
    id: String,
    title: String,
    look: Look,
) -> Res<String> {
    look.validate()?;
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 100 {
        return Err("Enter a name up to 100 characters.".into());
    }
    if !data.profile.lock().unwrap().choices.labs.creator {
        return Err("Enable Creator in Experimental.".into());
    }
    let mut copy = data
        .items
        .lock()
        .unwrap()
        .iter()
        .find(|i| i.id == id && i.kind != "Web")
        .cloned()
        .ok_or("Choose a video or image.")?;
    copy.id = library::unique();
    copy.app = 0;
    copy.author = "Local variant".into();
    copy.favorite = false;
    copy.title = title.into();
    copy.origin = None;
    let created = copy.id.clone();
    data.edit(|v| {
        v.insert(0, copy);
        Ok(())
    })?;
    let mut p = data.profile.lock().unwrap();
    p.looks.insert(created.clone(), look);
    if let Err(error) = p.save(&data.root) {
        p.looks.remove(&created);
        drop(p);
        data.edit(|items| {
            items.retain(|i| i.id != created);
            Ok(())
        })?;
        return Err(error);
    }
    Ok(created)
}
fn at_time(times: &[(u16, String)], now: u16) -> Option<&(u16, String)> {
    times
        .iter()
        .rev()
        .find(|t| t.0 <= now)
        .or_else(|| times.last())
}
pub fn tick(app: &AppHandle) {
    let data = app.state::<Data>();
    {
        let p = data.profile.lock().unwrap();
        if !p.rotation.enabled && !(p.choices.labs.schedule && p.rotation.scheduled) {
            return;
        }
    }
    let (active, paused) = {
        let engine = data.engine.lock().unwrap();
        (
            engine
                .active
                .iter()
                .map(|(s, r)| (s.clone(), (r.id.clone(), r.paused)))
                .collect::<HashMap<_, _>>(),
            engine.paused,
        )
    };
    if paused {
        return;
    }
    let mut p = data.profile.lock().unwrap();
    let target = p.rotation.target.clone();
    if active.get(&target).is_some_and(|r| r.1) {
        return;
    }
    let current = active.get(&target).map(|r| &r.0);
    let next = if p.choices.labs.schedule && p.rotation.scheduled && !p.rotation.times.is_empty() {
        let time = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let Some((slot, id)) = at_time(&p.rotation.times, time.wHour * 60 + time.wMinute).cloned()
        else {
            return;
        };
        if p.slot == Some(slot) {
            return;
        }
        p.slot = Some(slot);
        id
    } else if p.rotation.enabled && !p.rotation.ids.is_empty() {
        let minutes = p.rotation.minutes.max(1);
        if p.updated
            .is_some_and(|last| last.elapsed() < Duration::from_secs(60 * minutes as u64))
        {
            return;
        }
        p.updated = Some(Instant::now());
        let order = &p.rotation.ids;
        let index = current
            .and_then(|id| order.iter().position(|x| x == id))
            .map_or(0, |n| (n + 1) % order.len());
        order[index].clone()
    } else {
        return;
    };
    drop(p);
    if current == Some(&next) {
        return;
    }
    if let Err(error) = play_auto(app, &next, target) {
        let _ = app.emit_to("main", "issue", error);
    }
    let _ = app.emit_to("main", "refresh", ());
}
pub fn init(app: AppHandle) {
    let data = app.state::<Data>();
    if data.root.join("accent-backup.json").is_file() {
        let _ = platform::accent(&data, None);
    }
    let (restore, displays) = {
        let p = data.profile.lock().unwrap();
        (p.choices.restore, p.displays.clone())
    };
    if restore {
        for (screen, id) in displays {
            if let Err(e) = play_auto(&app, &id, screen) {
                *data.notice.lock().unwrap() = Some(format!("Could not restore wallpaper. {e}"));
            }
        }
    }
    let _ = app.emit_to("main", "refresh", ());
    super::poll(app);
}

const RELEASES: &str = "https://github.com/DemonSmp69420/Drift/releases/latest";
#[tauri::command]
pub(crate) async fn updates() -> Res<Option<String>> {
    let c = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("Drift desktop")
        .build()
        .map_err(|e| e.to_string())?;
    let response = c
        .get("https://api.github.com/repos/DemonSmp69420/Drift/releases/latest")
        .send()
        .await
        .map_err(|_| "Cannot reach GitHub")?
        .error_for_status()
        .map_err(|_| "GitHub release check unavailable")?;
    let json: serde_json::Value = response
        .json()
        .await
        .map_err(|_| "Invalid release response")?;
    let version = semver::Version::parse(
        json["tag_name"]
            .as_str()
            .unwrap_or("")
            .trim_start_matches('v'),
    )
    .map_err(|_| "Invalid release version")?;
    let current = semver::Version::parse(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?;
    Ok((version > current && version.pre.is_empty()).then(|| version.to_string()))
}
#[tauri::command]
pub(crate) fn open_release() -> Res<()> {
    platform::open(RELEASES)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overnight() {
        let t = vec![(420, "day".into()), (1200, "night".into())];
        assert_eq!(at_time(&t, 10).unwrap().0, 1200);
        assert_eq!(at_time(&t, 420).unwrap().0, 420)
    }
    #[test]
    fn recent_unique() {
        let mut p = Profile::default();
        p.remember("a", "left");
        p.remember("a", "span");
        assert_eq!(p.displays.len(), 1);
        assert_eq!(p.history, ["a"]);
    }
    #[test]
    fn experiments_default_off() {
        let c = Choices::default();
        assert!(!c.labs.creator && !c.labs.shortcuts && !c.labs.schedule && !c.labs.stats);
        assert!(!c.startup && !c.accent);
    }
    #[test]
    fn validate_media_options() {
        assert!(Look::default().validate().is_ok());
        assert!(
            Look {
                speed: f64::NAN,
                ..Look::default()
            }
            .validate()
            .is_err()
        );
        assert!(
            Look {
                fit: "invalid".into(),
                ..Look::default()
            }
            .validate()
            .is_err()
        );
    }
    #[test]
    fn stop_clears_display_and_active_rotation() {
        let mut p = Profile::default();
        p.rotation.target = "left".into();
        p.rotation.enabled = true;
        p.remember("a", "left");
        p.remember("b", "right");
        p.stopped(Some("left"));
        assert!(!p.rotation.enabled);
        assert_eq!(p.displays.len(), 1);
        assert_eq!(p.displays["right"], "b");
    }
}
