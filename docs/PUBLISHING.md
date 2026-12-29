# Publishing Dalil

Maintainer decision (2026-12-28): publish on GitHub (one public repo,
BN-Nasser/Dalil), a signed APT repository and the premium website on
GitHub Pages, and Snap (`dalil`, classic confinement). No Flatpak.
Everything public is English only; Arabic lives in the app.

## What is ready locally

- Commit `bd1eeb4` on `main`, tag `dalil-v0.6.5` (upstream Cajonera tags
  already occupy `v0.6.5`, so Dalil tags use the `dalil-v` prefix).
- `dist/`: `dalil_0.6.5-1_amd64.deb`, `Dalil-0.6.5-x86_64.AppImage`,
  `Dalil-0.6.5-x86_64.tar.gz`, `SHA256SUMS` (gitignored, release assets).
- `.github/workflows/publish.yml`: on push to `main` it tests, builds
  Linux packages and deploys website + signed APT to GitHub Pages; on a
  `dalil-v*` tag it also builds Windows (installer + portable zip),
  creates the GitHub release with all assets, and builds the Snap
  (uploading it when store credentials exist).
- APT signing key generated; public key committed at
  `website/apt/dalil-archive-keyring.asc`. The private key is NOT in git:
  it lives in `.secrets/apt-signing-key.asc` (gitignored) and must be
  added as the `APT_SIGNING_KEY` repository secret.
- Website: `website/index.html`, English only, animated SVG flow
  diagram, counters, scroll reveal, card spotlight, screenshot
  tilt/float, `prefers-reduced-motion`, gallery of 70 real screenshots
  with captions, download section for Windows and Linux
  (APT/Snap/.deb/AppImage).
- Snap: `snap/snapcraft.yaml`, English store text, icon, and the
  ordered list of store screenshots in its header comment.

## Blocked on approvals / accounts

1. Creating the public GitHub repo `BN-Nasser/Dalil` needs the
   maintainer's approval card (the 2026-12-28 attempt expired
   unanswered; nothing was created). After approval: create the repo,
   push `main` and tag `dalil-v0.6.5`, enable GitHub Pages
   (source: GitHub Actions), add secrets `APT_SIGNING_KEY` and
   optionally `SNAPCRAFT_STORE_CREDENTIALS`.
2. The GitHub MCP connector cannot push binary assets (204 binary
   files: icons, screenshots) or create releases; the push must be a
   real `git push`, after which CI creates the release, Windows build,
   APT repo, website deployment and Snap build automatically.
3. Snap classic confinement needs Snap Store review approval, and
   uploading needs the maintainer's Snapcraft account credentials.
   Until then the snap is built in CI and kept as an artifact, and the
   website says store review is the final step (no fake link).

## Verified before publishing

- `cargo test --workspace`: 1127 passed, 0 failed, 8 ignored.
- Installed the built `.deb` in a clean HOME and drove the installed
  binary under Xvfb: Yaru Dark + star folder style + crescent off,
  copy/paste duplicates, Undo, search, Drawer, quad panes, Settings,
  delete + Undo, Arabic RTL + Dalil Gold + crescent on after restart,
  config persistence. Space preview and cut/move via synthetic clicks
  were inconclusive (session restore changed the folder under the
  cursor); both are covered by the scene screenshots and unit tests.
- Signed APT repository generated locally and verified with an
  isolated `apt-get update` + `apt-cache policy` (candidate 0.6.5-1,
  signature accepted).

## Published 2026-12-29

- Public repo live: https://github.com/BN-Nasser/Dalil (main pushed;
  history rewritten only to strip `.github/workflows`, because the
  available GitHub token lacks the `workflow` scope and the GitHub App
  integration cannot write workflow files — 403).
- `APT_SIGNING_KEY` secret is set (value never printed).
- Website + signed APT live on GitHub Pages from the `gh-pages`
  branch: https://bn-nasser.github.io/Dalil/ — verified as a visitor,
  English only, gallery of real screenshots, mobile media query.
  APT verified with an isolated `apt-get update` against the live URL
  (candidate 0.6.5-1, signature accepted) and a downloaded .deb whose
  SHA256 matches the release.
- Release `dalil-v0.6.5` live with Linux .deb, AppImage, tarball and
  SHA256SUMS.
- Remaining, blocked on maintainer authorization: adding the workflow
  files (needs `gh auth refresh -s workflow` device authorization by
  the maintainer, or a token with workflow scope). Once workflows land,
  CI builds the Windows installer + zip and the Snap, and Pages/APT
  deploy from Actions. Snap additionally needs the maintainer's
  Snapcraft credentials and Snap Store classic-confinement review;
  the name `dalil` is not yet registered in the store.

## Completed 2026-12-29 (workflow scope granted)

- All four workflow files are on `main`; Pages source switched to
  GitHub Actions and the website + signed APT deployed from Actions
  (verified live, English only, APT candidate 0.6.5-1, signature OK).
- Tag pipeline green: Linux (.deb/AppImage/tarball), Windows
  (installer `Dalil-0.6.5-x64-setup.exe` + portable zip, unsigned),
  Snap built (`dalil_0.6.5_amd64.snap`, artifact + release asset).
- Release `dalil-v0.6.5` carries all assets + SHA256SUMS.
- Still open: Snap Store registration of the name `dalil` (page 404,
  likely available), maintainer Snapcraft credentials as
  `SNAPCRAFT_STORE_CREDENTIALS` secret, and Snap Store
  classic-confinement review. Windows was built on CI, not yet run
  as a user on a real Windows machine. The upstream CI workflow
  currently fails only on `cargo fmt --check`.
