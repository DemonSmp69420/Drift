import { useEffect, useState } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import ImportDialog, { ByLink } from "./ImportDialog";
import VideoVolume, {
  useVolume,
  defaultAudio,
  type AudioLevel,
} from "./VideoVolume";
import Preferences, { type SteamStatus } from "./Preferences";
import Workshop, { type Entry } from "./Workshop";
import {
  Sun,
  Moon,
  Compass,
  Library,
  Settings,
  Plus,
  Heart,
  Play,
  Pause,
  Monitor,
  Search,
  Square,
  Check,
  Globe,
  Film,
  Image,
  X,
  Trash2,
  ChevronDown,
  LoaderCircle,
} from "lucide-react";
import "./App.css";

export type Item = {
  id: string;
  title: string;
  author: string;
  kind: string;
  thumb: string | null;
  size: number;
  app: number;
  favorite: boolean;
};
type Snapshot = {
  audio: AudioLevel;
  source: string | null;
  tracks: string[];
  notice?: string;
  last: string;
  steam: SteamStatus;
  eco: boolean;
  items: Item[];
  screens: { id: string; width: number; height: number }[];
  active: Record<string, string>;
  paused: boolean;
  auto: boolean;
  sleeping: string[];
};
export const bytes = (n: number) =>
  n >= 1073741824
    ? (n / 1073741824).toFixed(1) + " GB"
    : n >= 1048576
      ? (n / 1048576).toFixed(1) + " MB"
      : Math.ceil(n / 1024) + " KB";
