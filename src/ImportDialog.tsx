import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { invoke } from "@tauri-apps/api/core";
import {
  Archive,
  Copy,
  ExternalLink,
  FolderOpen,
  Link2,
  Download,
} from "lucide-react";
import type { Entry } from "./Workshop";

export function FileImport({
  choose,
  disabled,
}: {
  choose: (path: string) => void;
  disabled: boolean;
}) {
  const [hot, highlight] = useState(false),
    [message, report] = useState("");
  const select = useRef(choose);
  select.current = choose;
  useEffect(() => {
    if (disabled) return;
    let active = true;
    const listener = getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (!active) return;
      highlight(payload.type === "enter" || payload.type === "over");
      if (payload.type === "drop") {
        report("");
        for (const path of payload.paths) select.current(path);
      }
    });
    return () => {
      active = false;
      listener.then((f) => f()).catch(() => {});
    };
  }, [disabled]);
  async function pick(directory: boolean) {
    try {
      const path = await open(
        directory
          ? { directory: true, multiple: false }
          : {
              multiple: true,
              filters: [
                {
                  name: "Wallpaper or archive",
                  extensions: [
                    "zip",
                    "pkg",
                    "mp4",
                    "webm",
                    "gif",
                    "mkv",
                    "m4v",
                    "jpg",
                    "jpeg",
                    "png",
                    "webp",
                    "bmp",
                    "htm",
                    "html",
                  ],
                },
              ],
            },
      );
      if (Array.isArray(path)) path.forEach(choose);
      else if (typeof path === "string") choose(path);
    } catch (e) {
      report(String(e));
    }
  }
  return (
    <section className="import-page" aria-label="Import file">
      <h2>Import file</h2>
      <div className={"dropzone" + (hot && !disabled ? " over" : "")}>
        <Archive />
        <h3>
          {disabled
            ? "Finish the current download first"
            : hot
              ? "Release to import"
              : "Drop files or folders here"}
        </h3>
        <small>Video, image, HTML, ZIP or PKG</small>
        <div className="flex gap-2 mt-3">
          <button
            disabled={disabled}
            className="primary"
            onClick={() => pick(false)}
          >
            Choose files
          </button>
          <button disabled={disabled} onClick={() => pick(true)}>
            <FolderOpen />
            Choose folder
          </button>
        </div>
      </div>
      <small>
        Import files you trust and have permission to use. For web wallpapers,
        select the project folder to include its assets.
      </small>
      {message && (
        <div role="alert" className="formerror">
          {message}
        </div>
      )}
    </section>
  );
}

