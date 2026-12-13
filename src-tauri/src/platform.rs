use super::*;
use std::{
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    thread,
};
use windows::{
    Win32::{
        Foundation::*,
        Media::Audio::{Endpoints::IAudioMeterInformation, *},
        System::{Com::*, Performance::*, ProcessStatus::*, Registry::*, Threading::*},
        UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::{HSTRING, Interface, PCWSTR, w},
};
pub fn open(url: &str) -> Res<()> {
    let url = HSTRING::from(url);
    let h = unsafe { ShellExecuteW(None, w!("open"), &url, None, None, SW_SHOWNORMAL) };
    if h.0 as isize <= 32 {
        return Err("Cannot open the browser.".into());
    }
    Ok(())
}
pub fn startup(enable: bool) -> Res<()> {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w!("DriftWallpaper");
    let status = unsafe {
        if enable {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let value = HSTRING::from(format!("\"{}\" --tray", exe.display()));
            if value.len() > 259 {
                return Err("Install Drift in a shorter path for Windows startup.".into());
            }
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key,
                name,
                REG_SZ.0,
                Some(value.as_ptr().cast()),
                ((value.len() + 1) * 2) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name)
        }
    };
    if status == ERROR_SUCCESS || !enable && status == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(format!("Windows could not change startup ({})", status.0))
    }
}
pub fn sleeping() -> bool {
    use windows::Win32::System::StationsAndDesktops::*;
    unsafe {
        let Ok(desktop) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS)
        else {
            return true;
        };
        let mut name = [0u16; 128];
        let status = GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            256,
            None,
        );
        let _ = CloseDesktop(desktop);
        if status.is_ok()
            && String::from_utf16_lossy(&name)
                .trim_end_matches('\0')
                .eq_ignore_ascii_case("Winlogon")
        {
            return true;
        }
        matches!(
            SHQueryUserNotificationState(),
            Ok(QUNS_RUNNING_D3D_FULL_SCREEN) | Ok(QUNS_PRESENTATION_MODE)
        )
    }
}
pub fn other_audio(excluded: &[u32]) -> bool {
    unsafe fn audible(excluded: &[u32]) -> windows::core::Result<bool> {
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for i in 0..sessions.GetCount()? {
                let Ok(session) = sessions.GetSession(i) else {
                    continue;
                };
                let Ok(s) = session.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let Ok(pid) = s.GetProcessId() else { continue };
                if pid == 0 || pid == std::process::id() || excluded.contains(&pid) {
                    continue;
                }
                if s.cast::<IAudioMeterInformation>()
                    .and_then(|m| m.GetPeakValue())
                    .unwrap_or_default()
                    > 0.005
                {
                    return Ok(true);
                }
            }
            Ok(false)
        }
    }
    unsafe { audible(excluded).unwrap_or(false) }
}
pub fn init_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}
pub fn keys(app: AppHandle) {
    thread::spawn(move || {
        let actions = [("toggle", b'P'), ("next", b'N'), ("sound", b'M')];
        let mut registered = false;
        loop {
            let d = app.state::<Data>();
            let enabled = d.profile.lock().unwrap().choices.labs.shortcuts;
            if !enabled && registered {
                for n in 0..actions.len() {
                    unsafe {
                        let _ = UnregisterHotKey(None, 500 + n as i32);
                    }
                }
                registered = false;
            }
            if !enabled {
                let _idle = d
                    .key_wake
                    .wait_while(d.profile.lock().unwrap(), |p| !p.choices.labs.shortcuts)
                    .unwrap();
                continue;
            }
            if !registered {
                for (n, (_, key)) in actions.iter().enumerate() {
                    if unsafe {
                        RegisterHotKey(
                            None,
                            500 + n as i32,
                            MOD_ALT | MOD_CONTROL | MOD_NOREPEAT,
                            *key as u32,
                        )
                    }
                    .is_err()
                    {
                        let _ = app.emit_to(
                            "main",
                            "issue",
                            format!("Ctrl+Alt+{} is already in use.", *key as char),
                        );
                    }
                }
                registered = true;
            }
            let mut msg = MSG::default();
            while unsafe { PeekMessageW(&mut msg, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }.as_bool()
            {
                if let Some((action, _)) = actions.get(msg.wParam.0.wrapping_sub(500)) {
                    tray(&app, action)
                }
            }
            thread::sleep(Duration::from_millis(120));
        }
    });
}
fn usage(ids: &[u32]) -> (u64, u64) {
    let mut ticks = 0;
    let mut bytes = 0;
    unsafe {
        for &id in ids {
            let Ok(h) = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, id) else {
                continue;
            };
            let [mut a, mut b, mut kernel, mut user] = [FILETIME::default(); 4];
            if GetProcessTimes(h, &mut a, &mut b, &mut kernel, &mut user).is_ok() {
                for t in [kernel, user] {
                    ticks += ((t.dwHighDateTime as u64) << 32) + t.dwLowDateTime as u64;
                }
            }
            let mut mem = PROCESS_MEMORY_COUNTERS::default();
            let size = std::mem::size_of_val(&mem) as u32;
            if K32GetProcessMemoryInfo(h, &mut mem, size).as_bool() {
                bytes += mem.WorkingSetSize as u64;
            }
            let _ = CloseHandle(h);
        }
    }
    (ticks, bytes)
}
struct Gpu(PDH_HQUERY, PDH_HCOUNTER);
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            let _ = PdhCloseQuery(self.0);
        }
    }
}
impl Gpu {
    fn start() -> Option<Self> {
        unsafe {
            let mut q = PDH_HQUERY::default();
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut q) != 0 {
                return None;
            }
            let mut group = Self(q, PDH_HCOUNTER::default());
            if PdhAddEnglishCounterW(
                q,
                w!("\\GPU Engine(*)\\Utilization Percentage"),
                0,
                &mut group.1,
            ) != 0
                || PdhCollectQueryData(q) != 0
            {
                return None;
            }
            Some(group)
        }
    }
    fn sample(&self, ids: &[u32]) -> Option<f64> {
        unsafe {
            if PdhCollectQueryData(self.0) != 0 {
                return None;
            }
            let (mut size, mut count) = (0, 0);
            PdhGetFormattedCounterArrayW(self.1, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            if size == 0 || size > 16 * 1024 * 1024 {
                return None;
            }
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let ptr = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(
                self.1,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                Some(ptr),
            ) != 0
                || count as usize * std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()
                    > buf.len() * 8
            {
                return None;
            }
            let mut peak = 0f64;
            for row in std::slice::from_raw_parts(ptr, count as usize) {
                if row.FmtValue.CStatus > 1 || row.szName.is_null() {
                    continue;
                }
                let name = row.szName.to_string().unwrap_or_default();
                if name
                    .strip_prefix("pid_")
                    .and_then(|s| s.split('_').next())
                    .and_then(|s| s.parse::<u32>().ok())
                    .is_some_and(|pid| ids.contains(&pid))
                {
                    peak = peak.max(row.FmtValue.Anonymous.doubleValue);
                }
            }
            Some(peak.clamp(0., 100.))
        }
    }
}
#[tauri::command]
pub(crate) async fn performance(app: AppHandle) -> Res<serde_json::Value> {
    let d = app.state::<Data>();
    if !d.profile.lock().unwrap().choices.labs.stats {
        return Err("Enable performance stats first.".into());
    }
    let mut ids = d.engine.lock().unwrap().players();
    ids.push(std::process::id());
    tauri::async_runtime::spawn_blocking(move || {
        let gpu = Gpu::start();
        let (first, _) = usage(&ids);
        let start = std::time::Instant::now();
        thread::sleep(Duration::from_millis(800));
        let (second, bytes) = usage(&ids);
        let n = unsafe { GetActiveProcessorCount(0xffff) }.max(1);
        let cpu = second.saturating_sub(first) as f64
            / (start.elapsed().as_secs_f64() * 100_000.0 * n as f64);
        let peak = gpu.and_then(|g| g.sample(&ids));
        serde_json::json!({"cpu":cpu.min(100.),"memory":bytes,"gpu":peak,"players":ids.len()-1})
    })
    .await
    .map_err(|e| e.to_string())
}

