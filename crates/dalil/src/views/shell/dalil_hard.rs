//! Phase B3 hard/platform UI: Connect to Server + Google Drive through
//! GVfs mounts (browsed as local FUSE paths), saved servers, cloud apps
//! with Hyprland window bringing, the embedded line console (F12; F4 stays
//! the full external terminal), the file picker (portal backend +
//! `--pick-folder`), FileManager1 handling, and the default-file-manager
//! button in Settings. Logic lives in `dalil_core::hard` / `hard_service`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use dalil_core::ToastLevel;
use dalil_core::hard::{self, CloudApp, PickMode, PickRequestData, PickedData};
#[cfg(target_os = "linux")]
use dalil_core::hard_service::{ServiceEvent, ServiceHandle};
use rune::{El, ScrollSpec, Tx, col, el, row};
use rune_kit::ScrollBar as _;

use super::{MenuCmd, MenuItemView};
use crate::i18n::{t, t_args};
use crate::state::AppState;
use crate::theme::{
    self, TYPE_BODY, TYPE_BODY_MEDIUM, TYPE_CAPTION, TYPE_MICRO, TYPE_MONO, TYPE_SMALL,
};
use crate::views::sidebar::{SidebarGlyph, SidebarRowView, SidebarSectionView};
use crate::views::{Ink, glyph, icons, txt};

pub const NETWORK_SECTION_ID: &str = "hard-network";
pub const ROW_CONNECT: &str = "hard:connect";
const ROW_DRIVE_PREFIX: &str = "hard:drive:";
const ROW_SERVER_PREFIX: &str = "hard:server:";
const ROW_CLOUD_PREFIX: &str = "hard:cloud:";
const ROW_MOUNT_PREFIX: &str = "hard:mount:";

pub enum Overlay {
    Connect {
        address: rune::TextEdit,
        name: rune::TextEdit,
    },
    Console,
    Picker,
}

pub struct PickerState {
    pub id: Option<u64>,
    pub mode: PickMode,
    pub title: String,
    pub accept: String,
    pub filters: Vec<hard::PickFilter>,
    pub filter: usize,
    pub cwd: PathBuf,
    pub selected: Vec<PathBuf>,
    pub name: rune::TextEdit,
    pub confirm: Option<(Vec<PathBuf>, Vec<PathBuf>)>,
    #[cfg(target_os = "linux")]
    pub reply: Option<Sender<Option<PickedData>>>,
    /// `--pick-folder FILE` / `--pick-result FILE`: write here, then quit.
    pub result_file: Option<PathBuf>,
    /// `--pick-folder` writes a bare path; portal IPC writes JSON.
    pub result_json: bool,
}

pub struct ConsoleState {
    pub session: Option<hard::ConsoleSession>,
    pub lines: Vec<String>,
    pub input: rune::TextEdit,
    pub history: Vec<String>,
    pub history_index: Option<usize>,
}

impl Default for ConsoleState {
    fn default() -> Self {
        Self {
            session: None,
            lines: Vec::new(),
            input: rune::TextEdit::default(),
            history: Vec::new(),
            history_index: None,
        }
    }
}

enum JobDone {
    Mounted {
        label: String,
        uri: String,
        result: Result<PathBuf, String>,
    },
    Unmounted {
        label: String,
        result: Result<(), String>,
    },
    DefaultManager {
        result: Result<String, String>,
        restored: bool,
    },
    CurrentDefault(Option<String>),
    Quiet,
}

#[derive(Default)]
pub struct HardUi {
    pub overlay: Option<Overlay>,
    pub picker: Option<PickerState>,
    pub console: ConsoleState,
    /// Settings two-step confirmation for the default-manager button.
    pub confirm_default: bool,
    pub current_default: Option<String>,
    pub previous_default: Option<String>,
    #[cfg(target_os = "linux")]
    service: Option<ServiceHandle>,
    service_started: bool,
    installed: bool,
    cloud_apps: Vec<CloudApp>,
    cloud_loaded: bool,
    job_tx: Option<Sender<JobDone>>,
    job_rx: Option<Receiver<JobDone>>,
    rebuilt_at: Option<Instant>,
}

impl HardUi {
    pub fn console_open(&self) -> bool {
        matches!(self.overlay, Some(Overlay::Console))
    }
}

fn home(s: &AppState) -> PathBuf {
    s.home
        .clone()
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_default()
}

fn config_home(s: &AppState) -> PathBuf {
    if let Some(paths) = &s.paths
        && let Some(parent) = paths.config_dir().parent()
    {
        return parent.to_path_buf();
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home(s).join(".config"))
}

fn current_dir(s: &AppState) -> PathBuf {
    s.workspace
        .active_pane()
        .map(|pane| pane.nav.current.clone())
        .unwrap_or_else(|| home(s))
}

fn save_config(s: &mut AppState) {
    if let Some(file) = s.config.as_mut()
        && let Err(error) = file.save()
    {
        s.push_toast(ToastLevel::Error, error.to_string());
    }
}

fn job_sender(s: &mut AppState) -> Sender<JobDone> {
    if s.hard.job_tx.is_none() {
        let (tx, rx) = channel();
        s.hard.job_tx = Some(tx);
        s.hard.job_rx = Some(rx);
    }
    s.hard.job_tx.clone().unwrap()
}

fn spawn_job<F>(s: &mut AppState, work: F)
where
    F: FnOnce() -> JobDone + Send + 'static,
{
    let tx = job_sender(s);
    let wake = s.wake.clone();
    std::thread::spawn(move || {
        let done = work();
        if tx.send(done).is_ok()
            && let Some(wake) = wake
        {
            wake();
        }
    });
}

// ---------------------------------------------------------------------------
// Startup: D-Bus service, CLI picker/settings/properties, sidebar section
// ---------------------------------------------------------------------------

