# Rebase phase B3 — hard / platform-boundary features

Phase B3 of the Dalil rebase onto the Cajonera base: the features that touch
the operating system boundary (network mounts, Google Drive, D-Bus services,
the file picker portal, terminals, compositor windows), the file-type icon
set completion, and the physical RTL surface audit. Phases B1 (easy) and B2
(medium) are documented in `rebase-phase-b1.md` / `rebase-phase-b2.md`.

Standing rules kept throughout: no cost, no hosted backend, no shared
accounts, no API keys on the maintainer; cloud access uses each user's own
account. Nothing published. No Flatpak/Flathub. Cajonera MIT attribution
kept. GitHub-facing text English; the app defaults to Arabic.

## Summary

| # | Item | Status |
|---|------|--------|
| 1 | Connect to Server (SMB/SFTP/FTP/WebDAV via GVfs) | Done, live-mount untested in VM |
| 2 | Google Drive via GNOME Online Accounts / GVfs | Done, needs a real user account to verify end to end |
| 3 | FileManager1 + default manager + CLI + picker portal + install.sh | Done, portal tested on a private bus |
| 4 | Embedded terminal | Partial by platform limit: pipe-backed line console + F4 external terminal |
| 5 | Hyprland cloud windows | Done in code, not live-tested (no Hyprland in VM) |
| 6 | File-type icons to 301 | Done: 273 named + 28 category = 301 original drawings |
| 7 | RTL physical surfaces (cascade/marquee/throw + photos wall) | Fixed and unit-tested |

Test suite after B3: **1115 passed, 0 failed, 8 ignored**
(`cargo test --workspace --offline --no-fail-fast`: 422 UI + 691 core +
2 others), up from 1096 after B2. Locale catalogs:
991 keys each (ar/en/es), +55 `hard.*` keys in B3 (Arabic translated,
Spanish currently English fallback for the new keys, as in B2).

Code layout mirrors B1/B2:

- `crates/dalil-core/src/hard.rs` — UI-free logic (URI parsing, GVfs/GOA
  discovery, saved servers, picker rules, CLI parsing, default-manager
  state, Hyprland parsing, embedded console session).
- `crates/dalil-core/src/hard_service.rs` — Linux D-Bus services
  (FileManager1 + FileChooser portal backend) on their own connection.
- `crates/dalil/src/views/shell/dalil_hard.rs` — sidebar section, overlays
  (connect / console / picker), Settings rows, job plumbing.

## 1. Connect to Server (SMB/SFTP/FTP/WebDAV)

- Entry points: "Network & Cloud" sidebar section → *Connect to Server*,
  background context menu, command palette.
- The connect overlay takes an address (`smb://nas/media`,
  `sftp://user@host/path`, `ftp://…`, `ftps://…`, `dav://…`, `davs://…`;
  `ssh://`, `webdav://`, `webdavs://` aliases; a bare `host/share` is
  assumed SMB), an optional display name, and *Save server* / *Connect*.
- Mounting is `gio mount <uri>`; the GVfs FUSE path under
  `$XDG_RUNTIME_DIR/gvfs/…` is then browsed inside Dalil as a normal local
  folder, so tabs, views, search, thumbnails and file operations all work
  through the existing local-path model. Mounted locations are listed in
  the sidebar and the connect overlay with open/unmount actions.
- Saved servers persist in `config.toml` as `[[servers.saved]]`
  (name + URI). **Passwords are never stored by Dalil**: a password typed
  in the URI is stripped before saving or mounting (with a toast), and
  credential prompts belong to GVfs / GNOME Keyring.
- If `gio mount` fails because it needs credentials and has no TTY, Dalil
  falls back to running the same `gio mount` in a real external terminal
  so the user can type the password there; Dalil never sees it.
- Missing `gio` or a missing GVfs backend (checked against
  `/usr/share/gvfs/mounts`) produces a clear toast instead of a hang.

Limits / not verified:

- The build VM has no GVfs backends (`/usr/share/gvfs/mounts` absent) and
  no test server, so a live SMB/SFTP/FTP/WebDAV mount was **not** exercised
  end to end. URI normalization, password stripping, GVfs mount-directory
  decoding, mount discovery and the `gio` argv are unit-tested.
