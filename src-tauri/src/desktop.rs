use serde::Serialize;
use std::{
    fs::OpenOptions,
    io::{Read, Write},
    os::windows::io::AsRawHandle,
    os::windows::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};
use windows::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    core::{BOOL, w},
};
type Res<T> = Result<T, String>;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Screen {
    pub id: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
impl Screen {
    fn rect(id: String, r: RECT) -> Self {
        Self {
            id,
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
        }
    }
}
pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn collect(mon: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        unsafe {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of_val(&info) as _;
            if GetMonitorInfoW(mon, &mut info.monitorInfo).as_bool() {
                let name = String::from_utf16_lossy(&info.szDevice)
                    .trim_end_matches('\0')
                    .to_owned();
                (*(data.0 as *mut Vec<Screen>))
                    .push(Screen::rect(name, info.monitorInfo.rcMonitor));
            }
            TRUE
        }
    }
    let mut list: Vec<Screen> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut list as *mut _ as _));
    }
    list.sort_by_key(|m| (m.x, m.y));
    if list.len() > 1 {
        unsafe {
            list.insert(
                0,
                Screen {
                    id: "span".into(),
                    x: GetSystemMetrics(SM_XVIRTUALSCREEN),
                    y: GetSystemMetrics(SM_YVIRTUALSCREEN),
                    width: GetSystemMetrics(SM_CXVIRTUALSCREEN),
                    height: GetSystemMetrics(SM_CYVIRTUALSCREEN),
                },
            );
        }
    }
    list
}
pub fn covered() -> Option<String> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() || IsIconic(fg).as_bool() {
            return None;
        }
        let mut buf = [0; 100];
        let n = GetClassNameW(fg, &mut buf);
        if matches!(
            String::from_utf16_lossy(&buf[..n as usize]).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return None;
        }
        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONULL);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of_val(&info) as _;
        if !GetMonitorInfoW(mon, &mut info.monitorInfo).as_bool() {
            return None;
        }
        let m = info.monitorInfo.rcMonitor;
        let mut r = RECT::default();
        GetWindowRect(fg, &mut r).ok()?;
        (IsZoomed(fg).as_bool()
            || (r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom))
            .then(|| {
                String::from_utf16_lossy(&info.szDevice)
                    .trim_end_matches('\0')
                    .to_owned()
            })
    }
}

