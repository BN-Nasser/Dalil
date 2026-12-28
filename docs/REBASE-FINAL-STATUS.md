# Dalil rebase — final status (phase C + closing pass, 2026-12-28)

Local only, **not published anywhere**, by the maintainer's decision —
even though the MIT license would allow it. No Flatpak/Flathub. No cost,
no hosted backend, no shared accounts. Base: Cajonera by Javi Cordero,
MIT (`LICENSE` + README attribution kept).

Evidence: `docs/rebase-phase-a.md`, `rebase-phase-b1.md`,
`rebase-phase-b2.md`, `rebase-phase-b3.md`, this phase C, and the gap
analysis (`~/workspace/projects/dalil-gap-analysis.md`).

## The recount: 315 items

Universe: 297 inventory items + 18 extras found in Lunar's code = **315**.
Baseline on the untouched Cajonera base was 218 covered / 44 partial /
50 missing / 3 limit.

Method: every item not fully done after phases B1+B2+B3+C and the
closing pass below is enumerated by name; the rest is done. The inventory counts some features more
than once (Lunar + Cajonera + agreed lists), while residuals below are
counted once per named theme — so the done share is an upper bound, and
the residual list is the part to trust item by item.

| State | Count | Share |
|---|---|---|
| ✅ Done | **289** | 91.7 % |
| 🟡 Partial (implemented, named gap or live path unverified) | **22** | 7.0 % |
| ❌ Missing | **0** | 0 % |
| ⛔ Limit / decision | **4** | 1.3 % |
| **Total** | **315** | 100 % |

Functional coverage (done + partial): **311 / 315 (98.7 %)**.

### ❌ Missing (0)

Both formerly missing actions were implemented in the closing pass
(2026-12-28, see below): Create Symbolic Link and copy/move to the
other pane (`Shift+F5`/`Shift+F6`).

### 🟡 Partial (22)

Platform/live-verification gaps (code done, real environment owed):

1. Connect to Server — live SMB/SFTP/FTP/WebDAV mount untested (no GVfs
   backends/server in the VM). B3 §1.
2. Google Drive via GOA — needs a real user's account to verify. B3 §2.
3. Portal FileChooser — private-bus tested; real xdg-desktop-portal +
   Brave/Chrome/Code session and GTK forwarding untested; portal
   `Close` does not kill the picker subprocess. B3 §3.
4. Hyprland cloud windows — unit-tested, no Hyprland in the VM. B3 §5.
5. Tracker indexed search — fallback verified; live Tracker query
   untested (not installed in the VM). B2 §8.
6. Windows — `cargo check --workspace --target x86_64-pc-windows-gnu`
   passes (phase C, after fixing a cfg bug: picker request/answer types
   moved to cross-platform `dalil_core::hard`); a real Windows build,
   installer run and GUI session are still owed on Windows hardware.
7. RTL — shell, marquee, cascade, Photos wall, Throw mirror and are
   unit-tested; columns-view progression, the drawer, and a real
   Wayland Arabic visual pass are not fully proven. B3 §7.

Implemented with a named functional gap:

8. Embedded terminal — pipe-backed line console (`F12`), no PTY/TUI/
   colors/job control; `F4` external terminal is the full form. B3 §4.
9. Glass — transparency slider done and separate from opacity; real
   backdrop blur is a compositor decision, not the app's. B1 §5.
10. Folder colors — all/per-folder done; sidebar pinned rows keep
    section colors, system theme folder icons are not recolored. B1 §4.
11. i18n — Arabic complete (999 keys, default, RTL) but long-tail
    strings deserve a human review pass; Spanish B2+B3 keys (121)
    currently fall back to English. B1 §9, B2/B3 locales.
12. Convert/PDF/media — system tools only (nothing bundled); RAR
    compression unsupported (extract only); Markdown preview is
    readable-lines, PDF preview is first page + count. B2 §1/§6.
13. Command palette covers the medium group + common commands, not
    every menu command; type-ahead moves focus to the search field
    instead of an independent in-view buffer. B2 §9.