const art = (i: Item) => (i.thumb ? convertFileSrc(i.thumb) : "/drift.svg");
const icons: Record<string, typeof Film> = { Video: Film, Web: Globe, Image };
import { getCurrentWindow } from "@tauri-apps/api/window";
import metal from "../src-tauri/starter/Chrome.svg";
function App() {
  const [theme, setTheme] = useState<"light" | "dark">(() =>
    localStorage.getItem("drift.theme") === "light" ? "light" : "dark",
  );
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    localStorage.setItem("drift.theme", theme);
    getCurrentWindow()
      .setTheme(theme)
      .catch(() => {});
  }, [theme]);
  const [revision, reload] = useState(1);
  const [download, track] = useState<Entry | null>(null);
  type Progress = { message: string; percent: number | null; guard: boolean };
  const [progress, status] = useState<Progress>({
    message: "",
    percent: null,
    guard: false,
  });
  const [code, enter] = useState("");
  const [fallback, setFallback] = useState<Entry | null>(null);
  const [reason, explain] = useState("");
  const [downloadOptions, options] = useState(false);
  const settings = () => {
    options(false);
    show("Settings");
  };
  function openImport(item: Entry | null = null, why = "") {
    setFallback(item);
    explain(why);
    error("");
    show(item ? "Workshop files" : "Import wallpaper");
  }
  async function answer(code: string) {
    try {
      await invoke("answer", { code });
      enter("");
    } catch (e) {
      error(String(e));
    }
  }
  async function install(item: Entry | null, path?: string, assisted = false) {
    if (download || busy) return;
    if (
      item &&
      data.items.some((i) => i.id === item.id && i.app === item.app)
    ) {
      show("");
      go("Library");
      search("");
      filter("All types");
      select(item.id);
      return;
    }
    error("");
    show("");
    enter("");
    track(
      item || {
        title: path?.split(/[\\/]/).pop() || "Import",
        author: "",
        id: "",
        app: 0,
        size: 0,
        thumb: "",
      },
    );
    status({ message: "Starting…", percent: null, guard: false });
    try {
      const id = await invoke<string>(
        assisted ? "assisted_install" : item ? "install" : "import_local",
        assisted ? { item } : item ? { item, path: path ?? null } : { path },
      );
      await refresh();
      setFallback(null);
      go("Library");
      filter("All types");
      search("");
      select(id);
      window.scrollTo(0, 0);
    } catch (e) {
      if (String(e).includes("canceled")) return;
      if (item) openImport(item, String(e));
      else error(String(e));
    } finally {
      track(null);
    }
  }
  const [data, set] = useState<Snapshot>({
    audio: defaultAudio,
    source: null,
    tracks: [],
    items: [],
    screens: [],
    last: "",
    eco: false,
    steam: {
      configured: false,
      remembered: false,
      account: false,
      remember_login: false,
      mirror: "",
      browser: "",
      depot: null,
      repkg: null,
    },
    active: {},
    paused: false,
    auto: true,
    sleeping: [],
  });
  const [display, selectDisplay] = useState(""),
    [selection, select] = useState("");
  const [page, go] = useState("Library"),
    [query, search] = useState(""),
    [type, filter] = useState("All types");
  const [modal, show] = useState(""),
    [issue, error] = useState(""),
    [busy, wait] = useState(false);
  const audio = useVolume(error);
  const refresh = () =>
    invoke<Snapshot>("snapshot")
      .then((next) => {
        audio.sync(next.audio);
        set(next);
        if (next.notice) error(next.notice);
      })
      .catch((e) => error(String(e)));
  useEffect(() => {
    refresh();
    let off = [
      listen<Progress>("progress", (e) => status(e.payload)),
      listen("refresh", refresh),
      listen<string>("issue", (e) => error(e.payload)),
    ];
    const focus = () => refresh();
    const escape = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        show("");
        error("");
      }
    };
    window.addEventListener("focus", focus);
    window.addEventListener("keydown", escape);
    return () => {
      off.forEach((f) => f.then((fn) => fn()));
      window.removeEventListener("focus", focus);
      window.removeEventListener("keydown", escape);
    };
  }, []);
  const target =
    data.screens.find((s) => s.id === display)?.id ||
    data.screens.find((s) => s.id === data.last)?.id ||
    data.screens[0]?.id ||
    "";
  const playing = data.active[target] || data.active.span;
  const playbackTarget = data.active.span ? "span" : target;
  const list = data.items.filter(
    (i) =>
      (page !== "Favorites" || i.favorite) &&
      (type === "All types" || type === i.kind) &&
      (i.title + " " + i.author)
        .toLowerCase()
        .includes(query.trim().toLowerCase()),
  );
  const current =
    list.find((i) => i.id === selection) ||
    list.find((i) => i.id === playing) ||
    list[0];
  const active = !!current && current.id === playing,
    paused =
      data.paused || data.sleeping.includes(data.active.span ? "span" : target);
  async function run(cmd: string, args: Record<string, unknown> = {}) {
    wait(true);
    error("");
    try {
      await invoke(cmd, args);
      await refresh();
      return true;
    } catch (e) {
      error(String(e));
      return false;
    } finally {
      wait(false);
    }
  }
  function control(action: string) {
    return run("control", {
      action,
      target: data.active.span ? "span" : target,
    });
  }
  function apply(i: Item, approved = false) {
    select(i.id);
    if (
      i.kind === "Web" &&
      !approved &&
      !(i.app === 0 && i.author === "Drift")
    ) {
      show("Trust this web wallpaper?");
      return;
    }
    show("");
    run("apply", { id: i.id, target });
  }
  const star = (i: Item) => (
    <button
      title={i.favorite ? "Remove favorite" : "Add favorite"}
      className={"icon star " + (i.favorite ? "liked" : "")}
      disabled={busy}
      onClick={() => run("change", { id: i.id, remove: false })}
    >
      <Heart size={17} fill={i.favorite ? "currentColor" : "none"} />
    </button>
  );
  return (
    <>
      <header>
        <div className="brand">
          <img width="32" src="/drift.svg" />
          Drift
        </div>
        <nav>
          {[
            ["Library", Library],
            ["Workshop", Compass],
            ["Favorites", Heart],
          ].map(([label, Icon]) => (
            <button
              key={String(label)}
              className={label === page ? "on" : ""}
              onClick={() => {
                go(String(label));
                search("");
                filter("All types");
              }}
            >
              <Icon size={17} />
              {String(label)}
            </button>
          ))}
        </nav>
        <div className="flex items-center gap-3 ml-auto">
          <div role="group" className="modes" aria-label="Appearance">
            <button
              aria-pressed={theme === "light"}
              onClick={() => setTheme("light")}
            >
              <Sun />
              Light
            </button>
            <button
              aria-pressed={theme === "dark"}
              onClick={() => setTheme("dark")}
            >
              <Moon />
              Dark
            </button>
          </div>
          <label className="picker">
            <Monitor />
            {data.screens.map((s, i) => (
              <span key={s.id} hidden={target !== s.id}>
                {s.id === "span"
                  ? "Span displays"
                  : "Display " +
                    (data.screens[0].id === "span" ? i : i + 1)}{" "}
                <small>
                  {s.width} × {s.height}
                </small>
              </span>
            ))}
            <ChevronDown />
            <select
              aria-label="Display"
              value={target}
              onChange={(e) => {
                selectDisplay(e.target.value);
                select("");
              }}
            >
              {data.screens.map((s, i) => (
                <option key={s.id} value={s.id}>
                  {s.id === "span"
                    ? "Span displays"
                    : "Display " +
                      (data.screens[0].id === "span" ? i : i + 1)}{" "}
                  · {s.width} × {s.height}
                </option>
              ))}
            </select>
          </label>
          <button
            className="icon"
            title="Settings"
            aria-label="Settings"
            onClick={settings}
          >
            <Settings size={20} />
          </button>
        </div>
      </header>
      <main>
        {page === "Workshop" ? (
          <Workshop
            byLink={() => show("Install by link")}
            canMirror={!!data.steam.mirror}
            manual={(item) =>
              openImport(
                item,
                "Steam did not provide a direct file. Try an assisted download or import your own copy.",
              )
            }
            install={install}
            busy={!!download || busy}
            api={data.steam.configured ? revision : 0}
            settings={settings}
            items={data.items}
            apply={(i) => {
              go("Library");
              search("");
              filter("All types");
              apply(i);
            }}
          />
        ) : (
          <>
            {current && (
              <section
                className={
                  "hero " + (current.id === "Chrome" ? "chrome" : "photo")
                }
                style={
                  current.id === "Chrome"
                    ? undefined
                    : {
                        backgroundImage:
                          'linear-gradient(90deg, var(--fade) 0%,var(--mid) 34%,transparent 81%), url("' +
                          art(current) +
                          '")',
                      }
                }
              >
                {current.id === "Chrome" && (
                  <img className="metal" alt="" src={metal} />
                )}
                {!active && (
                  <div className="eyebrow">
                    <span className="dot" />
                    Preview
                  </div>
                )}
                <h1 className="truncate" title={current.title}>
                  <span>{current.title}</span>
                </h1>
                <p>
                  {current.author} <b>·</b> {current.kind} <b>·</b>{" "}
                  {bytes(current.size)}
                </p>
                <div className="flex gap-2 mt-5">
                  {!active ? (
                    <button
                      className="primary"
                      disabled={busy}
                      onClick={() => apply(current)}
                    >
                      <Play fill="currentColor" />
                      Apply wallpaper
                    </button>
                  ) : (
                    <>
                      <button
                        className="primary"
                        disabled={paused && !data.paused}
                        title={
                          paused && !data.paused
                            ? "Playback resumes when auto-pause conditions end"
                            : undefined
                        }
                        onClick={() => control("pause")}
                      >
                        {paused ? <Play /> : <Pause />}
                        {data.paused
                          ? "Resume"
                          : paused
                            ? "Auto-paused"
                            : "Pause"}
                      </button>
                      <button
                        title="Stop wallpaper"
                        className="icon"
                        onClick={() => control("stop")}
                      >
                        <Square />
                      </button>
                    </>
                  )}
                  {active &&
                    current.kind === "Video" &&
                    (data.tracks.includes(playbackTarget) ? (
                      data.source === playbackTarget ? (
                        <VideoVolume audio={audio} target={playbackTarget} />
                      ) : (
                        <button
                          disabled={busy}
                          onClick={async () => {
                            await run("set_audio", {
                              target: playbackTarget,
                              value: {
                                volume:
                                  audio.level.volume || defaultAudio.volume,
                                muted: false,
                              },
                            });
                          }}
                        >
                          Play sound here
                        </button>
                      )
                    ) : (
                      <span className="no-track">No audio track</span>
                    ))}
                  {star(current)}
                  <button
                    className="icon"
                    title={
                      active
                        ? "Stop playback before removing"
                        : "Remove from library"
                    }
                    disabled={active || busy}
                    onClick={() => show("Remove wallpaper?")}
                  >
                    <Trash2 />
                  </button>
                </div>
              </section>
            )}
            <div className="bar">
              <h2>{page === "Library" ? "My library" : page}</h2>
              <span className="count">{list.length}</span>
              <label className="search ml-auto">
                <Search />
                <input
                  placeholder="Search library"
                  aria-label="Search library"
                  value={query}
                  onChange={(e) => search(e.target.value)}
                />
              </label>
              <label className="picker">
                {type}
                <ChevronDown />
                <select
                  aria-label="Filter type"
                  value={type}
                  onChange={(e) => filter(e.target.value)}
                >
                  {["All types", "Video", "Web", "Image"].map((k) => (
                    <option key={k}>{k}</option>
                  ))}
                </select>
              </label>
              <button
                className="primary"
                disabled={busy || !!download}
                onClick={() => openImport()}
              >
                <Plus />
                Import
              </button>
            </div>
            <div className="gridWall">
              {list.map((i) => {
                const Icon = icons[i.kind] || Image;
                return (
                  <article
                    key={i.id}
                    className={current.id === i.id ? "selected" : ""}
                  >
                    <button
                      className="art"
                      title={"Preview " + i.title}
                      onClick={() => {
                        select(i.id);
                        if (window.scrollY > 130)
                          window.scrollTo({ top: 0, behavior: "smooth" });
                      }}
                    >
                      <img src={art(i)} loading="lazy" />
                      <span className="pill">
                        <Icon />
                        {i.kind}
                      </span>
                    </button>
                    {star(i)}
                    <div className="details">
                      <div className="min-w-0">
                        <h3 className="truncate">{i.title}</h3>
                        <small className="block truncate">
                          {i.author} · {bytes(i.size)}
                        </small>
                      </div>
                      <button
                        disabled={busy}
                        className="mini"
                        onClick={() =>
                          playing === i.id ? select(i.id) : apply(i)
                        }
                      >
                        {playing === i.id ? (
                          <>
                            <Check />
                            Active
                          </>
                        ) : (
                          "Apply"
                        )}
                      </button>
                    </div>
                  </article>
                );
              })}
            </div>
            {!list.length && (
              <div className="empty">
                {query || type !== "All types"
                  ? "No wallpapers match your filters."
                  : page === "Favorites"
                    ? "Use the heart on a wallpaper to save it here."
                    : "Import a wallpaper file, ZIP or folder to get started."}
              </div>
            )}
          </>
        )}
      </main>
      {modal && (
        <div
          className="overlay"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) show("");
          }}
        >
          <section role="dialog" aria-modal="true" aria-label={modal}>
            <div className="modal-scroll">
              <div className="flex justify-between items-center">
                <h2>{modal}</h2>
                <button className="icon" title="Close" onClick={() => show("")}>
                  <X />
                </button>
              </div>
              {modal === "Install by link" ? (
                <ByLink install={install} />
              ) : modal === "Import wallpaper" || modal === "Workshop files" ? (
                <ImportDialog
                  item={fallback}
                  reason={reason}
                  browser={data.steam.browser}
                  choose={(path) => install(fallback, path)}
                  retry={() => install(fallback)}
                  assisted={() => install(fallback, undefined, true)}
                  configure={() => {
                    options(true);
                    show("Settings");
                  }}
                />
              ) : modal === "Settings" ? (
                <Preferences
                  downloads={downloadOptions}
                  audio={audio}
                  auto={data.auto}
                  eco={data.eco}
                  steam={data.steam}
                  saved={async () => {
                    await refresh();
                    reload((n) => n + 1);
                    error("");
                    if (downloadOptions && fallback)
                      openImport(
                        fallback,
                        "Settings saved. Retry the installation or choose a file.",
                      );
                    else show("");
                  }}
                />
              ) : (
                current && (
                  <>
                    <p>
                      {modal.startsWith("Trust")
                        ? "HTML wallpapers can run scripts and contact external sites. Only apply files from a creator you trust."
                        : "Remove " +
                          current.title +
                          " from your library? The files will stay on disk."}
                    </p>
                    <button
                      className="primary mt-5"
                      onClick={() => {
                        if (modal.startsWith("Trust")) apply(current, true);
                        else {
                          show("");
                          run("change", { id: current.id, remove: true });
                        }
                      }}
                    >
                      {modal.startsWith("Trust") ? "Trust and apply" : "Remove"}
                    </button>
                  </>
                )
              )}
            </div>
          </section>
        </div>
      )}
      {download && (
        <div className="transfer">
          <div className="flex items-center justify-between gap-3">
            <strong className="truncate">{download.title}</strong>
            <button
              className="icon"
              title="Cancel installation"
              onClick={() => answer("")}
            >
              <X />
            </button>
          </div>
          <progress max="100" value={progress.percent ?? undefined} />
          <div className="flex justify-between">
            <span>{progress.message}</span>
            {progress.percent !== null && (
              <span>{progress.percent.toFixed(1)}%</span>
            )}
          </div>
          {progress.guard && (
            <form
              className="flex gap-2 mt-3"
              onSubmit={(e) => {
                e.preventDefault();
                answer(code.trim());
              }}
            >
              <input
                aria-label="Steam Guard code"
                className="grow"
                autoComplete="off"
                required
                pattern="[A-Za-z0-9]{4,10}"
                value={code}
                onChange={(e) => enter(e.target.value)}
                placeholder="Steam Guard code"
              />
              <button className="primary">Submit</button>
            </form>
          )}
        </div>
      )}
      {(issue || busy) && (
        <div className="toast" role="status">
          {issue || (
            <>
              <LoaderCircle className="animate-spin" />
              Working…
            </>
          )}
          {issue && (
            <button className="icon" title="Dismiss" onClick={() => error("")}>
              <X />
            </button>
          )}
        </div>
      )}
    </>
  );
}
export default App;
