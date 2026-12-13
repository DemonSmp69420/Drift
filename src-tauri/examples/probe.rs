use drift_lib::desktop::*;
use std::{
    fs::OpenOptions,
    io::{BufRead, BufReader, Write},
    thread::sleep,
    time::Duration,
};
fn property(p: &Player, k: &str) -> serde_json::Value {
    let mut f = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&p.pipe)
        .unwrap();
    writeln!(
        f,
        "{}",
        serde_json::json!({"command":["get_property",k],"request_id":5})
    )
    .unwrap();
    for line in BufReader::new(f).lines() {
        let val: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
        if val["request_id"] == 5 {
            return val["data"].clone();
        }
    }
    panic!("IPC disconnected")
}
fn main() {
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let args: Vec<_> = std::env::args_os().collect();
    let p = Player::start(args[1].as_ref(), args[2].as_ref(), screens()[0].clone()).unwrap();
    let wait = || sleep(Duration::from_millis(700));
    wait();
    let t = property(&p, "time-pos");
    wait();
    let t2 = property(&p, "time-pos");
    println!(
        "Clock {t} -> {t2}, output {}, dimensions {}",
        property(&p, "current-vo"),
        property(&p, "osd-dimensions")
    );
    assert_ne!(t, t2);
    assert!(t2.is_number());
    assert!(property(&p, "vo-configured") == true);
    p.pause(true).unwrap();
    wait();
    assert_eq!(property(&p, "pause"), true);
    let a = property(&p, "time-pos");
    wait();
    assert_eq!(a, property(&p, "time-pos"));
    p.pause(false).unwrap();
    wait();
    assert_ne!(a, property(&p, "time-pos"));
    println!("Pause and resume passed");
}
