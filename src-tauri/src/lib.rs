mod audio;
pub mod desktop;
mod install;
mod library;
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
    last: String,
}
struct Running {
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
    items: Mutex<Vec<Item>>,
    engine: Mutex<Engine>,
    changing: Mutex<()>,
    secrets: Mutex<settings::Secrets>,
    wake: Condvar,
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
    let e = data.engine.lock().unwrap();
    Snapshot {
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
        steam: data.secrets.lock().unwrap().status(),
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
    })
}
fn launch(app: &AppHandle, item: &Item, s: Screen) -> Res<Running> {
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
            let _ = tx.send(desktop::attach(
                windows::Win32::Foundation::HWND(handle as _),
                &sc,
            ));
        })
        .map_err(|e| e.to_string())?;
        if let Err(e) = rx.recv().map_err(|e| e.to_string())? {
            let _ = w.destroy();
            return Err(e);
        }
        View::Web(w)
    } else {
        View::Video(Player::start(&bin("mpv")?, &item.path, s)?)
    };
    Ok(Running {
        id: item.id.clone(),
        paused: false,
        view,
    })
}
fn play(app: &AppHandle, id: &str, target: String) -> Res<()> {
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
    let mut running = launch(app, &item, screen)?;
    let mut e = d.engine.lock().unwrap();
    let previous = if target == "span" {
        std::mem::take(&mut e.active)
            .into_values()
            .collect::<Vec<_>>()
    } else {
        e.active.remove("span").into_iter().collect()
    };
    if e.paused {
        e.paused = false;
        for r in e.active.values_mut() {
            r.pause(false);
        }
    }
    e.last = target.clone();
    running.pause(
        (e.eco && desktop::on_battery())
            || (e.auto && desktop::covered().is_some_and(|fg| fg == target || target == "span")),
    );
    let old = e.active.insert(target.clone(), running);
    for prior in previous.iter().chain(old.iter()) {
        if let View::Video(p) = &prior.view {
            let _ = p.pause(true);
        }
    }
    if e.has_track(&target) {
        e.source = Some(target);
    }
    let _ = e.sync_audio();
    drop(e);
    d.wake.notify_one();
    drop(old);
    drop(previous);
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
// when requested. While installing, retain its progress and Steam Guard UI.
fn park(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
        if app.state::<install::Job>().lock().unwrap().is_none() {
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
            let eligible: Vec<_> = list
                .iter()
                .filter(|i| i.kind != "Web" || i.author == "Drift" && i.app == 0)
                .collect();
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
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let d = app.state::<Data>();
            let mut engine = d.engine.lock().unwrap();
            while engine.active.is_empty() {
                engine = d.wake.wait(engine).unwrap();
            }
            let fg = if engine.auto {
                desktop::covered()
            } else {
                None
            };
            let manual = engine.paused || (engine.eco && desktop::on_battery());
            let mut changed = false;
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
        install::assisted_install,
        install::answer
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
                secrets: Mutex::new(settings::Secrets::load(&root, &prefs)),
                wake: Condvar::new(),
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
            poll(app.handle().clone());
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
                let players = std::mem::take(&mut d.engine.lock().unwrap().active);
                drop(players);
            }
            _ => (),
        });
}
