# Orbit

A lightweight Rust game launcher for Windows 10 and 11 on x64. Orbit uses native Windows drawing and folder pickers. It has no background service, embedded browser, or separate installer.

[Download Orbit.exe](https://github.com/Glakork/game-launcher/releases/latest/download/Orbit.exe) · [Releases and checksums](https://github.com/Glakork/game-launcher/releases)

## First launch

1. Open `Orbit.exe` and choose **one folder**. You can select a Steam library, its `steamapps` or `common` folder, or a directory such as `D:\Games` containing a subfolder for each game. Orbit also picks up loose EXEs in the selected folder.
2. Choose an artwork source. Click **Open library**.
3. Use the gear to add more folders or switch artwork source and color theme. Removing a folder leaves the games and their play history in place. To replace your only folder, add the new one first.

Orbit detects Steam installations from their app manifests. For other games it looks for a likely executable up to five directory levels beneath each game folder. It skips common installers, crash reporters and support tools. Detection is heuristic. Check the game details before launching unfamiliar files and use **… → Choose executable** to correct the target. Only add folders you trust.

## Artwork and privacy

On first launch or after upgrading from 0.1, choose how to get artwork. Existing folders, favorites, custom covers, and play history are preserved. No game account, store client or developer key is needed for artwork.

| Source | What it does |
| --- | --- |
| Automatic (default) | Looks up game titles through Lutris for portrait covers, icons and banners. Uses the public Steam Store catalog for large banners, descriptions and missing covers. |
| Lutris only | Looks up titles through Lutris and makes no Steam artwork requests. |
| Offline | Disables all artwork requests. Shows generated tiles or covers you choose. |

Orbit no longer scans local images, executable icons or Steam's library cache. To choose an image yourself, use **… → Choose cover**. Portrait JPG and PNG covers work best at 2∶3. To correct a failed match, use **… → Match artwork by title** and enter the game's catalog title. This replaces any custom cover without changing the launch target. Leave the field blank to restore automatic matching.

Online lookups use a game title or Steam app ID. Orbit never sends launch paths, play history or account credentials. A title may come from the game folder name or executable filename. Matches must agree after punctuation and capitalization are normalized. Artwork availability varies by game and provider. Downloads are cached under `%LOCALAPPDATA%\OrbitLauncher\art\v2` for quick startup. Partially populated entries are retried after 24 hours. Back up `%LOCALAPPDATA%\OrbitLauncher\library.tsv` to preserve preferences and history.

## Using the library

- **Grid** lifts a cover on hover. Click the play button to launch directly, or the cover to see details.
- **List** animates the selection between titles. The right panel shows a banner, playtime, last played and sessions, plus a description when available.
- Click a star to favorite a game. The star above the library filters favorites. The sort button cycles through name, last played and playtime.
- **Ctrl+K** focuses search. **F5** rescans. Arrow keys select a title, **Enter** launches the selection, and **Esc** backs out or clears search.
- Choose purple, red, green, blue, pink, maroon, white, black or true-black OLED in Settings.

### Playtime

Playtime starts with sessions launched through Orbit. Steam games use Steam's launch protocol and running status. A standalone game is tracked by its selected executable. If a bootstrapper exits as soon as the real game opens, choose the actual game executable instead. Orbit checks active sessions once a second, saves every 30 seconds, and records the final duration on exit. Minimize Orbit to keep tracking. Closing it ends tracking and leaves running games alone. Orbit does not import historical Steam hours.

## Rendering

Orbit draws text with native Windows fonts, aligns it to physical pixels and displays the back buffer at a 1∶1 scale. Small labels use ClearType and larger headings use grayscale smoothing.

## Build and test

Use stable Rust for `x86_64-pc-windows-msvc`, the Visual Studio C++ build tools, and the Windows SDK. The SDK resource compiler embeds the generated icon.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

The binary is `target\release\orbit-launcher.exe`. To render visual checks at 100%, 125% and 150% Windows scaling, run `cargo test --bin orbit-launcher previews -- --ignored`. To check live artwork access using public sample titles, run `cargo test --bin orbit-launcher live_artwork -- --ignored --nocapture`. The previews stay under `target` and use sample play history. To test the native window and a temporary game in isolation, close Orbit and run `cargo test --release --test desktop -- --ignored --nocapture` on a Windows desktop.

## Releases

The Windows release workflow runs on pushes to `main` that change more than documentation or workflow files. It checks formatting, runs tests, builds the locked release, and publishes `Orbit.exe` with `SHA256SUMS.txt`. The first release for each Cargo version uses `vX.Y.Z`. Further builds of that version add the Actions run number. The workflow can also be started manually.
