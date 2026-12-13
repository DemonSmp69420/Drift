<div align="center">
  <img src="public/drift.svg" width="72" alt="">
  <h1>Drift</h1>
  <p><strong>Live wallpapers for Windows, with three Steam Workshops in one search.</strong></p>
  <p>
    <a href="https://github.com/DemonSmp69420/Drift/releases/download/v0.7.0/Drift_0.7.0_x64-setup.exe"><img alt="Download Windows x64 installer" src="https://img.shields.io/badge/Windows_x64-Download_installer-6D4DB4?style=for-the-badge"></a>
    <a href="https://github.com/DemonSmp69420/Drift/releases/download/v0.7.0/Drift_0.7.0_x64-portable.zip"><img alt="Download portable ZIP" src="https://img.shields.io/badge/Portable-ZIP-277569?style=for-the-badge"></a>
  </p>
  <p><a href="https://github.com/DemonSmp69420/Drift/releases/tag/v0.7.0">Release notes · v0.7.0</a> &nbsp; · &nbsp; <a href="#your-first-wallpaper">Quick start</a> &nbsp; · &nbsp; <a href="WORKSHOP.md">Workshop guide</a> &nbsp; · &nbsp; <a href="#build-from-source">Build from source</a> &nbsp; · &nbsp; <a href="LICENSE">MIT</a></p>
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="docs/library-light.png">
    <img src="docs/library.png" width="100%" alt="Drift library with a large preview, display selector, playback controls and five starter wallpapers">
  </picture>
  <p><sub>Explore the library in <a href="docs/library.png">dark mode</a> or <a href="docs/library-light.png">light mode</a>.</sub></p>
</div>

Drift plays videos and web animations behind your desktop icons. Start with the included wallpapers, bring your own files, or search **Wallpaper Engine**, **Wallpaper Alive** and **ScreenPlay** without a Steam login or API key.

| On your desktop | What you can do |
| --- | --- |
| **Multiple displays** | Put a different wallpaper on each monitor or span one across the desktop. |
| **Playback** | Loop videos with hardware decoding where available. Choose which display plays sound and adjust its volume independently of Windows. |
| **Auto-pause** | Pause a covered display when the focused window is maximized or fullscreen. Optionally pause on battery. |
| **System tray** | Close the library and keep the wallpaper running. Pause, mute, skip or quit from the tray. |
| **Library** | Favorite wallpapers, search by name, filter by type and switch between light and dark themes. |

## Your first wallpaper

