//! Blocking launch work. The UI only installs a completed workspace.
use crate::state::{AppState, Startup, home_dir, restore_mode};
use dalil_core::{
    CoreHandle,
    config::{ConfigFile, Paths, SessionStore},
    fsops::{Journal, JournalRecovery},
    session::{self, RestoreOutcome, SessionRestoreMode},
};
use std::path::PathBuf;

pub struct Launch {
    pub core: Option<CoreHandle>,
    pub home: PathBuf,
    pub paths: Option<Paths>,
    pub config: Option<ConfigFile>,
    pub recovery: Option<JournalRecovery>,
    pub restored: bool,
    pub outcome: RestoreOutcome,
    /// File passed on the command line: select it in its parent folder.
    pub reveal: Option<PathBuf>,
    pub notices: Vec<String>,
    pub places: crate::views::sidebar::SidebarView,
    pub bookmarks: dalil_core::bookmarks::BookmarkLibrary,
    pub tags: dalil_core::tags::TagLibrary,
    pub recents: dalil_core::tags::RecentFolders,
    pub kdeconnect_available: bool,
}

fn load(
    home: Option<PathBuf>,
    paths: Option<Paths>,
    wake: Option<rune::Waker>,
    requested: Option<PathBuf>,
) -> Result<Launch, String> {
    let home = home
        .or_else(home_dir)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
    let paths = paths.or_else(|| Paths::discover().ok());
    let mut notices = Vec::new();
    let mut options = dalil_core::Config::default();
    #[cfg(any(target_os = "linux", windows))]
    {
        options.thumbnail_renderer = crate::preview_worker::thumbnail;
    }
    let mut mode = SessionRestoreMode::Home;
    let mut config = None;
    let mut recovery = None;
    let mut snapshot = None;
    let mut bookmarks = dalil_core::bookmarks::BookmarkLibrary::default();
    let mut tags = dalil_core::tags::TagLibrary::with_defaults();
    let mut recents = dalil_core::tags::RecentFolders::default();
    if let Some(paths) = &paths {
        options.thumb_cache = Some(paths.cache_dir().join("thumbnails"));
        options.state_dir = Some(paths.state_dir().to_path_buf());
        let file = ConfigFile::load(paths.config_file());
        notices.extend(file.issues().iter().take(4).map(ToString::to_string));
        mode = restore_mode(file.config());
        config = Some(file);
        bookmarks = if paths.bookmarks_file().exists() {
            dalil_core::bookmarks::BookmarkStore::new(paths.bookmarks_file()).load_or_default()
        } else {
            dalil_core::bookmarks::BookmarkLibrary::starter()
        };
        tags = dalil_core::tags::TagStore::new(paths.tags_file()).load();
        recents = dalil_core::tags::RecentsStore::new(paths.recents_file()).load();
        match Journal::recover(paths.state_dir()) {
            Ok(journal) => recovery = Some(journal),
            Err(error) => notices.push(format!("Could not read the operation journal: {error}")),
        }
        let loaded = SessionStore::new(paths.session_file()).load();
        if let Some(notice) = loaded.notice {
            notices.push(notice.to_string());
        }
        snapshot = loaded.snapshot;
    } else {
        notices.push("Configuration directory unavailable; using defaults".into());
    }
    let restored = snapshot.is_some() && matches!(mode, SessionRestoreMode::Last);
    let mut outcome = match snapshot {
        Some(snapshot) => session::restore(&snapshot, mode, &home),
        None => session::restore_from_toml(None, mode, &home),
    };
    let reveal = open_requested_folder(&mut outcome.workspace, restored, requested);
    #[cfg(target_os = "linux")]
    repair_local_desktop_entry(&home);
    let places = crate::views::shell::discover_sidebar();
    let kdeconnect_available = dalil_core::kdeconnect::available();
    let core = wake
        .map(|w| CoreHandle::start(options, std::sync::Arc::new(crate::app::RuneWake(w))))
        .transpose()
        .map_err(|e| e.to_string())?;
    Ok(Launch {
        core,
        home,
        paths,
        config,
        recovery,
        restored,
        outcome,
        reveal,
        notices,
        places,
        bookmarks,
        tags,
        recents,
        kdeconnect_available,
    })
}

pub fn start(s: &mut AppState) {
    s.startup = Startup::Running;
    let home = s.home.clone();
    let paths = s.paths.clone();
    let wake = s.wake.clone();
    match rune::task::spawn_reply("dalil-start", wake.clone(), move || {
        load(home, paths, wake, crate::cli().positional.clone())
    }) {
        Ok(job) => s.launch = Some(job),
        Err(error) => failed(s, error.to_string()),
    }
}

fn failed(s: &mut AppState, error: String) {
    s.startup = Startup::Pending;
    s.set_status(error.clone());
    if let Some(pane) = s.shell.panes.first_mut() {
        pane.content.state = crate::views::shell::PaneLoadState::Failed;
        pane.content.error = Some(error);
    }
}

pub fn poll(s: &mut AppState) -> bool {
    let Some(reply) = s.launch.as_mut().and_then(|job| job.take()) else {
        return false;
    };
    s.launch = None;
    match reply.unwrap_or_else(|e| Err(e.to_string())) {
        Ok(data) => crate::poll::install(s, data),
        Err(error) => failed(s, error),
    }
    true
}

