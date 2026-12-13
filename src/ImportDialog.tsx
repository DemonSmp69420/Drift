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
  RefreshCw,
  Settings,
} from "lucide-react";
import type { Entry } from "./Workshop";

type Props = {
  item: Entry | null;
  reason: string;
  browser: string;
  choose: (path: string) => void;
  retry: () => void;
  assisted: () => void;
  configure: () => void;
};
export default function ImportDialog({
  item,
  reason,
  browser,
  choose,
  retry,
  assisted,
  configure,
}: Props) {
  const [hot, highlight] = useState(false),
    [message, report] = useState(""),
    [copied, mark] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const select = useRef(choose);
  select.current = choose;
  const url = item
    ? "https://steamcommunity.com/sharedfiles/filedetails/?id=" + item.id
    : "";
  useEffect(() => {
    const listener = getCurrentWebview().onDragDropEvent(({ payload }) => {
      highlight(payload.type === "enter" || payload.type === "over");
      if (payload.type === "drop") {
        if (payload.paths.length !== 1)
          report("Drop one wallpaper file or folder at a time.");
        else select.current(payload.paths[0]);
      }
    });
    return () => {
      listener.then((f) => f()).catch(() => {});
    };
  }, []);
  async function pick(directory: boolean) {
    try {
      const path = await open(
        directory
          ? { directory: true, multiple: false }
          : {
              multiple: false,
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
                    ...(!item ? ["htm", "html"] : []),
                  ],
                },
              ],
            },
      );
      if (typeof path === "string") choose(path);
    } catch (e) {
      report(String(e));
    }
  }
  async function copy() {
    try {
      await navigator.clipboard.writeText(url);
      mark(true);
    } catch {
      input.current?.select();
      if (document.execCommand("copy")) mark(true);
      else report("Select the link and press Ctrl+C to copy.");
    }
  }
  async function launch(custom: boolean, external = false) {
    try {
      await invoke("open_provider", { item, custom, assisted: external });
    } catch (e) {
      report(String(e));
    }
  }
  return (
    <div className="import-body">
      {item && (
        <>
          <h3 className="mt-4 truncate" title={item.title}>
            {item.title}
          </h3>
          <p role="status">{reason}</p>
          {item.app === 431960 && (
            <section className="assisted-download">
              <h3>Assisted download</h3>
              <p>
                Open this Workshop ID on ManifestDeX, a third-party service.
                Complete verification, select all files and choose{" "}
                <strong>ZIP selected</strong>. Drift checks the project ID and
                imports the ZIP.
              </p>
              <div className="flex gap-2 flex-wrap">
                <button className="primary" onClick={assisted}>
                  Open ManifestDeX <ExternalLink />
                </button>
                <button onClick={() => launch(false, true)}>Use browser</button>
              </div>
              <small>
                If verification stalls, copy the link below and choose Use
                browser. Paste the link there, then drop the ZIP here.
                Availability and size limits vary.
              </small>
            </section>
          )}
          <div className="keyrow mt-4">
            <label className="field">
              <input
                ref={input}
                value={url}
                readOnly
                aria-label="Workshop link"
                onFocus={(e) => e.target.select()}
              />
            </label>
            <button onClick={copy}>
              <Copy />
              {copied ? "Copied" : "Copy link"}
            </button>
          </div>
          <div className="flex gap-2 mt-3 flex-wrap">
            <button onClick={() => launch(false)}>
              <ExternalLink />
              Workshop page
            </button>
            {browser && (
              <button onClick={() => launch(true)}>
                <ExternalLink />
                Downloader site
              </button>
            )}
          </div>
        </>
      )}
      <div className={"dropzone" + (hot ? " over" : "")}>
        <Archive />
        <h3>{hot ? "Release to import" : "Drop a wallpaper here"}</h3>
        <small>ZIP, PKG, video, image or project folder</small>
        <div className="flex gap-2 mt-3">
          <button
            className={item?.app === 431960 ? "" : "primary"}
            onClick={() => pick(false)}
          >
            Choose file
          </button>
          <button onClick={() => pick(true)}>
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
      {item && (
        <div className="row-title mt-4">
          <button onClick={configure}>
            <Settings />
            Download settings
          </button>
          <button onClick={retry}>
            <RefreshCw />
            Retry direct
          </button>
        </div>
      )}
    </div>
  );
}

export function ByLink({ install }: { install: (item: Entry) => void }) {
  const [app, setApp] = useState(431960),
    [value, edit] = useState(""),
    [problem, report] = useState("");
  return (
    <form
      className="import-body"
      onSubmit={(e) => {
        e.preventDefault();
        let id = value.trim();
        if (!/^\d+$/.test(id)) {
          try {
            const url = new URL(id);
            if (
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
        if (!/^[1-9]\d{0,19}$/.test(id) || BigInt(id) > 18446744073709551615n) {
          report("Paste a Steam Workshop item link or a numeric item ID.");
          return;
        }
        install({
          app,
          id,
          author: "Steam Workshop",
          size: 0,
          thumb: "",
          title: "Workshop item " + id,
        });
      }}
    >
      <p>
        Choose the source and paste a Workshop item link or ID. No search key is
        needed.
      </p>
      <label className="field">
        Workshop source
        <select
          className="visible-select"
          value={app}
          onChange={(e) => setApp(+e.target.value)}
        >
          <option value={431960}>Wallpaper Engine</option>
          <option value={2003310}>Wallpaper Alive</option>
          <option value={672870}>ScreenPlay</option>
        </select>
      </label>
      <label className="field">
        Workshop link or ID
        <input
          autoFocus
          value={value}
          onChange={(e) => edit(e.target.value)}
          placeholder="https://steamcommunity.com/sharedfiles/…"
          required
        />
      </label>
      {problem && (
        <div role="alert" className="formerror">
          {problem}
        </div>
      )}
      <button className="primary mt-5">
        <Link2 />
        Continue
      </button>
    </form>
  );
}
