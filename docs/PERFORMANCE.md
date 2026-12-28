# Dalil performance — phase C measurement (2026-12-28)

Measured locally in the build VM after the Cajonera rebase (phases
B1/B2/B3 + phase C packaging). This is a **VM measurement, not the target
machine**: Ubuntu 24.04, 4 vCPU, 8 GiB RAM, Xvfb 1440×900, **CPU renderer**
(the VM has no Vulkan adapter, so Rune falls back to software rendering),
warm page cache. Numbers on a real laptop with a GPU will differ; these
exist to prove startup/RAM are sane and to catch regressions.
`docs/performance.md` keeps the upstream Cajonera Windows baseline.

Build: `cargo build --release -p dalil` (Dalil 0.6.5, stripped).

## Results

| Metric | Result | Method |
|---|---|---|
| Binary size | 88,309,312 bytes (84.2 MiB) | `target/release/dalil`, stripped, rebuilt after the closing pass (symlink + Shift+F5/F6) |
| CLI startup `--version` | p50 **4.7 ms** (min 4.4, max 5.5, n=20) | warm process spawn → exit |
| GUI startup, window mapped | p50 **34 ms** (min 32, max 45, n=7) | spawn → viewable X window >400×300, demo folder, Arabic RTL default |
| RSS idle, small folder | p50 **71.7 MiB** (71.4–72.1, n=5), 19 threads | `/proc/<pid>/status` VmRSS after 6 s |
| RSS idle, 10,000-file folder | p50 **78.2 MiB** (77.2–78.4, n=5), 18 threads | same, folder of 10k empty `.txt` files |
| Idle CPU | **0.00 %** over 4 s in every run | utime+stime delta, both folders |
| AppImage GUI | starts and stays alive under Xvfb | `--appimage-extract-and-run`, screenshot `docs/screenshots/dalil-phase-c-appimage.png` |

A 10k-entry folder costs about **+6.5 MiB** over a small folder — listing
is streamed and thumbnails are lazy, so memory does not scale with folder
size the way a full materialization would.

## Local packages (`dist/`, rebuilt 2026-12-28 after the closing pass)

| Package | Bytes | MiB |
|---|---|---|
| `dalil_0.6.5-1_amd64.deb` | 28,722,552 | 27.4 |
| `Dalil-0.6.5-x86_64.AppImage` | 35,863,032 | 34.2 |
| `Dalil-0.6.5-x86_64.tar.gz` | 37,862,543 | 36.1 |

Rebuilt with `packaging/linux/build-{deb,appimage,tarball}.sh` from the
closing-pass code (Create Symbolic Link, `Shift+F5`/`Shift+F6` other-pane
copy/move; 1,127 tests passing). `SHA256SUMS` and the per-file `.sha256`
files in `dist/` were regenerated and verified with `sha256sum -c`.
All three were verified by extracting and running the packaged binary
(`dalil --version` → `dalil 0.6.5`); the AppImage also opened its GUI
under Xvfb (Arabic RTL, screenshot
`docs/screenshots/dalil-phase-c-appimage.png`, refreshed from this
build) and passed `packaging/linux/check-appimage.sh` (no update feed).
Nothing is published; the AppImage carries no update feed.

## Honest limits of this measurement

- No GPU: first-frame and scrolling numbers on the CPU renderer say
  nothing about Vulkan performance on real hardware.
- `DALIL_LAUNCH_MARKS=1` printed no marks in this environment (the
  first-frame callback was not observed on the CPU-renderer path), so
  startup is reported as spawn→window-mapped instead of Rune's internal
  `frame.first.presented` mark.
- Warm cache only; cold-disk first launch after boot was not measured.
- The VM lacked `libxkbcommon-x11`; an extracted copy was put on
  `LD_LIBRARY_PATH` for the GUI runs (the AppImage bundles its own
  fallback copy under `usr/lib/xkb-fallback`).
- Re-measure on the target laptop (real Wayland + GPU) before quoting
  these numbers publicly.
