use crate::{Data, Engine, Res, View, settings};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
use tauri::State;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Audio {
    pub volume: u8,
    pub muted: bool,
}
impl Default for Audio {
    fn default() -> Self {
        Self {
            volume: 35,
            muted: true,
        }
    }
}
impl Audio {
    pub fn load(root: &Path) -> Self {
        fs::read(root.join("audio.json"))
            .ok()
            .and_then(|v| serde_json::from_slice::<Self>(&v).ok())
            .filter(|s| s.volume <= 100)
            .unwrap_or_default()
    }
    fn toggled(self) -> Self {
        if self.volume == 0 {
            return Self {
                muted: false,
                ..Default::default()
            };
        }
        Self {
            muted: !self.muted,
            ..self
        }
    }
    fn effective(self) -> u8 {
        if self.muted { 0 } else { self.volume }
    }
}
impl Engine {
    pub fn has_track(&self, target: &str) -> bool {
        self.active
            .get(target)
            .is_some_and(|r| matches!(&r.view,View::Video(p) if p.has_audio))
    }
    // Mute the old source before raising the new one. New players start at zero.
    // Only changed volumes touch the pipe. A failed write is retried on the next tick.
    pub fn sync_audio(&mut self) -> Res<()> {
        if self.source.as_deref().is_some_and(|k| !self.has_track(k)) {
            self.source = None;
        }
        let level = self.audio.effective();
        let level = ((level as u16 * (100 - self.reduction) as u16) / 100) as u8;
        for (name, r) in &mut self.active {
            if (level == 0 || Some(name) != self.source.as_ref())
                && let View::Video(p) = &mut r.view
            {
                p.volume(0)
                    .map_err(|_| "Could not silence the previous player. Retrying…")?;
            }
        }
        if level > 0
            && let Some(r) = self.source.as_ref().and_then(|k| self.active.get_mut(k))
            && let View::Video(p) = &mut r.view
        {
            p.volume(((level as u16 * r.gain as u16) / 100) as u8)
                .map_err(|_| "Could not update video volume. Retrying…")?;
        }
        Ok(())
    }
}
fn update(data: &Data, value: Option<Audio>, target: Option<String>) -> Res<()> {
    let mut engine = data.engine.lock().unwrap();
    let next = value.unwrap_or_else(|| engine.audio.toggled());
    if next.volume > 100 {
        return Err("Volume must be between 0 and 100.".into());
    }
    if let Some(name) = &target
        && !engine.has_track(name)
    {
        return Err("This display no longer has a video soundtrack.".into());
    }
    let changed = next != engine.audio;
    engine.audio = next;
    if let Some(name) = target {
        engine.source = Some(name);
    } else if engine.source.is_none() && next.effective() > 0 {
        let available = engine
            .active
            .keys()
            .filter(|k| engine.has_track(k))
            .min()
            .cloned();
        engine.source = available;
    }
    let playback = engine.sync_audio();
    if changed {
        settings::write(
            &data.root,
            "audio.json",
            &serde_json::to_vec(&next).map_err(|e| e.to_string())?,
        )?;
    }
    playback
}
#[tauri::command]
pub fn set_audio(data: State<Data>, value: Audio, target: Option<String>) -> Res<()> {
    update(&data, Some(value), target)
}
pub fn toggle(data: &Data) -> Res<()> {
    update(data, None, None)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_levels() {
        let a = Audio {
            volume: 66,
            muted: false,
        };
        assert_eq!(a.toggled().effective(), 0);
        assert_eq!(a.toggled().toggled(), a);
        assert_eq!(Audio::default().effective(), 0);
        assert!(
            Audio {
                volume: 0,
                muted: false
            }
            .toggled()
            .effective()
                > 0
        );
    }
    #[test]
    fn invalid_levels_are_silent() {
        let dir = std::env::temp_dir().join(crate::library::unique());
        fs::create_dir(&dir).unwrap();
        for bytes in [r#"{"volume":101,"muted":false}"#, "bad"] {
            settings::write(&dir, "audio.json", bytes.as_bytes()).unwrap();
            assert_eq!(Audio::load(&dir).effective(), 0);
        }
        settings::write(&dir, "audio.json", br#"{"volume":51,"muted":false}"#).unwrap();
        assert_eq!(Audio::load(&dir).effective(), 51);
        fs::remove_dir_all(dir).unwrap();
    }
}
