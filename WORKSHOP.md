# Downloading and importing wallpapers in Drift

## Quick start

Choose **Workshop → Install by link**, select the source, and paste the item’s numeric ID or Steam Community item URL. You can use a link without registering a Web API key. The search grid also works without a key. If you already have the wallpaper, choose **Library → Import** instead.

### Direct installs

**Workshop → Direct installs** lists four Wallpaper Engine projects with public creator archives. No Steam account, API key, Steam client or mirror is required. Select **Install**, then **Apply wallpaper**. Only approve web content you trust.

In normal search, **Install** means a public Steam file or a known creator project is listed. **Check** looks for a matching file and starts the download if one is found. **Options** offers an assisted download or local import. The public listings and files can change independently.

Drift checks Steam’s public item metadata in batches. It never installs the preview as the original. On demand, Drift can check up to four GitHub project links from the Workshop description for a root project.json that declares the same Workshop ID and a playable entry. Known projects use pinned revisions. Other matching repositories use their default branch. Drift checks the ID and file again after extracting the archive. A matching ID does not guarantee safety or an identical version to the Steam build. Wallpaper Engine scripting and audio visualizers may behave differently in WebView2.

### Assisted downloads for Wallpaper Engine

1. For items without a direct download, choose **Options → Open ManifestDeX**. This opens a third-party site for the selected Workshop ID in a private window. Drift sends no Steam account, cookies or API key. The site receives the item ID and normal browser request data.
2. Complete the site's verification yourself. Check the title, select all the project files including `project.json`, and choose **ZIP selected**. Use only files you trust and have permission to use.
3. Drift receives one ZIP into a temporary folder, checks its Workshop ID and entry file and adds a matching project to the library. Apply it when ready. Closing the window or canceling the job stops the import.

This is an optional browser workflow. There is no guarantee that a given listing is available. The provider controls verification, file sizes and quotas. If the item page or embedded browser fails, use **Copy link → Use browser**, paste the link into the lookup form and download the complete ZIP. Drop that ZIP into Drift. A manual import does not provide the same automatic ID check.

### Additional download options

| Source | How Drift acquires the files if public lookup fails |
| --- | --- |
| Wallpaper Alive (2003310) | Anonymous DepotDownloader first, then one account retry on access failure |
| ScreenPlay (672870) | Anonymous DepotDownloader first, then one account retry on access failure |
| Wallpaper Engine (431960) | Direct download from your configured mirror, otherwise the manual import dialog |
| All three | If automatic installation fails, use the original item link, a configured browser site, or a supplied file or folder. |

After a successful import, Drift selects the new library item. Choose **Apply wallpaper** when ready. Only open HTML projects from creators you trust.

## Download settings

Go to **Settings → Downloads**. The tool list shows the detected paths for DepotDownloader and RePKG. Drift checks beside its executable. Hover over a truncated path to see the full value. If a tool is missing, restore the matching file from the portable package or reinstall Drift. Source builds use `npm.cmd run sidecars`.

**Free Steam login** is optional. The free-app routes use anonymous mode by omitting the username, as required by the bundled DepotDownloader version. When access is refused, Drift can retry once with the account stored in Settings. If no account is set, choose **Download settings** in the fallback dialog, enter credentials, save and retry. Use the Steam Guard prompt or approve the login on your phone. The password is sent over standard input. The account name is a process argument. Select **Remember login with Windows encryption** to persist the credentials with user-scoped DPAPI. Otherwise they are held until you quit Drift. To remove the saved login, choose **Clear login** and save.

**Direct download URL template** accepts an HTTP or HTTPS endpoint you trust that serves files you are allowed to use. No mirror or shared account is supplied. A template must contain `{publishedfileid}` in its path or query. The optional `{appid}` token expands to the source ID. For example, `https://example.org/download/{appid}?id={publishedfileid}` illustrates the syntax only. Use your provider’s actual address. Prefer HTTPS. URLs are stored in plain text in `settings.json`. Do not include passwords, bearer tokens, or API keys.

The mirror receives a GET request with the item ID. It must return HTTP 200 and direct ZIP, PKG, MP4, WebM, GIF, PNG, or JPEG bytes. A download page, JSON response, login screen, or payment prompt is not a file. Drift does not forward Steam login data, session cookies or API keys. It rejects insecure redirect downgrades. Rate limits, timeouts, denied or missing files and invalid content lead to manual import. Availability depends on the service and your access to the item.

**Browser downloader site** is optional and may contain either token. The button opens your default browser only when clicked. Use **Copy link** for a site that needs the full Workshop URL. The canonical URL is `https://steamcommunity.com/sharedfiles/filedetails/?id={publishedfileid}`. Download the file in your browser, then drop it into the dialog. A plain browser page belongs in this field, not the direct mirror field.

## What gets installed

- Drop one ZIP, PKG, video, image or folder at a time. For an HTML project, choose the folder to preserve scripts, styles and images. A loose HTML file imported from Library stays linked to its original location for compatibility.
- Managed files first go into a private staging directory. Drift checks archive paths, link entries, file count, nesting and size, then reads `project.json`, `entryFile`, `index.html`, or available media. Ordinary stored and Deflate ZIP files are supported. Encrypted archives and filesystem links are rejected. Managed imports are limited to 8 GiB, 50,000 files and 16 directory levels.
- RePKG unpacks a scene. Drift prefers a video, then an animated GIF, then an image ranked by pixel area. Preview files are a last resort. Proprietary effects, particle systems, QML and executable wallpapers cannot be recreated by this process.
- Drift writes a normalized `project.json` only in its own copy, moves the prepared directory under `%LOCALAPPDATA%\org.driftwall.desktop\library`, then updates `library.json`. Existing files are never overwritten by a reimport. Removing a library entry leaves its managed folder on disk. Original files are not altered.
- Canceling prevents registration and cleans up staging files after the current operation returns. A blocked network read can delay cancellation. A hard shutdown can leave an unregistered staging folder.

No personal Steam purchase is needed to import local assets or files independently available from a configured provider. Drift cannot grant access to an item a server withholds.
