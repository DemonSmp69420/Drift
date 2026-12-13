# Downloading and importing wallpapers in Drift

## Quick start

Use **Workshop** to search, **Import link** to paste a Wallpaper Engine URL or item ID, and **Import file** to add files from your PC. None of these requires a Steam Web API key.

### Filters and queue

**Workshop → Filters** applies type, category and resolution to Steam search. Aspect ratio and availability narrow the current page. Items without size tags cannot match a specific ratio.

Select multiple downloads or drop several files into **Import file**. Drift processes the queue one item at a time. Expand **Downloads** to remove waiting items or retry failures. The queue stays in memory during transfers, including when minimized to the tray. Quitting ends the queue. Duplicate Workshop IDs and pending file paths are filtered before download. A local video or image with matching bytes reuses its existing library entry.

### Direct installs

**Workshop → Direct installs** lists four Wallpaper Engine projects with public creator archives. No Steam account, API key, Steam client or mirror is required. Select **Install**, then **Apply wallpaper**. Only approve web content you trust.

In normal search, **Install** means a public Steam file or a known creator project is listed. **Check** looks for a matching file and starts the download if one is found. **Browser** offers an external download. The public listings and files can change independently.

Drift checks Steam’s public item metadata in batches. It never installs the preview as the original. On demand, Drift can check up to four GitHub project links from the Workshop description for a root project.json that declares the same Workshop ID and a playable entry. Known projects use pinned revisions. Other matching repositories use their default branch. Drift checks the ID and file again after extracting the archive. A matching ID does not guarantee safety or an identical version to the Steam build. Wallpaper Engine scripting and audio visualizers may behave differently in WebView2.

### Browser downloads

1. Choose **Browser → Copy link & open** to copy the selected Workshop link and open [steamworkshopdownloader.net](https://steamworkshopdownloader.net/) in your default browser. Turn off **Detect downloads for this item** if you prefer to select files yourself.
2. Paste the link on the site, confirm the item and choose **Download** if available. The site controls availability and file limits. Drift never submits a request on your behalf or sends your Steam credentials. See the site's [terms](https://steamworkshopdownloader.net/terms).
3. Save the file under a new name in the top level of Windows Downloads. Drift waits for the file to finish writing. It automatically imports a project ZIP with a matching Workshop ID and valid entry. If the ID is missing, check the filename and choose **Import** or **Skip** in Drift. Files with a different ID are ignored. You still choose when to apply the wallpaper.

Detection starts before the built-in browser option opens the site. Drift uses Windows folder notifications and inspects new supported files locally. It leaves originals in Downloads. It ignores existing filenames, subfolders and partial download extensions. Detection ends after a successful import, cancellation, an error, exiting Drift or 30 minutes. It continues in the tray. Reopen Drift to confirm an unidentified download. If your browser saves elsewhere, choose **Choose manually** in the transfer panel to switch to **Import file**.

Only use files you trust and have permission to download. If the site cannot supply the original, try a creator ZIP or a local copy.

### Creator ZIP links

Open **Import link**, enter the Workshop URL or ID, expand **Add a creator ZIP link**, paste the direct HTTPS file address and choose **Install ZIP**. Drift uses the address for that import only. A web page, login prompt or file-sharing page will not work. The archive must contain a `project.json` with the matching `workshopid` and playable `file`, at the archive root or inside one enclosing folder.

When you choose **Check**, Drift also looks for explicit GitHub release ZIP links in Workshop descriptions. Drift checks the extracted project ID before registration. Only the original host and GitHub’s release asset hosts are permitted for redirects from creator links. Use the final HTTPS file address if another host redirects the download.

Direct files and unpacked projects are each limited to 8 GiB. Allow free space for both during installation. The creator’s host may impose smaller limits. If you already have files without a Workshop ID, use **Import file**.

### Additional download options

If a public file is unavailable, Drift can try an optional direct download provider. No source guarantees access to every listing.

After a successful import, Drift selects the new library item. Choose **Apply wallpaper** when ready. Only open HTML projects from creators you trust.

## Download settings

Go to **Settings → Downloads**. The scene extraction section shows the detected RePKG path. Drift checks beside its executable. Hover over a truncated path to see it in full. If RePKG is missing, restore it from the portable package or reinstall Drift. Source builds use `npm.cmd run sidecars`.

**Direct download URL template** accepts an HTTP or HTTPS endpoint you trust that serves files you are allowed to use. No mirror or shared account is supplied. A template must contain `{publishedfileid}` in its path or query. The optional `{appid}` token expands to the source ID. For example, `https://example.org/download/{appid}?id={publishedfileid}` illustrates the syntax only. Use your provider’s actual address. Prefer HTTPS. URLs are stored in plain text in `settings.json`. Do not include passwords, bearer tokens, or API keys.

The mirror receives a GET request with the item ID. It must return HTTP 200 and direct ZIP, PKG, MP4, WebM, GIF, PNG, or JPEG bytes. A download page, JSON response, login screen, or payment prompt is not a file. Drift does not forward session cookies or API keys. It rejects insecure redirect downgrades. Rate limits, timeouts, denied or missing files and invalid content lead to manual import. Availability depends on the service and your access to the item.

**Additional browser site** adds a **Custom site** button alongside the built-in downloader and may contain either token. Use **Show link** to copy the Workshop URL. For custom sites, download the file in your browser and drop it onto **Import file**. Both provider fields are under **Advanced download providers**.

## What gets installed

- Each ZIP, PKG, video, image or folder becomes a separate import. For an HTML project, choose the folder to preserve scripts, styles and images. A loose HTML file imported from Import file stays linked to its original location for compatibility.
- Managed files first go into a private staging directory. Drift checks archive paths, link entries, file count, nesting and size, then reads `project.json`, `entryFile`, `index.html`, or available media. Ordinary stored and Deflate ZIP files are supported. Encrypted archives and filesystem links are rejected. Managed imports are limited to 8 GiB, 50,000 files and 16 directory levels.
- RePKG unpacks a scene. Drift prefers a video, then an animated GIF, then an image ranked by pixel area. Preview files are a last resort. Proprietary effects, particle systems, QML and executable wallpapers cannot be recreated by this process.
- Drift writes a normalized `project.json` only in its own copy, moves the prepared directory under `%LOCALAPPDATA%\org.driftwall.desktop\library` or the selected storage location’s `Drift Library` folder, then updates `library.json`. Existing files are never overwritten by a reimport. Removing a library entry leaves its managed folder on disk. Original files are not altered.
- Canceling prevents registration and cleans up staging files after the current operation returns. A blocked network read can delay cancellation. A hard shutdown can leave an unregistered staging folder.

No personal Steam purchase is needed to import local assets or files independently available from a configured provider. Drift cannot grant access to an item a server withholds.
