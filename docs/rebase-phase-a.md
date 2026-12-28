# Dalil rebase — Phase A (Cajonera base, rebrand, build)

Date: 2026-12-28. Local only, not published. No Flatpak.

## Copy

- Copied `~/workspace/projects/cajonera` to `~/workspace/projects/dalil`
  (rsync, excluding `target/`).
- Excluded the two large trailer videos `Cajonera-004.mp4` and
  `Cajonera-004-es.mp4` (~15 MB each) and later removed their `.webp`
  posters — upstream branding, not Dalil material.
- Original `cajonera` and `Lunar` trees were not modified.
- `.git` history was kept (133 MB) but the `origin` remote pointing at
  upstream `javicordero/cajonera` was removed, so nothing can be pushed
  there by accident. Working tree excluding `target/`/`.git` is ~17 MB.

## Rebrand (Dalil identity)

- Packages/binary: `dalil`, `dalil-core`, `dalil-winshare`
  (crate directories renamed; all `dalil_core`/`dalil_winshare` paths,
  config/cache/state dirs `dalil/`, app_id `dalil`, window title
  "… — Dalil", `dalil.desktop`, packaging/installer/AppImage/deb/rpm/
  tarball/Arch names, locales, scripts, CI workflows). 139 text files
  changed by the rename pass, plus manual fixes.
- Icon: dark folder with gold crescent copied from Lunar `dalil.svg` to
  `assets/icons/dalil.svg` (+ symbolic); PNGs 16–512 regenerated from it;
  `packaging/windows/dalil.ico` regenerated.
- Attribution kept: `LICENSE` unchanged (MIT © 2026 Javi Cordero), README
  attribution section, vendored licenses untouched. The only remaining
  "Cajonera" mentions in code/packaging are attribution comments.
- Removed upstream identity leaks: pre-seeded `javicordero` starter
  bookmark (starter library is now empty, test updated), packaging
  project URL, AppImage zsync update info, deb maintainer, Windows
  publisher. The in-app updater and AppImage carry **no update feed**
  while unpublished.
- New English `README.md` and `AGENTS.md`; removed `README.es.md` and
  upstream header/icon images.
- Boundary: `docs/` (28 files mentioning Cajonera: upstream spec, design,
  shortcuts, release notes 0.1.0–0.6.5, feature animations) is kept as the
  merge reference and rewritten as features land — it is not presented as
  Dalil documentation. Internal module names inside crates were already
  generic (no Cajonera module names remained after the crate rename).

## Build and tests (VM, Rust 1.100.1 pinned toolchain)

- `cargo test --workspace -- --test-threads=2`: **all green** —
  dalil 413 passed, preview_worker 1, dalil-core 658, rune-updater 1
  (total 1073 passed, 8 ignored, 0 failed).
- With default test parallelism on this shared VM, two timing-sensitive
  upstream tests flake (`clicks_in_the_other_columns…` double-click
  window; `turns_finish_small_siblings…` folder-size budget); both pass
  alone and in the `--test-threads=2` run. Three window-title tests
  initially failed on an obfuscated `"Cajoner\u{61}"` expectation and
  were fixed to Dalil.
- `cargo build --release -p dalil`: success in 30m 48s (shared CPU),
  `target/release/dalil` is 82 MB.
- `cargo fmt --check` could not run: rustfmt is not installed for the
  pinned 1.100.1 toolchain in this VM.
- GUI run under Xvfb (1280×800, demo HOME, CPU renderer — no Vulkan
  adapter in the VM): window opens, sidebar/toolbar/folder icons and
  image thumbnails render with no missing-glyph boxes. Real screenshots:
  `docs/screenshots/dalil-cajonera-base.png` and
  `docs/screenshots/dalil-pictures-icons.png` (1100×720).
  `--list-scenes`/`--snap` need a `rune/tooling` build, so scene
  snapshots were not taken in this phase.

## Lunar features not in the Cajonera base (must be ported, none dropped)

Verified by code search in this tree (absent or only partial) against the
Lunar/Dalil inventory (`Lunar/docs/FEATURE_INVENTORY.md`):

- Arabic RTL + Arabic as app default (base: English/Spanish only).
- Starred view; Smart Folders (saved queries); Git badges + branch name.
- Folder colors (per-folder and global), 8 named themes, glass
  transparency slider, embedded wide file-type icon set, Media view,
  automatic view by content, per-folder saved view, persistent default
  view («عرض افتراضي»).
- Bulk rename UI (patterns/numbering/case/regex), Templates, Send To
  menu, type-ahead filter, Space quick preview incl. archive contents.
- Archive extract/compress UI, Convert To (image/audio/video/document),
  PDF tools (compress/merge/split/pages-to-images), video/image
  compression to target size.
- Custom actions (Thunar UCA compatible) with in-app editor.
- Embedded terminal (VTE), Connect to Server via GVfs
  (SMB/SFTP/FTP/WebDAV), Google Drive via each user's GNOME Online
  Accounts/GVfs, other cloud accounts, LAN HTTP folder sharing.
- Indexed search (Tracker) with fallback, file-picker portal for
  specific apps, `org.freedesktop.FileManager1` service, default
  file-manager registration flow.
- Disk usage analyzer (base has Free Up Space/duplicates, not the full
  analyzer), duplicate finder depth, `.deb` + APT repo + Snap packaging
  from Lunar, animated Arabic website with real screenshots.

Next phases port these onto this base; the Cajonera feature set
(Drawer, cascade, peek, stack, panes, Columns, Photos, category search,
web bookmarks, Free Up Space, undo/tags) stays.