/// Called once after startup install. Starts the FileManager1 + portal
/// service (Linux), applies `--settings` / `--pick-*` / `--properties`,
/// and builds the Network & Cloud sidebar section.
pub fn install(s: &mut AppState, tx: &mut Tx) {
    rebuild_network(s);
    refresh_default_manager(s);
    #[cfg(target_os = "linux")]
    start_service(s);
    let cli = crate::cli().clone();
    if cli.settings {
        super::preferences::launch(s, tx, false);
    }
    if let Some(path) = &cli.properties {
        show_properties(s, std::slice::from_ref(path));
    }
    if let Some(out) = &cli.pick_folder {
        let start = cli
            .pick_start
            .clone()
            .filter(|dir| dir.is_dir())
            .unwrap_or_else(|| home(s));
        start_picker(
            s,
            PickerState {
                id: None,
                mode: PickMode::Folder,
                title: PickMode::Folder.default_title().into(),
                accept: PickMode::Folder.default_accept().into(),
                filters: Vec::new(),
                filter: 0,
                cwd: start,
                selected: Vec::new(),
                name: rune::TextEdit::default(),
                confirm: None,
                #[cfg(target_os = "linux")]
                reply: None,
                result_file: Some(out.clone()),
                result_json: false,
            },
        );
    }
    if let (Some(request_file), Some(result_file)) = (&cli.pick_request, &cli.pick_result) {
        match std::fs::read_to_string(request_file)
            .ok()
            .and_then(|text| serde_json::from_str::<PickRequestData>(&text).ok())
        {
            Some(request) => {
                let cwd = request
                    .current_folder
                    .clone()
                    .filter(|dir| dir.is_dir())
                    .unwrap_or_else(|| home(s));
                let name = match &request.mode {
                    PickMode::Save { name } => name.clone(),
                    _ => String::new(),
                };
                start_picker(
                    s,
                    PickerState {
                        id: None,
                        mode: request.mode,
                        title: request.title,
                        accept: request.accept,
                        filters: request.filters,
                        filter: request.current_filter,
                        cwd,
                        selected: Vec::new(),
                        name: rune::TextEdit::new(name),
                        confirm: None,
                        #[cfg(target_os = "linux")]
                        reply: None,
                        result_file: Some(result_file.clone()),
                        result_json: true,
                    },
                );
            }
            None => {
                // Unreadable request: answer "cancelled" and quit.
                let _ = std::fs::write(result_file, "null");
                tx.quit();
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn start_service(s: &mut AppState) {
    if s.hard.service_started || std::env::var_os("DALIL_NO_SERVICE").is_some() {
        return;
    }
    s.hard.service_started = true;
    let picker_apps = s
        .config
        .as_ref()
        .map(|file| file.config().picker.apps.clone())
        .unwrap_or_default();
    let wake = s.wake.clone();
    match dalil_core::hard_service::start_service(picker_apps, move || {
        if let Some(wake) = &wake {
            wake();
        }
    }) {
        Ok(handle) => {
            tracing::info!(
                file_manager1 = handle.file_manager1,
                portal = handle.portal,
                "dalil D-Bus service started"
            );
            s.hard.service = Some(handle);
        }
        Err(error) => {
            tracing::warn!(%error, "dalil D-Bus service unavailable");
        }
    }
}

pub fn refresh_default_manager(s: &mut AppState) {
    s.hard.previous_default = hard::read_previous_manager(&config_home(s));
    spawn_job(s, || {
        JobDone::CurrentDefault(hard::current_default_manager())
    });
}

// ---------------------------------------------------------------------------
// Network & Cloud sidebar section
// ---------------------------------------------------------------------------

pub fn rebuild_network(s: &mut AppState) {
    let home = home(s);
    if home.as_os_str().is_empty() {
        return;
    }
    s.hard.rebuilt_at = Some(Instant::now());
    if !s.hard.cloud_loaded {
        s.hard.cloud_loaded = true;
        s.hard.cloud_apps = hard::discover_cloud_apps(&hard::xdg_app_dirs(&home));
    }
    let running = if hard::hypr_available() {
        hard::hypr_clients()
    } else {
        Vec::new()
    };
    let mut rows: Vec<SidebarRowView> = Vec::new();
    rows.push(SidebarRowView {
        id: ROW_CONNECT.into(),
        label: t("hard.connect_server"),
        glyph: SidebarGlyph::Globe,
        ..SidebarRowView::default()
    });
    for account in hard::google_drive_accounts(&config_home(s)) {
        rows.push(SidebarRowView {
            id: format!("{ROW_DRIVE_PREFIX}{}", account.identity),
            label: format!("{} — {}", t("hard.google_drive"), account.label()),
            glyph: SidebarGlyph::Cloud,
            tooltip: Some(account.drive_uri()),
            ..SidebarRowView::default()
        });
    }
    let root = hard::session_gvfs_root(&home);
    for mount in hard::list_remote_mounts(&root) {
        rows.push(SidebarRowView {
            id: format!("{ROW_MOUNT_PREFIX}{}", mount.path.display()),
            label: mount.label.clone(),
            glyph: SidebarGlyph::Drive,
            detail: Some(mount.scheme.clone()),
            tooltip: Some(mount.path.display().to_string()),
            ..SidebarRowView::default()
        });
    }
    if let Some(file) = &s.config {
        for server in &file.config().servers.saved {
            rows.push(SidebarRowView {
                id: format!("{ROW_SERVER_PREFIX}{}", server.uri),
                label: server.name.clone(),
                glyph: SidebarGlyph::Globe,
                tooltip: Some(server.uri.clone()),
                ..SidebarRowView::default()
            });
        }
    }
    for app in &s.hard.cloud_apps {
        let is_running =
            hard::find_cloud_window(&running, &app.name, app.wm_class.as_deref()).is_some();
        rows.push(SidebarRowView {
            id: format!("{ROW_CLOUD_PREFIX}{}", app.name),
            label: app.name.clone(),
            glyph: SidebarGlyph::Cloud,
            detail: is_running.then(|| t("hard.cloud_running")),
            tooltip: Some(app.desktop_id.clone()),
            ..SidebarRowView::default()
        });
    }
    let title = t("hard.network_cloud");
    if let Some(section) = s
        .shell
        .sidebar
        .sections
        .iter_mut()
        .find(|sec| sec.id == NETWORK_SECTION_ID)
    {
        section.title = title;
        section.rows = rows;
        section.hidden = false;
    } else {
        // After Places when present, else near the top.
        let insert_at = s
            .shell
            .sidebar
            .sections
            .iter()
            .position(|sec| sec.id == super::dalil_medium::PLACES_SECTION_ID)
            .map(|index| index + 1)
            .unwrap_or_else(|| s.shell.sidebar.sections.len().min(2));
        s.shell.sidebar.sections.insert(
            insert_at,
            SidebarSectionView {
                id: NETWORK_SECTION_ID.into(),
                title,
                icon: None,
                color: None,
                hidden: false,
                collapsed: false,
                rows,
            },
        );
    }
}

pub fn is_hard_row(row_id: &str) -> bool {
    row_id == ROW_CONNECT
        || row_id.starts_with(ROW_DRIVE_PREFIX)
        || row_id.starts_with(ROW_SERVER_PREFIX)
        || row_id.starts_with(ROW_CLOUD_PREFIX)
        || row_id.starts_with(ROW_MOUNT_PREFIX)
}

pub fn activate_row(s: &mut AppState, row_id: &str) {
    if row_id == ROW_CONNECT {
        open_connect(s);
    } else if let Some(account) = row_id.strip_prefix(ROW_DRIVE_PREFIX) {
        connect_uri(s, &hard::google_drive_uri(account));
    } else if let Some(uri) = row_id.strip_prefix(ROW_SERVER_PREFIX) {
        connect_uri(s, uri);
    } else if let Some(path) = row_id.strip_prefix(ROW_MOUNT_PREFIX) {
        s.navigate(path.to_owned());
    } else if let Some(name) = row_id.strip_prefix(ROW_CLOUD_PREFIX) {
        open_cloud_app(s, name);
    }
}

/// Hyprland: bring the app's window to Dalil's workspace; otherwise launch.
pub fn open_cloud_app(s: &mut AppState, name: &str) {
    let Some(app) = s
        .hard
        .cloud_apps
        .iter()
        .find(|app| app.name == name)
        .cloned()
    else {
        return;
    };
    let label = app.name.clone();
    spawn_job(s, move || {
        let brought =
            hard::hypr_bring_cloud_window(&app.name, app.wm_class.as_deref()).unwrap_or(false);
        if !brought && let Some((program, args)) = app.exec.split_first() {
            let _ = std::process::Command::new(program)
                .args(args)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
        }
        let _ = label;
        JobDone::Quiet
    });
}

// ---------------------------------------------------------------------------
// Connect to Server / Google Drive mounting
// ---------------------------------------------------------------------------

pub fn open_connect(s: &mut AppState) {
    s.hard.overlay = Some(Overlay::Connect {
        address: rune::TextEdit::default(),
        name: rune::TextEdit::default(),
    });
}

pub fn close_overlay(s: &mut AppState) {
    s.hard.overlay = None;
}

pub fn connect_uri(s: &mut AppState, uri: &str) {
    let address = match hard::parse_remote_address(uri) {
        Ok(address) => address,
        Err(_) => {
            s.push_toast(ToastLevel::Warning, t("hard.connect_bad_address"));
            return;
        }
    };
    if address.had_password {
        s.push_toast(ToastLevel::Warning, t("hard.connect_password_stripped"));
    }
    if !hard::gio_available() {
        s.push_toast(ToastLevel::Error, t("hard.gio_missing"));
        return;
    }
    let backends = hard::gvfs_backends();
    if !backends.is_empty()
        && !backends
            .iter()
            .any(|backend| backend == hard::backend_for_scheme(&address.scheme))
    {
        s.push_toast(
            ToastLevel::Error,
            t_args(
                "hard.backend_missing",
                &[("scheme", address.scheme.clone())],
            ),
        );
        return;
    }
    let label = address.label();
    s.push_toast(
        ToastLevel::Info,
        t_args("hard.connecting", &[("target", label.clone())]),
    );
    let root = hard::session_gvfs_root(&home(s));
    let uri = address.uri.clone();
    spawn_job(s, move || {
        let result = hard::mount_remote(&root, &address);
        JobDone::Mounted { label, uri, result }
    });
}

fn connect_submit(s: &mut AppState) {
    let Some(Overlay::Connect { address, .. }) = &s.hard.overlay else {
        return;
    };
    let uri = address.text.trim().to_owned();
    s.hard.overlay = None;
    connect_uri(s, &uri);
}

fn save_server_submit(s: &mut AppState) {
    let Some(Overlay::Connect { address, name }) = &s.hard.overlay else {
        return;
    };
    let (uri, name) = (address.text.trim().to_owned(), name.text.trim().to_owned());
    let mut saved = false;
    if let Some(file) = s.config.as_mut() {
        saved = file.config_mut().servers.upsert(&name, &uri).is_ok();
    }
    if saved {
        save_config(s);
        rebuild_network(s);
    } else {
        s.push_toast(ToastLevel::Warning, t("hard.connect_bad_address"));
    }
}

fn remove_server(s: &mut AppState, uri: &str) {
    if let Some(file) = s.config.as_mut() {
        file.config_mut().servers.remove(uri);
    }
    save_config(s);
    rebuild_network(s);
}

fn unmount(s: &mut AppState, path: &Path, label: &str) {
    let path = path.to_path_buf();
    let label = label.to_owned();
    spawn_job(s, move || {
        let result = hard::unmount_remote(&path);
        JobDone::Unmounted { label, result }
    });
}

fn open_online_accounts(s: &mut AppState) {
    let spawned = std::process::Command::new("gnome-control-center")
        .arg("online-accounts")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .is_ok();
    if !spawned {
        s.push_toast(ToastLevel::Warning, t("hard.google_no_account"));
    }
}

/// GVfs needs a password: run the same `gio mount` in a real terminal so
/// the user types it there (it goes to GVfs/Keyring, never to Dalil).
fn mount_in_terminal(s: &mut AppState, uri: &str) {
    let dir = current_dir(s);
    let configured = s.config.as_ref().and_then(|file| {
        file.config()
            .navigation
            .terminal_command()
            .map(str::to_owned)
    });
    let terminal_env = std::env::var("TERMINAL").ok();
    let path_env = std::env::var("PATH").unwrap_or_default();
    let uri = uri.to_owned();
    std::thread::spawn(move || {
        if let Some(terminal) =
            dalil_core::terminal::detect(configured.as_deref(), terminal_env.as_deref(), &path_env)
        {
            let command = hard::gio_mount_argv(&uri);
            let argv = terminal.argv_for_command(&dir, &command);
            let _ = dalil_core::terminal::spawn(&argv, &dir);
        }
    });
}

// ---------------------------------------------------------------------------
// Embedded console (F12)
// ---------------------------------------------------------------------------

pub fn toggle_console(s: &mut AppState) {
    if matches!(s.hard.overlay, Some(Overlay::Console)) {
        s.hard.overlay = None;
        return;
    }
    if s.hard.console.session.is_none() {
        let cwd = current_dir(s);
        match hard::ConsoleSession::start(&cwd) {
            Ok(session) => {
                s.hard.console.lines.push(cwd.display().to_string());
                s.hard.console.session = Some(session);
            }
            Err(error) => {
                s.push_toast(ToastLevel::Error, error);
                return;
            }
        }
    }
    s.hard.overlay = Some(Overlay::Console);
}

fn console_run(s: &mut AppState) {
    let command = s.hard.console.input.text.trim().to_owned();
    if command.is_empty() {
        return;
    }
    s.hard.console.input = rune::TextEdit::default();
    s.hard.console.history.push(command.clone());
    s.hard.console.history_index = None;
    let cwd = s
        .hard
        .console
        .session
        .as_ref()
        .map(|session| session.cwd.display().to_string())
        .unwrap_or_default();
    s.hard.console.lines.push(format!("{cwd} $ {command}"));
    if command == "clear" {
        s.hard.console.lines.clear();
        return;
    }
    if command == "exit" {
        s.hard.console.session = None;
        s.hard.overlay = None;
        return;
    }
    if let Some(session) = s.hard.console.session.as_mut()
        && let Err(error) = session.run(&command)
    {
        s.hard.console.lines.push(error);
        s.hard.console.session = None;
    }
}

pub(super) fn console_history(s: &mut AppState, delta: isize) {
    let history = &s.hard.console.history;
    if history.is_empty() {
        return;
    }
    let index = match s.hard.console.history_index {
        None if delta < 0 => history.len() - 1,
        None => return,
        Some(index) => {
            let next = index as isize + delta;
            if next < 0 || next as usize >= history.len() {
                if delta > 0 {
                    s.hard.console.history_index = None;
                    s.hard.console.input = rune::TextEdit::default();
                }
                return;
            }
            next as usize
        }
    };
    s.hard.console.history_index = Some(index);
    s.hard.console.input = rune::TextEdit::new(history[index].clone());
}

// ---------------------------------------------------------------------------
// File picker
// ---------------------------------------------------------------------------

pub fn start_picker(s: &mut AppState, picker: PickerState) {
    s.hard.picker = Some(picker);
    s.hard.overlay = Some(Overlay::Picker);
}

fn picker_entries(s: &AppState, picker: &PickerState) -> Vec<(PathBuf, bool)> {
    let filter = picker.filters.get(picker.filter);
    let mut entries: Vec<(PathBuf, bool)> = std::fs::read_dir(&picker.cwd)
        .map(|read| {
            read.filter_map(Result::ok)
                .filter_map(|entry| {
                    let path = entry.path();
                    let is_dir = path.is_dir();
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if !s.show_hidden && name.starts_with('.') {
                        return None;
                    }
                    let shown = match filter {
                        Some(filter) => filter.shows(&picker.mode, &name, is_dir, || {
                            mime_guess::from_path(&path)
                                .first_raw()
                                .unwrap_or("application/octet-stream")
                                .to_owned()
                        }),
                        None => is_dir || picker.mode.shows_files(),
                    };
                    shown.then_some((path, is_dir))
                })
                .collect()
        })
        .unwrap_or_default();
    entries.sort_by(|a, b| {
        b.1.cmp(&a.1).then_with(|| {
            a.0.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
                .cmp(
                    &b.0.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase(),
                )
        })
    });
    entries.truncate(500);
    entries
}

fn picker_click(s: &mut AppState, path: PathBuf, is_dir: bool) {
    let Some(picker) = s.hard.picker.as_mut() else {
        return;
    };
    if is_dir && matches!(picker.mode, PickMode::Open { .. } | PickMode::Save { .. }) {
        picker.cwd = path;
        picker.selected.clear();
        return;
    }
    if let Some(index) = picker.selected.iter().position(|p| p == &path) {
        picker.selected.remove(index);
    } else {
        if matches!(picker.mode, PickMode::Open { multiple: false }) {
            picker.selected.clear();
        }
        picker.selected.push(path);
    }
}

fn picker_up(s: &mut AppState) {
    if let Some(picker) = s.hard.picker.as_mut()
        && let Some(parent) = picker.cwd.parent().map(Path::to_path_buf)
    {
        picker.cwd = parent;
        picker.selected.clear();
    }
}

fn picker_cycle_filter(s: &mut AppState) {
    if let Some(picker) = s.hard.picker.as_mut()
        && !picker.filters.is_empty()
    {
        picker.filter = (picker.filter + 1) % picker.filters.len();
        picker.selected.clear();
    }
}

pub fn picker_accept(s: &mut AppState, tx: &mut Tx) {
    let Some(picker) = s.hard.picker.as_ref() else {
        return;
    };
    if let Some((paths, _)) = &picker.confirm {
        let paths = paths.clone();
        picker_finish(s, Some(paths), tx);
        return;
    }
    let selection: Vec<(PathBuf, bool)> = picker
        .selected
        .iter()
        .map(|path| (path.clone(), path.is_dir()))
        .collect();
    let choice = hard::pick_choose(
        &picker.mode,
        Some(&picker.cwd),
        &selection,
        &picker.name.text,
        &home(s),
    );
    match choice {
        hard::PickChoice::Done(paths) => picker_finish(s, Some(paths), tx),
        hard::PickChoice::Enter(dir) => {
            if let Some(picker) = s.hard.picker.as_mut() {
                picker.cwd = dir;
                picker.selected.clear();
            }
        }
        hard::PickChoice::Confirm(paths, taken) => {
            if let Some(picker) = s.hard.picker.as_mut() {
                picker.confirm = Some((paths, taken));
            }
        }
        hard::PickChoice::Problem(code) => {
            s.push_toast(
                ToastLevel::Warning,
                t(&format!("hard.picker_problem_{}", code.replace('-', "_"))),
            );
        }
    }
}

pub fn picker_cancel(s: &mut AppState, tx: &mut Tx) {
    if let Some(picker) = s.hard.picker.as_mut()
        && picker.confirm.is_some()
    {
        picker.confirm = None;
        return;
    }
    picker_finish(s, None, tx);
}

fn picker_finish(s: &mut AppState, paths: Option<Vec<PathBuf>>, tx: &mut Tx) {
    let Some(picker) = s.hard.picker.take() else {
        return;
    };
    s.hard.overlay = None;
    #[cfg(target_os = "linux")]
    if let Some(reply) = picker.reply {
        let picked = paths.clone().map(|paths| PickedData {
            paths,
            filter: (!picker.filters.is_empty()).then_some(picker.filter),
        });
        let _ = reply.send(picked);
    }
    if let Some(result_file) = picker.result_file {
        if picker.result_json {
            let picked = paths.map(|paths| PickedData {
                paths,
                filter: (!picker.filters.is_empty()).then_some(picker.filter),
            });
            let text = serde_json::to_string(&picked).unwrap_or_else(|_| "null".into());
            let _ = std::fs::write(&result_file, text);
        } else {
            let text = paths
                .and_then(|paths| paths.into_iter().next())
                .map(|path| path.display().to_string())
                .unwrap_or_default();
            let _ = std::fs::write(&result_file, text);
        }
        tx.quit();
    }
}

// ---------------------------------------------------------------------------
// Default file manager (Settings button with confirmation)
// ---------------------------------------------------------------------------

pub fn make_default_manager(s: &mut AppState) {
    s.hard.confirm_default = false;
    let config_home = config_home(s);
    spawn_job(s, move || JobDone::DefaultManager {
        result: hard::make_dalil_default(&config_home),
        restored: false,
    });
}

pub fn restore_default_manager(s: &mut AppState) {
    let config_home = config_home(s);
    spawn_job(s, move || JobDone::DefaultManager {
        result: hard::restore_previous_manager(&config_home),
        restored: true,
    });
}

// ---------------------------------------------------------------------------
// Service events (FileManager1 / portal) + poll
// ---------------------------------------------------------------------------

fn show_folders(s: &mut AppState, paths: &[PathBuf]) {
    for (index, path) in paths.iter().enumerate() {
        let dir = if path.is_dir() {
            path.clone()
        } else {
            path.parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| home(s))
        };
        if index == 0 {
            s.navigate(dir.display().to_string());
        } else {
            s.workspace.open_tab(dir, dalil_core::ViewMode::Details);
            s.sync_shell();
        }
    }
}

fn show_items(s: &mut AppState, paths: &[PathBuf]) {
    let mut seen = std::collections::HashSet::new();
    let parents: Vec<PathBuf> = paths
        .iter()
        .filter_map(|path| path.parent().map(Path::to_path_buf))
        .filter(|parent| seen.insert(parent.clone()))
        .collect();
    show_folders(s, &parents);
}

fn show_properties(s: &mut AppState, paths: &[PathBuf]) {
    if let Some(first) = paths.first()
        && let Some(parent) = first.parent()
    {
        s.navigate(parent.display().to_string());
    }
    super::properties::open_properties(s, paths.to_vec());
}

#[cfg(target_os = "linux")]
fn handle_service_event(s: &mut AppState, event: ServiceEvent) {
    match event {
        ServiceEvent::ShowFolders(paths) => show_folders(s, &paths),
        ServiceEvent::ShowItems(paths) => show_items(s, &paths),
        ServiceEvent::ShowProperties(paths) => show_properties(s, &paths),
        ServiceEvent::Pick { id, request, reply } => {
            let cwd = request
                .current_folder
                .clone()
                .filter(|dir| dir.is_dir())
                .unwrap_or_else(|| current_dir(s));
            let name = match &request.mode {
                PickMode::Save { name } => name.clone(),
                _ => String::new(),
            };
            start_picker(
                s,
                PickerState {
                    id: Some(id),
                    mode: request.mode,
                    title: request.title,
                    accept: request.accept,
                    filters: request.filters,
                    filter: request.current_filter,
                    cwd,
                    selected: Vec::new(),
                    name: rune::TextEdit::new(name),
                    confirm: None,
                    reply: Some(reply),
                    result_file: None,
                    result_json: false,
                },
            );
        }
        ServiceEvent::PickCancelled(id) => {
            if s.hard.picker.as_ref().and_then(|picker| picker.id) == Some(id) {
                // Answer the waiting portal call as cancelled.
                let picker = s.hard.picker.take().unwrap();
                s.hard.overlay = None;
                if let Some(reply) = picker.reply {
                    let _ = reply.send(None);
                }
            }
        }
    }
}

pub fn poll(s: &mut AppState, tx: &mut Tx) -> bool {
    let mut changed = false;
    // One-time install after deferred startup (config/paths loaded).
    // Headless scenes preset Ready with no config/paths and must stay pure.
    if !s.hard.installed
        && s.startup == crate::state::Startup::Ready
        && (s.config.is_some() || s.paths.is_some())
    {
        s.hard.installed = true;
        install(s, tx);
        changed = true;
    }
    // Job results.
    let mut done = Vec::new();
    if let Some(rx) = &s.hard.job_rx {
        while let Ok(job) = rx.try_recv() {
            done.push(job);
        }
    }
    for job in done {
        changed = true;
        match job {
            JobDone::Mounted { label, uri, result } => match result {
                Ok(path) => {
                    s.push_toast(
                        ToastLevel::Success,
                        t_args("hard.connected", &[("target", label)]),
                    );
                    s.hard.overlay = None;
                    rebuild_network(s);
                    s.navigate(path.display().to_string());
                }
                Err(error) if hard::needs_credentials(&error) => {
                    s.push_toast(ToastLevel::Warning, t("hard.connect_needs_password"));
                    mount_in_terminal(s, &uri);
                }
                Err(error) => {
                    s.push_toast(
                        ToastLevel::Error,
                        t_args("hard.connect_failed", &[("error", error)]),
                    );
                }
            },
            JobDone::Unmounted { label, result } => match result {
                Ok(()) => {
                    if !label.is_empty() {
                        s.push_toast(
                            ToastLevel::Success,
                            t_args("hard.unmounted", &[("target", label)]),
                        );
                    }
                    rebuild_network(s);
                }
                Err(error) => s.push_toast(ToastLevel::Error, error),
            },
            JobDone::DefaultManager { result, restored } => match result {
                Ok(name) => {
                    s.hard.current_default = Some(name.clone());
                    s.hard.previous_default = hard::read_previous_manager(&config_home(s));
                    s.push_toast(
                        ToastLevel::Success,
                        if restored {
                            t_args("hard.default_fm_restored", &[("name", name)])
                        } else {
                            t("hard.default_fm_done")
                        },
                    );
                }
                Err(error) => s.push_toast(
                    ToastLevel::Error,
                    t_args("hard.default_fm_failed", &[("error", error)]),
                ),
            },
            JobDone::CurrentDefault(current) => {
                s.hard.current_default = current;
            }
            JobDone::Quiet => {}
        }
    }
    // D-Bus service events.
    #[cfg(target_os = "linux")]
    {
        let mut events = Vec::new();
        if let Some(service) = &s.hard.service {
            while let Ok(event) = service.events.try_recv() {
                events.push(event);
            }
        }
        for event in events {
            changed = true;
            handle_service_event(s, event);
        }
    }
    // Console output.
    if let Some(session) = s.hard.console.session.as_mut() {
        let mut lines = Vec::new();
        while let Ok(line) = session.output.try_recv() {
            lines.push(line);
        }
        if !lines.is_empty() {
            changed = true;
            s.hard.console.lines.extend(lines);
            let excess = s.hard.console.lines.len().saturating_sub(500);
            if excess > 0 {
                s.hard.console.lines.drain(..excess);
            }
        }
        if matches!(s.hard.overlay, Some(Overlay::Console)) {
            tx.wake_after(Duration::from_millis(120));
        }
    }
    // Mounts/cloud running state drift outside Dalil: refresh occasionally.
    if s.hard
        .rebuilt_at
        .is_some_and(|at| at.elapsed() > Duration::from_secs(10))
        && s.startup == crate::state::Startup::Ready
    {
        rebuild_network(s);
        changed = true;
    }
    if s.hard.rebuilt_at.is_some() {
        tx.wake_after(Duration::from_secs(10));
    }
    changed
}

// ---------------------------------------------------------------------------
// Context menu + command palette entries
// ---------------------------------------------------------------------------

pub fn context_entries(s: &AppState, selection: usize) -> Vec<MenuItemView> {
    if selection != 0 {
        return Vec::new();
    }
    let entry = |key: &str, label: String, shortcut: Option<&str>, cmd: MenuCmd| {
        super::keys::menu_entry(key, label, shortcut, true, false, false, cmd)
    };
    let _ = s;
    vec![
        entry(
            "connect-server",
            t("hard.connect_server"),
            None,
            MenuCmd::ConnectServer,
        ),
        entry(
            "embedded-terminal",
            t("hard.terminal_panel"),
            Some("F12"),
            MenuCmd::EmbeddedTerminal,
        ),
    ]
}

// ---------------------------------------------------------------------------
// Views
// ---------------------------------------------------------------------------

fn action_button(
    key: &str,
    label: String,
    p: &theme::Palette,
    primary: bool,
    action: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    row()
        .key(key.to_owned())
        .px(12.0)
        .py(7.0)
        .center()
        .radius(theme::RADIUS_MD)
        .fill(if primary {
            p.accent.ink()
        } else {
            p.surface_overlay.ink()
        })
        .border(1.0, p.border.ink())
        .hover_fill(p.surface_hover.ink())
        .focusable(true)
        .role("button")
        .label(label.clone())
        .on_press(move |s: &mut AppState, tx: &mut Tx| action(s, tx))
        .child(txt(
            label,
            TYPE_SMALL,
            if primary {
                p.text_on_accent.ink()
            } else {
                p.text_primary.ink()
            },
        ))
}

fn panel(p: &theme::Palette, width: f32, content: El) -> El {
    el().key("hard/overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .child(
            el().key("hard/scrim")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(p.scrim.ink())
                .on_press(|s: &mut AppState, tx: &mut Tx| {
                    if s.hard.picker.is_some() {
                        picker_cancel(s, tx);
                    } else {
                        close_overlay(s);
                    }
                }),
        )
        .child(
            col()
                .key("hard/panel")
                .w(width)
                .max_h(680.0)
                .radius(theme::RADIUS_LG)
                .fill(p.surface.ink())
                .border(1.0, p.border.ink())
                .child(content),
        )
}

fn overlay_header(title: String, p: &theme::Palette) -> El {
    row()
        .key("hard/overlay-header")
        .w_full()
        .px(18.0)
        .pt(16.0)
        .pb(10.0)
        .gap(10.0)
        .center_y()
        .child(txt(title, TYPE_BODY_MEDIUM, p.text_primary.ink()))
        .child(el().grow(1.0))
        .child(
            row()
                .key("hard/close")
                .size(28.0, 28.0)
                .center()
                .radius(7.0)
                .fill(p.surface_overlay.ink())
                .border(1.0, p.border.ink())
                .focusable(true)
                .role("button")
                .label(t("common.close"))
                .on_press(|s: &mut AppState, tx: &mut Tx| {
                    if s.hard.picker.is_some() {
                        picker_cancel(s, tx);
                    } else {
                        close_overlay(s);
                    }
                })
                .child(glyph(&icons::CLOSE, 13.0, p.text_primary.ink())),
        )
}

fn text_field(
    key: &'static str,
    placeholder: String,
    p: &theme::Palette,
    edit: &rune::TextEdit,
    get: fn(&mut AppState) -> Option<&mut rune::TextEdit>,
    submit: fn(&mut AppState, &mut Tx),
) -> El {
    rune::text_input(edit, TYPE_BODY.rune())
        .key(key)
        .grow(1.0)
        .min_w(0.0)
        .h(34.0)
        .single_line()
        .placeholder(placeholder.clone(), p.text_muted.ink())
        .label(placeholder)
        .color(p.text_primary.ink())
        .on_edit_opt(move |s: &mut AppState| get(s))
        .on_submit(move |s: &mut AppState, tx: &mut Tx| submit(s, tx))
}

fn section_label(label: String, p: &theme::Palette) -> El {
    txt(label, TYPE_MICRO, p.text_muted.ink())
}

pub(super) fn overlay_view(s: &AppState, appearance: theme::Appearance) -> Option<El> {
    let p = appearance.palette();
    match s.hard.overlay.as_ref()? {
        Overlay::Connect { address, name } => Some(connect_overlay(s, address, name, &p)),
        Overlay::Console => Some(console_overlay(s, &p)),
        Overlay::Picker => Some(picker_overlay(s, &p)),
    }
}

fn connect_overlay(
    s: &AppState,
    address: &rune::TextEdit,
    name: &rune::TextEdit,
    p: &theme::Palette,
) -> El {
    let home = home(s);
    let mut body = col()
        .key("hard/connect")
        .w_full()
        .px(18.0)
        .pb(18.0)
        .gap(10.0)
        .child(overlay_header(t("hard.connect_title"), p))
        .child(txt(
            t("hard.connect_hint"),
            TYPE_SMALL,
            p.text_secondary.ink(),
        ))
        .child(text_field(
            "hard/connect-address",
            t("hard.connect_address"),
            p,
            address,
            |s| match &mut s.hard.overlay {
                Some(Overlay::Connect { address, .. }) => Some(address),
                _ => None,
            },
            |s, _| connect_submit(s),
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(text_field(
                    "hard/connect-name",
                    t("hard.connect_name"),
                    p,
                    name,
                    |s| match &mut s.hard.overlay {
                        Some(Overlay::Connect { name, .. }) => Some(name),
                        _ => None,
                    },
                    |s, _| connect_submit(s),
                ))
                .child(action_button(
                    "hard/connect-save",
                    t("hard.save_server"),
                    p,
                    false,
                    |s, _| save_server_submit(s),
                ))
                .child(action_button(
                    "hard/connect-go",
                    t("hard.connect"),
                    p,
                    true,
                    |s, _| connect_submit(s),
                )),
        );
    if !hard::gio_available() {
        body = body.child(txt(t("hard.gio_missing"), TYPE_SMALL, p.warning.ink()));
    }
    // Google Drive: the user's own GOA accounts.
    body = body.child(section_label(t("hard.google_drive"), p));
    body = body.child(
        txt(
            t("hard.google_drive_hint"),
            TYPE_CAPTION,
            p.text_muted.ink(),
        )
        .wrap()
        .min_w(0.0)
        .grow(1.0),
    );
    let accounts = hard::google_drive_accounts(&config_home(s));
    if accounts.is_empty() {
        body = body.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    txt(
                        t("hard.google_no_account"),
                        TYPE_SMALL,
                        p.text_secondary.ink(),
                    )
                    .wrap()
                    .min_w(0.0)
                    .grow(1.0),
                )
                .child(action_button(
                    "hard/google-settings",
                    t("hard.google_open_settings"),
                    p,
                    false,
                    |s, _| open_online_accounts(s),
                )),
        );
    } else {
        for account in accounts {
            let uri = account.drive_uri();
            body = body.child(
                row()
                    .key(format!("hard/drive/{}", account.identity))
                    .w_full()
                    .px(12.0)
                    .py(8.0)
                    .gap(10.0)
                    .center_y()
                    .radius(theme::RADIUS_MD)
                    .fill(p.surface_overlay.ink())
                    .border(1.0, p.border_subtle.ink())
                    .hover_fill(p.surface_hover.ink())
                    .focusable(true)
                    .role("button")
                    .label(account.label())
                    .on_press(move |s: &mut AppState, _: &mut Tx| {
                        s.hard.overlay = None;
                        connect_uri(s, &uri);
                    })
                    .child(glyph(&icons::CLOUD, 16.0, p.text_secondary.ink()))
                    .child(txt(account.label(), TYPE_BODY, p.text_primary.ink()).grow(1.0)),
            );
        }
    }
    // Mounted locations with unmount.
    let mounts = hard::list_remote_mounts(&hard::session_gvfs_root(&home));
    if !mounts.is_empty() {
        body = body.child(section_label(t("hard.mounted"), p));
        for mount in mounts {
            let path = mount.path.clone();
            let label = mount.label.clone();
            let open_path = mount.path.clone();
            body = body.child(
                row()
                    .key(format!("hard/mount/{}", mount.dir_name))
                    .w_full()
                    .px(12.0)
                    .py(8.0)
                    .gap(10.0)
                    .center_y()
                    .radius(theme::RADIUS_MD)
                    .fill(p.surface_overlay.ink())
                    .border(1.0, p.border_subtle.ink())
                    .child(glyph(&icons::DRIVE, 16.0, p.text_secondary.ink()))
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(
                                txt(mount.label.clone(), TYPE_BODY, p.text_primary.ink())
                                    .truncate(),
                            )
                            .child(
                                txt(mount.scheme.clone(), TYPE_CAPTION, p.text_muted.ink())
                                    .truncate(),
                            ),
                    )
                    .child(action_button(
                        &format!("hard/mount-open/{}", mount.dir_name),
                        t("hard.connect"),
                        p,
                        false,
                        move |s, _| {
                            s.hard.overlay = None;
                            s.navigate(open_path.display().to_string());
                        },
                    ))
                    .child(action_button(
                        &format!("hard/mount-unmount/{}", mount.dir_name),
                        t("hard.unmount"),
                        p,
                        false,
                        move |s, _| unmount(s, &path, &label),
                    )),
            );
        }
    }
    // Saved servers.
    let saved = s
        .config
        .as_ref()
        .map(|file| file.config().servers.saved.clone())
        .unwrap_or_default();
    if !saved.is_empty() {
        body = body.child(section_label(t("hard.saved_servers"), p));
        for server in saved {
            let uri = server.uri.clone();
            let remove_uri = server.uri.clone();
            body = body.child(
                row()
                    .key(format!("hard/server/{}", server.uri))
                    .w_full()
                    .px(12.0)
                    .py(8.0)
                    .gap(10.0)
                    .center_y()
                    .radius(theme::RADIUS_MD)
                    .fill(p.surface_overlay.ink())
                    .border(1.0, p.border_subtle.ink())
                    .child(glyph(&icons::GLOBE, 16.0, p.text_secondary.ink()))
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(
                                txt(server.name.clone(), TYPE_BODY, p.text_primary.ink())
                                    .truncate(),
                            )
                            .child(
                                txt(server.uri.clone(), TYPE_CAPTION, p.text_muted.ink())
                                    .truncate(),
                            ),
                    )
                    .child(action_button(
                        &format!("hard/server-connect/{}", server.uri),
                        t("hard.connect"),
                        p,
                        false,
                        move |s, _| {
                            s.hard.overlay = None;
                            connect_uri(s, &uri);
                        },
                    ))
                    .child(action_button(
                        &format!("hard/server-remove/{}", server.uri),
                        t("hard.remove_server"),
                        p,
                        false,
                        move |s, _| remove_server(s, &remove_uri),
                    )),
            );
        }
    }
    panel(
        p,
        560.0,
        col()
            .key("hard/connect-scroll")
            .w_full()
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(body)
            .scroll_bar_styled(p.scroll_bar_style()),
    )
}

