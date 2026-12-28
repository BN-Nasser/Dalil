# Dalil rebase — Phase B1 (easy group on the Cajonera base)

Date: 2026-12-28. Local only, not published. No Flatpak/Flathub, no cost,
no hosted backend, no shared accounts. Base: Cajonera by Javi Cordero,
MIT (`LICENSE` + README attribution kept).

All nine easy-group items are implemented in `~/workspace/projects/dalil`:

## 1. «عرض افتراضي» (persistent default view) — done
- Right-click any view icon in the toolbar pins that view as the default
  for **every folder and every tab**, clears per-folder choices, applies
  immediately to all panes, and persists to `config.toml`
  (`views.default_mode` + `views.pinned_default`) so it survives restart
  and power-off.
- Manual view switch remembers the choice per folder
  (`views.per_folder`), persisted on disk.
- Overflow menu: **Automatic view** (unpin; choose by content — mostly
  pictures → Photos, mostly videos → Icons, else Details) and
  **Clear view customizations**. Settings → Files exposes both toggles.
- Resolution priority (unit-tested in `dalil-core::easy::resolve_view`):
  pinned default > per-folder > automatic > configured default.
- Videos/Automatic are also accepted `default_mode` values.

## 2. Starred — done
- Star/unstar files **and** folders from the context menu; gold star badge
  on starred items in every file view; Starred section in the sidebar with
  a live count and a main-pane list (star toggle per row). Persisted in
  `config.toml` `[starred]`.

## 3. Eight named themes — done
- Mocha, Dalil Gold, Latte, Dracula, Nord, Tokyo Night, Rosé Pine,
  Gruvbox (Lunar palettes) plus System (dark→Mocha, light→Latte) and the
  legacy Dark/Dark Gray/Light for config compatibility. Each derives a
  full 37-token semantic palette, so choosing a theme recolors every
  surface (window, sidebar, menus, dialogs, status); artwork (thumbnails,
  folder art, throw game) keeps its colors. Contrast is unit-tested
  (text ≥4.5:1, accent ≥3:1 on surfaces, 8 distinct backgrounds).
- Settings theme picker lists all of them with live preview.

## 4. Folder colors — done
- All-folders color in Settings → Colors (10 presets; default classic
  gold) and per-folder color from the folder context menu (presets +
  "use all-folders color"). Per-folder wins over all-folders
  (unit-tested). Persisted in `appearance.folder_color(s)`. Folder glyphs
  in file views and the easy-group lists use the resolved color.
  Boundary: sidebar pinned-folder rows still use their section/icon
  colors, and system theme folder icons (when present) are not recolored.

## 5. Glass slider (semantically separate) — done
- Settings → Colors has **Glass transparency** (0–100) separate from
  **Window opacity** (40–100). Opacity fades the whole window backdrop;
  glass fades raised surfaces/menus/tooltips and washes the backdrop with
  the accent, text stays solid (unit-tested separation).
- Boundary, stated plainly: real backdrop **blur** is a compositor
  decision (KWin/Hyprland/GNOME), not something the app can do itself.

## 6. Text tags + Smart Folders + Saved/Advanced Search — done
- Free-text tags: context menu "Add Text Tags…" (comma/space separated,
  normalized, de-duplicated), sidebar Text Tags section, `#tag` shown on
  items, persisted in `[text-tags]`. Color tags from the base remain.
- Query language (unit-tested parser/matcher): free text plus
  `ext:pdf,docx kind:document size:>10mb size:<1gb newer:7d older:30d
  tag:work starred:true`.
- Advanced Search view (sidebar) runs a query under the current folder
  and can save it as a Smart Folder or a Saved Search; both get sidebar
  sections and re-run live on open. Persisted in
  `[[smart-folders.folders]]` / `[[saved-searches.searches]]`.

## 7. Disk Analyzer — done
- Context menu (folder or background) and sidebar entry. Recursive
  analysis of any folder: total size/files, direct children ranked by
  size with share % and bars, and the largest individual files anywhere
  under the root. Bounded, symlink-safe walk in `dalil-core::easy`
  (unit-tested with real files). Free Up Space/duplicates from the base
  remain separate.

## 8. Wide embedded file-type icons — done (toward 301)
- 28 category drawings + **127 new named drawings** = **155 embedded
  SVGs**, matched by file name first (Dockerfile, Cargo.toml, Makefile,
  .env, LICENSE…), then by **215+ extensions** (languages, tools,
  formats), then MIME/kind. No external icon font, no font files; the
  extension tag is live text.
- Licensing documented in `assets/file-types/README.md`: all original
  Dalil artwork under the project MIT license. Lunar's 301 devicon/logo
  set was deliberately **not** copied — its per-icon licensing is
  undocumented in that tree. Boundary: 155/301 drawings; reaching 301
  needs either more original drawings or a license-audited icon source.

## 9. Arabic locale (default) + RTL — done, with one honest boundary
- `locales/ar.json`: all **870 keys** (same keys/placeholders as en/es,
  enforced by test); **96.8%** of values contain Arabic script (the rest
  are proper nouns/shortcuts/placeholders like ISO, URL, Mocha, Español).
  Seeded from Lunar's Arabic strings + Egyptian-dialect translations.
  Quality boundary: long-tail strings were translated by phrase mapping
  and deserve a human review pass; chrome/settings/menus are hand-checked.
- Arabic is the **default** language (explicit setting or `DALIL_LANG`
  wins; a non-Arabic system locale no longer overrides the default).
  Settings offers العربية (RTL) / English / Español. Arabic CLDR plurals
  (zero/one/two/few/many/other) with one/other fallback. Arabic month
  names in the Photos timeline.
- **RTL layout works**: Rune supports it natively — `El::dir(Direction::Rtl)`
  at the shell root mirrors rows, alignment, padding, border sides,
  corner radii and anchored overlays, and `rune::labels::set_direction`
  covers kit chrome (menus, tooltips, window controls). Bidi shaping
  keeps file names/paths as LTR islands. Verified in the Xvfb
  screenshots below (sidebar on the right, Arabic chrome, no boxes —
  Noto Sans Arabic is present in the VM; on user machines the system
  Arabic font is used, nothing is bundled).
- Boundary: surfaces that hard-code physical left/right (throw game,
  cascade panels, marquee geometry) were not individually re-audited for
  mirroring; the shell chrome mirrors, those need a visual pass.

## Verification
- `cargo test --workspace -- --test-threads=2`: dalil 416 passed,
  dalil-core 665 passed, preview_worker 1, rune-updater 1
  (total 1083 passed, 0 failed; ignored are pre-existing).
  New tests: easy-group logic (6), config round-trip incl. all themes,
  8-theme contrast/recolor, glass-vs-opacity separation, Arabic catalog
  parity/coverage + plurals, named-icon rasterization.
- Real GUI screenshots under Xvfb with a demo HOME (Arabic default,
  Dalil Gold theme, glass 82, pinned Icons default view, starred items,
  folder colors): `docs/screenshots/dalil-b1-arabic-rtl.png` and
  `docs/screenshots/dalil-b1-starred.png`. No missing-glyph boxes.
- Not run: real Wayland session, Windows, Snap packaging (later phase).
