# AGENTS.md — Dalil

Dalil is a native file manager (Rust + Rune, Linux + Windows) built on the
Cajonera codebase by Javi Cordero (MIT, see `LICENSE` and README
attribution), merging in every Lunar/Dalil feature. Publishing (maintainer
decision 2026-12-28): one public repo BN-Nasser/Dalil, GitHub release,
signed APT on GitHub Pages, Snap `dalil` (classic), premium English
website; never push to the upstream Cajonera repository. No
Flatpak/Flathub. No cost, hosted backend, or shared accounts — cloud
access uses each user's own account.

## Layout

- `crates/dalil-core` — core services/contracts (fs, fsops, nav, search,
  thumb, watch, config, session, Linux platform); no Rune/GPU/window.
- `crates/dalil` — Rune application, views, binary `dalil`.
- `crates/dalil-winshare` — isolated Windows shell bridges (Share UI,
  thumbnails). Vendored: `vendor/rune-settings`, `vendor/rune-updater`
  (keep their licenses/notices).
- Rune is pinned to one git rev everywhere (`Cargo.toml` workspace deps,
  `crates/dalil/Cargo.toml` `rune-kit`, `vendor/rune-settings/Cargo.toml`).
  Do not mix URLs or revisions. Rust is pinned in `rust-toolchain.toml`.

## Commands

- Build: `cargo build --release -p dalil`; run `./target/release/dalil`.
- Test: `cargo test --workspace`.
- Quality: `cargo fmt --check`, `cargo check --workspace --all-targets`,
  `cargo clippy --workspace --all-targets`.
- Linux needs `libxkbcommon`, Wayland, and a working Vulkan driver.
- Packaging: `packaging/linux/build-{tarball,deb,rpm,appimage}.sh`,
  `packaging/install.sh`, Windows `packaging/dalil.iss`. Artifacts are not
  versioned. AppImage/updater carry no update feed while unpublished.

## Identity

- Name **Dalil**, binary/packages `dalil`, `dalil-core`, `dalil-winshare`,
  app_id/desktop `dalil` / `dalil.desktop`, config/cache/state under
  `dalil/`. Icon: dark folder with gold crescent (`assets/icons/dalil.svg`,
  PNGs in `assets/icons/png/`, `packaging/windows/dalil.ico`).
- Keep upstream attribution: `LICENSE` (MIT © Javi Cordero) and the README
  attribution section. Do not present upstream screenshots/videos as Dalil.
- Everything public is English only: GitHub, website, Snap store. Arabic
  belongs in the app itself (default, RTL).
- `docs/` is still the upstream Cajonera spec/release notes, kept as the
  merge reference and rewritten as features land. Embedded file-type icons
  (`assets/file-types/`) must keep rendering — no missing-glyph boxes.
