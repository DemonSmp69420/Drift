import VideoVolume, { type AudioControls } from "./VideoVolume";
import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ExternalLink, LoaderCircle, Check, Power } from "lucide-react";
import { Storage, Metrics, Updates, type Choices } from "./Features";
export type SteamStatus = {
  configured: boolean;
  remembered: boolean;
  mirror: string;
  browser: string;
  repkg: string | null;
};
type Props = {
  choices: Choices;
  storage: string;
  initialTab: "Steam" | "Playback";
  audio: AudioControls;
  steam: SteamStatus;
  auto: boolean;
  eco: boolean;
  saved: () => void;
};
export default function Preferences({
  initialTab,
  choices,
  storage,
  audio,
  steam,
  auto,
  eco,
  saved,
}: Props) {
  const [form, set] = useState({
    key: "",
    choices,
    remember: steam.remembered,
    forget: false,
    mirror: steam.mirror,
    browser: steam.browser,
    auto,
    eco,
  });
  const [tab, select] = useState<string>(initialTab),
    [busy, wait] = useState(false),
    [message, report] = useState(""),
    [verified, verify] = useState(false);
  const edit = (changes: Partial<typeof form>) => {
    set({ ...form, ...changes });
    report("");
    if (changes.key !== undefined || changes.forget !== undefined)
      verify(false);
  };
  const hasKey = !!form.key.trim() || (steam.configured && !form.forget);
  async function handle(action: "save_settings" | "test_key" | "open_steam") {
    wait(true);
    report("");
    try {
      await invoke(
        action,
        action === "save_settings"
          ? { form }
          : action === "test_key"
            ? { key: form.key }
            : {},
      );
      if (action === "save_settings") saved();
      if (action === "test_key") verify(true);
    } catch (e) {
      report(String(e));
    } finally {
      wait(false);
    }
  }
  const prefs = form.choices;
  const toggle = (
    key: Exclude<keyof Choices, "storage" | "labs">,
    label: string,
  ) => (
    <label className="line">
      <input
        type="checkbox"
        checked={prefs[key]}
        onChange={(e) =>
          edit({ choices: { ...prefs, [key]: e.target.checked } })
        }
      />
      {label}
    </label>
  );
  return (
    <>
      <div
        className="tabs modes sections"
        aria-label="Settings section"
        role="group"
      >
        {["Playback", "General", "Downloads", "Steam", "Experimental"].map(
          (t) => (
            <button key={t} aria-pressed={tab === t} onClick={() => select(t)}>
              {t}
            </button>
          ),
        )}
      </div>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          handle("save_settings");
        }}
      >
        <fieldset disabled={busy}>
          {tab === "General" ? (
            <>
              <h3>Startup</h3>
              {toggle("startup", "Start silently with Windows")}
              {toggle("restore", "Restore previous wallpapers on launch")}
              <small>
                Web projects from other creators require approval each session.
              </small>
              <h3 className="mt-5">Appearance</h3>
              {toggle("previews", "Play muted video previews on hover")}
              {toggle("fade", "Crossfade on the same display")}
              {toggle(
                "accent",
                "Match Windows accent and taskbar to the wallpaper",
              )}
              <small>
                Changes your Windows user colors while Drift runs. Taskbar tint
                depends on your Windows theme.
              </small>
              <h3 className="mt-5">Updates</h3>
              {toggle("updates", "Check GitHub for releases daily")}
              <Updates />
            </>
          ) : tab === "Experimental" ? (
            <>
              <h3>Experimental features</h3>
              {(
                [
                  [
                    "shortcuts",
                    "Global shortcuts",
                    "Ctrl + Alt + P pauses, N skips and M mutes.",
                  ],
                  [
                    "schedule",
                    "Time-based wallpapers",
                    "Set daily times under Library → Playlist.",
                  ],
                  [
                    "creator",
                    "Wallpaper creator",
                    "Open Personalize on a video or image to create a variant.",
                  ],
                  [
                    "stats",
                    "Performance stats",
                    "Sample CPU, GPU and RAM while this panel is open.",
                  ],
                ] as const
              ).map(([key, title, help]) => (
                <div key={key}>
                  <label className="line">
                    <input
                      type="checkbox"
                      checked={prefs.labs[key]}
                      onChange={(e) =>
                        edit({
                          choices: {
                            ...prefs,
                            labs: { ...prefs.labs, [key]: e.target.checked },
                          },
                        })
                      }
                    />
                    {title}
                  </label>
                  <small>{help}</small>
                </div>
              ))}
              {choices.labs.stats && prefs.labs.stats && <Metrics />}
            </>
          ) : tab === "Steam" ? (
            <>
              <div className="row-title">
                <h3>Steam Web API key · Optional</h3>
                <button
                  type="button"
                  className="mini"
                  onClick={() => handle("open_steam")}
                >
                  Open Steam <ExternalLink />
                </button>
              </div>
              <p>
                Leave this blank for public Workshop search. Save a key only to
                switch to Steam’s Web API.
              </p>
              <ol className="steps">
                <li>
                  Sign in at <strong>steamcommunity.com/dev/apikey</strong> in
                  your browser.
                </li>
                <li>
                  Copy your existing key, or complete Steam’s registration form
                  if offered. Keep your key private.
                </li>
                <li>Paste the key below, test it, then save your settings.</li>
              </ol>
              <div className="keyrow">
                <label className="field">
                  <input
                    type="password"
                    aria-label="Steam Web API key"
                    autoComplete="off"
                    value={form.key}
                    placeholder={
                      steam.configured && !form.forget
                        ? "Key configured · paste to replace"
                        : "Paste your 32-character key"
                    }
                    onChange={(e) =>
                      edit({ key: e.target.value, forget: false })
                    }
                  />
                </label>
                <button
                  type="button"
                  disabled={!hasKey}
                  onClick={() => handle("test_key")}
                >
                  {verified ? (
                    <>
                      <Check />
                      Verified
                    </>
                  ) : (
                    "Test key"
                  )}
                </button>
              </div>
              <label className="line">
                <input
                  type="checkbox"
                  checked={form.remember}
                  disabled={form.forget}
                  onChange={(e) => edit({ remember: e.target.checked })}
                />
                Remember key for this Windows account
              </label>
              <small>
                {form.remember && !form.forget
                  ? "Windows encrypts the saved key for your user profile."
                  : "The key stays in memory until you quit Drift."}
              </small>
              {steam.configured && (
                <button
                  className="link"
                  type="button"
                  onClick={() => edit({ forget: !form.forget, key: "" })}
                >
                  {form.forget
                    ? "Key will be removed on save · Undo"
                    : "Forget key"}
                </button>
              )}
            </>
          ) : tab === "Downloads" ? (
            <>
              <Storage
                choices={prefs}
                path={
                  choices.storage ? "Default · Windows local app data" : storage
                }
                change={(v) => edit({ choices: v })}
                report={report}
              />
              <h3 className="mt-5">Browser downloads</h3>
              <p>
                Choose Browser on a Workshop item to open
                steamworkshopdownloader.net. Drift can detect the completed file
                in Windows Downloads.
              </p>
              <details className="zip-option">
                <summary>Advanced download providers</summary>
                <label className="field">
                  Direct download URL template
                  <input
                    type="url"
                    placeholder="https://example.org/download?id={publishedfileid}"
                    value={form.mirror}
                    onChange={(e) => edit({ mirror: e.target.value })}
                  />
                </label>
                <small>
                  Use a trusted file endpoint with {"{publishedfileid}"}. Leave
                  blank to use public downloads only. URLs are saved as plain
                  text. Never include secrets.
                </small>
                <label className="field">
                  Additional browser site · Optional
                  <input
                    type="url"
                    placeholder="https://example.org/"
                    value={form.browser}
                    onChange={(e) => edit({ browser: e.target.value })}
                  />
                </label>
                <small>
                  To add a second site, enter its URL here. It can include{" "}
                  {"{publishedfileid}"} and {"{appid}"}.
                </small>
              </details>
              <div className="tools-status">
                <h3>Scene extraction</h3>
                <div className="row-title">
                  <span>RePKG</span>
                  <small title={steam.repkg || ""} className="truncate">
                    {steam.repkg || "Missing · reinstall Drift"}
                  </small>
                </div>
              </div>
            </>
          ) : (
            <>
              <div className="volume-preference">
                <h3>Video volume</h3>
                <VideoVolume audio={audio} />
                <small>
                  Changes apply immediately and are saved automatically. Only
                  one display plays sound at a time.
                </small>
              </div>
              {toggle("duck", "Lower volume when other apps play sound")}
              <h3 className="mt-5">Automatic pause</h3>
              {toggle(
                "smart",
                "Pause on lock, presentations and fullscreen games",
              )}
              <label className="line">
                <input
                  type="checkbox"
                  checked={form.auto}
                  onChange={(e) => edit({ auto: e.target.checked })}
                />
                Pause under maximized and fullscreen apps
              </label>
              <label className="line">
                <input
                  type="checkbox"
                  checked={form.eco}
                  onChange={(e) => edit({ eco: e.target.checked })}
                />
                Pause while running on battery
              </label>
              <h3 className="mt-6">System tray</h3>
              <p>
                Close or minimize to keep wallpapers running. Open Drift from
                the notification area or launch it again. Windows may place it
                under the hidden icons arrow.
              </p>
              <p>
                Right-click the tray icon to pause, skip, stop playback or quit.
              </p>
              <button
                type="button"
                className="mt-5"
                onClick={() => invoke("quit")}
              >
                <Power />
                Quit Drift
              </button>
            </>
          )}
        </fieldset>
        {message && (
          <div role="alert" className="formerror">
            {message}
          </div>
        )}
        <div className="row-title actions">
          <small>
            {tab === "Steam"
              ? verified
                ? "Steam accepted this key."
                : "Public Workshop search works without a key."
              : "Settings are saved on this PC."}
          </small>
          <button className="primary" disabled={busy}>
            {busy && <LoaderCircle className="animate-spin" />}Save settings
          </button>
        </div>
      </form>
    </>
  );
}
