# Orbit

A lightweight Rust game launcher for Windows 10 and 11 on x64. Orbit uses native Windows drawing and folder pickers. It has no background service, embedded browser, or separate installer.

[Download Orbit.exe](https://github.com/Glakork/game-launcher/releases/latest/download/Orbit.exe) · [Releases and checksums](https://github.com/Glakork/game-launcher/releases)

## First launch

1. Open `Orbit.exe` and choose **one folder**. You can select a Steam library, its `steamapps` or `common` folder, or a directory such as `D:\Games` containing a subfolder for each game. Orbit also picks up loose EXEs in the selected folder.
2. Choose an artwork source. Click **Open library**.
3. Use the gear to add more folders or switch artwork source and color theme. Removing a folder leaves the games and their play history in place. To replace your only folder, add the new one first.

Orbit detects Steam installations from their app manifests. For other games it looks for a likely executable up to five directory levels beneath each game folder. It skips common installers, crash reporters and support tools. Detection is heuristic. Check the game details before launching unfamiliar files and use **… → Choose executable** to correct the target. Only add folders you trust.

## Artwork and privacy

| Source | What it does |
| --- | --- |
| Steam library (default) | Reads local images and Steam's existing cache. Works offline. |
| Steam Store | Adds optional lookups using Steam IDs or game titles. Exact normalized title matches provide metadata only. Orbit never changes a game's launch command based on a search result. |
| Local files | Uses your images, descriptions and available executable icons without Steam artwork lookups. |

Place `cover.jpg`, `hero.jpg`, `icon.png` or `description.txt` inside a game folder. JPG, JPEG and PNG images are supported. For a loose EXE, use a matching file stem such as `Example.jpg` beside `Example.exe`. You can set a custom cover from the game’s **…** menu. Portrait covers look best at 2∶3.

Online mode contacts Steam's Store and artwork servers. Steam can change endpoints, restrict lookups or omit images for individual titles. Orbit falls back to local art or a generated tile when needed. It stores preferences and play history in `%LOCALAPPDATA%\OrbitLauncher\library.tsv` and downloaded files in the adjacent `art` folder. Back up that TSV before moving to another PC.

## Using the library

- **Grid** lifts a cover on hover. Click the play button to launch directly, or the cover to see details.
- **List** animates the selection between titles. The right panel shows a banner, playtime, last played and sessions, plus a description when available.
- Click a star to favorite a game. The star above the library filters favorites. The sort button cycles through name, last played and playtime.
- **Ctrl+K** focuses search. **F5** rescans. Arrow keys select a title, **Enter** launches the selection, and **Esc** backs out or clears search.
- Choose purple, red, green, blue, pink, maroon, white, black or true-black OLED in Settings.

### Playtime

Playtime starts with sessions launched through Orbit. Steam games use Steam's launch protocol and running status. A standalone game is tracked by its selected executable. If a bootstrapper exits as soon as the real game opens, choose the actual game executable instead. Orbit checks active sessions once a second, saves every 30 seconds, and records the final duration on exit. Minimize Orbit to keep tracking. Closing it ends tracking and leaves running games alone. Orbit does not import historical Steam hours.

## Build and test

Use stable Rust for `x86_64-pc-windows-msvc`, the Visual Studio C++ build tools, and the Windows SDK. The SDK resource compiler embeds the generated icon.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

The binary is `target\release\orbit-launcher.exe`. To render visual checks using any available local Steam cache, run `cargo test --bin orbit-launcher previews -- --ignored`. The previews stay under `target` and use sample play history. To test the native window and a temporary game in isolation, close Orbit and run `cargo test --release --test desktop -- --ignored --nocapture` on a Windows desktop.

## Releases

The Windows release workflow runs on pushes to `main` that change more than documentation or workflow files. It checks formatting, runs tests, builds the locked release, and publishes `Orbit.exe` with `SHA256SUMS.txt`. The first release for each Cargo version uses `vX.Y.Z`. Further builds of that version add the Actions run number. The workflow can also be started manually.