fn console_overlay(s: &AppState, p: &theme::Palette) -> El {
    let mut lines = col().key("hard/console-lines").w_full().gap(1.0);
    for line in s.hard.console.lines.iter().rev().take(200).rev() {
        lines = lines.child(
            txt(
                if line.is_empty() {
                    " ".into()
                } else {
                    line.clone()
                },
                TYPE_MONO,
                p.text_primary.ink(),
            )
            .truncate(),
        );
    }
    let body = col()
        .key("hard/console")
        .w_full()
        .px(18.0)
        .pb(18.0)
        .gap(10.0)
        .child(overlay_header(t("hard.terminal_panel"), p))
        .child(txt(
            t("hard.terminal_hint"),
            TYPE_CAPTION,
            p.text_muted.ink(),
        ))
        .child(
            col()
                .w_full()
                .h(320.0)
                .min_h(0.0)
                .px(10.0)
                .py(8.0)
                .radius(theme::RADIUS_MD)
                .fill(p.surface_overlay.ink())
                .border(1.0, p.border_subtle.ink())
                .scroll(ScrollSpec { stick_bottom: true })
                .child(lines)
                .scroll_bar_styled(p.scroll_bar_style()),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(text_field(
                    "hard/console-input",
                    t("hard.terminal_command"),
                    p,
                    &s.hard.console.input,
                    |s| Some(&mut s.hard.console.input),
                    |s, _| console_run(s),
                ))
                .child(action_button(
                    "hard/console-run",
                    t("hard.terminal_run"),
                    p,
                    true,
                    |s, _| console_run(s),
                ))
                .child(action_button(
                    "hard/console-clear",
                    t("hard.terminal_clear"),
                    p,
                    false,
                    |s, _| s.hard.console.lines.clear(),
                )),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(action_button(
                    "hard/console-external",
                    t("hard.terminal_open_external"),
                    p,
                    false,
                    |s, _| super::keys::open_terminal_public(s),
                ))
                .child(el().grow(1.0))
                .child(action_button(
                    "hard/console-close",
                    t("hard.terminal_close"),
                    p,
                    false,
                    |s, _| close_overlay(s),
                )),
        );
    panel(p, 780.0, body)
}