- Remote folders behave like local ones through FUSE, but watcher latency,
  search speed, thumbnailing, trash and undo semantics on a remote mount
  can differ from local disk; that is a GVfs property, not hidden by Dalil.

## 2. Google Drive (each user's own account)

- Discovery parses `~/.config/goa-1.0/accounts.conf`; Google accounts with
  `FilesEnabled=true` appear as *Google Drive — \<account\>* rows in the
  Network & Cloud sidebar section and in the connect overlay.
- Connecting mounts `google-drive://<account>/` through GVfs, exactly like
  Nautilus. There is **no Dalil backend, no API key, no shared account** —
  authentication is the user's own GNOME Online Accounts sign-in, and
  Drive files are browsed as a local FUSE path.
- With no account configured, the overlay explains the situation and offers
  *Open GNOME Online Accounts* (`gnome-control-center online-accounts`)
  when that tool exists.

Limits / not verified:

- Full verification needs a real user's GOA account; the VM has none.
  GOA parsing (including disabled-files accounts), the Drive URI builder
  and GVfs mount discovery are unit-tested with fixtures only.
- Drive quota, offline behaviour and conflict handling are GVfs/GOA
  properties; Dalil adds nothing on top.

## 3. FileManager1, default manager, CLI, picker, install.sh

### org.freedesktop.FileManager1

- Dalil serves `ShowFolders`, `ShowItems` and `ShowItemProperties` on
  `/org/freedesktop/FileManager1`, converting `file://` URIs to local
  paths (navigate / select-in-parent / open Properties).
- The running GUI owns the name when free; `dalil --service` runs the same
  service headlessly and spawns GUI windows on demand. `install.sh`
  installs the D-Bus activation file
  (`~/.local/share/dbus-1/services/org.freedesktop.FileManager1.service`,
  `Exec=dalil --service`) so "Show in file manager" works with no Dalil
  window open.
- Name takeover uses `DO_NOT_QUEUE | ALLOW_REPLACEMENT`: if another file
  manager owns the name and does not allow replacement, Dalil reports the
  service as not owned instead of fighting; the next login resolves it.

### Default file manager (Settings, with confirmation)

- Settings → General shows the current default handler for
  `inode/directory`. *Make Dalil the default* is a two-step inline
  confirmation; the previous manager is remembered first (first value
  wins, Dalil itself never remembered) in
  `$XDG_CONFIG_HOME/dalil/previous-file-manager`, and a *Restore \<name\>*
  button appears whenever a previous manager is remembered.
- The change itself is `xdg-mime default dalil.desktop inode/directory`;
  KDE Plasma's own component chooser may still need a manual pick (noted
  by the installer).

### CLI

```
dalil [FOLDER]            open a folder (or a file's parent)
dalil --settings          open Settings
dalil --service           headless FileManager1 + picker portal backend
dalil --pick-folder FILE  folder picker; chosen path written to FILE
dalil --pick-start DIR    start folder for --pick-folder
dalil --effective-view    print the pinned default view, or "automatic"
dalil --properties PATH   open PATH's parent with Properties shown
dalil --help / --version
```

Rune's own flags (`--scene`, `--snap`, …) pass through untouched.

### Picker + portal routing

- Portal backend `org.freedesktop.impl.portal.desktop.dalil` implements
  FileChooser `OpenFile` / `SaveFile` / `SaveFiles` with multiple,
  directory, current name/file/folder, accept label, and glob + MIME
  filters (including portal-style `*.[pP][nN][gG]` classes).
- Caller identification: D-Bus sender → pid → `/proc/<pid>/exe`. Listed
  apps (default `brave, chrome, chromium, code, antigravity,
  antigravity-ide`, configurable as `[picker] apps` in `config.toml`,
  `-bin`/`-stable` suffixes tolerated) get the Dalil picker overlay;
  every other app is forwarded unchanged to the GTK backend
  (`org.freedesktop.impl.portal.desktop.gtk`).