#[cfg(test)]
pub fn load_fixture(s: &AppState) -> Launch {
    load(s.home.clone(), s.paths.clone(), None, None).unwrap()
}

// %f supplies one absolute local path. Leave Rune flags and the real home alone.
// A file path opens its parent folder and returns the file to select there;
// it must never become a "not a directory" tab.
fn open_requested_folder(
    workspace: &mut session::Workspace,
    restored: bool,
    requested: Option<PathBuf>,
) -> Option<PathBuf> {
    let path = requested.filter(|path| path.is_absolute())?;
    let reveal = (path.exists() && !path.is_dir()).then(|| path.clone());
    let dir = session::dir_for_open(&path);
    if workspace
        .active_pane()
        .is_some_and(|pane| pane.dir.path == dir)
    {
        return reveal;
    }
    if !restored {
        *workspace = session::Workspace::new();
    }
    workspace.open_tab(dir, dalil_core::ViewMode::Details);
    reveal
}

/// A stale per-user `dalil.desktop` (left by an old manual install) shadows
/// the packaged launcher, so the dock icon starts an old binary while the
/// terminal starts the new one. Point its Exec lines at the running binary.
#[cfg(target_os = "linux")]
fn repair_local_desktop_entry(home: &std::path::Path) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    let entry = data_home.join("applications/dalil.desktop");
    repair_desktop_entry_at(&entry, &exe);
}

/// Rewrite `Exec=` lines in `entry` that launch a different dalil binary
/// than `exe`. `Exec=dalil ...` (PATH lookup) and an already-correct entry
/// are left alone. Returns whether the file changed.
#[cfg(any(target_os = "linux", test))]
fn repair_desktop_entry_at(entry: &std::path::Path, exe: &std::path::Path) -> bool {
    let Ok(text) = std::fs::read_to_string(entry) else {
        return false;
    };
    let exe_text = exe.display().to_string();
    let mut changed = false;
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Exec=") {
            let program = rest
                .trim()
                .trim_start_matches('"')
                .split(['"', ' '])
                .next()
                .unwrap_or_default();
            let stale = program != "dalil"
                && program != exe_text
                && std::path::Path::new(program)
                    .file_name()
                    .is_some_and(|name| name == "dalil" || name == "lunar");
            if stale {
                let args = if rest.contains("%f") || rest.contains("%F") {
                    " %f"
                } else {
                    ""
                };
                out.push_str(&format!("Exec=\"{exe_text}\"{args}\n"));
                changed = true;
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    if changed {
        let _ = std::fs::write(entry, out);
    }
    changed
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn desktop_folder_replaces_only_the_default_tab() {
        for restored in [false, true] {
            let mut workspace = session::Workspace::new();
            workspace.open_tab("/home", dalil_core::ViewMode::Details);
            for arg in [None, Some(PathBuf::from("--scene"))] {
                open_requested_folder(&mut workspace, restored, arg);
                assert_eq!(
                    workspace.active_pane().unwrap().dir.path,
                    PathBuf::from("/home")
                );
            }
            let target = PathBuf::from("/tmp/Música #100%");
            for _ in 0..2 {
                open_requested_folder(&mut workspace, restored, Some(target.clone()));
                assert_eq!(workspace.active_pane().unwrap().dir.path, target);
                assert_eq!(workspace.tabs().len(), if restored { 2 } else { 1 });
            }
        }
    }

    #[test]
    fn desktop_file_opens_parent_folder_and_reveals_the_file() {
        let dir = std::env::temp_dir().join(format!("dalil-open-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Screencast.mp4");
        std::fs::write(&file, "x").unwrap();
        let mut workspace = session::Workspace::new();
        let reveal = open_requested_folder(&mut workspace, false, Some(file.clone()));
        assert_eq!(reveal, Some(file));
        assert_eq!(workspace.active_pane().unwrap().dir.path, dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_local_desktop_entry_is_repointed_at_the_running_binary() {
        let dir = std::env::temp_dir().join(format!("dalil-desktop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let entry = dir.join("dalil.desktop");
        std::fs::write(
            &entry,
            "[Desktop Entry]\nExec=/home/mo/.local/bin/dalil %f\nIcon=dalil\n\n[Desktop Action new-window]\nExec=/home/mo/.local/bin/lunar\n",
        )
        .unwrap();
        let exe = PathBuf::from("/usr/bin/dalil");
        assert!(repair_desktop_entry_at(&entry, &exe));
        let text = std::fs::read_to_string(&entry).unwrap();
        assert!(text.contains("Exec=\"/usr/bin/dalil\" %f"), "{text}");
        assert!(text.contains("Exec=\"/usr/bin/dalil\"\n"), "{text}");
        // Already correct: no further change. PATH lookup stays untouched.
        assert!(!repair_desktop_entry_at(&entry, &exe));
        std::fs::write(&entry, "[Desktop Entry]\nExec=dalil %f\n").unwrap();
        assert!(!repair_desktop_entry_at(&entry, &exe));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
