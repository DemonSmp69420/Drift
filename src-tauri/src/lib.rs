mod audio;
pub mod desktop;
mod features;
mod install;
mod library;
mod platform;
mod settings;
mod steam;
use desktop::{Player, Screen};
use library::Item;
use serde::Serialize;
use std::sync::{
    Condvar,
    atomic::{AtomicBool, Ordering},
};
use std::{collections::HashMap, path::PathBuf, sync::Mutex, time::Duration};
use tauri::{
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    menu::MenuBuilder, tray::TrayIconBuilder,
};

type Res<T> = Result<T, String>;
fn bin(name: &str) -> Res<PathBuf> {
    let path = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name(format!("{name}.exe"));
    if !path.is_file() {
        return Err(format!(
            "Missing {name}.exe. Run npm run sidecars and rebuild."
        ));
    }
    Ok(path)
}
#[derive(Default)]
struct Engine {
    audio: audio::Audio,
    source: Option<String>,
    active: HashMap<String, Running>,
    paused: bool,
    auto: bool,
    eco: bool,
    ducked: bool,
    reduction: u8,
    last: String,
}
impl Engine {
    fn players(&self) -> Vec<u32> {
        self.active
            .values()
            .filter_map(|r| match &r.view {
                View::Video(p) => Some(p.child.id()),
                _ => None,
            })
            .collect()
    }
}
struct Running {
    gain: u8,
    id: String,
    paused: bool,
    view: View,
}
enum View {
    Video(Player),
    Web(WebviewWindow),
}
impl Drop for Running {
    fn drop(&mut self) {
        if let View::Web(w) = &self.view {
            let _ = w.destroy();
        }
    }
}
impl Running {
    fn pause(&mut self, p: bool) -> bool {
        if self.paused == p {
            return false;
        }
        let ok = match &self.view {
            View::Video(player) => player.pause(p).is_ok(),
            View::Web(w) => w.eval(format!("window.__driftPause?.({p})")).is_ok(),
        };
        if ok {
            self.paused = p
        }
        ok
    }
}
struct Data {
    root: PathBuf,
    profile: Mutex<features::Profile>,
    tint: Mutex<()>,
    items: Mutex<Vec<Item>>,
    engine: Mutex<Engine>,
    changing: Mutex<()>,
    secrets: Mutex<settings::Secrets>,
    wake: Condvar,
    key_wake: Condvar,
    pending_transfers: AtomicBool,
    opening: AtomicBool,
    notice: Mutex<Option<String>>,
}
impl Data {
    fn edit(&self, f: impl FnOnce(&mut Vec<Item>) -> Res<()>) -> Res<()> {
        let mut current = self.items.lock().unwrap();
        let mut next = current.clone();
        f(&mut next)?;
        library::save(&self.root, &next)?;
        *current = next;
        Ok(())
    }
}
#[derive(Serialize)]
struct Snapshot {
    choices: features::Choices,
    rotation: features::Rotation,
    playlists: Vec<features::Rotation>,
    history: Vec<String>,
    looks: HashMap<String, features::Look>,
    ducked: bool,
    storage: String,
    audio: audio::Audio,
    source: Option<String>,
    tracks: Vec<String>,
    notice: Option<String>,
    last: String,
    steam: settings::Status,
    eco: bool,
    items: Vec<Item>,
    screens: Vec<Screen>,
    active: HashMap<String, String>,
    paused: bool,
    auto: bool,
    sleeping: Vec<String>,
}
#[tauri::command]
fn snapshot(data: State<Data>) -> Snapshot {
    let items = data.items.lock().unwrap().clone();
    let storage = features::storage(&data).display().to_string();
    let (choices, rotation, playlists, history, looks) = {
        let p = data.profile.lock().unwrap();
        (
            p.choices.clone(),
            p.rotation.clone(),
            p.playlists.values().cloned().collect(),
            p.history.clone(),
            p.looks.clone(),
        )
    };
    let steam = data.secrets.lock().unwrap().status();
    let e = data.engine.lock().unwrap();
    Snapshot {
        choices,
        rotation,
        playlists,
        history,
        looks,
        ducked: e.ducked,
        storage,
        audio: e.audio,
        source: e.source.clone(),
        tracks: e
            .active
            .keys()
            .filter(|k| e.has_track(k))
            .cloned()
            .collect(),
        notice: data.notice.lock().unwrap().take(),
        last: e.last.clone(),
        steam,
        eco: e.eco,
        items,
        screens: desktop::screens(),
        active: e
            .active
            .iter()
            .map(|(k, v)| (k.clone(), v.id.clone()))
            .collect(),
        paused: e.paused,
        auto: e.auto,
        sleeping: e
            .active
            .iter()
            .filter(|(_, v)| v.paused)
            .map(|(k, _)| k.clone())
            .collect(),
    }
}
#[tauri::command]
fn change(data: State<Data>, id: String, remove: bool) -> Res<()> {
    if remove
        && data
            .engine
            .lock()
            .unwrap()
            .active
            .values()
            .any(|r| r.id == id)
    {
        return Err("Stop this wallpaper before removing it".into());
    }
    data.edit(|list| {
        let i = list.iter().position(|x| x.id == id).ok_or("Unknown item")?;
        if remove {
            list.remove(i);
        } else {
            list[i].favorite = !list[i].favorite
        }
        Ok(())
    })?;
    if remove {
        let mut profile = data.profile.lock().unwrap();
        profile.forget(&id);
        profile.save(&data.root)?;
    }
    Ok(())
}
fn launch(
    app: &AppHandle,
    item: &Item,
    s: Screen,
    fade: bool,
    look: &features::Look,
) -> Res<Running> {
    if !item.path.is_file() {
        return Err("File missing. Import it again from its new location.".into());
    }
    let view = if item.kind == "Web" {
        let url =
            tauri::Url::from_file_path(&item.path).map_err(|_| "Invalid web wallpaper path")?;
        let w = WebviewWindowBuilder::new(
            app,
            format!("paper-{}", library::unique()),
            WebviewUrl::External(url.clone()),
        )
        .on_navigation(move |u| {
            u.scheme() == "about" || u.as_str().split('#').next() == url.as_str().split('#').next()
        })
        .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .visible(false)
        .decorations(false)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .shadow(false)
        .disable_drag_drop_handler()
        .initialization_script(include_str!("wallpaper.js"))
        .build()
        .map_err(|e| e.to_string())?;
        let _ = w.with_webview(|view| unsafe {
            use webview2_com::Microsoft::Web::WebView2::Win32::*;
            use windows_core::Interface;
            if let Ok(core) = view.controller().CoreWebView2() {
                if let Ok(low) = core.cast::<ICoreWebView2_19>() {
                    let _ =
                        low.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
                }
                if let Ok(audio) = core.cast::<ICoreWebView2_8>() {
                    let _ = audio.SetIsMuted(true);
                }
            }
        });
        let handle = w.hwnd().map_err(|e| e.to_string())?.0 as isize;
        let sc = s.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        w.run_on_main_thread(move || {
            let _ = tx.send(desktop::attach_with_fade(
                windows::Win32::Foundation::HWND(handle as _),
                &sc,
                fade,
            ));
        })
        .map_err(|e| e.to_string())?;
        if let Err(e) = rx.recv().map_err(|e| e.to_string())? {
            let _ = w.destroy();
            return Err(e);
        }
        View::Web(w)
    } else {
        let player = Player::start_with_fade(&bin("mpv")?, &item.path, s, fade)?;
        if look != &features::Look::default() {
            player
                .adjust(look.speed, look.brightness, look.saturation, &look.fit)
                .map_err(|e| e.to_string())?;
        }
        View::Video(player)
    };
    Ok(Running {
        gain: look.volume,
        id: item.id.clone(),
        paused: false,
        view,
    })
}
fn play(app: &AppHandle, id: &str, target: String) -> Res<()> {
    play_inner(app, id, target, false)
}
fn play_auto(app: &AppHandle, id: &str, target: String) -> Res<()> {
    play_inner(app, id, target, true)
}
fn play_inner(app: &AppHandle, id: &str, target: String, automatic: bool) -> Res<()> {
    let d = app.state::<Data>();
    let _lock = d.changing.lock().unwrap();
    let screen = desktop::screens()
        .into_iter()
        .find(|s| s.id == target)
        .ok_or("Select a connected display")?;
    let item = d
        .items
        .lock()
        .unwrap()
        .iter()
        .find(|i| i.id == id)
        .cloned()
        .ok_or("Unknown wallpaper")?;
    if automatic && d.engine.lock().unwrap().paused {
        return Ok(());
    }
    if automatic && !features::safe_auto(&item) {
        return Err("Open the library to approve this web project.".into());
    }
    let (choices, look) = {
        let p = d.profile.lock().unwrap();
        (
            p.choices.clone(),
            p.looks.get(id).cloned().unwrap_or_default(),
        )
    };
    let fade = choices.fade && d.engine.lock().unwrap().active.contains_key(&target);
    let mut running = launch(app, &item, screen, fade, &look)?;
    if fade {
        let raw = match &running.view {
            View::Video(p) => p.hwnd(),
            View::Web(w) => w.hwnd().map_err(|e| e.to_string())?.0 as isize,
        };
        platform::fade(raw);
    }

    let mut e = d.engine.lock().unwrap();
    let previous = if target == "span" {
        std::mem::take(&mut e.active)
            .into_values()
            .collect::<Vec<_>>()
    } else {
        e.active.remove("span").into_iter().collect()
    };
    if e.paused && !automatic {
        e.paused = false;
        for r in e.active.values_mut() {
            r.pause(false);
        }
    }
    e.last = target.clone();
    running.pause(
        e.paused
            || (choices.smart && platform::sleeping())
            || (e.eco && desktop::on_battery())
            || (e.auto && desktop::covered().is_some_and(|fg| fg == target || target == "span")),
    );
    let old = e.active.insert(target.clone(), running);
    for prior in previous.iter().chain(old.iter()) {
        if let View::Video(p) = &prior.view {
            let _ = p.pause(true);
        }
    }
    if e.has_track(&target) {
        e.source = Some(target.clone());
    }
    let _ = e.sync_audio();
    drop(e);
    d.wake.notify_one();
    drop(old);
    drop(previous);
    {
        let mut profile = d.profile.lock().unwrap();
        profile.remember(id, &target);
        if let Err(err) = profile.save(&d.root) {
            let _ = app.emit_to("main", "issue", err);
        }
    }
    drop(_lock);
    if choices.accent
        && let Some(thumb) = item.thumb.as_deref()
        && let Err(err) = platform::accent(&d, Some(thumb))
    {
        let _ = app.emit_to("main", "issue", err);
    }
    Ok(())
}
#[tauri::command]
async fn apply(app: AppHandle, id: String, target: String) -> Res<()> {
    tauri::async_runtime::spawn_blocking(move || play(&app, &id, target))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
fn control(data: State<Data>, action: String, target: String) {
    let mut e = data.engine.lock().unwrap();
    match action.as_str() {
        "stop" => {
            let old = e.active.remove(&target);
            let _ = e.sync_audio();
            if e.active.is_empty() {
                e.paused = false
            }
            drop(e);
            drop(old);
            let mut p = data.profile.lock().unwrap();
            p.stopped(Some(&target));
            let _ = p.save(&data.root);
        }
        "pause" => {
            e.paused = !e.paused;
            let pause = e.paused;
            for r in e.active.values_mut() {
                r.pause(pause);
            }
        }

        _ => (),
    }
}
#[tauri::command]
fn quit(app: AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || handle.exit(0));
}
// Keep the lightweight native tray and renderers. Recreate the library only
// when requested. While installing, retain progress and cancellation controls.
fn park(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
        if !app
            .state::<Data>()
            .pending_transfers
            .load(Ordering::Acquire)
            && app.state::<install::Job>().lock().unwrap().is_none()
        {
            let _ = w.destroy();
        }
    }
}
fn reveal(app: &AppHandle) {
    let Some(state) = app.try_state::<Data>() else {
        return;
    };
    if state.opening.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let window = app.get_webview_window("main").or_else(|| {
            WebviewWindowBuilder::from_config(&app, &app.config().app.windows[0])
                .and_then(|b| b.build())
                .ok()
        });
        if let Some(w) = window {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
        app.state::<Data>().opening.store(false, Ordering::Release);
    });
}
fn tray(app: &AppHandle, id: &str) {
    match id {
        "open" => reveal(app),
        "quit" => {
            app.exit(0);
            return;
        }
        "stop" => {
            let d = app.state::<Data>();
            let mut e = d.engine.lock().unwrap();
            let players = std::mem::take(&mut e.active);
            e.source = None;
            e.paused = false;
            drop(e);
            drop(players);
            let mut p = d.profile.lock().unwrap();
            p.stopped(None);
            let _ = p.save(&d.root);
        }
        "sound" => {
            if let Err(err) = audio::toggle(&app.state::<Data>()) {
                let _ = app.emit_to("main", "issue", err);
            }
        }
        "toggle" => control(app.state(), "pause".into(), String::new()),
        "next" => {
            let d = app.state::<Data>();
            let (target, cur) = {
                let e = d.engine.lock().unwrap();
                (e.last.clone(), e.active.get(&e.last).map(|r| r.id.clone()))
            };
            let list = d.items.lock().unwrap().clone();
            let playlist = d.profile.lock().unwrap().rotation.clone();
            let eligible: Vec<_> = if playlist.enabled && playlist.target == target {
                playlist
                    .ids
                    .iter()
                    .filter_map(|id| list.iter().find(|i| i.id == *id && features::safe_auto(i)))
                    .collect()
            } else {
                list.iter().filter(|i| features::safe_auto(i)).collect()
            };
            if !eligible.is_empty() {
                let n = eligible
                    .iter()
                    .position(|i| Some(&i.id) == cur.as_ref())
                    .map_or(0, |i| (i + 1) % eligible.len());
                if let Err(msg) = play(app, &eligible[n].id, target) {
                    reveal(app);
                    let _ = app.emit_to("main", "issue", msg);
                }
            }
        }
        _ => (),
    }
    let _ = app.emit_to("main", "refresh", ());
}
fn poll(app: AppHandle) {
    std::thread::spawn(move || {
        platform::init_com();
        let mut last_sound = None::<std::time::Instant>;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let d = app.state::<Data>();
            features::tick(&app);
            let (smart, duck, timer) = {
                let p = d.profile.lock().unwrap();
                (
                    p.choices.smart,
                    p.choices.duck,
                    p.rotation.enabled || (p.choices.labs.schedule && p.rotation.scheduled),
                )
            };
            let mut engine = d.engine.lock().unwrap();
            if engine.active.is_empty() {
                engine.ducked = false;
                engine.reduction = 0;
                if !timer {
                    let _wait = d.wake.wait_timeout(engine, Duration::from_secs(10));
                }
                continue;
            }
            let check = duck
                && !engine.paused
                && !engine.audio.muted
                && engine.audio.volume > 0
                && engine.source.is_some();
            let players = if check { engine.players() } else { Vec::new() };
            drop(engine);
            if check && platform::other_audio(&players) {
                last_sound = Some(std::time::Instant::now());
            }
            let ducked = check && last_sound.is_some_and(|v| v.elapsed() < Duration::from_secs(3));
            let mut engine = d.engine.lock().unwrap();
            let mut changed = engine.ducked != ducked;
            if changed {
                engine.ducked = ducked;
                for step in 1..=8 {
                    engine.reduction = if ducked { step * 10 } else { 80 - step * 10 };
                    let _ = engine.sync_audio();
                    drop(engine);
                    std::thread::sleep(Duration::from_millis(35));
                    engine = d.engine.lock().unwrap();
                }
            }
            let fg = if engine.auto {
                desktop::covered()
            } else {
                None
            };
            let manual = engine.paused
                || (engine.eco && desktop::on_battery())
                || (smart && platform::sleeping());
            engine.active.retain(|name, r| {
                if let View::Video(p) = &mut r.view {
                    if let Ok(Some(_)) = p.child.try_wait() {
                        let _ = app.emit_to(
                            "main",
                            "issue",
                            "Playback ended unexpectedly. Check the media format.",
                        );
                        changed = true;
                        return false;
                    }
                }
                let paused = manual || fg.as_ref().is_some_and(|x| x == name || name == "span");
                changed |= r.pause(paused);
                true
            });
            let _ = engine.sync_audio();
            drop(engine);
            if changed {
                let _ = app.emit_to("main", "refresh", ());
            }
        }
    });
}

