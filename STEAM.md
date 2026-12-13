# Search Steam Workshop

For a selection of creator-hosted Workshop projects, choose **Workshop → Direct installs**. See [download options](WORKSHOP.md).

Open **Workshop** to browse public wallpapers with no Steam key or sign-in. Enter a title or keyword and press **Search**. Choose a source or keep all three. Popular covers seven days. Recent and Most subscribed are also available. Results are interleaved by source.

Drift reads Steam Community’s public page data. Steam can change the page format, filter items or limit requests. If search fails, retry later or use **Install by link**. [Download access](WORKSHOP.md) is separate from search.

## Optional Web API search

Saving a key switches search to the Web API. Forget the key and save to return to public search.

1. Open **Settings → Steam**.
2. Choose **Open Steam**. Your default browser opens [Steam’s official API key page](https://steamcommunity.com/dev/apikey). Check the address before signing in.
3. Sign in to your own Steam account. If the page already shows a key, copy the key itself. If Steam offers registration, follow its form, supply the requested information for your application and review the [Steam Web API terms](https://steamcommunity.com/dev/apiterms). Complete any verification Steam requests. If registration is unavailable, you can still use public search.
4. Paste only the 32-character key into **Steam Web API key** in Drift. Leave out the word “Key”, any domain name, and surrounding punctuation.
5. Choose **Test key**. A successful test means Steam accepted a real Workshop request. Choose **Remember key for this Windows account** if you want automatic setup on subsequent launches.
6. Choose **Save settings**, then return to **Workshop** and search. If you started from Workshop, Drift refreshes it automatically.

Drift never ships a shared key. With **Remember key** off, the key lasts until you quit Drift, including time spent in the tray. With it on, Drift stores a Windows DPAPI-encrypted copy in `%LOCALAPPDATA%\org.driftwall.desktop\steam.dpapi`. Do not share keys, credential files, or screenshots of Steam’s key page. Encryption does not protect against software already running with your Windows account’s privileges.

## Change or remove a key

To replace a key, paste a new one, test and save. **Forget key → Save settings** removes the local copy. Unchecking **Remember key** and saving keeps the key for the current session only. Removing the local copy does not revoke it at Steam. If the key was exposed, revoke it through Steam’s own key page.

## Troubleshooting

- **Key rejected** — check that you copied the Web API key for your account. Passwords, Steam Guard codes and Workshop IDs cannot be used here.
- **Network error or rate limit** — wait and retry. Check whether the official Steam page loads in your browser.
- **Search works but a download fails** — choose **Options** for an assisted download or local import in Wallpaper Engine listings. For Wallpaper Alive and ScreenPlay, use **Settings → Downloads → Free Steam login** after anonymous access fails. See [provider details](WORKSHOP.md).
- **Can’t find Drift after closing the window** — expand the notification area using the hidden icons arrow, or open Drift again. The same process reopens the library. To stop everything, right-click the tray icon and choose **Quit**.