fn picker_overlay(s: &AppState, p: &theme::Palette) -> El {
    let Some(picker) = &s.hard.picker else {
        return el();
    };
    let mut body = col()
        .key("hard/picker")
        .w_full()
        .px(18.0)
        .pb(18.0)
        .gap(10.0)
        .child(overlay_header(picker.title.clone(), p))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(action_button(
                    "hard/picker-up",
                    "↑".into(),
                    p,
                    false,
                    |s, _| picker_up(s),
                ))
                .child(
                    txt(
                        picker.cwd.display().to_string(),
                        TYPE_SMALL,
                        p.text_secondary.ink(),
                    )
                    .truncate()
                    .grow(1.0),
                )
                .child(match picker.filters.get(picker.filter) {
                    Some(filter) => action_button(
                        "hard/picker-filter",
                        t_args("hard.picker_filter", &[("name", filter.name.clone())]),
                        p,
                        false,
                        |s, _| picker_cycle_filter(s),
                    ),
                    None => el(),
                }),
        );
    if matches!(picker.mode, PickMode::Save { .. }) {
        body = body.child(text_field(
            "hard/picker-name",
            t("hard.picker_problem_type_name"),
            p,
            &picker.name,
            |s| s.hard.picker.as_mut().map(|picker| &mut picker.name),
            |s, tx| picker_accept(s, tx),
        ));
    }
    if let Some((_, taken)) = &picker.confirm {
        let names = taken
            .iter()
            .filter_map(|path| path.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect::<Vec<_>>()
            .join(", ");
        body = body
            .child(txt(
                t("hard.picker_replace"),
                TYPE_BODY_MEDIUM,
                p.warning.ink(),
            ))
            .child(txt(
                t_args("hard.picker_replace_detail", &[("names", names)]),
                TYPE_SMALL,
                p.text_secondary.ink(),
            ));
    }
    let mut list = col().key("hard/picker-list").w_full().gap(2.0);
    for (path, is_dir) in picker_entries(s, picker) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let selected = picker.selected.contains(&path);
        let click_path = path.clone();
        list = list.child(
            row()
                .key(format!("hard/picker/item/{}", path.display()))
                .w_full()
                .px(10.0)
                .py(6.0)
                .gap(8.0)
                .center_y()
                .radius(theme::RADIUS_MD)
                .fill(if selected {
                    p.accent_muted.ink()
                } else {
                    p.surface_overlay.ink()
                })
                .border(
                    1.0,
                    if selected {
                        p.accent.ink()
                    } else {
                        p.border_subtle.ink()
                    },
                )
                .hover_fill(p.surface_hover.ink())
                .focusable(true)
                .role("button")
                .label(name.clone())
                .on_press(move |s: &mut AppState, _: &mut Tx| {
                    picker_click(s, click_path.clone(), is_dir)
                })
                .child(glyph(
                    if is_dir {
                        &icons::FOLDER
                    } else {
                        &icons::DOCUMENT
                    },
                    15.0,
                    p.text_secondary.ink(),
                ))
                .child(
                    txt(name, TYPE_BODY, p.text_primary.ink())
                        .truncate()
                        .grow(1.0),
                )
                .child(txt(
                    if selected {
                        "✓".into()
                    } else {
                        String::new()
                    },
                    TYPE_SMALL,
                    p.accent.ink(),
                )),
        );
    }
    body = body
        .child(
            col()
                .w_full()
                .h(320.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list)
                .scroll_bar_styled(p.scroll_bar_style()),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(action_button(
                    "hard/picker-cancel",
                    t("hard.picker_cancel"),
                    p,
                    false,
                    |s, tx| picker_cancel(s, tx),
                ))
                .child(action_button(
                    "hard/picker-accept",
                    if picker.confirm.is_some() {
                        t("hard.picker_replace_yes")
                    } else {
                        picker.accept.clone()
                    },
                    p,
                    true,
                    |s, tx| picker_accept(s, tx),
                )),
        );
    panel(p, 640.0, body)
}

