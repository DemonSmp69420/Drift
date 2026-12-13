import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Link2, Search, ChevronDown, Globe, LoaderCircle } from "lucide-react";
import { bytes, type Item } from "./App";
const apps: Record<number, string> = {
  0: "All workshops",
  1: "Direct installs",
  431960: "Wallpaper Engine",
  2003310: "Wallpaper Alive",
  672870: "ScreenPlay",
};
export type Entry = Omit<Item, "favorite" | "kind">;
type Availability = "creator" | "steam" | "candidate" | "none";
type Listing = { item: Entry; availability: Availability };
type Page = { items: Entry[]; warnings: string[]; more: boolean };
type Props = {
  byLink: () => void;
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
  byLink,
  canMirror,
  manual,
  api,
  settings,
  items,
  apply,
  install,
  busy,
}: Props) {
  const [app, source] = useState(0),
    [sort, order] = useState(3),
    [page, jump] = useState(1);
  const [query, search] = useState(""),
    [draft, edit] = useState(""),
    [revision, reload] = useState(0);
  const [results, set] = useState<Page>(),
    [issue, error] = useState("");
  const [sources, setSources] = useState<Record<string, Availability>>({});
  useEffect(() => {
    let stale = false;
    error("");
    set(undefined);
    setSources({});
    async function load() {
      const result =
        app === 1
          ? null
          : await invoke<Page>("workshop", { app, sort, page, query });
      if (stale) return;
      if (result) {
        set(result);
        if (!result.items.length) return;
      }
      try {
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
      }
    }
    load().catch((e) => {
      if (!stale) error(String(e));
    });
    return () => {
      stale = true;
    };
  }, [api, app, sort, query, page, revision]);
  return (
    <section className="workshop">
      <div className="row-title">
        <div>
          <h2>Steam Workshop</h2>
          <small>
            {app === 1
              ? "Workshop projects shared by their creators on GitHub"
              : api
                ? "Steam Web API"
                : "Public search · No key needed"}
          </small>
        </div>
        <button disabled={busy} onClick={byLink}>
          <Link2 />
          Install by link
        </button>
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
        <label className="picker">
          {apps[app]}
          <ChevronDown />
          <select
            aria-label="Workshop source"
            value={app}
            onChange={(e) => {
              source(+e.target.value);
              jump(1);
            }}
          >
            {[0, 1, 431960, 2003310, 672870].map((k) => (
              <option key={k} value={k}>
                {apps[k]}
              </option>
            ))}
          </select>
        </label>
        {app !== 1 && (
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
      {!issue && app !== 1 && (
        <p className="mb-4 text-sm">
          Choose{" "}
          <button
            className="link"
            type="button"
            onClick={() => {
              source(1);
              jump(1);
              search("");
              edit("");
            }}
          >
            Direct installs
          </button>{" "}
          for creator downloads. <strong>Check</strong> looks for a downloadable
          project. <strong>Options</strong> opens assisted download or file
          import.
        </p>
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
          {!results.items.length && (
            <div className="empty">No matching wallpapers on this page.</div>
          )}
          <div className="gridWall">
            {results.items.map((i) => {
              const access = sources[i.id];
              const direct = access === "creator" || access === "steam";
              const local = access === "none" && i.app === 431960 && !canMirror;
              const hint = local
                ? "Open assisted download or import your own files."
                : access === "creator"
                  ? "Download the creator’s GitHub project"
                  : access === "steam"
                    ? "Download from Steam"
                    : access === "candidate"
                      ? "Check the creator’s GitHub links for this Workshop ID"
                      : "Check download availability";
              const installed = items.find(
                (x) => x.id === i.id && x.app === i.app,
              );
              return (
                <article key={i.app + "-" + i.id}>
                  <div className="art">
                    <img
                      referrerPolicy="no-referrer"
                      src={i.thumb || "/drift.svg"}
                      loading="lazy"
                      onError={(e) => {
                        if (
                          e.currentTarget.getAttribute("src") !== "/drift.svg"
                        )
                          e.currentTarget.src = "/drift.svg";
                      }}
                    />
                    <span className="pill">{apps[i.app]}</span>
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
                        disabled={busy}
                        title={hint}
                        onClick={() => (local ? manual(i) : install(i))}
                      >
                        {direct ? "Install" : local ? "Options" : "Check"}
                      </button>
                    )}
                  </div>
                </article>
              );
            })}
          </div>
          {app !== 1 && (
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