// Classic Explorer uses sibling top-level windows. Raised desktops put both
// the icon view and WorkerW inside Progman and composite layered children.
fn layer() -> Res<(HWND, Option<HWND>)> {
    unsafe extern "system" fn visit(top: HWND, p: LPARAM) -> BOOL {
        unsafe {
            if FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), None).is_ok() {
                if let Ok(worker) = FindWindowExW(None, Some(top), w!("WorkerW"), None) {
                    *(p.0 as *mut HWND) = worker;
                    return FALSE;
                }
            }
            TRUE
        }
    }
    unsafe {
        let prog =
            FindWindowW(w!("Progman"), None).map_err(|_| "Windows Explorer is unavailable")?;
        for (a, b) in [(13, 0), (13, 1), (0, 0)] {
            let _ = SendMessageTimeoutW(
                prog,
                0x052c,
                WPARAM(a),
                LPARAM(b),
                SMTO_ABORTIFHUNG,
                1000,
                None,
            );
            if let (Ok(icons), Ok(_)) = (
                FindWindowExW(Some(prog), None, w!("SHELLDLL_DefView"), None),
                FindWindowExW(Some(prog), None, w!("WorkerW"), None),
            ) {
                return Ok((prog, Some(icons)));
            }
            let mut worker = HWND::default();
            let _ = EnumWindows(Some(visit), LPARAM(&mut worker as *mut _ as _));
            if !worker.is_invalid() {
                return Ok((worker, None));
            }
        }
        Err("Explorer did not expose a wallpaper layer. Restart Explorer and retry.".into())
    }
}
pub fn attach(hwnd: HWND, s: &Screen) -> Res<()> {
    attach_with_fade(hwnd, s, false)
}
pub(crate) fn attach_with_fade(hwnd: HWND, s: &Screen, fade: bool) -> Res<()> {
    let (parent, icons) = layer()?;
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        SetWindowLongW(
            hwnd,
            GWL_STYLE,
            ((style & !(WS_POPUP | WS_OVERLAPPEDWINDOW).0) | WS_CHILD.0 | WS_CLIPCHILDREN.0) as _,
        );
        let mut ex = (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & !WS_EX_APPWINDOW.0)
            | WS_EX_TOOLWINDOW.0
            | WS_EX_NOACTIVATE.0;
        if icons.is_some() || fade {
            ex |= WS_EX_LAYERED.0
        }
        SetWindowLongW(hwnd, GWL_EXSTYLE, ex as _);
        let _ = SetParent(hwnd, Some(parent));
        if GetParent(hwnd).ok() != Some(parent) {
            return Err("Could not attach to Explorer".into());
        }
        if icons.is_some() || fade {
            SetLayeredWindowAttributes(hwnd, COLORREF(0), if fade { 0 } else { 255 }, LWA_ALPHA)
                .map_err(|e| e.to_string())?;
        }
        let mut pt = POINT { x: s.x, y: s.y };
        if !ScreenToClient(parent, &mut pt).as_bool() {
            return Err("Desktop coordinates unavailable".into());
        }
        SetWindowPos(
            hwnd,
            icons.or(Some(HWND_TOP)),
            pt.x,
            pt.y,
            s.width,
            s.height,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
        .map_err(|e| e.to_string())?;
        #[cfg(debug_assertions)]
        eprintln!("Attached {hwnd:?} to {parent:?}, icons={icons:?}, {s:?}");
        Ok(())
    }
}
fn host(s: Screen, fade: bool) -> Res<isize> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    thread::spawn(move || unsafe {
        let h = match CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!("Drift wallpaper"),
            WS_POPUP,
            0,
            0,
            s.width,
            s.height,
            None,
            None,
            None,
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                let _ = tx.send(Err(e.to_string()));
                return;
            }
        };
        let result = attach_with_fade(h, &s, fade).map(|_| h.0 as isize);
        let failed = result.is_err();
        if tx.send(result).is_err() || failed {
            let _ = DestroyWindow(h);
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_APP + 19 {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if !IsWindow(Some(h)).as_bool() {
                break;
            }
        }
        let _ = DestroyWindow(h);
    });
    rx.recv()
        .map_err(|_| "Creating the desktop host failed".to_owned())?
}
pub struct Player {
    pub child: Child,
    pub pipe: String,
    hwnd: isize,
    pub has_audio: bool,
    volume: u8,
}
impl Player {
    pub fn start(exe: &Path, file: &Path, s: Screen) -> Res<Self> {
        Self::start_with_fade(exe, file, s, false)
    }
    pub(crate) fn start_with_fade(exe: &Path, file: &Path, s: Screen, fade: bool) -> Res<Self> {
        let hwnd = host(s, fade)?;
        let pipe = format!(r"\\.\pipe\drift-{}-{hwnd}", std::process::id());
        let child = Command::new(exe)
            .args([
                "--no-config",
                "--no-terminal",
                "--aid=auto",
                "--volume=0",
                "--volume-max=100",
                "--audio-display=no",
                "--no-osc",
                "--cache=no",
                "--vo=gpu,gpu-next",
                "--profile=fast",
                "--vd-lavc-threads=2",
                "--demuxer-max-bytes=8MiB",
                "--demuxer-max-back-bytes=1MiB",
                "--no-input-cursor",
                "--osd-level=0",
                "--no-input-default-bindings",
                "--hwdec=auto-safe",
                "--d3d11-flip=no",
                "--loop-file=inf",
                "--panscan=1",
                "--image-display-duration=inf",
                "--load-scripts=no",
                "--sub-auto=no",
                "--audio-file-auto=no",
                "--ytdl=no",
            ])
            .arg(format!("--wid={hwnd}"))
            .arg(format!("--input-ipc-server={pipe}"))
            .arg("--")
            .arg(file)
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| {
                close_host(hwnd);
                e.to_string()
            })?;
        watch(&child);
        let mut p = Self {
            child,
            pipe,
            hwnd,
            has_audio: false,
            volume: 0,
        };
        let deadline = std::time::Instant::now() + Duration::from_secs(7);
        while std::time::Instant::now() < deadline {
            if let Ok(Some(code)) = p.child.try_wait() {
                return Err(format!("mpv stopped ({code}). Check the media file."));
            }
            if let Ok(Some(audio)) = p.inspect_tracks() {
                p.has_audio = audio;
                return Ok(p);
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err("mpv could not load the media tracks in time".into())
    }
    // Probe once while the player is muted. Peek first to bound the wait
    // if mpv opens its IPC pipe but stops responding during file loading.
    fn inspect_tracks(&self) -> std::io::Result<Option<bool>> {
        let mut file = OpenOptions::new().read(true).write(true).open(&self.pipe)?;
        file.write_all(b"{\"command\":[\"get_property\",\"track-list\"],\"request_id\":9}\n")?;
        let mut reply = Vec::new();
        let mut chunk = [0u8; 4096];
        for _ in 0..60 {
            let mut n = 0u32;
            unsafe {
                windows::Win32::System::Pipes::PeekNamedPipe(
                    HANDLE(file.as_raw_handle()),
                    None,
                    0,
                    None,
                    Some(&mut n),
                    None,
                )
            }
            .map_err(std::io::Error::other)?;
            if n == 0 {
                thread::sleep(Duration::from_millis(4));
                continue;
            }
            let len = chunk.len().min(n as usize);
            let read = file.read(&mut chunk[..len])?;
            if read == 0 {
                break;
            }
            reply.extend_from_slice(&chunk[..read]);
            while let Some(end) = reply.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = reply.drain(..=end).collect();
                if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&line)
                    && val["request_id"] == 9
                {
                    return Ok(val["data"]
                        .as_array()
                        .filter(|list| !list.is_empty())
                        .map(|list| list.iter().any(|t| t["type"] == "audio")));
                }
            }
        }
        Ok(None)
    }
    pub fn volume(&mut self, level: u8) -> std::io::Result<()> {
        let level = level.min(100);
        if self.volume != level {
            let mut pipe = OpenOptions::new().read(true).write(true).open(&self.pipe)?;
            let cmd = serde_json::json!({"command":["set_property","volume",level]});
            pipe.write_all(format!("{cmd}\n").as_bytes())?;
            self.volume = level;
        }
        Ok(())
    }
    pub(crate) fn hwnd(&self) -> isize {
        self.hwnd
    }
    pub(crate) fn adjust(
        &self,
        speed: f64,
        brightness: i32,
        saturation: i32,
        fit: &str,
    ) -> std::io::Result<()> {
        let mut pipe = OpenOptions::new().read(true).write(true).open(&self.pipe)?;
        use serde_json::json;
        for (name, value) in [
            ("speed", json!(speed)),
            ("brightness", json!(brightness)),
            ("saturation", json!(saturation)),
            ("keepaspect", json!(fit != "stretch")),
            ("panscan", json!(if fit == "cover" { 1.0 } else { 0.0 })),
        ] {
            writeln!(pipe, "{}", json!({"command":["set_property",name,value]}))?;
        }
        Ok(())
    }
    pub fn pause(&self, on: bool) -> std::io::Result<()> {
        let mut f = OpenOptions::new().read(true).write(true).open(&self.pipe)?;
        writeln!(
            f,
            "{}",
            serde_json::json!({"command":["set_property","pause",on]})
        )
    }
}
fn close_host(hwnd: isize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as _)), WM_APP + 19, WPARAM(0), LPARAM(0));
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        close_host(self.hwnd);
    }
}

// Keep one non-inheritable job handle for the process lifetime. Windows closes
// it on exit even if Drift does not get a chance to run Drop.
pub fn watch(child: &Child) {
    use std::{os::windows::io::AsRawHandle, sync::OnceLock};
    use windows::Win32::System::JobObjects::*;
    static JOB: OnceLock<Option<isize>> = OnceLock::new();
    unsafe {
        let job = JOB.get_or_init(|| {
            let h = CreateJobObjectW(None, None).ok()?;
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                &limits as *const _ as _,
                std::mem::size_of_val(&limits) as _,
            )
            .is_err()
            {
                let _ = CloseHandle(h);
                return None;
            }
            Some(h.0 as isize)
        });
        if let Some(h) = job {
            let _ = AssignProcessToJobObject(HANDLE(*h as _), HANDLE(child.as_raw_handle()));
        }
    }
}

pub fn on_battery() -> bool {
    use windows::Win32::System::Power::*;
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status).is_ok() && status.ACLineStatus == 0 }
}