- The picker runs on its own D-Bus connection/thread, never the UI thread
  (the deadlock Lunar documented). `Close` on the request object cancels.
  In `--service` mode the picker is a subprocess
  (`--pick-request/--pick-result` JSON files) so the service stays
  responsive; a portal `Close` while that subprocess is on screen does
  not kill it — the user cancels it there. That is a known limit.
- Save mode confirms before replacing an existing file; SaveFiles works
  on basenames and reports existing targets.

### install.sh

- Default: binary, desktop entry (with *New Window* action), icons,
  FileManager1 service file; asks interactively before becoming the
  default file manager and remembers the previous one first.
- `--picker`: mirrors system `.portal` files into
  `$XDG_DATA_HOME/xdg-desktop-portal/portals/`, writes `dalil.portal`,
  the portal D-Bus service file, a systemd user drop-in setting
  `XDG_DESKTOP_PORTAL_DIR`, and routes `FileChooser=dalil` in
  `$XDG_CONFIG_HOME/xdg-desktop-portal/<desktop>-portals.conf`
  (existing file backed up to `.bak-dalil`), then restarts
  xdg-desktop-portal when systemctl is available.
- `--no-picker`: removes all of the above and restores the backed-up
  portals conf (or removes the Dalil-created one).
- `--uninstall`: picker cleanup, restore previous default file manager,
  remove service/desktop/binary/icons; user config is kept.

Verified in a temporary HOME with a fake binary and fake `xdg-mime`:
install, desktop Exec rewriting (main `%f` vs action without), FM1
service file, `--picker`, `--no-picker` (both Dalil-created and
pre-existing portals conf, with backup restore), `--uninstall` restoring
the previous manager.

Limits / not verified:

- The portal backend is tested on a **private D-Bus bus**: FileManager1
  `ShowItems` reaches the owner as a decoded local path, and a portal
  `OpenFile` from a listed test process reaches the owner and returns the
  chosen file URI. It was **not** tested against a real
  xdg-desktop-portal + Brave/Chrome/Code session, and GTK forwarding was
  not exercised live (no GTK backend in the VM).
- Windows: FileManager1/portal/GVfs/GOA are Linux-only. The picker CLI,
  console, icons and RTL logic are cross-platform where applicable. The
  Windows build was not run in this VM.

## 4. Embedded terminal

- `F12` toggles an embedded console overlay: a real `$SHELL` process
  (pipe-backed, `TERM=dumb`) rooted at the current folder. `cd` persists
  across commands, Up/Down walk history, output streams in, ANSI escapes
  are stripped, and *Open terminal here* jumps to the full external
  terminal. `F4` remains the full external terminal, unchanged.
- Context menu and command palette expose both.

Limit (platform): Rune has no PTY/VTE widget and no PTY crate is available
in the local Cargo cache, so this is a **line console, not a terminal
emulator**: no full-screen TUI (`vim`, `top`, `less` interactive use), no
colors or cursor addressing, no job-control terminal semantics,
interactive password prompts will not work. Anything needing a real TTY
belongs in the F4 terminal. This is the strongest embedded form available
without vendoring a terminal emulator.

## 5. Hyprland cloud windows

- Cloud apps are discovered from `.desktop` files (Google Drive, WhatsApp,
  Nextcloud, Dropbox, OneDrive, MEGA, Proton Drive, iCloud); browser PWAs
  get `--new-window` inserted the way Lunar did.
- On Hyprland, activating a cloud app first looks for its existing window
  (`hyprctl clients -j`, matched by WM class / initial class, then title)
  and brings it to Dalil's workspace
  (`movetoworkspacesilent`, then `focuswindow`); the sidebar shows a
  "running" detail. No window → normal launch.
- On GNOME/KDE/etc. cloud apps simply launch; there is no window bringing.

Limit / not verified: the VM has no Hyprland session or `hyprctl`, so this
was **not live-tested**. Client parsing, own-workspace detection, window
selection and dispatch argv are unit-tested with fixtures.

## 6. File-type icons: 301

- B1 stopped at 155 drawings (28 category + 127 named) because Lunar's 301
  set was devicon/logo artwork with undocumented per-icon licensing.