14. Keymap override (C67) — `[keymap] override` is parsed, the resolver
    is still not wired into key handling.
15. C87 later list — reopen-closed-tab (`Ctrl+Shift+T`) is implemented
    (closing pass: layout/folders/focus restored at the old index, last
    10 tabs, tab menu + palette entries); Vim preset, fullscreen and the
    in-app keymap editor remain later.
16. Shortcut semantics — `Ctrl+D` is Duplicate (Cajonera), not Lunar's
    pin; `Alt+D`/`Alt+P` Lunar bindings absent. Documented in
    `docs/shortcuts.md`.
17. E05 icon font — 301 original SVG drawings embedded; Lunar's
    "Dalil Icons" Nerd Font subset/materialization was not ported.
18. E12 — journal/recovery exist; clean signal exit (SIGTERM/INT/HUP
    cancelling jobs) and convert work-folder sweep unverified.
19. E18 — video preview metadata via `ffprobe` done; tumbler D-Bus
    thumbnails not done.

Distribution (deferred by the no-publish decision, not by code):

20. Snap — `snap/snapcraft.yaml` ready, classic confinement; not built
    (no snapcraft/LXD in the VM) and classic needs Snap Store review.
21. APT repository — `.deb` built and verified locally; a hosted APT
    repo is publishing, deferred.
22. Auto-update — updater present, carries **no update feed** while
    unpublished (deliberately no upstream feed either).

### ⛔ Limit / decision (4)

- No Flatpak/Flathub, by decision.
- C105 Workspaces (parked upstream branch) — only if the maintainer
  asks for it.
- N12 starter promotional bookmark — deliberately not ported.
- The baseline's third limit item stands as recorded in the gap
  analysis (decision-bound, not code-bound).

## Closing pass (2026-12-28, after phase C)

Implemented and tested in the VM, closing both missing items and three
partials (E11, search category filter, interactive status bar), and
narrowing C87:

- **Create Symbolic Link** — context menu, command bar `•••` menu and
  command palette; one relative `name (link).ext` link beside each
  selected file/folder (multi-selection included), numbered on
  collision, never overwriting. Runs as a core operation
  (`OpKind::CreateSymlink`), so it is journaled, progress-reported,
  error-aggregated and undoable. Windows uses `symlink_file` /
  `symlink_dir` by target kind (Developer Mode or the create-symlink
  privilege is required there; refusal surfaces as a per-item error).
  Locales: ar/en/es (`ops.create_symlink`, `undo.step.symlink.*`).
- **Copy/move to the other pane** — `Shift+F5`/`Shift+F6`, context menu
  (shown when a second pane is visible), command bar (disabled with one
  pane) and palette. Target is the next visible pane's folder (the
  other pane in a dual layout); conflicts use the same dialog as paste.
  With a single pane the shortcuts explain that a second pane is needed
  (F3) instead of doing nothing. Plain `F5` stays Reload, plain `F6`
  stays unbound. `docs/shortcuts.md` updated.
- **E11 completed** — Open in New Tabs for multi-selected folders
  (background tabs, user stays put) joins open-in-new-tab,
  open-containing-folder and the other-pane transfer.
- **Search category filter** — All + per-category chips with counts
  above the grouped results; filtering keeps score ranking and moves
  the keyboard cursor to the first visible hit.
- **Interactive status bar** — clipboard chip pastes, trash badge opens
  the Trash, zoom percent resets icon size (task center and operation
  cancel were already interactive).
- **Reopen closed tab** (`Ctrl+Shift+T`, tab menu, palette) — see
  partial item 15 for what of C87 remains.
- Screenshots: `docs/screenshots/dalil-other-pane-menu.png` and
  `dalil-symlink-result.png` (headless scene snaps, new `other-pane-menu`
  and `symlink-result` scenes) and `dalil-gui-xvfb.png` (real GUI under
  Xvfb, Arabic RTL, symlink badge visible). 17 captures total now.
