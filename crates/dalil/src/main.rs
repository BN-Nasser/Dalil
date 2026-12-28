//! Dalil: native file manager shell built with Rune.
//!
//! The window is one AppSpec; deferred startup is installed through the App
//! builder because AppSpec has no `on_ready` field at the pinned Rune rev.

#![forbid(unsafe_code)]
// Release builds are GUI programs on Windows: no console window behind the app.
// Debug builds keep the console for logs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod columns;
mod drawer;
mod files_drag;
mod folder_highlights;
mod folder_sizes;
mod i18n;
mod poll;
mod preview;
#[cfg(any(target_os = "linux", windows))]
mod preview_worker;
#[cfg(target_os = "linux")]
mod read_ahead;
mod scenes;
mod search_results;
mod startup;
mod state;
mod theme;
mod theme_icons;
mod throw;
mod views;

/// Parsed command line (phase B3), set once in `main`.
static CLI: std::sync::OnceLock<dalil_core::hard::Cli> = std::sync::OnceLock::new();

pub fn cli() -> &'static dalil_core::hard::Cli {
    CLI.get_or_init(dalil_core::hard::Cli::default)
}

fn main() {
    #[cfg(any(target_os = "linux", windows))]
    if let Some(code) = preview_worker::entry() {
        std::process::exit(code);
    }
    if rune_updater::entry("dalil", env!("CARGO_PKG_VERSION")) {
        return;
    }
    let parsed = dalil_core::hard::parse_cli(
        std::env::args_os().map(|arg| arg.to_string_lossy().into_owned()),
    );
    if parsed.help {
        print!("{}", dalil_core::hard::CLI_HELP);
        return;
    }
    if parsed.version {
        println!("dalil {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if parsed.effective_view {
        let config_path = dalil_core::config::Paths::discover()
            .map(|paths| paths.config_file())
            .unwrap_or_else(|_| {
                let config_home = std::env::var_os("XDG_CONFIG_HOME")
                    .map(std::path::PathBuf::from)
                    .filter(|path| path.is_absolute())
                    .unwrap_or_else(|| {
                        std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                            .join(".config")
                    });
                config_home.join("dalil").join("config.toml")
            });
        let text = std::fs::read_to_string(config_path).unwrap_or_default();
        println!("{}", dalil_core::hard::effective_view(&text));
        return;
    }
    if parsed.service {
        std::process::exit(run_service());
    }
    let _ = CLI.set(parsed);
    init_tracing();
    let spec = rune::AppSpec::<state::AppState> {
        setup: Some(app::setup),
        poll: Some(poll::poll),
        scenes: scenes::ALL,
        ..rune::AppSpec::new(
            "Dalil",
            (1100.0, 720.0),
            state::AppState::default,
            app::view,
        )
    };
    // Window icon (title bar, taskbar, Alt+Tab): Rune does not load the
    // executable's icon on its own, so pass the embedded 256px product PNG
    // before `run` opens any window.
    if let Err(error) =
        rune::set_app_icon(include_bytes!("../../../assets/icons/png/dalil-256.png").as_slice())
    {
        eprintln!("dalil: could not apply the application icon: {error}");
    }
    let app = rune::App::new(spec)
        // Open immediately on the CPU renderer for first-frame speed, then always
        // hand over to the GPU in the background (including WARP / lavapipe on
        // software-only systems) so Rune's shared GPU is live for native out-of-window
        // PopupHost menus instead of staying in SoftwareDeferred indefinitely.
        .cpu_first(rune::CpuFirst::Gpu)
        .on_frame_presented(|_| {
            // Windowed runs exit through the platform quit path, so the marks printed
            // after `run()` never appear there: print them once on the first frame.
            static PRINTED: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if !PRINTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                report_launch_marks();
            }
        })
        .app_id("dalil")
        .titlebar(rune_settings::integrated_titlebar(
            views::metrics::TAB_STRIP,
        ));
    let handle = app.handle();
    let menus = handle.clone();
    let menus_released = handle.clone();
    let app = app
        // Runs again whenever a transparency change rebuilds the native window.
        .on_window(move |window| {
            let window = window.clone();
            let wake = menus.clone();
            menus.update(move |state, _| {
                state.window = Some(window.clone());
                state.floating_menu.bind(window, move || wake.wake());
                state.raise_settings();
            });
        })
        .on_window_released(move |_| {
            menus_released.update(|state, _| {
                state.floating_menu.parent_closed();
            });
        })
        .on_focus(|state, focused, _| state.floating_menu.parent_focus_changed(focused))
        .on_close(|state, _| state.floating_menu.parent_closed());
    // Runs once after the first frame: config, session and the thumbnail pool
    // never gate the window opening.
    let updates = handle.clone();
    rune_updater::watch_boot!(app)
        .on_quit(|state, _| {
            if let Some(mut core) = state.core.take() {
                core.shutdown();
            }
            rune_updater::on_quit();
        })
        .on_ready(move |window| {
            let window = window.clone();
            let updates = updates.clone();
            rune_updater::start(move || updates.update(|_, _| {}));
            let app_for_throw = handle.clone();
            handle.update(move |state, tx| {
                state.window = Some(window);
                state.throw.app = Some(app_for_throw);
                if state.startup == state::Startup::Pending {
                    startup::start(state);
                    tx.request_poll();
                }
            });
        })
        .run();
    report_launch_marks();
}