1. Run the [Windows installer](https://github.com/DemonSmp69420/Drift/releases/download/v0.7.0/Drift_0.7.0_x64-setup.exe) or use the [portable ZIP](https://github.com/DemonSmp69420/Drift/releases/download/v0.7.0/Drift_0.7.0_x64-portable.zip). For the portable version, extract the **entire folder** and run `drift.exe`. Keep the helper programs and starter files beside it.
2. Select a display in the top bar. Choose **Cinder Lake → Apply wallpaper** to try a looping sunset with a stereo water soundtrack.
3. Click the **speaker** in the large preview to hear the water. Videos start muted. Drift remembers the volume you set.
4. Close the window. Click the Drift icon in the notification area to reopen it, or right-click and choose **Quit** to stop playback.

> [!NOTE]
> Drift needs Windows x64, Explorer and the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). The Windows packages are unsigned. [SHA-256 checksums](https://github.com/DemonSmp69420/Drift/releases/download/v0.7.0/Drift_0.7.0_SHA256SUMS.txt) are available for both downloads. Quit any running copy from the tray before upgrading.

## Find a wallpaper

Open **Workshop**, enter a phrase like `rain`, and press **Search**. Keep **All workshops** selected for a mix of results or pick one source. Sort by **Popular** (seven days), **Recent** or **Most subscribed**. Already have an item URL? Choose **Install by link**.

For a first download, try **Workshop → Direct installs → The Matrix Rain**. The four projects in this view have creator-hosted archives. Drift checks the Workshop ID before importing a creator project. Once it appears in your library, choose **Apply wallpaper**.

### What the download buttons mean

| Button | What happens |
| --- | --- |
| **Install** | Drift downloads a public Steam file or a known creator project, extracts it and adds it to your library. |
| **Check** | Drift looks for a matching original and starts the download if it finds one. Wallpaper Alive and ScreenPlay can also use anonymous Steam downloads where available. |
| **Options** | For Wallpaper Engine, you can import a local copy or open the optional ManifestDeX window. Complete the site's verification and select the entire ZIP. Drift checks the project ID before importing it. |
| **Apply** | The wallpaper is already in your library. Select a display to play it there. |

> [!NOTE]
> **A public listing does not guarantee a downloadable project.** Some items require account access or a copy from the creator. The assisted download feature is experimental. Local ZIP handoff was tested, but live third-party verification is unconfirmed. [See download limits and fallback options](WORKSHOP.md#assisted-downloads-for-wallpaper-engine).

Public search reads Steam Community pages. Rate limits or changes to Steam’s layout can interrupt it. You can still import local files or switch to the optional Web API in **Settings → Steam**.

[Search and API key guide](STEAM.md) · [Download settings, Steam Guard and imports](WORKSHOP.md)

## Bring your own files

Choose **Library → Import** and drop a file or folder into the dialog. Drift prepares a local copy and selects it in the library. Choose **Apply wallpaper** when ready.

| Input | How Drift plays it |
| --- | --- |
| MP4, WebM, GIF | Loops the media with mpv. Videos with an audio track have volume and mute controls. |
| PNG, JPEG | Displays a still image. |
| HTML project | Opens the page in WebView2. Import the whole folder to keep scripts, styles and images together. A single HTML file stays linked to its original location. |
| ZIP or project folder | Looks for project metadata, an HTML entry point or playable media. |
| Wallpaper Engine PKG | Extracts assets with RePKG, preferring video, then GIF, then a high-resolution image. |

> [!IMPORTANT]
> A scene may look different from its Workshop preview. Drift cannot reproduce proprietary scene effects, particles, audio-reactive logic, executable wallpapers or ScreenPlay QML. Only import trusted content. HTML wallpapers can run scripts and make network requests.

## Everyday controls

<details>
<summary><strong>What happens when I close Drift?</strong></summary>

Closing or minimizing normally releases the library window. Playback and the native tray remain active. During an installation, Drift keeps the hidden window available for progress and Steam Guard. Check the hidden icons menu if the tray icon is missing. Launching Drift again reopens the same instance.

**Next** cycles the last targeted display and skips third-party HTML. **Quit** stops every player. Apply a wallpaper again after starting a new session.

</details>

<details>
<summary><strong>How do multiple monitors and sound work?</strong></summary>

**Span displays** replaces individual players and pauses as a unit. Applying to a single monitor ends the span. If Explorer restarts or your monitor layout changes, reapply the wallpaper.

Only one video supplies audio at a time. Choose **Play sound here** on a different preview to change it. **Settings → Playback & tray** controls the default volume, automatic pause and battery behavior. Web wallpapers stay silent. Some third-party web animations may continue during pause.

</details>

<details>
<summary><strong>Where are my files and settings?</strong></summary>

Drift stores managed imports under `%LOCALAPPDATA%\org.driftwall.desktop\library`. Removing a library entry leaves the managed folder on disk. The portable build uses the same Windows profile storage.

Saved Steam credentials and API keys use Windows DPAPI for the current user. Provider URLs are stored in plain text. Keep credentials out of URLs and bug reports.

</details>

## Build from source

Drift uses **Tauri 2** with a **Rust** backend and **React, TypeScript and Tailwind CSS** for the interface. Use Windows x64 with Node.js 24, npm, stable Rust MSVC, Visual Studio C++ Build Tools, the Windows SDK, WebView2, PowerShell, curl and Windows tar with 7z support.

```powershell
git clone https://github.com/DemonSmp69420/Drift.git
cd Drift
npm.cmd ci
npm.cmd run sidecars
npm.cmd run tauri dev
```

The [sidecar script](scripts/sidecars.ps1) fetches pinned builds of mpv, DepotDownloader and RePKG, verifies their SHA-256 digests and puts them in `src-tauri/binaries`. Run it before building or testing. No Steam credentials are needed.

To run the library tests and package a release, stop the development server and run the following from the project root.

```powershell
npm.cmd run build
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm.cmd run tauri build
```

The installer appears under `src-tauri/target/release/bundle/nsis` unless you set `CARGO_TARGET_DIR`.

### Where to start in the code

| Area | Entry points |
| --- | --- |
| Library and settings | [React interface](src/App.tsx) · [Preferences](src/Preferences.tsx) · [Library index](src-tauri/src/library.rs) |
| Desktop and playback | [Explorer integration](src-tauri/src/desktop.rs) · [Audio](src-tauri/src/audio.rs) · [Tray and app state](src-tauri/src/lib.rs) |
| Workshop | [Search grid](src/Workshop.tsx) · [Public search and API client](src-tauri/src/steam.rs) |
| Downloads | [Public files and creator projects](src-tauri/src/install/public.rs) · [Assisted ZIP downloads](src-tauri/src/install/assisted.rs) |
| Imports | [Providers](src-tauri/src/install/providers.rs) · [Extraction and registration](src-tauri/src/install/normalize.rs) |

## Contributing

[Report a bug](https://github.com/DemonSmp69420/Drift/issues/new?template=bug.yml) with your Drift version, Windows build, monitor layout and steps to reproduce the problem. For playback issues, include the file type and whether the problem also happens with Cinder Lake. Reports from physical multi-monitor setups are especially useful. Remove private paths, passwords, keys and Steam Guard codes before sharing logs.

## License and credits

Drift’s source and starter wallpapers are available under the [MIT license](LICENSE). Third-party programs retain their own licenses. See the [bundled notices](src-tauri/notices), [mpv source](https://github.com/mpv-player/mpv/tree/afd386480c), [mpv Windows builds](https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261210), [DepotDownloader 3.4.0](https://github.com/SteamRE/DepotDownloader/tree/DepotDownloader_3.4.0) and [RePKG 0.4.0-alpha](https://github.com/notscuffed/repkg/tree/v0.4.0-alpha).

Drift is an independent project. Workshop content belongs to its respective creators.