- The `dist/` packages were rebuilt from this closing-pass code on
  2026-12-28 (see Phase C deliverables below for sizes/verification).

## Phase C deliverables

- Local packages in `dist/`, rebuilt 2026-12-28 from the closing-pass
  code with `packaging/linux/build-{deb,appimage,tarball}.sh`, all
  extracted and run (`dalil --version` → `dalil 0.6.5`); AppImage GUI
  opened under Xvfb (Arabic RTL, symlink badge visible; screenshot
  `docs/screenshots/dalil-phase-c-appimage.png` refreshed from this
  build) and passed `packaging/linux/check-appimage.sh`:
  - `dalil_0.6.5-1_amd64.deb` — 28,722,552 bytes (27.4 MiB)
  - `Dalil-0.6.5-x86_64.AppImage` — 35,863,032 bytes (34.2 MiB)
    (linuxdeploy + appimagetool, bundled `libxkbcommon-x11` fallback,
    no update feed)
  - `Dalil-0.6.5-x86_64.tar.gz` — 37,862,543 bytes (36.1 MiB)
  - `SHA256SUMS` for all three, plus per-file `.sha256` files,
    regenerated and verified with `sha256sum -c`.
- Snap: `snap/snapcraft.yaml` (classic) — definition only, not built.
- Windows: cross-check passes for the whole workspace
  (`x86_64-pc-windows-gnu`); one real cfg bug found and fixed.
  No Windows binary was built or run.
- Performance: `docs/PERFORMANCE.md` — window mapped p50 34 ms,
  71.7 MiB RSS idle, 78.2 MiB with 10k files, 0.00 % idle CPU
  (VM, Xvfb, CPU renderer; not the target machine).
- README: premium English, real screenshots, Cajonera MIT attribution.
- Website: `website/index.html` — Arabic RTL, animated (SVG flow
  diagram, counters, scroll-reveal stagger, spotlight hover, screenshot
  tilt, smooth anchors, reduced-motion, mobile), download links to the
  local `dist/` packages. Local only, not hosted.
- Screenshots: 14 real captures in `docs/screenshots/` at phase C
  (17 after the closing pass), including two phase C release-build GUI
  captures under Xvfb (`dalil-phase-c-main.png`,
  `dalil-phase-c-appimage.png`).

## Verification

- `cargo test --workspace --offline --no-fail-fast` (closing pass final
  run): **1,127 passed, 0 failed, 8 ignored**
  (429 UI + 696 core + 1 preview_worker + 1 rune-updater). 12 tests are
  new: symlink creation on disk (file/folder/multi/numbering/link-to-link/
  missing source/journal+undo), other-pane copy+move through the real
  core, menu visibility/explanation with one pane, symlink menu command,
  reopen-closed-tab, open-in-new-tabs, category filter chips + logic.
  One unrelated timing test (`folder_sizes` parallel turns) flaked once
  under full-suite load and passed on rerun and in isolation (3/3).
- `cargo check --workspace --target x86_64-pc-windows-gnu`: passes
  (4 dead-code warnings on Windows for Linux-service fields), including
  the new symlink code paths.
- Packages rebuilt after the closing pass and verified by extraction +
  execution (`dalil --version` → `dalil 0.6.5` from the .deb, tarball
  and AppImage/AppRun), `sha256sum -c` on `SHA256SUMS` and every
  `.sha256`, `check-appimage.sh` (metadata, no update feed), and an
  AppImage GUI launch under Xvfb with screenshot.

## What remains, in one line each

No missing actions remain. What is left: live-environment verification
(GVfs/Drive/portal/Hyprland/Tracker/Wayland/Windows — each needs the
real service, account, compositor or hardware named in the partial
list); the named functional gaps (keymap resolver wiring, Vim preset,
fullscreen, keymap editor, PTY terminal, tumbler thumbnails, signal-exit
proof); Snap build + store review and APT hosting whenever publishing
is decided; Arabic long-tail + Spanish translation pass. (The dist
packages were rebuilt with the closing-pass code on 2026-12-28.)
