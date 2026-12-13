import { taskKey, recent } from "./rules";
import { useEffect, useRef, useState } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { FileImport, ByLink, WorkshopDownload } from "./ImportDialog";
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
  Link2,
  FolderOpen,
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
  SlidersHorizontal,
  ListMusic,
  History,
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
import {
  basic,
  defaults,
  emptyRotation,
  Thumbnail,
  Personalize,
  Playlist,
  type Choices,
  type Rotation,
  type Look,
} from "./Features";
type Transfer = {
  item: Entry | null;
  path?: string;
  archive?: string;
  watch: boolean;
  key: string;
  title: string;
};
type Snapshot = {
  choices: Choices;
  rotation: Rotation;
  playlists: Rotation[];
  looks: Record<string, Look>;
  history: string[];
  ducked: boolean;
  storage: string;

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
  const [historyMode, historyView] = useState(false);
  const [release, offer] = useState("");
  const stayHere = useRef(false);
  const [expanded, expand] = useState(false);
  const [failures, fail] = useState<(Transfer & { message: string })[]>([]);
  const waiting = useRef<Transfer[]>([]);
  const processing = useRef<Transfer | null>(null);
  const [queue, displayQueue] = useState<Transfer[]>([]);
  function removeQueued(key: string) {
    waiting.current = waiting.current.filter((t) => t.key !== key);
    displayQueue([...waiting.current]);
  }

  const [download, track] = useState<Entry | null>(null);
  type Progress = {
    message: string;
    percent: number | null;
    watching?: boolean;
    candidate?: { token: string; name: string } | null;
  };
  const [progress, status] = useState<Progress>({
    message: "",
    percent: null,
  });
  const [fallback, setFallback] = useState<Entry | null>(null);
  // A background import can change the library selection while a dialog is open.
  const [confirmItem, setConfirmItem] = useState<Item | null>(null);
  const [reason, explain] = useState("");
  const [steamTab, setSteamTab] = useState(false);
  const settings = () => {
    stayHere.current = true;
    setSteamTab(false);
    show("Settings");
  };
  function openImport(item: Entry, why = "") {
    setFallback(item);
    explain(why);
    error("");
    show("Browser download");
  }
  async function decideDownload(accept: boolean) {
    if (!progress.candidate) return;
    try {
      await invoke("confirm_download", {
        token: progress.candidate.token,
        accept,
      });
    } catch (e) {
      error(String(e));
    }
  }
  async function cancelInstall() {
    try {
      await invoke("cancel_install");
    } catch (e) {
      error(String(e));
    }
  }
  function install(
    item: Entry | null,
    path?: string,
    archive?: string,
    watch = false,
  ) {
    const key = taskKey(item?.id, path);
    if (
      processing.current?.key === key ||
      waiting.current.some((t) => t.key === key)
    ) {
      error("Already in the download queue.");
      return;
    }
    const existing =
      item && data.items.find((i) => i.id === item.id && i.app === item.app);
    show("");
    if (existing) {
      fail((list) => list.filter((x) => x.key !== key));
      selectInstalled(existing.id);
      return;
    }
    const task = {
      item,
      path,
      archive,
      watch,
      key,
      title: item?.title || path?.split(/[\\/]/).pop() || "Import",
    };
    fail((list) => list.filter((x) => x.key !== key));
    waiting.current.push(task);
    displayQueue([...waiting.current]);
    if (processing.current) {
      stayHere.current = true;
      expand(true);
      return;
    }
    stayHere.current = false;
    void drain();
  }
  function selectInstalled(id: string) {
    go("Library");
    historyView(false);
    filter("All types");
    search("");
    select(id);
    window.scrollTo(0, 0);
  }
  async function drain() {
    if (processing.current) return;
    let last = "",
      message = "",
      failed = false;
    while (waiting.current.length) {
      const task = waiting.current.shift()!;
      const { item, path, watch, archive } = task;
      processing.current = task;
      displayQueue([...waiting.current]);
      error("");
      track(
        item || {
          title: task.title,
          author: "",
          id: "",
          app: 0,
          size: 0,
          thumb: "",
        },
      );
      status({ message: "Starting…", percent: null });
      try {
        last = await invoke<string>(
          watch ? "watch_download" : item ? "install" : "import_local",
          watch
            ? { item }
            : item
              ? { item, path: path ?? null, archive: archive ?? null }
              : { path },
        );
        message = "Wallpaper ready in your library.";
        if (!item && data.items.some((i) => i.id === last))
          error("Already in your library. Reusing the existing wallpaper.");
        await refresh();
      } catch (e) {
        if (!String(e).includes("canceled")) {
          failed = true;
          message = String(e);
          fail((list) =>
            [
              ...list.filter((x) => x.key !== task.key),
              { ...task, message: String(e) },
            ].slice(-10),
          );
          expand(true);
          if (
            !stayHere.current &&
            !waiting.current.length &&
            item &&
            !watch &&
            !archive &&
            !message.startsWith("This item belongs")
          )
            openImport(item, message);
        } else message = "Import canceled.";
      }
    }
    processing.current = null;
    track(null);
    if (last && stayHere.current && !failed) {
      error("Downloads complete. Open Library to see your wallpapers.");
    }
    if (last && !failed && !stayHere.current) {
      selectInstalled(last);
      expand(false);
    }
    await invoke("transfers_finished", {
      message: failed
        ? "Some downloads failed. Retry from Workshop or Import file."
        : message,
    }).catch((e) => error(String(e)));
  }
  const [data, set] = useState<Snapshot>({
    choices: defaults,
    rotation: emptyRotation,
    playlists: [],
    looks: {},
    history: [],
    ducked: false,
    storage: "",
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
      mirror: "",
      browser: "",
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
        ready(true);
        if (next.notice) error(next.notice);
      })
      .catch((e) => error(String(e)));
  const [loaded, ready] = useState(false);
  useEffect(() => {
    if (!loaded || !data.choices.updates) return;
    function check() {
      const last = Number(localStorage.getItem("drift.checked") || 0);
      if (Date.now() - last < 86400000) return;
      localStorage.setItem("drift.checked", String(Date.now()));
      invoke<string | null>("updates")
        .then((v) => {
          if (v) offer(v);
        })
        .catch(() => {});
    }
    check();
    const timer = window.setInterval(check, 3600000);
    return () => clearInterval(timer);
  }, [loaded, data.choices.updates]);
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
  const library =
    historyMode && page === "Library"
      ? recent(data.history, data.items)
      : data.items;
  const list = library.filter(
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
      setConfirmItem(i);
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
        <nav aria-label="Main">
          {[
            ["Library", Library],
            ["Workshop", Compass],
            ["Import file", FolderOpen],
            ["Import link", Link2],
            ["Favorites", Heart],
          ].map(([label, Icon]) => (
            <button
              key={String(label)}
              aria-current={label === page ? "page" : undefined}
              className={label === page ? "on" : ""}
              onClick={() => {
                stayHere.current = true;
                go(String(label));
                historyView(false);
                window.scrollTo(0, 0);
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
              aria-label="Light"
              title="Light"
              aria-pressed={theme === "light"}
              onClick={() => setTheme("light")}
            >
              <Sun />
              <span>Light</span>
            </button>
            <button
              aria-label="Dark"
              title="Dark"
              aria-pressed={theme === "dark"}
              onClick={() => setTheme("dark")}
            >
              <Moon />
              <span>Dark</span>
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
        {release && (
          <div className="release row-title">
            <span>Drift {release} is available.</span>
            <button
              className="mini ml-auto"
              onClick={() =>
                invoke("open_release").catch((e) => error(String(e)))
              }
            >
              View release
            </button>
            <button
              className="icon"
              title="Dismiss update"
              onClick={() => offer("")}
            >
              <X />
            </button>
          </div>
        )}
        {page === "Import file" ? (
          <FileImport
            disabled={busy || !!modal}
            choose={(path) => install(null, path)}
          />
        ) : page === "Import link" ? (
          <ByLink disabled={busy || !!modal} install={install} />
        ) : page === "Workshop" ? (
          <Workshop
            canMirror={!!data.steam.mirror}
            manual={(item) => openImport(item)}
            install={install}
            busy={busy}
            queued={queue.map((t) => t.key)}
            activeDownload={download?.id}
            previews={data.choices.previews}
            api={data.steam.configured ? revision : 0}
            settings={() => {
              stayHere.current = true;
              setSteamTab(true);
              show("Settings");
            }}
            items={data.items}
            apply={(i) => {
              go("Library");
              historyView(false);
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
                  {current.kind !== "Web" && (
                    <button
                      className="icon"
                      title="Personalize"
                      onClick={() => {
                        setConfirmItem(current);
                        show("Personalize");
                      }}
                    >
                      <SlidersHorizontal />
                    </button>
                  )}
                  {star(current)}
                  <button
                    className="icon"
                    title={
                      active
                        ? "Stop playback before removing"
                        : "Remove from library"
                    }
                    disabled={active || busy}
                    onClick={() => {
                      setConfirmItem(current);
                      show("Remove wallpaper?");
                    }}
                  >
                    <Trash2 />
                  </button>
                </div>
              </section>
            )}
            {data.ducked && (
              <small role="status">
                Video volume lowered while another app plays audio
              </small>
            )}
            <div className="bar library-bar">
              <h2>
                {page === "Library"
                  ? historyMode
                    ? "History"
                    : "My library"
                  : page}
              </h2>
              <span className="count">{list.length}</span>
              {page === "Library" && (
                <>
                  <button
                    title="Recent wallpapers"
                    aria-pressed={historyMode}
                    onClick={() => {
                      historyView(!historyMode);
                      search("");
                      filter("All types");
                    }}
                  >
                    <History />
                    <span>{historyMode ? "All" : "History"}</span>
                  </button>
                  <button onClick={() => show("Playlist")} title="Playlist">
                    <ListMusic />
                    <span>Playlist</span>
                  </button>
                </>
              )}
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
                      <Thumbnail
                        item={i}
                        enabled={data.choices.previews && !modal}
                        art={art(i)}
                      />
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
                {historyMode && !library.length
                  ? "Apply a wallpaper to start your history."
                  : query || type !== "All types"
                    ? "No wallpapers match your filters."
                    : page === "Favorites"
                      ? "Use the heart on a wallpaper to save it here."
                      : "Open Import file or Import link to add a wallpaper."}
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
              {modal === "Playlist" ? (
                <Playlist
                  items={data.items}
                  initial={data.rotation}
                  playlists={data.playlists}
                  remove={async (name) => {
                    if (await run("delete_playlist", { name })) show("");
                  }}
                  target={target}
                  screens={data.screens}
                  schedule={data.choices.labs.schedule}
                  save={async (value) => {
                    try {
                      await invoke("rotation", { value });
                      await refresh();
                      show("");
                    } catch (e) {
                      error(String(e));
                    }
                  }}
                />
              ) : modal === "Personalize" && confirmItem ? (
                <Personalize
                  item={confirmItem}
                  initial={data.looks[confirmItem.id] || basic}
                  creator={data.choices.labs.creator}
                  save={async (look) => {
                    if (await run("adjust", { id: confirmItem.id, look }))
                      show("");
                  }}
                  create={async (title, look) => {
                    try {
                      const id = await invoke<string>("create_variant", {
                        id: confirmItem.id,
                        title,
                        look,
                      });
                      await refresh();
                      show("");
                      selectInstalled(id);
                    } catch (e) {
                      error(String(e));
                    }
                  }}
                />
              ) : modal === "Browser download" && fallback ? (
                <WorkshopDownload
                  item={fallback}
                  reason={reason}
                  browser={data.steam.browser}
                  watch={() => install(fallback, undefined, undefined, true)}
                />
              ) : modal === "Settings" ? (
                <Preferences
                  initialTab={steamTab ? "Steam" : "Playback"}
                  choices={data.choices}
                  storage={data.storage}
                  audio={audio}
                  auto={data.auto}
                  eco={data.eco}
                  steam={data.steam}
                  saved={async () => {
                    await refresh();
                    reload((n) => n + 1);
                    error("");
                    show("");
                  }}
                />
              ) : (
                confirmItem && (
                  <>
                    <p>
                      {modal.startsWith("Trust")
                        ? confirmItem.title +
                          " can run scripts and contact external sites. Only apply files from a creator you trust."
                        : "Remove " +
                          confirmItem.title +
                          " from your library? The files will stay on disk."}
                    </p>
                    <button
                      className="primary mt-5"
                      onClick={() => {
                        if (modal.startsWith("Trust")) apply(confirmItem, true);
                        else {
                          show("");
                          run("change", { id: confirmItem.id, remove: true });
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
      {(download || failures.length > 0) && (
        <div className="transfer">
          <div className="row-title">
            <button
              className="mini"
              aria-expanded={expanded}
              onClick={() => expand(!expanded)}
            >
              Downloads{queue.length ? " · " + queue.length + " waiting" : ""}{" "}
              {failures.length > 0 ? " · " + failures.length + " failed" : ""}{" "}
              <ChevronDown />
            </button>
            {!download && (
              <button
                className="icon"
                title="Clear failed"
                onClick={() => fail([])}
              >
                <X />
              </button>
            )}
          </div>
          {expanded && (
            <div className="queue-list">
              {queue.map((t) => (
                <div className="row-title" key={t.key}>
                  <span className="truncate">{t.title}</span>
                  <button
                    className="icon"
                    title="Remove queued download"
                    onClick={() => removeQueued(t.key)}
                  >
                    <X />
                  </button>
                </div>
              ))}
              {failures.map((t) => (
                <div key={t.key}>
                  <div className="row-title">
                    <strong className="truncate grow">{t.title}</strong>
                    <button
                      className="mini"
                      onClick={() =>
                        install(t.item, t.path, t.archive, t.watch)
                      }
                    >
                      Retry
                    </button>
                    <button
                      className="icon"
                      title="Dismiss failure"
                      onClick={() =>
                        fail((list) => list.filter((x) => x.key !== t.key))
                      }
                    >
                      <X />
                    </button>
                  </div>
                  <small>{t.message}</small>
                </div>
              ))}
            </div>
          )}
          {download && (
            <>
              <div className="flex items-center justify-between gap-3">
                <strong className="truncate">{download.title}</strong>
                <button
                  className="icon"
                  title="Cancel installation"
                  onClick={cancelInstall}
                >
                  <X />
                </button>
              </div>
              {!progress.watching && (
                <progress max="100" value={progress.percent ?? undefined} />
              )}
              {progress.watching && (
                <div className="mt-3" aria-live="polite">
                  {progress.candidate && (
                    <strong
                      className="block truncate"
                      title={progress.candidate.name}
                    >
                      {progress.candidate.name}
                    </strong>
                  )}
                </div>
              )}
              <div className="flex justify-between">
                <span role="status">{progress.message}</span>
                {progress.percent !== null && (
                  <span>{progress.percent.toFixed(1)}%</span>
                )}
              </div>
              {progress.watching && (
                <div className="flex gap-2 mt-3">
                  {progress.candidate ? (
                    <>
                      <button
                        className="primary mini"
                        onClick={() => decideDownload(true)}
                      >
                        Import
                      </button>
                      <button
                        className="mini"
                        onClick={() => decideDownload(false)}
                      >
                        Skip
                      </button>
                    </>
                  ) : (
                    <button
                      className="mini"
                      onClick={async () => {
                        await cancelInstall();
                        go("Import file");
                        window.scrollTo(0, 0);
                      }}
                    >
                      Choose manually
                    </button>
                  )}
                </div>
              )}
            </>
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
