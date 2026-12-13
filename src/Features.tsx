import { timeLabel, automatic, reorder } from "./rules";
import { useEffect, useState } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ArrowUp,
  ArrowDown,
  FolderOpen,
  X,
  Plus,
  ExternalLink,
} from "lucide-react";
import type { Item } from "./App";

export type Look = {
  speed: number;
  brightness: number;
  saturation: number;
  fit: string;
  volume: number;
};
export const basic: Look = {
  speed: 1,
  brightness: 0,
  saturation: 0,
  fit: "cover",
  volume: 100,
};
export const defaults = {
  startup: false,
  restore: false,
  storage: "",
  updates: true,
  previews: true,
  duck: false,
  smart: true,
  fade: true,
  accent: false,
  labs: { shortcuts: false, schedule: false, creator: false, stats: false },
};
export type Choices = typeof defaults;
export type Rotation = {
  name: string;
  scheduled: boolean;
  target: string;
  ids: string[];
  minutes: number;
  enabled: boolean;
  times: [number, string][];
};
export const emptyRotation: Rotation = {
  name: "",
  scheduled: false,
  target: "",
  ids: [],
  minutes: 10,
  enabled: false,
  times: [],
};

export function Thumbnail({
  item,
  enabled,
  art,
}: {
  item: Item;
  enabled: boolean;
  art: string;
}) {
  const [hover, set] = useState(false),
    [src, show] = useState("");
  useEffect(() => {
    if (!hover || !enabled || item.kind !== "Video") return;
    let active = true;
    const timer = setTimeout(
      () =>
        invoke<string>("preview", { id: item.id })
          .then((path) => {
            if (active) show(convertFileSrc(path));
          })
          .catch(() => {}),
      350,
    );
    return () => {
      active = false;
      clearTimeout(timer);
      show("");
    };
  }, [hover, item.id, enabled, item.kind]);
  return (
    <span
      className="thumbnail"
      onPointerEnter={() => set(true)}
      onPointerLeave={() => set(false)}
    >
      <img src={art} loading="lazy" alt="" />
      {src &&
        (/\.gif$/i.test(src) ? (
          <img src={src} alt="" />
        ) : (
          <video
            muted
            loop
            autoPlay
            playsInline
            src={src}
            onError={() => show("")}
          />
        ))}
    </span>
  );
}
export function Personalize({
  item,
  initial,
  creator,
  save,
  create,
}: {
  item: Item;
  initial: Look;
  creator: boolean;
  save: (look: Look) => void;
  create: (title: string, look: Look) => void;
}) {
  const [value, set] = useState(initial),
    [name, rename] = useState(item.title + " · Edit");
  const field = (
    key: "speed" | "brightness" | "saturation" | "volume",
    label: string,
    min: number,
    max: number,
    step = 1,
  ) => (
    <label className="adjust-line">
      {label}
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value[key]}
        onChange={(e) => set({ ...value, [key]: e.target.valueAsNumber })}
      />
      <output>
        {value[key]}
        {key === "speed" ? "×" : "%"}
      </output>
    </label>
  );
  return (
    <div className="panel-fields">
      {item.thumb && (
        <img
          className="look-preview"
          alt={item.title}
          src={convertFileSrc(item.thumb)}
          style={{
            filter:
              "brightness(" +
              (100 + value.brightness) +
              "%) saturate(" +
              (100 + value.saturation) +
              "%)",
            objectFit:
              value.fit === "stretch"
                ? "fill"
                : value.fit === "cover"
                  ? "cover"
                  : "contain",
          }}
        />
      )}
      {item.kind === "Video" && field("speed", "Speed", 0.25, 3, 0.05)}
      {field("brightness", "Brightness", -100, 100)}
      {field("saturation", "Saturation", -100, 100)}
      {item.kind === "Video" && field("volume", "Volume limit", 0, 100)}
      <label className="row-title">
        Scaling
        <select
          className="native"
          value={value.fit}
          onChange={(e) => set({ ...value, fit: e.target.value })}
        >
          <option value="cover">Fill</option>
          <option value="contain">Fit</option>
          <option value="stretch">Stretch</option>
        </select>
      </label>
      <small>
        Preview is approximate. Changes apply to this wallpaper across displays.
      </small>
      <div className="row-title">
        <button onClick={() => set(basic)}>Reset</button>
        <button className="primary" onClick={() => save(value)}>
          Save adjustments
        </button>
      </div>
      {creator && (
        <details className="zip-option">
          <summary>Create a new wallpaper · Experimental</summary>
          <label className="field">
            Name
            <input
              value={name}
              maxLength={100}
              onChange={(e) => rename(e.target.value)}
            />
          </label>
          <small>
            Save these effects as a separate library item that uses the same
            media file.
          </small>
          <button
            className="mt-3"
            disabled={!name.trim()}
            onClick={() => create(name, value)}
          >
            Create wallpaper
          </button>
        </details>
      )}
    </div>
  );
}
export function Playlist({
  items,
  initial,
  playlists,
  remove,
  target,
  screens,
  schedule,
  save,
}: {
  items: Item[];
  initial: Rotation;
  playlists: Rotation[];
  remove: (name: string) => void;
  target: string;
  screens: { id: string }[];
  schedule: boolean;
  save: (v: Rotation) => void;
}) {
  const eligible = items.filter(automatic);
  const [value, set] = useState<Rotation>({
    ...initial,
    name: initial.name || "My playlist",
    target: screens.some((s) => s.id === initial.target)
      ? initial.target
      : target,
    minutes: initial.minutes || 10,
  });
  const options = eligible.map((i) => (
    <option key={i.id} value={i.id}>
      {i.title}
    </option>
  ));
  const timed = schedule && value.scheduled && value.times.length > 0;
  function move(index: number, step: number) {
    const ids = reorder(value.ids, index, step);
    set({ ...value, ids });
  }
  return (
    <div className="panel-fields">
      {playlists.length > 0 && (
        <div className="row-title">
          <select
            aria-label="Saved playlist"
            className="native grow min-w-0"
            value={playlists.find((p) => p.name === value.name)?.name || ""}
            onChange={(e) => {
              const selected =
                playlists.find((p) => p.name === e.target.value) ||
                emptyRotation;
              set({
                ...selected,
                target: screens.some((s) => s.id === selected.target)
                  ? selected.target
                  : target,
                minutes: selected.minutes || 10,
              });
            }}
          >
            <option value="">New playlist</option>
            {playlists.map((p) => (
              <option key={p.name}>{p.name}</option>
            ))}
          </select>
          {playlists.some((p) => p.name === value.name) && (
            <button
              className="mini"
              onClick={() => {
                if (
                  window.confirm(
                    "Delete this playlist? Your wallpapers will stay in the library.",
                  )
                )
                  remove(value.name);
              }}
            >
              Delete
            </button>
          )}
        </div>
      )}
      <label className="field">
        Playlist name
        <input
          value={value.name}
          maxLength={64}
          placeholder="Name your playlist"
          onChange={(e) => set({ ...value, name: e.target.value })}
        />
      </label>
      <label className="row-title">
        Display
        <select
          className="native"
          value={value.target}
          onChange={(e) => set({ ...value, target: e.target.value })}
        >
          {screens.map((s, i) => (
            <option key={s.id} value={s.id}>
              {s.id === "span"
                ? "Span displays"
                : "Display " + (i + (screens[0].id === "span" ? 0 : 1))}
            </option>
          ))}
        </select>
      </label>
      {schedule && (
        <details open={timed} className="zip-option">
          <summary>Time of day · Experimental</summary>
          {!!value.times.length && (
            <label className="line">
              <input
                type="checkbox"
                checked={value.scheduled}
                onChange={(e) => set({ ...value, scheduled: e.target.checked })}
              />
              Use daily schedule
            </label>
          )}
          <small>
            Daily times use your local clock and take priority over interval
            rotation. Turn off the schedule to return to interval rotation.
          </small>
          {value.times.map(([t, id], n) => (
            <div className="row-title mt-3" key={n}>
              <input
                aria-label="Start time"
                type="time"
                className="native"
                value={timeLabel(t)}
                onChange={(e) => {
                  if (!e.target.value) return;
                  const [h, m] = e.target.value.split(":").map(Number);
                  const times = [...value.times];
                  times[n] = [h * 60 + m, id];
                  set({ ...value, times });
                }}
              />
              <select
                aria-label="Scheduled wallpaper"
                className="native grow min-w-0"
                value={id}
                onChange={(e) => {
                  const times = [...value.times];
                  times[n] = [t, e.target.value];
                  set({ ...value, times });
                }}
              >
                {options}
              </select>
              <button
                title="Remove time"
                className="icon"
                onClick={() =>
                  set({
                    ...value,
                    times: value.times.filter((_, i) => i !== n),
                  })
                }
              >
                <X />
              </button>
            </div>
          ))}
          <button
            className="mt-3"
            disabled={!eligible.length}
            onClick={() =>
              set({
                ...value,
                scheduled: true,
                times: [
                  ...value.times,
                  [(420 + value.times.length * 300) % 1440, eligible[0].id],
                ],
              })
            }
          >
            <Plus />
            Add time
          </button>
        </details>
      )}
      {!timed && (
        <>
          <label className="line">
            <input
              type="checkbox"
              checked={value.enabled}
              onChange={(e) => set({ ...value, enabled: e.target.checked })}
            />
            Rotate automatically
          </label>
          <label className="row-title">
            Minutes per wallpaper
            <input
              type="number"
              className="native"
              min={1}
              max={1440}
              value={value.minutes || ""}
              onChange={(e) =>
                set({ ...value, minutes: Number(e.target.value) })
              }
            />
          </label>
          <div className="playlist-list">
            {value.ids.map((id, n) => (
              <div className="row-title" key={id}>
                <span className="truncate grow">
                  {n + 1}.{" "}
                  {eligible.find((i) => i.id === id)?.title || "Unavailable"}
                </span>
                <button
                  title="Move up"
                  className="icon"
                  disabled={!n}
                  onClick={() => move(n, -1)}
                >
                  <ArrowUp />
                </button>
                <button
                  title="Move down"
                  className="icon"
                  disabled={n === value.ids.length - 1}
                  onClick={() => move(n, 1)}
                >
                  <ArrowDown />
                </button>
                <button
                  title="Remove from playlist"
                  className="icon"
                  onClick={() => move(n, 0)}
                >
                  <X />
                </button>
              </div>
            ))}
          </div>
          <select
            aria-label="Add wallpaper"
            className="native"
            value=""
            onChange={(e) =>
              set({ ...value, ids: [...value.ids, e.target.value] })
            }
          >
            <option value="" disabled>
              Add a wallpaper…
            </option>
            {eligible
              .filter((i) => !value.ids.includes(i.id))
              .map((i) => (
                <option key={i.id} value={i.id}>
                  {i.title}
                </option>
              ))}
          </select>
          <small>
            Choose at least two items for rotation. Third-party web projects
            require manual approval.
          </small>
        </>
      )}
      <button
        className="primary"
        disabled={
          !value.name.trim() ||
          !value.target ||
          !Number.isInteger(value.minutes) ||
          value.minutes < 1 ||
          value.minutes > 1440 ||
          (!timed && value.enabled && value.ids.length < 2)
        }
        onClick={() =>
          save({ ...value, enabled: !timed && value.enabled, scheduled: timed })
        }
      >
        {timed || value.enabled ? "Save and start" : "Save playlist"}
      </button>
    </div>
  );
}
export function Metrics() {
  const [s, set] = useState<{
    cpu: number;
    gpu: number | null;
    memory: number;
    players: number;
  }>();
  const [error, report] = useState("");
  useEffect(() => {
    let active = true;
    let timer: number;
    async function read() {
      try {
        const result = await invoke<NonNullable<typeof s>>("performance");
        if (active) set(result);
      } catch (e) {
        if (active) report(String(e));
      }
      if (active) timer = window.setTimeout(read, 3200);
    }
    read();
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, []);
  return (
    <div className="metrics">
      <strong>Performance · Experimental</strong>
      {s ? (
        <div className="row-title">
          <span>CPU {s.cpu.toFixed(1)}%</span>
          <span>GPU {s.gpu == null ? "—" : s.gpu.toFixed(1) + "%"}</span>
          <span>RAM {Math.round(s.memory / 1048576)} MB</span>
        </div>
      ) : (
        <p>{error || "Sampling…"}</p>
      )}
      <small>
        Drift and its mpv players. GPU shows peak engine usage. WebView2 helper
        processes are excluded.
      </small>
    </div>
  );
}
export function Storage({
  choices,
  path,
  change,
  report,
}: {
  choices: Choices;
  path: string;
  change: (c: Choices) => void;
  report: (s: string) => void;
}) {
  return (
    <div className="storage">
      <h3>New wallpaper files</h3>
      <small className="select-text">
        {choices.storage ? choices.storage + "\\Drift Library" : path}
      </small>
      <div className="flex gap-2 mt-3">
        <button
          type="button"
          onClick={async () => {
            try {
              const v = await open({ directory: true, multiple: false });
              if (typeof v === "string") change({ ...choices, storage: v });
            } catch (e) {
              report(String(e));
            }
          }}
        >
          <FolderOpen />
          Choose folder
        </button>
        <button
          type="button"
          disabled={!choices.storage}
          onClick={() => change({ ...choices, storage: "" })}
        >
          Use default
        </button>
      </div>
      <small>
        Existing files stay in place. Leave enough space for downloads and
        extraction.
      </small>
    </div>
  );
}
export function Updates() {
  const [message, report] = useState(""),
    [version, set] = useState("");
  async function check(silent = false) {
    if (!silent) report("Checking GitHub…");
    try {
      const next = await invoke<string | null>("updates");
      set(next || "");
      report(
        next
          ? "Drift " + next + " is available."
          : silent
            ? ""
            : "Drift is up to date.",
      );
    } catch (e) {
      if (!silent) report(String(e));
    }
  }
  return (
    <div className="update-row">
      <small>{message}</small>
      <button
        type="button"
        className="mini"
        onClick={() =>
          version
            ? invoke("open_release").catch((e) => report(String(e)))
            : check()
        }
      >
        {version ? (
          <>
            <ExternalLink />
            View release
          </>
        ) : (
          "Check for updates"
        )}
      </button>
    </div>
  );
}