/// Install the local log subscriber: `RUST_LOG` when set, `warn` otherwise.
///
/// Logs go to stderr; nothing is sent off the machine and no file sink is opened.
/// The filter is parsed once at startup and disabled callsites cost a branch.
fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
}

/// `DALIL_LAUNCH_MARKS=1`: print Rune's launch marks and startup spans, in ms since
/// process start, on the first presented frame and again when the app exits. Off by
/// default; scripts/measure.sh reads the output.
///
/// Marks are the first time each launch step was reached (`frame.first.presented`,
/// `text.complete`, `input.ready`, ...); spans are the opt-in `RUNE_STARTUP_SPANS=1`
/// begin/end pairs around post-first-frame work. `process_age` places both from the
/// process's start, so the time before `main` is included.
fn report_launch_marks() {
    if std::env::var_os("DALIL_LAUNCH_MARKS").is_none() {
        return;
    }
    let Some(age) = rune::process_age() else {
        return;
    };
    let now = std::time::Instant::now();
    for (name, at) in rune::marks::marks() {
        let ms = age
            .saturating_sub(now.saturating_duration_since(at))
            .as_secs_f64()
            * 1000.0;
        println!("dalil-mark {name} {ms:.3}");
    }
    for span in rune::marks::spans() {
        println!(
            "dalil-span {} {:.3}",
            span.name,
            span.duration().as_secs_f64() * 1000.0
        );
    }
    for (key, value) in rune::marks::notes() {
        println!("dalil-note {key} {value}");
    }
}

/// Headless `--service`: own FileManager1 + the FileChooser portal backend
/// and answer by spawning the GUI on demand (folder windows, picker window).
/// When a Dalil GUI already owns both names this exits quietly — the GUI
/// handles the same requests in-process.
#[cfg(target_os = "linux")]
fn run_service() -> i32 {
    use dalil_core::hard_service::{PickedData, ServiceEvent};
    let picker_apps = dalil_core::config::Paths::discover()
        .map(|paths| {
            dalil_core::config::ConfigFile::load(paths.config_file())
                .config()
                .picker
                .apps
                .clone()
        })
        .unwrap_or_default();
    let handle = match dalil_core::hard_service::start_service(picker_apps, || {}) {
        Ok(handle) => handle,
        Err(error) => {
            eprintln!("dalil --service: {error}");
            return 1;
        }
    };
    if !handle.file_manager1 && !handle.portal {
        eprintln!("dalil --service: another Dalil instance already owns the service names");
        return 0;
    }
    eprintln!(
        "dalil --service: FileManager1={} portal={}",
        handle.file_manager1, handle.portal
    );
    let exe = std::env::current_exe().unwrap_or_else(|_| "dalil".into());
    let spawn_gui = |args: &[std::ffi::OsString]| {
        let _ = std::process::Command::new(&exe)
            .args(args)
            .env("DALIL_NO_SERVICE", "1")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    };
    while let Ok(event) = handle.events.recv() {
        match event {
            ServiceEvent::ShowFolders(paths) => {
                for path in paths {
                    let dir = if path.is_dir() {
                        path
                    } else {
                        path.parent().map(|p| p.to_path_buf()).unwrap_or(path)
                    };
                    spawn_gui(&[dir.into_os_string()]);
                }
            }
            ServiceEvent::ShowItems(paths) => {
                let mut seen = std::collections::HashSet::new();
                for path in paths {
                    if let Some(parent) = path.parent()
                        && seen.insert(parent.to_path_buf())
                    {
                        spawn_gui(&[parent.as_os_str().to_os_string()]);
                    }
                }
            }
            ServiceEvent::ShowProperties(paths) => {
                if let Some(first) = paths.first() {
                    spawn_gui(&[
                        "--properties".into(),
                        first.as_os_str().to_os_string(),
                    ]);
                }
            }
            ServiceEvent::Pick { request, reply, .. } => {
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let dir = std::env::temp_dir();
                let request_file = dir.join(format!("dalil-pick-{stamp}.json"));
                let result_file = dir.join(format!("dalil-pick-{stamp}.result.json"));
                let picked = (|| -> Option<PickedData> {
                    std::fs::write(
                        &request_file,
                        serde_json::to_string(&request).ok()?,
                    )
                    .ok()?;
                    let status = std::process::Command::new(&exe)
                        .arg("--pick-request")
                        .arg(&request_file)
                        .arg("--pick-result")
                        .arg(&result_file)
                        .env("DALIL_NO_SERVICE", "1")
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status()
                        .ok()?;
                    if !status.success() {
                        return None;
                    }
                    let text = std::fs::read_to_string(&result_file).ok()?;
                    serde_json::from_str::<Option<PickedData>>(&text).ok()?
                })();
                let _ = std::fs::remove_file(&request_file);
                let _ = std::fs::remove_file(&result_file);
                let _ = reply.send(picked);
            }
            ServiceEvent::PickCancelled(_) => {
                // The picker subprocess is already on screen; the user can
                // cancel it there. (Cancelling it from here would need the
                // child handle tracked across the blocking wait.)
            }
        }
    }
    0
}

#[cfg(not(target_os = "linux"))]
fn run_service() -> i32 {
    eprintln!("dalil --service: FileManager1/portal services are Linux-only");
    1
}