// Use PowerShell's built-in .NET image reader on the generated thumbnail only.
// No paths from wallpaper metadata are interpolated into script source.
pub fn accent(d: &Data, thumb: Option<&str>) -> Res<()> {
    let _guard = d.tint.lock().unwrap();
    let backup = d.root.join("accent-backup.json");
    if thumb.is_none() && !backup.exists() {
        return Ok(());
    }
    if thumb.is_some() && !d.profile.lock().unwrap().choices.accent {
        return Ok(());
    }
    let ps = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .ok_or("Missing Windows directory")?
        .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let status = Command::new(ps)
        .creation_flags(0x08000000)
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            include_str!("accent.ps1"),
        ])
        .env("DRIFT_THUMB", thumb.unwrap_or(""))
        .env("DRIFT_BACKUP", backup)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("Windows could not synchronize the taskbar accent.".into());
    }
    unsafe {
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(w!("ImmersiveColorSet").as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            100,
            None,
        );
    }
    Ok(())
}

pub fn fade(raw: isize) {
    let hwnd = HWND(raw as _);
    for step in 1..=18 {
        let x = step as f32 / 18.;
        let alpha = (255. * x * x * (3. - 2. * x)).round() as u8;
        unsafe {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
        }
        if step < 18 {
            thread::sleep(Duration::from_millis(16))
        }
    }
}
