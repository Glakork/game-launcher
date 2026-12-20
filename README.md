# Orbit

A lightweight Rust game launcher for Windows 10 and 11 on x64. Orbit uses native Windows drawing and folder pickers. It has no background service, embedded browser, or separate installer.

[Download Orbit.exe](https://github.com/Glakork/game-launcher/releases/latest/download/Orbit.exe) · [Releases and checksums](https://github.com/Glakork/game-launcher/releases)

## First launch

1. Open `Orbit.exe` and choose **one folder**. You can select a Steam library, its `steamapps` or `common` folder, or a directory such as `D:\Games` containing a subfolder for each game. Orbit also picks up loose EXEs in the selected folder.
2. Choose an artwork source. Click **Open library**.
3. Use the gear to add more folders or switch artwork source and color theme. Removing a folder leaves the games and their play history in place. To replace your only folder, add the new one first.

Orbit detects Steam installations from their app manifests. For other games it looks for a likely executable up to five directory levels beneath each game folder. It skips common installers, crash reporters and support tools. Detection is heuristic. Check the game details before launching unfamiliar files and use **… → Choose executable** to correct the target. Only add folders you trust.

## Artwork and privacy

On first launch or after upgrading from 0.1, choose how to get artwork. Existing folders, custom covers and play history are preserved. No game account, store client or developer key is needed for artwork.

| Source | What it does |
| --- | --- |
| Automatic (default) | Looks up game titles through Lutris for portrait covers, icons and banners. Uses the public Steam Store catalog for large banners, descriptions and missing covers. |
| Lutris only | Looks up titles through Lutris and makes no Steam artwork requests. |
| Offline | Disables all artwork requests. Shows generated tiles and any custom artwork you choose. |

Orbit only reads local game images you select. To correct an online match for a game without custom images, right-click the game, choose **Match artwork by title** and enter its catalog title. Leave the field blank to use the detected title. Changing the match preserves the launch target.

Online lookups use a game title or Steam app ID. Orbit never sends launch paths, play history or account credentials. A title may come from the game folder name or executable filename. Matches must agree after punctuation and capitalization are normalized. Artwork availability varies by game and provider. Downloads are cached under `%LOCALAPPDATA%\OrbitLauncher\art\v2` for quick startup. Partially populated entries are retried after 24 hours. Back up `library.tsv` and the `custom` folder under `%LOCALAPPDATA%\OrbitLauncher` to keep preferences, play history and imported artwork.

### Custom artwork

Choose **Custom artwork** from the right-click menu in Grid or List, or from **…** on the game details page. Select a preview or **Choose image** to open the Windows file picker.

| Image | Where it appears | Suggested ratio |
| --- | --- | --- |
| Capsule | Grid cover | 2:3 portrait |
| Banner | Game details | 5:2 landscape |
| Icon | List row | 1:1 square |

Orbit accepts PNG, JPEG, BMP, GIF, TIFF and ICO files up to 36 megapixels. Orbit fits images to each artwork slot. GIFs display as still images. Each selection saves immediately as a private copy in the `custom` folder. You can move the original. Click **Replace** to choose another image, or click the reset arrow to return just that slot to automatic artwork or a fallback.

Choosing even one custom image pauses all online artwork searches and missing-art notices for that game, including after a rescan or restart. Other slots can still use previously cached art. Reset the last custom image to resume matching with your selected provider. Offline mode always keeps online searches disabled.

## Using the library

- **Grid** centers every row at the top of the library, including short rows and search results. Covers lift and tilt toward the pointer. Drag the slider above the grid to resize covers from 60% to 160%. Click the percentage to return to 100%. Click the play button to launch directly, or the cover to see details.
- **List** animates the selection between titles and opens game details in the right panel.
- **Game details** keep Play and the **…** menu together. Orbit uses your custom banner first, then a downloaded banner, then the capsule. Even a square or 4:3 image in the Banner slot gets the large backdrop treatment. Portrait capsules appear in full beside the title. Playtime, last played and sessions move below the artwork in smaller windows. **Open folder** takes you to the selected executable’s folder or the Steam installation directory.
- Click the current **sort order** in Grid or List and choose Name (A–Z), Last played, Playtime or Sessions. The menu marks your current selection.
- **Ctrl+K** focuses search. **F5** rescans. Arrow keys select a title and **Enter** launches it.
- Use the **mouse Back button**, **Alt+Left**, browser Back key or **Esc** to dismiss the topmost menu, exit Settings, or return to the grid with your search intact. Back again clears the search.
- **Right-click** a game or use **…** on its details page for Play, edits, artwork, the launch target and the game folder. **F10** opens the menu for the selected game. Use the arrow keys and **Enter** to choose an action.
- **Rename** or **F2** changes the display name used in search and sorting. The name on disk and online artwork lookup stay the same. Save a blank name to restore the detected name.
- **Hide from library** puts unwanted games or utilities in **Settings → Hidden games**. Restore them there with their play history and artwork intact.
- **Reset overrides** asks for confirmation, then restores the detected name, executable and automatic artwork. Play history is preserved.

### Settings

Orbit opens at up to 1860 × 1230 logical pixels, capped to the available desktop. Changes save automatically. **Appearance** has nine theme previews, a grid size slider and simpler placeholder covers. Turn on **Reduce motion** to skip hover tilt, selection slides, page transitions and menu fades. **Library** controls the layout, sorting, grid playtime, starting maximized, minimizing on launch and restoring Orbit when the last game exits. The other tabs manage game folders, artwork sources and hidden games.

### Playtime

Playtime starts with sessions launched through Orbit. Steam games use Steam's launch protocol and running status. A standalone game is tracked by its selected executable. If a bootstrapper exits as soon as the real game opens, choose the actual game executable instead. Orbit checks active sessions once a second, saves every 30 seconds, and records the final duration on exit. Minimize Orbit to keep tracking. Closing it ends tracking and leaves running games alone. Orbit does not import historical Steam hours.

To correct your totals, close the game and choose **Edit playtime** or **Edit sessions** from the game menu. Use `12:30` or `12.5` for twelve and a half hours, or `12:30:15` for second precision. Sessions are a whole-number count. Editing one total preserves the other and the last-played date. New launches add to the saved totals.

## Rendering

Orbit draws text with native Windows fonts, aligns it to physical pixels and displays the back buffer at a 1∶1 scale. Small labels use ClearType and larger headings use grayscale smoothing.

Opening a game from Grid brings its details up from below in 185 ms. Back lowers the page in 145 ms, revealing the grid where you left it. You can reverse the transition before it finishes. List selections and settings tabs use shorter movements, and menus fade in place.

Orbit schedules animation frames at the window’s monitor refresh rate (30–240 Hz). On older Windows builds it can fall back to a timed message wait. It only repaints moving covers during hover. Once motion stops, Orbit releases the transition buffers and stops requesting animation frames.

Grid and List draw the rows in view with a small margin for animation. The artwork cache keeps up to 48 MiB of decoded pixels and 384 entries, including missing images. Other memory, such as the window buffers and temporary image decoders, falls outside that budget. Minimizing Orbit clears the image cache.

Folder scans and online artwork run on separate workers. Each keeps only the latest pending request and exits when idle. Rescanning cancels outdated work between file and network operations. An HTTPS request already in progress can finish, but its result cannot update a newer library view.

## Build and test

Use stable Rust for `x86_64-pc-windows-msvc`, the Visual Studio C++ build tools, and the Windows SDK. The SDK resource compiler embeds the generated icon.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

The binary is `target\release\orbit-launcher.exe`. To render visual checks at 100%, 125% and 150% Windows scaling, run `cargo test --bin orbit-launcher previews -- --ignored`. To check live artwork access using public sample titles, run `cargo test --bin orbit-launcher live_artwork -- --ignored --nocapture`. The previews stay under `target` and use sample play history. To test the native window and a temporary game in isolation, close Orbit and run `cargo test --release --test desktop -- --ignored --nocapture` on a Windows desktop.

### Performance checks

Run the following test by itself on Windows so other tests do not affect the process counters.

```powershell
cargo test --release --locked --bin orbit-launcher -- backend_profile --ignored --nocapture --test-threads=1
```

The test creates a temporary library, measures median scan, save and artwork repaint times over seven warm runs, then checks image reuse and Windows resource counts across 120 navigation cycles and five 4K grid rebuilds. Compare timings on the same system and drive. The desktop test above separately reports idle CPU time and working set.

## Releases

The Windows release workflow runs on pushes to `main` that change more than documentation or workflow files. It checks formatting, runs tests, builds the locked release, and publishes `Orbit.exe` with `SHA256SUMS.txt`. The first release for each Cargo version uses `vX.Y.Z`. Further builds of that version add the Actions run number. The workflow can also be started manually.
