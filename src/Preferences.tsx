import VideoVolume, { type AudioControls } from "./VideoVolume";
import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ExternalLink,
  KeyRound,
  Monitor,
  LoaderCircle,
  Check,
  ChevronDown,
  Power,
} from "lucide-react";
export type SteamStatus = {
  configured: boolean;
  remembered: boolean;
  account: boolean;
  remember_login: boolean;
  mirror: string;
  browser: string;
  depot: string | null;
  repkg: string | null;
};
type Props = {
  downloads: boolean;
  audio: AudioControls;
  steam: SteamStatus;
  auto: boolean;
  eco: boolean;
  saved: () => void;
};
export default function Preferences({
  downloads,
  audio,
  steam,
  auto,
  eco,
  saved,
}: Props) {
  const [form, set] = useState({
    username: "",
    password: "",
    key: "",
    remember: steam.remembered,
    forget: false,
    logout: false,
    remember_login: steam.remember_login,
    mirror: steam.mirror,
    browser: steam.browser,
    auto,
    eco,
  });
  const [tab, select] = useState(downloads ? "Downloads" : "Steam"),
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
  return (
    <>
      <div className="tabs modes" aria-label="Settings section" role="group">
        <button aria-pressed={tab === "Steam"} onClick={() => select("Steam")}>
          <KeyRound />
          Steam
        </button>
        <button
          aria-pressed={tab === "Downloads"}
          onClick={() => select("Downloads")}
        >
          Downloads
        </button>
        <button
          aria-pressed={tab === "Playback"}
          onClick={() => select("Playback")}
        >
          <Monitor />
          Playback & tray
        </button>
      </div>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          handle("save_settings");
        }}
      >
        <fieldset disabled={busy}>
          {tab === "Steam" ? (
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
              <h3>Wallpaper Engine mirror</h3>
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
                Browser downloader site · Optional
                <input
                  type="url"
                  placeholder="https://example.org/"
                  value={form.browser}
                  onChange={(e) => edit({ browser: e.target.value })}
                />
              </label>
              <small>
                May include {"{publishedfileid}"} and {"{appid}"}. Drift sends
                no Steam credentials to these sites.
              </small>
              <details className="access" open={downloads}>
                <summary>
                  Free Steam login{" "}
                  <small>
                    {steam.account && !form.logout ? "Account set" : "Optional"}
                  </small>
                  <ChevronDown />
                </summary>
                <p>
                  Drift tries Wallpaper Alive and ScreenPlay anonymously first.
                  It uses this account only if Steam denies access.
                </p>
                <div className="fields">
                  <label className="field">
                    Account name
                    <input
                      autoComplete="off"
                      value={form.username}
                      onChange={(e) =>
                        edit({ username: e.target.value, logout: false })
                      }
                    />
                  </label>
                  <label className="field">
                    Password
                    <input
                      type="password"
                      autoComplete="new-password"
                      value={form.password}
                      onChange={(e) =>
                        edit({ password: e.target.value, logout: false })
                      }
                    />
                  </label>
                </div>
                <label className="line">
                  <input
                    type="checkbox"
                    checked={form.remember_login}
                    onChange={(e) => edit({ remember_login: e.target.checked })}
                  />
                  Remember login with Windows encryption
                </label>
                {steam.account && (
                  <button
                    type="button"
                    className="link"
                    onClick={() =>
                      edit({ logout: !form.logout, username: "", password: "" })
                    }
                  >
                    {form.logout
                      ? "Sign-in will be cleared · Undo"
                      : "Clear login"}
                  </button>
                )}
              </details>
              <div className="tools-status">
                <h3>Bundled tools</h3>
                {[
                  ["DepotDownloader", steam.depot],
                  ["RePKG", steam.repkg],
                ].map(([name, file]) => (
                  <div className="row-title" key={name}>
                    <span>{name}</span>
                    <small title={file || ""} className="truncate">
                      {file || "Missing · reinstall Drift"}
                    </small>
                  </div>
                ))}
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
              <h3>Automatic pause</h3>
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
