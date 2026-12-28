# Dalil rebase phase B2 — medium group

Status: implemented locally, not published. No Flatpak, no hosted backend,
no shared accounts, no cost. Core logic lives in
`crates/dalil-core/src/medium.rs` (UI-free, unit-tested); the shell wiring
lives in `crates/dalil/src/views/shell/dalil_medium.rs`.

## Space decision

Lunar used Space for quick preview; Cajonera used Space to toggle the
selection. Decision: **Space = quick preview** (Lunar behavior, the
feature being ported) and **Ctrl+Space = toggle selection** (the old
Cajonera behavior, moved). Documented in `docs/shortcuts.md` and locked by
the `ctrl_space_toggles_and_ctrl_a_selects_all_then_none` selection test.

## Item-by-item state

### 1. Space preview — done
Overlay preview for image, text, Markdown (rendered to readable lines),
code, PDF (first page via the existing thumbnail renderer + page count),
archive contents **without extracting**, folder contents, video/audio
(thumbnail + `ffprobe` metadata when available). Arrow keys / buttons step
through siblings; Escape or Space closes. Text reads are capped at 64 KiB
and binary content is refused.

### 2. Archive extract/compress from the UI — done
Context menu: Extract Here, Extract Each to Folder, Compress ZIP,
Compress TAR.GZ. ZIP and TAR.GZ are native (no external tool); tar.xz /
tar.bz2 / tar.zst use the system `tar`; 7z and RAR extraction use system
`7z` / `unrar` when present and report `tool-missing:<tool>` otherwise.
Extraction is traversal-guarded (`safe_join` + canonical containment).

### 3. Bulk Rename — done
Overlay with find/replace, real regex (`$1` groups), prefix/suffix, case
(keep/lower/upper/title), scope (name/whole/extension), numbering
(start/step/pad/position). Live preview of the first 12, collision and
invalid-name detection before applying, two-phase rename with rollback.

### 4. Custom Actions + Send To + Templates — done
Built-in editor overlay (name, command, extensions, files/folders),
persisted in `[custom-actions]` config, Thunar `uca.xml` import subset,
placeholders `%f %F %d %n %N %%` with POSIX shell escaping. Send To:
Desktop/Downloads/Documents/Home copy, desktop link, email via
`xdg-email`, Bluetooth via `blueman-sendto` (each only when the tool
exists). Templates from the XDG Templates folder in the background menu
(up to 12).

### 5. Git badges + branch — done
Branch chip in the command bar (read from `.git/HEAD`, worktree-aware);
per-file badges M/A/D/U/R from one `git status --porcelain` run per folder
(not per file), parent folders marked M. Refreshes on folder change and
every 5 s, without forcing frames when nothing changed.

### 6. Convert To + PDF tools + target-size media compression — done
Convert targets by type (image/video/audio/PDF/Markdown/office/ebook).
External system tools only, nothing heavy bundled: `ffmpeg`,
ImageMagick `magick`/`convert`, Ghostscript `gs`, `pdftotext`, `pandoc`,
`libreoffice`, `ebook-convert`. A missing tool produces a toast naming the
tool. PDF merge/split/compress via Ghostscript. Video to target size:
bitrate from duration with 128 kbps audio reserve and a corrective second
pass. Image to target size: JPEG quality binary search, then downscale.

### 7. LAN HTTP share — done
Read-only HTTP server on the local network (ports 8765–8775, then
ephemeral), directory listing + file download, GET/HEAD only (405
otherwise), traversal and symlink-escape guarded. **No authentication**:
anyone on the LAN with the link can browse and download; the UI warns
about this before/while sharing. Verified with real HTTP requests in the
core test (listing 200, download, nested file, traversal 403, POST 405).

### 8. Tracker indexed search with fallback — done, fallback verified
When `tracker3`/`tracker`/`localsearch` exists, search also queries
Tracker via SPARQL and merges hits (deduped, contained in the search
root). When it does not, the existing recursive name search is the
fallback and the status line says so. Tracker was **not installed in the
build VM**, so the live Tracker path is covered by SPARQL/parser unit
tests only, not a live query.

### 9. Lunar extras — done
- Command Palette `Ctrl+Shift+P` with fuzzy ranking.
- GTK bookmarks shared via `~/.config/gtk-3.0/bookmarks` (read/write,
  shown in Places, add/remove from the context menu).
- XDG places section (Home/Desktop/Documents/Downloads/Music/Pictures/
  Videos, honoring `user-dirs.dirs`) with count badges (fresh Downloads,
  Trash, Recent).
- Type-ahead filtering: typing in the file view starts filtering.
- Media view: recursive image/video/audio scan of the current folder
  (home when empty), newest first.
- Drawer persisted on disk (`[drawer] paths` in config, restored on
  startup, missing paths skipped).
- Recent Files (GTK `recently-used.xbel`) together with Recent Folders.

## Locales

66 new `medium.*` keys in en/ar/es (936 keys per catalog). Arabic is
translated; the new Spanish keys currently fall back to English text.

## Limits, honestly

- Markdown preview is a readable-lines conversion, not a full renderer.
- PDF preview shows the first page + page count; split/merge/compress
  need Ghostscript.
- RAR compression is not supported (extraction only, via `unrar`).
- 7z/RAR/pandoc/Tracker paths depend on system tools that were absent in
  the build VM; their missing-tool behavior is tested, the live path is
  not.
- LAN share has no password by design; it is read-only and LAN-only.
- Type-ahead moves focus to the search field; it is not an independent
  in-view buffer.
- The command palette covers the medium group plus common shell commands,
  not every menu command in the app.
- Not tested: real Wayland session, Windows, Snap packaging, live
  Tracker, live 7z/unrar/pandoc.

## Screenshots

No missing glyphs in any capture:

- `docs/screenshots/dalil-b2-git-places.png` — real Xvfb capture of the
  release build, Arabic RTL: Git branch chip (`main`) + M/U badges.
- `docs/screenshots/dalil-b2-medium-preview.png` — Space preview of an
  archive's contents without extracting (headless scene snap).
- `docs/screenshots/dalil-b2-medium-palette.png` — Command Palette.
- `docs/screenshots/dalil-b2-medium-bulk.png` — Bulk Rename with live
  preview and numbering.
- `docs/screenshots/dalil-b2-medium-share.png` — LAN share dialog with
  the direct link and the no-password warning.

The Arabic Command Palette was also verified live under Xvfb before the
VM lost `libxkbcommon-x11` mid-phase; the Places section order fix
(sections sinking below Devices) is covered by a unit test, and its live
re-capture is still owed on a machine with a working X11/Wayland session.

## Verification numbers

- `cargo test --workspace --offline`: **1096 passed, 0 failed,
  8 ignored** (418 UI + 676 core + 2 others), up from 1083 after B1
  (+11 core medium tests, +2 UI tests).
- Release build: `cargo build --release -p dalil` succeeded.
- `cargo fmt --check` / clippy could not run: rustfmt and clippy are not
  installed for the pinned 1.100.1 toolchain in this VM.