// ---------------------------------------------------------------------------
// Headless scenes (screenshots without a real account/server)
// ---------------------------------------------------------------------------

pub fn scene_connect(s: &mut AppState) {
    s.hard.overlay = Some(Overlay::Connect {
        address: rune::TextEdit::new("smb://nas/media".to_owned()),
        name: rune::TextEdit::default(),
    });
    rebuild_network(s);
}

pub fn scene_console(s: &mut AppState) {
    s.hard.console.lines = vec![
        "/home/mo/Documents".into(),
        "/home/mo/Documents $ ls".into(),
        "notes.txt  report.pdf  budget.xlsx".into(),
        "/home/mo/Documents $ git status --short".into(),
        " M report.pdf".into(),
    ];
    s.hard.overlay = Some(Overlay::Console);
    rebuild_network(s);
}

pub fn scene_picker(s: &mut AppState, cwd: PathBuf) {
    start_picker(
        s,
        PickerState {
            id: None,
            mode: PickMode::Open { multiple: true },
            title: "Open files".into(),
            accept: "Open".into(),
            filters: vec![
                hard::PickFilter {
                    name: "Images".into(),
                    globs: vec!["*.png".into(), "*.jpg".into()],
                    mimes: vec!["image/*".into()],
                },
                hard::PickFilter {
                    name: "All files".into(),
                    globs: vec!["*".into()],
                    mimes: Vec::new(),
                },
            ],
            filter: 1,
            cwd,
            selected: Vec::new(),
            name: rune::TextEdit::default(),
            confirm: None,
            #[cfg(target_os = "linux")]
            reply: None,
            result_file: None,
            result_json: false,
        },
    );
    rebuild_network(s);
}

