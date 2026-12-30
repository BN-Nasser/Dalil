<h1 align="center">Dalil</h1>

<p align="center">
  <img src="assets/icons/png/dalil-256.png" alt="Dalil — dark folder with a gold crescent" width="112">
</p>

<p align="center"><strong>Every folder, guided.</strong></p>

<p align="center">
  A native file manager for Linux and Windows, built with Rust and Rune.<br>
  English by default, with full Arabic RTL and Spanish included.
</p>

<p align="center">
  <img src="docs/screenshots/dalil-phase-c-main.png" alt="Dalil main window in Arabic RTL" width="880">
</p>

> **Status: local development only — not published.** Dalil merges two file
> managers into one: the **Cajonera** codebase (this repository's base) and
> the full feature set of **Lunar/Dalil** — Arabic RTL, folder colors,
> glass, 32 named themes, starred, Connect to Server, Google Drive through
> each user's own GNOME Online Accounts/GVfs, indexed search, Space
> preview, and more. The merge is complete and verified locally
> (1,115 tests passing, local `.deb` / AppImage / tarball packages built
> and run); nothing is released until the maintainer decides. See
> [`docs/REBASE-FINAL-STATUS.md`](docs/REBASE-FINAL-STATUS.md) for the
> honest final count, including every remaining limit.

## Attribution and license

Dalil is based on **Cajonera** by **Javi Cordero**
(<https://github.com/javicordero/cajonera>), used under the MIT License.
The original copyright notice is preserved in [`LICENSE`](LICENSE):

> MIT License — Copyright (c) 2026 Javi Cordero

Vendored components under `vendor/` keep their own licenses and copyright
notices. The Dalil name, icon (dark folder with a gold crescent), Arabic
localization, and the features ported from Lunar/Dalil are this project's
own, under the same MIT license. All 301 embedded file-type icons are
original Dalil artwork (see `assets/file-types/README.md`). The embedded
folder artwork (`assets/folder/folder.svg`) is the real folder icon from
the GNOME **Adwaita icon theme**, used under CC BY-SA 3.0 and recolored
at runtime; see [`assets/folder/NOTICE.md`](assets/folder/NOTICE.md).

## What Dalil does

**Gather, then act.** The *Drawer* collects files from several folders so
you can copy or move them all to one place. Hold a file over a folder and
its subfolders *cascade* open — drop wherever you want in one gesture.
Folders *peek* at their contents on hover, and multi-selections drag as a
stack.

**Panes, tabs, views.** One, two, three or four panes with saved layouts
and drag between them. Details, List, Icons, Columns and Photos views
(uncropped, with a timeline), group by kind, folder sizes, tabs, preview —
and a persistent **pinned default view**: right-click any view
icon to pin it for every folder and tab, on disk, across restarts.
Automatic view picks by content when you unpin.

**English by default, Arabic fully mirrored.** The app starts in English;
Arabic is one setting away with a complete RTL layout — sidebar, marquee
selection, cascade panels, Photos wall and even the Throw-to-Trash game
mirror correctly; file names and paths stay readable LTR islands. Spanish
is included too, and your language choice is saved.

**Make it yours.** 32 named themes plus System — every Lunar theme
(Mocha, Dalil Gold, Latte, Dracula, Nord, Tokyo Night, Rosé Pine, Gruvbox),
every Cajonera theme (Dark, Dark Gray, Light), Ubuntu's Yaru Dark and
Yaru Light, and a premium library (Catppuccin Frappé/Macchiato, Rosé Pine
Moon/Dawn, Solarized Dark/Light, One Dark, Ayu Mirage/Light, Material
Ocean, Everforest, Kanagawa, Nightfox, Monokai, Night Owl, GitHub
Dark/Light, Synthwave '84, Cobalt2) — choosing one recolors every
surface. A folder-icon library with 12 embedded styles (Classic, Outline,
Rounded, Minimal, Crescent, Star, Heart, Code, Music, Photo, Lock, Gem)
for all folders or per folder, folder colors, an optional Dalil crescent
badge on folder icons (the app icon always keeps it), a
**glass transparency** slider separate from window opacity, and 301
embedded file-type icons that never render as missing-glyph boxes.

**Find anything.** Search by category with thumbnails and keyboard
navigation; Tracker indexed search when available, with an honest
fallback; text tags and color tags; Smart Folders and Saved Searches with
a query language (`ext:pdf size:>10mb newer:7d tag:work starred:true`);
Starred files and folders; Recent files and folders; GTK bookmarks shared
with Nautilus; web bookmarks in collections next to your folders;
`Ctrl+Shift+P` command palette; type-ahead filtering.

**Work on files, in place.** Space quick preview (image, text, Markdown,
code, PDF first page, archive contents without extracting, video/audio
metadata). Extract/compress archives, bulk rename with regex and live
preview, custom actions (Thunar UCA import), Send To, templates, Convert
To and PDF tools via system tools (nothing heavy bundled), Git branch and
per-file status badges, a disk analyzer, Free Up Space with duplicate
finding, and safe operations everywhere: conflicts, progress,
cancellation, undo history, a restorable Trash.

**Connect, with your own account.** Connect to Server (SMB/SFTP/FTP/
WebDAV via GVfs) and Google Drive through each user's own GNOME Online
Accounts — **no Dalil backend, no API keys, no shared accounts, no
cost**. Passwords are never stored by Dalil. LAN HTTP share (read-only,
with a clear no-password warning), KDE Connect, Hyprland cloud-window
bringing, an embedded line console (`F12`) plus full external terminal
(`F4`).

**A real desktop citizen.** `org.freedesktop.FileManager1` service,
default-file-manager registration with restore, a FileChooser portal
backend that routes chosen apps (Brave/Chrome/Code/…) to the Dalil picker
and forwards the rest to GTK, and a CLI (`dalil --settings`,
`--pick-folder`, `--effective-view`, …).

<p align="center">
  <img src="docs/screenshots/dalil-b1-arabic-rtl.png" alt="Arabic RTL with folder colors and starred items" width="430">
  <img src="docs/screenshots/dalil-b2-medium-palette.png" alt="Command palette" width="430">
</p>
<p align="center">
  <img src="docs/screenshots/dalil-b3-connect.png" alt="Connect to Server and Google Drive" width="430">
  <img src="docs/screenshots/dalil-b2-git-places.png" alt="Git branch chip and status badges in Arabic RTL" width="430">
</p>

## Performance

Measured in the build VM (Xvfb, CPU renderer, warm cache — see
[`docs/PERFORMANCE.md`](docs/PERFORMANCE.md) for method and limits):
window mapped in **34 ms** (p50), **71.7 MiB** RSS idle, 78.2 MiB with a
10,000-file folder open, 0.00 % idle CPU.

## Build and test

Requires Rust (see `rust-toolchain.toml`), `libxkbcommon`, Wayland
libraries and a working Vulkan driver on Linux.

```sh
cargo test --workspace
cargo build --release -p dalil
./target/release/dalil
```

Packages: `dalil` (app + binary), `dalil-core` (services, no UI),
`dalil-winshare` (Windows shell bridges).

## Packaging

Local packages are built into `dist/` (not published):

- `.deb` — `packaging/linux/build-deb.sh`
- AppImage — `packaging/linux/build-appimage.sh` (linuxdeploy +
  appimagetool; bundles an `libxkbcommon-x11` fallback; **no update
  feed** while Dalil is unpublished)
- tarball — `packaging/linux/build-tarball.sh`
- Snap — `snap/snapcraft.yaml`, classic confinement (definition ready;
  not built or published — classic needs Snap Store review)
- Windows — Inno Setup definition in `packaging/dalil.iss`; the workspace
  cross-checks for `x86_64-pc-windows-gnu`, a real Windows run is still
  owed on Windows hardware

There is **no Flatpak/Flathub build, by decision**.

## Rules

- No cost, no hosted backend, no shared accounts: cloud access goes
  through each user's own account (GNOME Online Accounts/GVfs).
- Everything on GitHub and the website is English; Arabic belongs in the
  app, where it is one setting away (English is the default).
- Nothing here updates from, or publishes to, the upstream Cajonera
  project. Upstream screenshots are never presented as Dalil; every
  screenshot above is a real Dalil capture.

## License

MIT — see [`LICENSE`](LICENSE). Copyright (c) 2026 Javi Cordero (Cajonera
upstream); Dalil modifications under the same license.