export function WorkshopDownload({
  item,
  reason,
  browser,
  watch,
}: {
  item: Entry;
  reason: string;
  browser: string;
  watch: () => void;
}) {
  const [auto, setAuto] = useState(true);
  const [message, report] = useState("");
  const [busy, wait] = useState(false);
  const [manual, setManual] = useState(false);
  const url =
    "https://steamcommunity.com/sharedfiles/filedetails/?id=" + item.id;
  async function launch(provider: "workshop" | "custom" | "downloader") {
    wait(true);
    report("");
    try {
      if (provider === "downloader") {
        if (!manual) {
          try {
            await navigator.clipboard.writeText(url);
          } catch {
            setManual(true);
            report("Copy the link below, then choose Open site.");
            return;
          }
        }
        if (auto) {
          watch();
          return;
        }
      }
      await invoke("open_provider", { item, provider });
    } catch (e) {
      report(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <div className="browser-download">
      <h3 className="truncate" title={item.title}>
        {item.title}
      </h3>
      {reason && <p role="status">{reason}</p>}
      <p>
        Paste the Workshop link on <strong>steamworkshopdownloader.net</strong>{" "}
        and choose Download if available.
      </p>
      <label className="line">
        <input
          type="checkbox"
          checked={auto}
          onChange={(e) => setAuto(e.target.checked)}
        />
        Detect downloads for this item
      </label>
      <small>
        {auto
          ? "Drift watches Windows Downloads for 30 minutes. Matching ZIPs go into your library. Unidentified files need confirmation."
          : "Save the wallpaper, then use the Import file tab."}
      </small>
      {message && (
        <div role="alert" className="formerror">
          {message}
        </div>
      )}
      {manual && (
        <label className="field">
          Workshop link
          <input
            autoFocus
            readOnly
            value={url}
            onFocus={(e) => e.target.select()}
          />
        </label>
      )}
      <button
        disabled={busy}
        className="primary"
        onClick={() => launch("downloader")}
      >
        <ExternalLink />
        {manual ? "Open site" : "Copy link & open"}
      </button>
      <div className="flex gap-3 flex-wrap">
        <button
          className="link"
          disabled={busy}
          onClick={() => launch("workshop")}
        >
          Workshop page
        </button>
        {!manual && (
          <button className="link" onClick={() => setManual(true)}>
            <Copy />
            Show link
          </button>
        )}
        {browser && (
          <button
            className="link"
            disabled={busy}
            onClick={() => launch("custom")}
          >
            Custom site
          </button>
        )}
      </div>
    </div>
  );
}

export function ByLink({
  install,
  disabled,
}: {
  install: (item: Entry, path?: string, archive?: string) => void;
  disabled: boolean;
}) {
  const [archive, setArchive] = useState("");
  const [withZip, setWithZip] = useState(false);
  const [value, edit] = useState(""),
    [problem, report] = useState("");
  return (
    <section className="import-page">
      <h2>Import link</h2>
      <form
        className="link-import"
        onSubmit={(e) => {
          e.preventDefault();
          if (disabled) return;
          let id = value.trim();
          if (!/^\d+$/.test(id)) {
            try {
              const url = new URL(id);
              if (
                !["https:", "http:"].includes(url.protocol) ||
                url.hostname !== "steamcommunity.com" ||
                !["/sharedfiles/filedetails", "/workshop/filedetails"].includes(
                  url.pathname.replace(/\/$/, ""),
                )
              )
                throw Error();
              id = url.searchParams.get("id") || "";
            } catch {
              id = "";
            }
          }
          if (
            !/^[1-9]\d{0,19}$/.test(id) ||
            BigInt(id) > 18446744073709551615n
          ) {
            report("Paste a Steam Workshop item link or a numeric item ID.");
            return;
          }
          const link = withZip ? archive.trim() : "";
          if (link) {
            try {
              const parsed = new URL(link);
              if (
                parsed.protocol !== "https:" ||
                parsed.username ||
                parsed.password ||
                parsed.port
              )
                throw Error();
            } catch {
              report("Paste a direct HTTPS ZIP link without login details.");
              return;
            }
          }
          install(
            {
              app: 431960,
              id,
              author: "Steam Workshop",
              size: 0,
              thumb: "",
              title: "Workshop item " + id,
            },
            undefined,
            link || undefined,
          );
        }}
      >
        <Link2 className="import-icon" />
        <label className="field">
          Wallpaper Engine Workshop link or ID
          <input
            autoFocus
            value={value}
            onChange={(e) => {
              edit(e.target.value);
              report("");
            }}
            placeholder="https://steamcommunity.com/sharedfiles/…"
            required
          />
        </label>
        <details
          className="zip-option"
          onToggle={(e) => {
            setWithZip(e.currentTarget.open);
            report("");
          }}
        >
          <summary>Add a creator ZIP link</summary>
          <label className="field">
            Direct HTTPS link
            <input
              type="url"
              autoComplete="off"
              disabled={!withZip}
              required={withZip}
              value={archive}
              onChange={(e) => {
                setArchive(e.target.value);
                report("");
              }}
              maxLength={8192}
              placeholder="https://…/wallpaper.zip"
            />
          </label>
          <small>
            The project ID in the ZIP must match the Workshop item above.
          </small>
        </details>
        {problem && (
          <div role="alert" className="formerror">
            {problem}
          </div>
        )}
        <button disabled={disabled || !value.trim()} className="primary mt-5">
          <Download />
          {withZip ? "Install ZIP" : "Install"}
        </button>
      </form>
    </section>
  );
}