/// Settings → General: default file manager with two-step confirmation
/// and restore of the remembered previous manager.
pub fn default_manager_settings(s: &AppState, look: rune_settings::Look) -> El {
    let current = s.hard.current_default.clone().unwrap_or_else(|| "…".into());
    let is_dalil = current == hard::DALIL_DESKTOP_ID;
    let mut group = col()
        .key("hard/default-manager")
        .w_full()
        .gap(6.0)
        .child(look.row(
            &t("hard.default_fm"),
            txt(
                t_args("hard.default_fm_current", &[("name", current)]),
                TYPE_SMALL,
                look.muted,
            ),
        ));
    if s.hard.confirm_default {
        group = group
            .child(
                txt(t("hard.default_fm_confirm"), TYPE_SMALL, look.text)
                    .wrap()
                    .min_w(0.0)
                    .grow(1.0),
            )
            .child(
                row()
                    .gap(8.0)
                    .child(
                        look.button(&t("hard.default_fm_confirm_yes"), true)
                            .key("hard/default-confirm")
                            .on_press(|s: &mut AppState, _: &mut Tx| make_default_manager(s)),
                    )
                    .child(
                        look.button(&t("hard.picker_cancel"), false)
                            .key("hard/default-cancel")
                            .on_press(|s: &mut AppState, _: &mut Tx| {
                                s.hard.confirm_default = false
                            }),
                    ),
            );
    } else if !is_dalil {
        group = group.child(
            look.row(
                &t("hard.default_fm_make"),
                look.button(&t("hard.default_fm_make"), false)
                    .key("hard/default-make")
                    .on_press(|s: &mut AppState, _: &mut Tx| {
                        s.hard.confirm_default = true;
                        refresh_default_manager(s);
                    }),
            ),
        );
    }
    if let Some(previous) = &s.hard.previous_default {
        let label = t_args("hard.default_fm_restore", &[("name", previous.clone())]);
        group = group.child(
            look.row(
                &label,
                look.button(&label, false)
                    .key("hard/default-restore")
                    .on_press(|s: &mut AppState, _: &mut Tx| restore_default_manager(s)),
            ),
        );
    }
    group
}