fn dispatch() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        snapshot,
        features::adjust,
        features::rotation,
        features::delete_playlist,
        features::preview,
        features::create_variant,
        features::updates,
        features::open_release,
        platform::performance,
        install::transfers_finished,
        audio::set_audio,
        quit,
        settings::open_steam,
        settings::test_key,
        settings::save_settings,
        install::import_local,
        settings::open_provider,
        change,
        apply,
        control,
        steam::workshop,
        install::workshop_files,
        install::install,
        install::watch_download,
        install::confirm_download,
        install::cancel_install
    ]
}
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| reveal(app)))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(move |invoke: tauri::ipc::Invoke<tauri::Wry>| {
            if invoke.message.webview().label() != "main" {
                invoke
                    .resolver
                    .reject("Wallpaper windows cannot call Drift commands");
                true
            } else {
                dispatch()(invoke)
            }
        })
        .setup(|app| {
            let root = app.path().app_local_data_dir()?;
            let items = library::load(&root, &app.path().resource_dir()?)?;
            let prefs: settings::Preferences = std::fs::read(root.join("settings.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            let engine = Engine {
                audio: audio::Audio::load(&root),
                last: desktop::screens()
                    .first()
                    .map(|s| s.id.clone())
                    .unwrap_or_default(),
                auto: prefs.auto,
                eco: prefs.eco,
                ..Default::default()
            };
            app.manage(install::Job::default());
            app.manage(Data {
                profile: Mutex::new(features::Profile::load(&root)),
                tint: Mutex::new(()),
                secrets: Mutex::new(settings::Secrets::load(&root, &prefs)),
                wake: Condvar::new(),
                key_wake: Condvar::new(),
                pending_transfers: AtomicBool::new(false),
                opening: AtomicBool::new(false),
                notice: Mutex::new(None),
                root,
                items: Mutex::new(items),
                engine: Mutex::new(engine),
                changing: Mutex::new(()),
            });
            let menu = MenuBuilder::new(app)
                .text("open", "Open Drift")
                .separator()
                .text("toggle", "Pause / Resume")
                .text("sound", "Mute / Unmute video")
                .text("next", "Next wallpaper")
                .text("stop", "Stop all wallpapers")
                .separator()
                .text("quit", "Quit")
                .build()?;
            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("Drift")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|t, event| {
                    if matches!(
                        event,
                        tauri::tray::TrayIconEvent::Click {
                            button: tauri::tray::MouseButton::Left,
                            button_state: tauri::tray::MouseButtonState::Up,
                            ..
                        }
                    ) {
                        reveal(t.app_handle())
                    }
                })
                .on_menu_event(|a, event| {
                    let app = a.clone();
                    std::thread::spawn(move || tray(&app, event.id().as_ref()));
                })
                .build(app)?;
            if std::env::args_os().any(|a| a == "--tray") {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.destroy();
                }
            } else if let Some(w) = app.get_webview_window("main") {
                w.show()?;
            }
            let handle = app.handle().clone();
            platform::keys(handle.clone());
            std::thread::spawn(move || features::init(handle));
            Ok(())
        })
        .on_window_event(|w, event| {
            if w.label() == "main" {
                match event {
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        park(w.app_handle());
                    }
                    tauri::WindowEvent::Resized(_) if w.is_minimized().unwrap_or(false) => {
                        park(w.app_handle());
                    }
                    _ => (),
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("starting Drift")
        .run(|app, event| match event {
            tauri::RunEvent::ExitRequested {
                api, code: None, ..
            } => api.prevent_exit(),
            tauri::RunEvent::ExitRequested { code: Some(_), .. } => {
                let d = app.state::<Data>();
                d.profile.lock().unwrap().choices.accent = false;
                let _ = platform::accent(&d, None);
                let players = std::mem::take(&mut d.engine.lock().unwrap().active);
                drop(players);
            }
            _ => (),
        });
}