- B3 adds **146 new original icons** (`scripts/gen_named_icons.py`):
  the same sheet/fold/shadow system as the existing named icons, one
  original geometric symbol + colour per type, no third-party logos or
  icon fonts; the extension tag stays live text so nothing renders as a
  missing-glyph box. Provenance is documented in
  `assets/file-types/README.md` (MIT, same as the project).
- Totals: **273 named + 28 category = 301 embedded drawings**,
  340 extension mappings, 143 exact-filename mappings. The generator
  rejects duplicate names/extensions and clashes with existing mappings.
- Honest scope: symbols are a geometric/colour system, not brand logos —
  that is the price of a clean licence, and it is deliberate.

## 7. RTL physical surfaces

Audit of the surfaces that position things physically instead of logically,
in Arabic (RTL) mode:

- **Grid marquee** — real bug: Rune mirrors grid tiles in RTL (first tile
  at the right) but marquee hit math counted columns from the left, so a
  rubber band selected the mirrored tiles. Pointer x and the marquee rect
  are now mirrored into logical space. Details/List marquee is y-only and
  was already direction-agnostic.
- **Cascade** — the chain always continued rightward and `opens_left` was
  physical-LTR. Now the chain continues toward the inline end: RTL opens
  left by default and only opens right in the left quarter; down-first
  RTL panels align to the anchor's right edge.
- **Photos wall** — absolute physical layout put the first picture
  top-left even in RTL. Lane 0 is now the inline start (right in RTL),
  tile x mirrors, and Left/Right arrow lane movement mirrors with it.
- **Throw** — the bin was hardcoded on the right. It is now the
  inline-end side (left in RTL), with random layouts and ball start
  mirrored to match.

Each fix has a unit test (`rtl_marquee_mirrors_into_logical_space`,
cascade `opens_left`, `rtl_wall_starts_at_the_right_and_arrows_mirror`,
`rtl_bin_mirrors_to_the_left`).

Not fully proven: columns-view progression and the drawer in RTL, and a
real Wayland Arabic visual pass — the VM evidence is headless scenes plus
unit tests.

## Verification

- `cargo test --workspace --offline --no-fail-fast`: **1115 passed,
  0 failed, 8 ignored** (422 UI + 691 core + 2 others), up from 1096
  after B2.
- `cargo build --release -p dalil --offline`: succeeded (dalil 0.6.5).
- `cargo check --workspace --all-targets --offline`: succeeded
  (3 pre-existing test-only warnings).
- `cargo fmt --check` / `cargo clippy`: rustfmt/clippy are **not installed
  for the pinned 1.100.1 toolchain in this VM** (same as B2), so they were
  not run; no claim is made for them.
- CLI smoke (temp HOME, release binary): `--help`, `--version`
  (0.6.5), `--effective-view` → `automatic` with no config and with an
  unpinned config, `icons`/`details` with `pinned_default = true`;
  `--list-scenes` lists `hard-connect`, `hard-console`, `hard-picker`
  (debug build with Rune's `tooling` feature, as scene tooling requires).
- `--service` on a private D-Bus session (`dbus-run-session`): owns both
  `org.freedesktop.FileManager1` and
  `org.freedesktop.impl.portal.desktop.dalil`; a `ShowItems` call
  returned successfully and spawned the GUI (which then reported no
  display in this VM, as expected without X11/Wayland libraries).
- install.sh in a temporary HOME: verified as described in §3.
- Screenshots (headless Rune scene snaps at 1100×720, inspected for
  missing-glyph boxes and clipping; one clipped Drive hint was found and
  fixed): `docs/screenshots/dalil-b3-connect.png`,
  `docs/screenshots/dalil-b3-console.png`,
  `docs/screenshots/dalil-b3-picker.png`.
- Real GUI under Xvfb could **not** run in this VM: `libxkbcommon-x11`
  is missing (the same loss recorded in B2) and there is no Vulkan/GL
  adapter, so windowed captures are still owed on a machine with a
  working X11/Wayland session.
- Not tested, stated plainly: live GVfs mounts (no backends/server),
  real Google Drive account, real portal + browser session, Hyprland
  live, Windows build, real Wayland RTL pass.
