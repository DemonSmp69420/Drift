import { aspectMatches } from "./rules";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Search, ChevronDown, Globe, LoaderCircle } from "lucide-react";
import { bytes, type Item } from "./App";
export type Entry = Omit<Item, "favorite" | "kind"> & {
  tags?: string[];
  preview?: string;
};
type Availability = "creator" | "steam" | "candidate" | "none";
type Listing = { item: Entry; availability: Availability };
type Page = { items: Entry[]; warnings: string[]; more: boolean };
type Props = {
  queued: string[];
  activeDownload?: string;
  previews: boolean;
  canMirror: boolean;
  manual: (i: Entry) => void;
  api: number;
  settings: () => void;
  items: Item[];
  apply: (i: Item) => void;
  install: (i: Entry) => void;
  busy: boolean;
};
export default function Workshop({
  canMirror,
  queued,
  activeDownload,
  previews,
  manual,
  api,
  settings,
  items,
  apply,
  install,
  busy,
}: Props) {
  const [kind, setKind] = useState(""),
    [category, setCategory] = useState(""),
    [resolution, setResolution] = useState(""),
    [ratio, setRatio] = useState(""),
    [availability, setAccess] = useState("");
  const [checking, checkingFiles] = useState(false);
  const [hover, setHover] = useState("");
  const [directOnly, setDirectOnly] = useState(false),
    [sort, order] = useState(3),
    [page, jump] = useState(1);
  const [query, search] = useState(""),
    [draft, edit] = useState(""),
    [revision, reload] = useState(0);
  const [results, set] = useState<Page>(),
    [issue, error] = useState("");
  const [sources, setSources] = useState<Record<string, Availability>>({});
  const visible =
    results?.items.filter((i) => {
      if (directOnly) return true;
      const match = sources[i.id];
      if (availability === "ready" && !["creator", "steam"].includes(match))
        return false;
      if (availability === "check" && match !== "candidate") return false;
      if (availability === "browser" && match !== "none") return false;
      return aspectMatches(i.tags, ratio);
    }) || [];
  const filters = [kind, category, resolution].filter(Boolean);
  const filterCount = filters.length + Number(!!ratio) + Number(!!availability);
  useEffect(() => {
    let stale = false;
    error("");
    set(undefined);
    setSources({});
    checkingFiles(false);
    async function load() {
      const result = directOnly
        ? null
        : await invoke<Page>("workshop", { sort, page, query, filters });
      if (stale) return;
      if (result) {
        set(result);
        if (!result.items.length) return;
      }
      try {
        checkingFiles(true);
        const list = await invoke<Listing[]>("workshop_files", {
          items: result?.items ?? null,
        });
        if (stale) return;
        setSources(
          Object.fromEntries(list.map((x) => [x.item.id, x.availability])),
        );
        if (!result)
          set({
            items: list
              .map((x) => x.item)
              .filter((x) =>
                (x.title + " " + x.author)
                  .toLowerCase()
                  .includes(query.trim().toLowerCase()),
              ),
            more: false,
            warnings: [],
          });
      } catch (e) {
        if (!stale) {
          if (result)
            set({
              ...result,
              warnings: [
                ...result.warnings,
                "Could not check public downloads. Select Check to try an individual item.",
              ],
            });
          else error(String(e));
        }
      } finally {
        if (!stale) checkingFiles(false);
      }
    }
    load().catch((e) => {
      if (!stale) error(String(e));
    });
    return () => {
      stale = true;
    };
  }, [
    api,
    directOnly,
    sort,
    query,
    page,
    revision,
    kind,
    category,
    resolution,
  ]);
  return (
    <section className="workshop">
      <div className="row-title">
        <div>
          <h2>Wallpaper Engine Workshop</h2>
          <small>
            {directOnly
              ? "Workshop projects shared by their creators on GitHub"
              : api
                ? "Steam Web API"
                : "Public search · No key needed"}
          </small>
        </div>
      </div>
      <form
        className="bar"
        onSubmit={(e) => {
          e.preventDefault();
          search(draft);
          jump(1);
          reload((i) => i + 1);
        }}
      >
        <label className="search grow">
          <Search />
          <input
            className="grow"
            maxLength={120}
            value={draft}
            placeholder="Search wallpapers"
            onChange={(e) => edit(e.target.value)}
          />
        </label>
        <div className="modes" role="group" aria-label="Workshop view">
          <button
            type="button"
            aria-pressed={!directOnly}
            onClick={() => {
              setDirectOnly(false);
              jump(1);
              search(draft);
            }}
          >
            Browse
          </button>
          <button
            type="button"
            aria-pressed={directOnly}
            onClick={() => {
              setDirectOnly(true);
              jump(1);
              search("");
              edit("");
            }}
          >
            Direct installs
          </button>
        </div>
        {!directOnly && (
          <label className="picker">
            {sort === 3 ? "Popular" : sort === 1 ? "Recent" : "Most subscribed"}
            <ChevronDown />
            <select
              aria-label="Sort"
              value={sort}
              onChange={(e) => {
                order(+e.target.value);
                jump(1);
              }}
            >
              <option value={3}>Popular</option>
              <option value={1}>Recent</option>
              <option value={12}>Most subscribed</option>
            </select>
          </label>
        )}
        <button
          className="primary"
          disabled={!issue && !results && draft === query}
        >
          Search
        </button>
      </form>
      {!directOnly && (
        <details className="filter-panel">
          <summary>Filters{filterCount ? " · " + filterCount : ""}</summary>
          <div className="filter-fields">
            {(
              [
                ["Type", kind, setKind, ["Scene", "Video", "Web"]],
                [
                  "Category",
                  category,
                  setCategory,
                  [
                    "Abstract",
                    "Animal",
                    "Anime",
                    "Cartoon",
                    "Cyberpunk",
                    "Fantasy",
                    "Game",
                    "Landscape",
                    "Music",
                    "Nature",
                    "Relaxing",
                    "Sci-Fi",
                    "Space",
                    "Technology",
                  ],
                ],
                [
                  "Resolution",
                  resolution,
                  setResolution,
                  [
                    "1280 x 720",
                    "1920 x 1080",
                    "2560 x 1440",
                    "3840 x 2160",
                    "Ultrawide 3440 x 1440",
                    "Portrait 1080 x 1920",
                    "Portrait 1440 x 2560",
                    "Dynamic resolution",
                  ],
                ],
              ] as const
            ).map(([label, value, setValue, choices]) => (
              <label key={label}>
                {label}
                <select
                  className="native"
                  value={value}
                  onChange={(e) => {
                    setValue(e.target.value);
                    jump(1);
                  }}
                >
                  <option value="">Any</option>
                  {choices.map((c) => (
                    <option key={c}>{c}</option>
                  ))}
                </select>
              </label>
            ))}
            <label>
              Aspect ratio
              <select
                className="native"
                value={ratio}
                onChange={(e) => setRatio(e.target.value)}
              >
                <option value="">Any</option>
                <option>16:9</option>
                <option>16:10</option>
                <option value="portrait">Portrait</option>
                <option value="wide">Ultrawide</option>
              </select>
            </label>
            <label>
              Availability
              <select
                className="native"
                value={availability}
                onChange={(e) => setAccess(e.target.value)}
              >
                <option value="">Any</option>
                <option value="ready">Direct install</option>
                <option value="check">Creator link</option>
                <option value="browser">No public link</option>
              </select>
            </label>
            <button
              className="mini"
              type="button"
              onClick={() => {
                setKind("");
                setCategory("");
                setResolution("");
                setRatio("");
                setAccess("");
                jump(1);
              }}
            >
              Clear filters
            </button>
          </div>
          <small>
            Aspect ratio and availability filter this page. The other filters
            search the catalogue.
          </small>
        </details>
      )}
      {issue ? (
        <div className="connect">
          <div className="emblem">
            <Globe />
          </div>
          <h3>Workshop unavailable</h3>
          <p>{issue}</p>
          <div className="flex justify-center gap-3 mt-4">
            <button className="primary" onClick={() => reload((i) => i + 1)}>
              Retry
            </button>
            {api > 0 && <button onClick={settings}>Steam settings</button>}
          </div>
        </div>
      ) : !results ? (
        <div className="empty">
          <LoaderCircle
            role="status"
            aria-label="Searching Workshop"
            className="animate-spin mx-auto"
          />
        </div>
      ) : (
        <>
          {results.warnings.map((w) => (
            <p className="mb-4" key={w}>
              {w}
            </p>
          ))}
          {!visible.length && (
            <div className="empty">
              {checking && availability
                ? "Checking downloads…"
                : "No matching wallpapers on this page."}
            </div>
          )}
          <div className="gridWall">
            {visible.map((i) => {
              const access = sources[i.id];
              const direct = access === "creator" || access === "steam";
              const local = access === "none" && !canMirror;
              const queuedItem =
                activeDownload === i.id || queued.includes(i.id);
              const hint = local
                ? "Download in your browser"
                : access === "creator"
                  ? "Download the creator’s GitHub project"
                  : access === "steam"
                    ? "Download from Steam"
                    : access === "candidate"
                      ? "Check GitHub releases and projects for this Workshop ID"
                      : "Check download availability";
              const installed = items.find(
                (x) => x.id === i.id && x.app === i.app,
              );
              return (
                <article key={i.app + "-" + i.id}>
                  <div
                    className="art"
                    onPointerEnter={() => previews && setHover(i.id)}
                    onPointerLeave={() => setHover("")}
                  >
                    {hover === i.id &&
                    i.preview &&
                    /\.(mp4|webm)(?:\?|$)/i.test(i.preview) ? (
                      <video
                        className="workshop-clip"
                        muted
                        autoPlay
                        loop
                        playsInline
                        src={i.preview}
                        onError={() => setHover("")}
                      />
                    ) : (
                      <img
                        referrerPolicy="no-referrer"
                        src={
                          (hover === i.id && i.preview) ||
                          i.thumb ||
                          "/drift.svg"
                        }
                        loading="lazy"
                        onError={(e) => {
                          if (
                            e.currentTarget.getAttribute("src") !== "/drift.svg"
                          )
                            e.currentTarget.src = "/drift.svg";
                        }}
                      />
                    )}
                    {direct && (
                      <span className="pill">
                        {access === "creator"
                          ? "Creator download"
                          : "Steam download"}
                      </span>
                    )}
                  </div>
                  <div className="details">
                    <div className="min-w-0">
                      <h3 className="truncate" title={i.title}>
                        {i.title}
                      </h3>
                      <small className="block truncate" title={i.author}>
                        {i.author} ·{" "}
                        {access === "creator"
                          ? "Creator project"
                          : bytes(i.size)}
                      </small>
                    </div>
                    {installed ? (
                      <button className="mini" onClick={() => apply(installed)}>
                        Apply
                      </button>
                    ) : (
                      <button
                        className="mini"
                        disabled={
                          busy ||
                          queuedItem ||
                          (local &&
                            (activeDownload !== undefined || queued.length > 0))
                        }
                        title={hint}
                        onClick={() => (local ? manual(i) : install(i))}
                      >
                        {queuedItem
                          ? "Queued"
                          : direct
                            ? "Install"
                            : local
                              ? "Browser"
                              : "Check"}
                      </button>
                    )}
                  </div>
                </article>
              );
            })}
          </div>
          {!directOnly && (
            <div className="flex items-center justify-center gap-5 my-6">
              <button
                disabled={page === 1}
                onClick={() => {
                  jump(page - 1);
                  window.scrollTo(0, 0);
                }}
              >
                Previous
              </button>
              Page {page}
              <button
                disabled={!results.more}
                onClick={() => {
                  jump(page + 1);
                  window.scrollTo(0, 0);
                }}
              >
                Next
              </button>
            </div>
          )}
        </>
      )}
    </section>
  );
}
