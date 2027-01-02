//! Phase B2 medium-group UI: Space quick preview, archive extract/compress,
//! bulk rename, custom actions + Send To + Templates, Git badges/branch,
//! Convert/PDF/media-compress, LAN share, Tracker search merge, command
//! palette, XDG places + GTK bookmarks + count badges, type-ahead, Media
//! view, persisted drawer, Recent Files + Folders.
//!
//! Logic lives in `dalil_core::medium`; this module is the shell surface.
//! Long work runs on worker threads and reports through `poll` as toasts;
//! missing system tools are named in the toast (nothing heavy is bundled).
//!
//! Shortcut decision (documented in docs/rebase-phase-b2.md): **Space =
//! quick preview** (Lunar semantics), **Ctrl+Space = toggle selection**
//! (the old Cajonera Space behaviour, moved).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use dalil_core::ToastLevel;
use dalil_core::medium::{
    self, BulkRenameSpec, CustomAction, GitInfo, PreviewContent, PreviewKind, RenameCase,
    ShareServer,
};
use rune::{El, ScrollSpec, Tx, col, el, row};
use rune_kit::ScrollBar as _;

use super::{MenuCmd, MenuItemView, MenuView, NameDialog, NameKind};
use crate::i18n::{self, t, t_args};
use crate::state::AppState;
use crate::theme::{
    self, TYPE_BODY, TYPE_BODY_MEDIUM, TYPE_CAPTION, TYPE_MICRO, TYPE_MONO, TYPE_SMALL,
};
use crate::views::sidebar::{SidebarGlyph, SidebarRowView, SidebarSectionView};
use crate::views::{Ink, glyph, icons, txt};

pub const PLACES_SECTION_ID: &str = "medium-places";
pub const LIBRARY_SECTION_ID: &str = "medium-library";
pub const BOOKMARKS_SECTION_ID: &str = "medium-bookmarks";
pub const ROW_RECENT_FILES: &str = "medium:recent-files";
pub const ROW_MEDIA: &str = "medium:media";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediumView {
    RecentFiles,
    Media,
}

pub struct PreviewState {
    pub siblings: Vec<PathBuf>,
    pub index: usize,
    pub content: PreviewContent,
    pub pixels: Option<rune::Pixels>,
    pub pixel_size: (u32, u32),
}

#[derive(Default)]
pub struct BulkState {
    pub paths: Vec<PathBuf>,
    pub find: rune::TextEdit,
    pub replace: rune::TextEdit,
    pub prefix: rune::TextEdit,
    pub suffix: rune::TextEdit,
    pub regex: bool,
    pub numbering: bool,
    pub case: RenameCase,
}

pub enum Overlay {
    Preview(PreviewState),
    Bulk(Box<BulkState>),
    Actions {
        name: rune::TextEdit,
        command: rune::TextEdit,
        extensions: rune::TextEdit,
        folders: bool,
        files: bool,
    },
    Palette {
        query: rune::TextEdit,
    },
    CompressMedia {
        paths: Vec<PathBuf>,
        size: rune::TextEdit,
    },
    Share,
}

type JobResult = (String, Result<String, String>);

#[derive(Default)]
pub struct MediumUi {
    pub overlay: Option<Overlay>,
    pub view: Option<MediumView>,
    pub results: Vec<PathBuf>,
    /// Active Media sub-category (Images/Videos/…).
    pub category: medium::MediaCategory,
    /// A background scan is running; the view shows a loading row.
    pub loading: bool,
    /// Cancels the running scan (leaving the view / switching category).
    scan_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    scan_rx: Option<Receiver<(u64, Vec<PathBuf>)>>,
    scan_generation: u64,
    pub share: Option<ShareServer>,
    pub git: Option<GitInfo>,
    git_dir: Option<PathBuf>,
    git_at: Option<Instant>,
    git_rx: Option<Receiver<(PathBuf, Option<GitInfo>)>>,
    job_tx: Option<Sender<JobResult>>,
    job_rx: Option<Receiver<JobResult>>,
    tracker_rx: Option<Receiver<(dalil_core::SearchId, dalil_core::Generation, Vec<PathBuf>)>>,
    drawer_loaded: bool,
    drawer_saved: Vec<PathBuf>,
}

impl MediumUi {
    pub fn active_sidebar_row_id(&self) -> Option<String> {
        match self.view {
            Some(MediumView::RecentFiles) => Some(ROW_RECENT_FILES.into()),
            Some(MediumView::Media) => Some(if self.category == medium::MediaCategory::All {
                ROW_MEDIA.into()
            } else {
                format!("{ROW_MEDIA}:{}", self.category.name())
            }),
            None => None,
        }
    }
    pub fn overlay_open(&self) -> bool {
        self.overlay.is_some()
    }
}

fn save_config(s: &mut AppState) {
    if let Some(file) = s.config.as_mut()
        && let Err(error) = file.save()
    {
        s.push_toast(ToastLevel::Error, error.to_string());
    }
}

fn home(s: &AppState) -> PathBuf {
    s.home
        .clone()
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .unwrap_or_default()
}

fn current_dir(s: &AppState) -> PathBuf {
    s.workspace
        .active_pane()
        .map(|pane| pane.nav.current.clone())
        .unwrap_or_else(|| home(s))
}

/// Translate a core error, naming a missing system tool when that is it.
fn report(s: &mut AppState, label: &str, result: Result<String, String>) {
    match result {
        Ok(detail) => {
            let detail = if detail.is_empty() {
                label.to_owned()
            } else {
                format!("{label}: {detail}")
            };
            s.push_toast(
                ToastLevel::Success,
                t_args("medium.done", &[("detail", detail)]),
            );
            s.reload();
            rebuild_places(s);
        }
        Err(error) => {
            if let Some(tool) = error.strip_prefix("tool-missing:") {
                s.push_toast(
                    ToastLevel::Warning,
                    t_args("medium.tool_missing", &[("tool", tool.to_owned())]),
                );
            } else {
                s.push_toast(
                    ToastLevel::Error,
                    t_args("medium.failed", &[("detail", error)]),
                );
            }
        }
    }
}

/// Run `work` on a worker thread; `poll` toasts the outcome and reloads.
pub fn spawn_job<F>(s: &mut AppState, label: String, work: F)
where
    F: FnOnce() -> Result<String, String> + Send + 'static,
{
    if s.medium.job_tx.is_none() {
        let (tx, rx) = channel();
        s.medium.job_tx = Some(tx);
        s.medium.job_rx = Some(rx);
    }
    let Some(tx) = s.medium.job_tx.clone() else {
        return;
    };
    std::thread::spawn(move || {
        let result = work();
        let _ = tx.send((label, result));
    });
}

// ---------------------------------------------------------------------------
// Space quick preview
// ---------------------------------------------------------------------------

fn load_preview(path: &Path) -> (PreviewContent, Option<rune::Pixels>, (u32, u32)) {
    let content = medium::preview_content(path);
    let wants_pixels = matches!(
        content.kind,
        PreviewKind::Image | PreviewKind::Pdf | PreviewKind::Video
    );
    if wants_pixels
        && let Ok(rendered) = dalil_core::thumb::render_thumbnail(
            path,
            dalil_core::ThumbClass::Px512,
            &dalil_core::thumb::DecodeLimits::default(),
            &|| false,
        )
    {
        let size = (rendered.width, rendered.height);
        return (
            content,
            Some(rune::Pixels::from_rgba(
                rendered.width,
                rendered.height,
                rendered.rgba,
            )),
            size,
        );
    }
    (content, None, (0, 0))
}

pub fn open_preview(s: &mut AppState) {
    let Some(cursor) = super::keys::cursor_path(s) else {
        return;
    };
    let siblings: Vec<PathBuf> = s
        .files_pane()
        .map(|pane| pane.entries().iter().map(|e| e.path.clone()).collect())
        .unwrap_or_default();
    let index = siblings.iter().position(|p| p == &cursor).unwrap_or(0);
    let (content, pixels, pixel_size) = load_preview(&cursor);
    s.medium.overlay = Some(Overlay::Preview(PreviewState {
        siblings,
        index,
        content,
        pixels,
        pixel_size,
    }));
}

pub fn preview_step(s: &mut AppState, delta: isize) {
    let Some(Overlay::Preview(state)) = &mut s.medium.overlay else {
        return;
    };
    if state.siblings.is_empty() {
        return;
    }
    let next = (state.index as isize + delta).clamp(0, state.siblings.len() as isize - 1) as usize;
    if next == state.index {
        return;
    }
    state.index = next;
    let path = state.siblings[next].clone();
    let (content, pixels, pixel_size) = load_preview(&path);
    if let Some(Overlay::Preview(state)) = &mut s.medium.overlay {
        state.content = content;
        state.pixels = pixels;
        state.pixel_size = pixel_size;
    }
}

pub fn close_overlay(s: &mut AppState) {
    s.medium.overlay = None;
}

// ---------------------------------------------------------------------------
// Archive / convert / pdf / media jobs
// ---------------------------------------------------------------------------

pub fn extract_here(s: &mut AppState) {
    let paths = s.selection_in_order();
    let dest = current_dir(s);
    spawn_job(s, t("medium.extract_here"), move || {
        let mut total = 0;
        for path in &paths {
            total += medium::extract_archive(path, &dest)?;
        }
        Ok(format!("{total}"))
    });
}

pub fn extract_each(s: &mut AppState) {
    let paths = s.selection_in_order();
    spawn_job(s, t("medium.extract_each"), move || {
        let results = medium::extract_each_to_folder(&paths);
        let mut total = 0;
        for (_, result) in results {
            total += result?;
        }
        Ok(format!("{total}"))
    });
}

pub fn compress_selection(s: &mut AppState, suffix: &str) {
    let paths = s.selection_in_order();
    if paths.is_empty() {
        return;
    }
    let dir = current_dir(s);
    let stem = if paths.len() == 1 {
        paths[0]
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "archive".into())
    } else {
        dir.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "archive".into())
    };
    let dest = dir.join(format!("{stem}.{suffix}"));
    let label = if suffix == "zip" {
        t("medium.compress_zip")
    } else {
        t("medium.compress_targz")
    };
    spawn_job(s, label, move || {
        let made = medium::compress_paths(&paths, &dest)?;
        Ok(made
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default())
    });
}

pub fn convert_selection(s: &mut AppState, target_ext: &str) {
    let paths = s.selection_in_order();
    let target = target_ext.to_owned();
    let label = format!("{} .{target}", t("medium.convert_to"));
    spawn_job(s, label, move || {
        let mut made = Vec::new();
        for path in &paths {
            made.push(medium::convert_file(path, &target)?);
        }
        Ok(made
            .iter()
            .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect::<Vec<_>>()
            .join(", "))
    });
}

pub fn pdf_merge_selection(s: &mut AppState) {
    let paths: Vec<PathBuf> = s
        .selection_in_order()
        .into_iter()
        .filter(|p| medium::extension_of(p) == "pdf")
        .collect();
    let dest = current_dir(s).join("merged.pdf");
    spawn_job(s, t("medium.pdf_merge"), move || {
        let made = medium::pdf_merge(&paths, &dest)?;
        Ok(made.display().to_string())
    });
}

pub fn pdf_split_selection(s: &mut AppState) {
    let paths = s.selection_in_order();
    spawn_job(s, t("medium.pdf_split"), move || {
        let mut total = 0;
        for path in &paths {
            total += medium::pdf_split(path)?.len();
        }
        Ok(format!("{total}"))
    });
}

pub fn pdf_compress_selection(s: &mut AppState) {
    let paths = s.selection_in_order();
    spawn_job(s, t("medium.pdf_compress"), move || {
        let mut names = Vec::new();
        for path in &paths {
            names.push(medium::pdf_compress(path, "ebook")?.display().to_string());
        }
        Ok(names.join(", "))
    });
}

pub fn open_compress_media(s: &mut AppState) {
    let paths = s.selection_in_order();
    if paths.is_empty() {
        return;
    }
    s.medium.overlay = Some(Overlay::CompressMedia {
        paths,
        size: rune::TextEdit::new("10mb".to_owned()),
    });
}

fn run_compress_media(s: &mut AppState) {
    let Some(Overlay::CompressMedia { paths, size }) = s.medium.overlay.take() else {
        return;
    };
    let Some(target) = medium::parse_target_size(&size.text) else {
        s.push_toast(ToastLevel::Warning, t("medium.target_size"));
        return;
    };
    spawn_job(s, t("medium.compress_media"), move || {
        let mut names = Vec::new();
        for path in &paths {
            let made = match medium::preview_kind(path) {
                PreviewKind::Video => medium::compress_video_to_size(path, target)?,
                PreviewKind::Image => medium::compress_image_to_size(path, target)?,
                _ => return Err("not-media".into()),
            };
            names.push(
                made.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            );
        }
        Ok(names.join(", "))
    });
}

// ---------------------------------------------------------------------------
// Bulk rename
// ---------------------------------------------------------------------------

pub fn open_bulk_rename(s: &mut AppState) {
    let paths = s.selection_in_order();
    if paths.len() < 2 {
        s.push_toast(ToastLevel::Warning, t("medium.bulk_rename"));
        return;
    }
    s.medium.overlay = Some(Overlay::Bulk(Box::new(BulkState {
        paths,
        ..BulkState::default()
    })));
}

fn bulk_spec(state: &BulkState) -> BulkRenameSpec {
    BulkRenameSpec {
        find: state.find.text.clone(),
        replace: state.replace.text.clone(),
        prefix: state.prefix.text.clone(),
        suffix: state.suffix.text.clone(),
        regex: state.regex,
        numbering: state.numbering,
        number_start: 1,
        number_step: 1,
        number_pad: 3,
        case: state.case,
        ..BulkRenameSpec::default()
    }
}

fn run_bulk_rename(s: &mut AppState) {
    let Some(Overlay::Bulk(state)) = s.medium.overlay.take() else {
        return;
    };
    let plan = medium::plan_bulk_rename(&state.paths, &bulk_spec(&state));
    spawn_job(s, t("medium.bulk_rename"), move || {
        let renamed = medium::apply_bulk_rename(&plan)?;
        Ok(format!("{renamed}"))
    });
}

// ---------------------------------------------------------------------------
// Custom actions + Send To + Templates
// ---------------------------------------------------------------------------

pub fn open_actions_editor(s: &mut AppState) {
    s.medium.overlay = Some(Overlay::Actions {
        name: rune::TextEdit::default(),
        command: rune::TextEdit::default(),
        extensions: rune::TextEdit::default(),
        folders: true,
        files: true,
    });
}

fn save_action(s: &mut AppState) {
    let Some(Overlay::Actions {
        name,
        command,
        extensions,
        folders,
        files,
    }) = &s.medium.overlay
    else {
        return;
    };
    let action = CustomAction {
        name: name.text.trim().to_owned(),
        command: command.text.trim().to_owned(),
        extensions: extensions
            .text
            .split(',')
            .map(|e| e.trim().trim_start_matches('.').to_owned())
            .filter(|e| !e.is_empty())
            .collect(),
        folders: *folders,
        files: *files,
    };
    if action.name.is_empty() || action.command.is_empty() {
        s.push_toast(ToastLevel::Warning, t("medium.action_name"));
        return;
    }
    if let Some(file) = s.config.as_mut() {
        file.config_mut().custom_actions.upsert(action);
    }
    save_config(s);
    s.push_toast(ToastLevel::Success, t("medium.custom_actions"));
}

fn delete_action(s: &mut AppState, name: &str) {
    if let Some(file) = s.config.as_mut() {
        file.config_mut().custom_actions.remove(name);
    }
    save_config(s);
}

fn import_legacy_actions(s: &mut AppState) {
    let home = home(s);
    let candidates = [
        home.join(".config/Thunar/uca.xml"),
        home.join(".config/thunar/uca.xml"),
    ];
    let mut imported = 0;
    for candidate in candidates {
        if let Ok(xml) = std::fs::read_to_string(&candidate) {
            let actions = medium::import_legacy_actions(&xml);
            imported = actions.len();
            if let Some(file) = s.config.as_mut() {
                for action in actions {
                    file.config_mut().custom_actions.upsert(action);
                }
            }
            break;
        }
    }
    save_config(s);
    s.push_toast(
        ToastLevel::Success,
        t_args("medium.done", &[("detail", format!("{imported}"))]),
    );
}

pub fn run_custom_action_by_index(s: &mut AppState, index: usize) {
    let paths = s.selection_in_order();
    let action = s
        .config
        .as_ref()
        .and_then(|f| f.config().custom_actions.actions.get(index).cloned());
    let Some(action) = action else { return };
    let label = action.name.clone();
    spawn_job(s, label, move || medium::run_custom_action(&action, &paths));
}

pub fn send_to_by_index(s: &mut AppState, index: usize) {
    let paths = s.selection_in_order();
    let home = home(s);
    let targets = medium::send_to_targets(&home);
    let Some((label, target)) = targets.into_iter().nth(index) else {
        return;
    };
    spawn_job(s, format!("{} {label}", t("medium.send_to")), move || {
        medium::send_to(&paths, &target, &home)
    });
}

pub fn create_from_template(s: &mut AppState, template: &Path) {
    let dir = current_dir(s);
    let template = template.to_path_buf();
    spawn_job(s, t("medium.templates"), move || {
        let made = medium::create_from_template(&template, &dir)?;
        Ok(made
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default())
    });
}

// ---------------------------------------------------------------------------
// LAN share
// ---------------------------------------------------------------------------

pub fn toggle_share(s: &mut AppState) {
    if s.medium.share.is_some() {
        s.medium.overlay = Some(Overlay::Share);
        return;
    }
    let root = super::keys::cursor_path(s)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| current_dir(s));
    match ShareServer::start(&root) {
        Ok(server) => {
            s.medium.share = Some(server);
            s.medium.overlay = Some(Overlay::Share);
        }
        Err(error) => report(s, &t("medium.share_lan"), Err(error)),
    }
}

pub fn stop_share(s: &mut AppState) {
    if let Some(server) = s.medium.share.take() {
        server.stop();
    }
    s.medium.overlay = None;
    s.push_toast(ToastLevel::Success, t("medium.share_stop"));
}

// ---------------------------------------------------------------------------
// Places / GTK bookmarks / Recent / Media views
// ---------------------------------------------------------------------------

fn place_label(key: &str, fallback: &str) -> String {
    match key {
        "home" => t("medium.home"),
        "desktop" => t("medium.desktop"),
        "documents" => t("medium.documents"),
        "downloads" => t("medium.downloads"),
        "music" => t("medium.music"),
        "pictures" => t("medium.pictures"),
        "videos" => t("medium.videos"),
        _ => fallback.to_owned(),
    }
}

/// Rebuild the Places section: XDG places with count badges, Recent Files,
/// Media, then the user's GTK bookmarks (shared with Nautilus).
pub fn rebuild_places(s: &mut AppState) {
    let home = home(s);
    if home.as_os_str().is_empty() {
        return;
    }
    let badges = medium::place_badges(&home);
    let mut rows: Vec<SidebarRowView> = Vec::new();
    for place in medium::xdg_places(&home) {
        if place.key == "templates" {
            continue;
        }
        // Standard places must always open: a missing Videos/Pictures/…
        // folder (deleted, or never created because recordings live in
        // ~/Screencasts) is recreated like GNOME's xdg-user-dirs does,
        // instead of showing a row that fails with "not found".
        if !place.path.is_dir() {
            let _ = std::fs::create_dir_all(&place.path);
        }
        if !place.path.is_dir() {
            continue;
        }
        let detail = match place.key.as_str() {
            "downloads" if badges.downloads_recent > 0 => Some(badges.downloads_recent.to_string()),
            _ => None,
        };
        rows.push(SidebarRowView {
            id: place.path.display().to_string(),
            label: place_label(&place.key, &place.label),
            glyph: match place.key.as_str() {
                // The distinctive Media-category icons live on the real
                // Places rows themselves: one row per folder, and pressing
                // it opens that folder (no duplicate search category).
                "documents" => SidebarGlyph::Documents,
                "music" => SidebarGlyph::Audio,
                "pictures" => SidebarGlyph::Images,
                "videos" => SidebarGlyph::Videos,
                _ => SidebarGlyph::Folder,
            },
            detail,
            tooltip: Some(place.path.display().to_string()),
            ..SidebarRowView::default()
        });
    }
    // Screen recordings live in ~/Screencasts on Ubuntu, not ~/Videos:
    // show it right under the places so recordings are one click away,
    // without moving any of the user's files.
    let screencasts = home.join("Screencasts");
    if screencasts.is_dir()
        && !rows
            .iter()
            .any(|row| row.id == screencasts.display().to_string())
    {
        rows.push(SidebarRowView {
            id: screencasts.display().to_string(),
            label: "Screencasts".into(),
            glyph: SidebarGlyph::Videos,
            tooltip: Some(screencasts.display().to_string()),
            ..SidebarRowView::default()
        });
    }
    let library = vec![
        SidebarRowView {
            id: ROW_RECENT_FILES.into(),
            label: t("medium.recent_files"),
            glyph: SidebarGlyph::Search,
            detail: (badges.recent > 0).then(|| badges.recent.to_string()),
            ..SidebarRowView::default()
        },
        SidebarRowView {
            id: ROW_MEDIA.into(),
            label: t("medium.media"),
            glyph: SidebarGlyph::Images,
            ..SidebarRowView::default()
        },
    ];
    let mut bookmarks: Vec<SidebarRowView> = Vec::new();
    for (path, label) in medium::read_gtk_bookmarks(&home) {
        if rows.iter().any(|row| row.id == path.display().to_string())
            || bookmarks
                .iter()
                .any(|row| row.id == path.display().to_string())
        {
            continue;
        }
        bookmarks.push(SidebarRowView {
            id: path.display().to_string(),
            label,
            glyph: SidebarGlyph::Bookmark,
            tooltip: Some(path.display().to_string()),
            ..SidebarRowView::default()
        });
    }
    // Apply the user's dragged Places order; rows not in it keep their
    // default place after the ordered ones.
    if let Some(order) = s
        .config
        .as_ref()
        .map(|file| file.config().sidebar.places_order.clone())
        .filter(|order| !order.is_empty())
    {
        rows.sort_by_key(|row| {
            order
                .iter()
                .position(|id| id == &row.id)
                .unwrap_or(usize::MAX)
        });
    }
    // Upsert the three groups together, in order, right after Favorites,
    // so the sidebar always reads Places -> Bookmarks -> Library.
    let groups: Vec<(&str, String, Vec<SidebarRowView>)> = vec![
        (PLACES_SECTION_ID, t("medium.places"), rows),
        (BOOKMARKS_SECTION_ID, t("nav.sidebar.bookmarks"), bookmarks),
        (LIBRARY_SECTION_ID, t("medium.library"), library),
    ];
    let mut kept: Vec<SidebarSectionView> = Vec::new();
    for (id, title, rows) in groups {
        // Bookmarks stays visible even when empty: it is the drop target
        // for dragging a folder into Bookmarks.
        if rows.is_empty() && id != BOOKMARKS_SECTION_ID {
            continue;
        }
        let collapsed = s
            .shell
            .sidebar
            .sections
            .iter()
            .find(|sec| sec.id == id)
            .map(|sec| sec.collapsed)
            .unwrap_or(false);
        kept.push(SidebarSectionView {
            id: id.into(),
            title,
            icon: None,
            color: None,
            hidden: false,
            collapsed,
            rows,
        });
    }
    s.shell.sidebar.sections.retain(|sec| {
        ![PLACES_SECTION_ID, LIBRARY_SECTION_ID, BOOKMARKS_SECTION_ID].contains(&sec.id.as_str())
    });
    let insert_at = s.shell.sidebar.sections.len().min(1);
    for (offset, section) in kept.into_iter().enumerate() {
        s.shell.sidebar.sections.insert(insert_at + offset, section);
    }
}

pub fn is_medium_row(row_id: &str) -> bool {
    row_id == ROW_RECENT_FILES || row_id == ROW_MEDIA || row_id.starts_with("medium:media:")
}

/// Stop any running Media/Recent scan.
pub fn cancel_scan(s: &mut AppState) {
    if let Some(cancel) = s.medium.scan_cancel.take() {
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    s.medium.scan_rx = None;
    s.medium.loading = false;
}

/// Start a background scan for `view`/`category`. The UI thread never
/// walks the disk: results arrive through `poll`, and switching category
/// or leaving cancels the previous walk.
fn start_scan(s: &mut AppState, view: MediumView, category: medium::MediaCategory) {
    cancel_scan(s);
    s.medium.view = Some(view);
    s.medium.category = category;
    s.medium.results.clear();
    s.medium.loading = true;
    s.medium.scan_generation += 1;
    let generation = s.medium.scan_generation;
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    s.medium.scan_cancel = Some(cancel.clone());
    let (tx, rx) = channel();
    s.medium.scan_rx = Some(rx);
    let home = home(s);
    let root = current_dir(s);
    let recents: Vec<PathBuf> = s.tags.recents.paths().to_vec();
    let wake = s.wake.clone();
    std::thread::spawn(move || {
        let results = match view {
            MediumView::RecentFiles => {
                let mut results = medium::recent_files(&home, 200);
                for folder in recents {
                    if !results.contains(&folder) {
                        results.push(folder);
                    }
                }
                results
            }
            MediumView::Media => {
                // Current folder first; fall back to home when it has none.
                let mut results = medium::scan_media_category(&root, category, 500, &cancel);
                if results.is_empty()
                    && root != home
                    && !cancel.load(std::sync::atomic::Ordering::Relaxed)
                {
                    results = medium::scan_media_category(&home, category, 500, &cancel);
                }
                results
            }
        };
        let _ = tx.send((generation, results));
        if let Some(waker) = &wake {
            waker();
        }
    });
}

pub fn activate_row(s: &mut AppState, row_id: &str) {
    super::bookmarks::exit(s);
    super::tags::exit(s);
    super::dalil_easy::exit(s);
    #[cfg(any(windows, target_os = "linux"))]
    super::trash::exit(s);
    if row_id == ROW_RECENT_FILES {
        start_scan(s, MediumView::RecentFiles, medium::MediaCategory::All);
    } else if row_id == ROW_MEDIA {
        start_scan(s, MediumView::Media, medium::MediaCategory::All);
    } else if let Some(name) = row_id.strip_prefix("medium:media:") {
        let category = medium::MediaCategory::from_name(name).unwrap_or_default();
        start_scan(s, MediumView::Media, category);
    } else {
        return;
    }
    s.shell.sidebar.active = Some(row_id.to_owned());
    s.sync_shell();
}

pub fn exit(s: &mut AppState) {
    cancel_scan(s);
    if s.medium.view.take().is_some() {
        s.medium.results.clear();
    }
}

/// Open a Media/search result: folders navigate, files launch.
pub fn open_result(s: &mut AppState, path: &Path) {
    if path.is_dir() {
        exit(s);
        s.navigate(path.display().to_string());
    } else {
        s.open_external(path);
    }
}

/// Drop a result row after it was trashed from its menu.
pub fn forget_result(s: &mut AppState, path: &Path) {
    s.medium.results.retain(|p| p != path);
}

/// Full right-click menu for a Media/Recent/search/smart-folder result.
pub fn open_result_menu(
    s: &mut AppState,
    path: PathBuf,
    point: (f32, f32),
    trigger: String,
    tx: &mut Tx,
) {
    let item = |key: &str, label: String, cmd: MenuCmd| {
        MenuItemView::new(key, label)
            .action(cmd)
            .target(path.clone())
    };
    let mut items = vec![
        item("result-open", t("ops.open"), MenuCmd::ResultOpen),
        item(
            "result-open-containing",
            t("ops.open_containing"),
            MenuCmd::ResultOpenContaining,
        ),
        MenuItemView::separator(),
        item("result-copy", t("ops.copy"), MenuCmd::ResultCopy),
        item("result-cut", t("ops.cut"), MenuCmd::ResultCut),
        item(
            "result-copy-path",
            t("ops.copy_path"),
            MenuCmd::CopyTargetPath,
        ),
        MenuItemView::separator(),
        item("result-trash", t("ops.trash"), MenuCmd::ResultTrash),
    ];
    let mut delete = item("result-delete", t("ops.delete"), MenuCmd::ResultDelete);
    delete.danger = true;
    items.push(delete);
    items.push(MenuItemView::separator());
    items.push(item(
        "result-properties",
        t("ops.properties"),
        MenuCmd::Properties,
    ));
    tx.focus_when_shown("menu/result-open", true);
    s.shell.overlays.open_menu(
        MenuView {
            title: None,
            items,
            open_submenu: None,
        },
        Some(point),
        Some(trigger),
    );
}

/// Right-click menu for a GTK bookmark row in Places (e.g. Telegram,
/// imported from the shared GTK bookmarks file Nautilus uses).
pub fn open_place_bookmark_menu(
    s: &mut AppState,
    path: PathBuf,
    point: (f32, f32),
    trigger: String,
    tx: &mut Tx,
) {
    let item = |key: &str, label: String, cmd: MenuCmd| {
        MenuItemView::new(key, label)
            .action(cmd)
            .target(path.clone())
    };
    let mut remove = item(
        "remove-bookmark",
        t("sidebar.remove_from_sidebar"),
        MenuCmd::RemoveGtkBookmarkTarget,
    );
    remove.danger = true;
    let items = vec![
        item("open", t("ops.open"), MenuCmd::OpenTarget),
        item(
            "open-tab",
            t("ops.open_new_tab"),
            MenuCmd::OpenTargetInNewTab,
        ),
        MenuItemView::separator(),
        item(
            "rename-bookmark",
            t("sidebar.rename_bookmark"),
            MenuCmd::RenameGtkBookmark,
        ),
        remove,
        MenuItemView::separator(),
        item("properties", t("ops.properties"), MenuCmd::Properties),
    ];
    tx.focus_when_shown("menu/open", true);
    s.shell.overlays.open_menu(
        MenuView {
            title: None,
            items,
            open_submenu: None,
        },
        Some(point),
        Some(trigger),
    );
}

/// Remove a GTK bookmark: edits the shared bookmarks file, so it stays
/// removed after restart (and in Nautilus).
pub fn remove_gtk_bookmark_target(s: &mut AppState, path: &Path) {
    let home = home(s);
    match medium::remove_gtk_bookmark(&home, path) {
        Ok(_) => {
            rebuild_places(s);
            s.push_toast(ToastLevel::Success, t("sidebar.remove_from_sidebar"));
        }
        Err(error) => report(s, &t("medium.places"), Err(error)),
    }
}

pub fn open_rename_gtk_bookmark_dialog(s: &mut AppState, path: PathBuf, tx: &mut Tx) {
    let home = home(s);
    let current = medium::read_gtk_bookmarks(&home)
        .into_iter()
        .find(|(p, _)| p == &path)
        .map(|(_, label)| label)
        .unwrap_or_else(|| {
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        });
    let len = current.len();
    let mut edit = rune::TextEdit::new(current);
    edit.set_selection(0, len);
    s.shell.overlays.name_dialog = Some(NameDialog {
        kind: NameKind::RenameGtkBookmark(path),
        text: edit,
        icon: None,
        color: None,
    });
    tx.focus_when_shown("name-dialog/field", true);
}

pub fn rename_gtk_bookmark_label(s: &mut AppState, path: &Path, label: &str) {
    let home = home(s);
    match medium::rename_gtk_bookmark(&home, path, label) {
        Ok(_) => rebuild_places(s),
        Err(error) => report(s, &t("medium.places"), Err(error)),
    }
}

pub fn clear_recent_folders(s: &mut AppState) {
    s.tags.recents = dalil_core::tags::RecentFolders::default();
    super::tags::persist_recents_public(s);
    super::tags::rebuild_sections(s);
    rebuild_places(s);
    s.push_toast(ToastLevel::Success, t("medium.clear_recent"));
}

/// Add dragged folders to BOOKMARKS (the GTK bookmarks file), confirming
/// with a toast; already-bookmarked folders say so instead of looking broken.
pub fn add_gtk_bookmark_folders(s: &mut AppState, folders: &[PathBuf]) {
    let home = home(s);
    let mut added = false;
    for folder in folders.iter().filter(|path| path.is_dir()) {
        match medium::add_gtk_bookmark(&home, folder) {
            Ok(changed) => added |= changed,
            Err(error) => {
                report(s, &t("nav.sidebar.bookmarks"), Err(error));
                return;
            }
        }
    }
    rebuild_places(s);
    let name = t("nav.sidebar.bookmarks");
    if added {
        s.push_toast(
            ToastLevel::Success,
            t_args("sidebar.pinned_to", &[("name", name)]),
        );
    } else {
        s.push_toast(
            ToastLevel::Info,
            t_args("sidebar.already_pinned", &[("name", name)]),
        );
    }
}

/// Persist a dragged BOOKMARKS order into the GTK bookmarks file itself,
/// so it survives restarts (and shows in Nautilus too). Labels are kept;
/// bookmarks not in `order` (hidden duplicates of Places) keep their
/// relative place after the ordered ones.
pub fn persist_bookmark_order(s: &mut AppState, order: &[String]) {
    let home = home(s);
    let mut bookmarks = medium::read_gtk_bookmarks(&home);
    bookmarks.sort_by_key(|(path, _)| {
        order
            .iter()
            .position(|id| id == &path.display().to_string())
            .unwrap_or(usize::MAX)
    });
    if let Err(error) = medium::write_gtk_bookmarks(&home, &bookmarks) {
        report(s, &t("nav.sidebar.bookmarks"), Err(error));
        return;
    }
    rebuild_places(s);
}

pub fn toggle_gtk_bookmark(s: &mut AppState, add: bool) {
    let Some(path) = super::keys::cursor_path(s).filter(|p| p.is_dir()) else {
        return;
    };
    let home = home(s);
    let result = if add {
        medium::add_gtk_bookmark(&home, &path)
    } else {
        medium::remove_gtk_bookmark(&home, &path)
    };
    match result {
        Ok(_) => {
            rebuild_places(s);
            s.push_toast(
                ToastLevel::Success,
                t(if add {
                    "medium.add_gtk_bookmark"
                } else {
                    "medium.remove_gtk_bookmark"
                }),
            );
        }
        Err(error) => report(s, &t("medium.places"), Err(error)),
    }
}

pub fn open_containing_folder(s: &mut AppState) {
    if let Some(path) = super::keys::cursor_path(s)
        && let Some(parent) = path.parent()
    {
        s.navigate(parent.display().to_string());
    }
}

// ---------------------------------------------------------------------------
// Command palette
// ---------------------------------------------------------------------------

/// (id, label, shortcut) — ids dispatch in `run_palette_command`.
pub fn palette_commands(s: &AppState) -> Vec<(String, String, Option<&'static str>)> {
    let mut commands: Vec<(String, String, Option<&'static str>)> = vec![
        ("preview".into(), t("medium.preview"), Some("Space")),
        ("bulk-rename".into(), t("medium.bulk_rename"), None),
        ("extract-here".into(), t("medium.extract_here"), None),
        ("compress-zip".into(), t("medium.compress_zip"), None),
        ("custom-actions".into(), t("medium.custom_actions"), None),
        ("share-lan".into(), t("medium.share_lan"), None),
        ("recent-files".into(), t("medium.recent_files"), None),
        ("media".into(), t("medium.media"), None),
        (
            "new-folder".into(),
            t("ops.new_folder"),
            Some("Ctrl+Shift+N"),
        ),
        ("new-file".into(), t("ops.new_file"), Some("Ctrl+Alt+N")),
        ("terminal".into(), t("ops.open_terminal"), Some("F4")),
        ("starred".into(), t("easy.starred"), None),
        ("disk".into(), t("easy.disk_analyzer"), None),
        ("advanced".into(), t("easy.advanced_search"), None),
        ("hidden".into(), t("view.show_hidden"), Some("Ctrl+H")),
        ("refresh".into(), t("nav.reload"), Some("F5")),
        ("select-all".into(), t("ops.select_all"), Some("Ctrl+A")),
        ("properties".into(), t("ops.properties"), Some("Alt+Enter")),
        ("settings".into(), t("app.settings"), Some("F1")),
        ("connect-server".into(), t("hard.connect_server"), None),
        (
            "embedded-terminal".into(),
            t("hard.terminal_panel"),
            Some("F12"),
        ),
        ("create-symlink".into(), t("ops.create_symlink"), None),
        (
            "copy-other-pane".into(),
            t("ops.copy_to_other_pane"),
            Some("Shift+F5"),
        ),
        (
            "move-other-pane".into(),
            t("ops.move_to_other_pane"),
            Some("Shift+F6"),
        ),
        (
            "reopen-closed-tab".into(),
            t("tabs.reopen"),
            Some("Ctrl+Shift+T"),
        ),
    ];
    if s.medium.share.is_some() {
        commands.push(("stop-share".into(), t("medium.share_stop"), None));
    }
    commands
}

pub fn open_palette(s: &mut AppState) {
    s.medium.overlay = Some(Overlay::Palette {
        query: rune::TextEdit::default(),
    });
}

pub fn run_palette_command(s: &mut AppState, id: &str, tx: &mut Tx) {
    s.medium.overlay = None;
    match id {
        "preview" => open_preview(s),
        "bulk-rename" => open_bulk_rename(s),
        "extract-here" => extract_here(s),
        "compress-zip" => compress_selection(s, "zip"),
        "custom-actions" => open_actions_editor(s),
        "share-lan" => toggle_share(s),
        "stop-share" => stop_share(s),
        "recent-files" => activate_row(s, ROW_RECENT_FILES),
        "media" => activate_row(s, ROW_MEDIA),
        "new-folder" => super::keys::run_menu_cmd(s, MenuCmd::NewFolder, tx),
        "new-file" => super::keys::run_menu_cmd(s, MenuCmd::NewFile, tx),
        "terminal" => super::keys::run_menu_cmd(s, MenuCmd::OpenTerminal, tx),
        "starred" => super::dalil_easy::activate_row(s, super::dalil_easy::ROW_STARRED),
        "disk" => super::dalil_easy::activate_row(s, super::dalil_easy::ROW_DISK),
        "advanced" => super::dalil_easy::activate_row(s, super::dalil_easy::ROW_ADVANCED),
        "hidden" => super::keys::run_menu_cmd(s, MenuCmd::ToggleHidden, tx),
        "refresh" => s.reload(),
        "select-all" => super::keys::run_menu_cmd(s, MenuCmd::SelectAll, tx),
        "properties" => super::keys::run_menu_cmd(s, MenuCmd::Properties, tx),
        "settings" => super::preferences::launch(s, tx, false),
        "connect-server" => super::dalil_hard::open_connect(s),
        "embedded-terminal" => super::dalil_hard::toggle_console(s),
        "create-symlink" => super::keys::run_menu_cmd(s, MenuCmd::CreateSymlink, tx),
        "copy-other-pane" => super::keys::run_menu_cmd(s, MenuCmd::CopyToOtherPane, tx),
        "move-other-pane" => super::keys::run_menu_cmd(s, MenuCmd::MoveToOtherPane, tx),
        "reopen-closed-tab" => super::keys::run_menu_cmd(s, MenuCmd::ReopenClosedTab, tx),
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Context-menu entries (appended by keys::context_menu_model)
// ---------------------------------------------------------------------------

pub fn context_entries(s: &AppState, selection: usize, cursor_dir: bool) -> Vec<MenuItemView> {
    let entry = |key: &str, label: String, cmd: MenuCmd| {
        super::keys::menu_entry(key, label, None, true, false, false, cmd)
    };
    let mut items = Vec::new();
    if selection == 0 {
        // Background menu: templates, palette, share current folder.
        let templates = medium::list_templates(&home(s));
        let children: Vec<MenuItemView> = templates
            .iter()
            .take(12)
            .map(|template| {
                let name = template
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                entry(&format!("template-{name}"), name, MenuCmd::TemplateNew)
                    .arg(template.display().to_string())
            })
            .collect();
        if !children.is_empty() {
            items.push(MenuItemView::new("templates", t("medium.templates")).submenu(children));
        }
        items.push(entry("share-lan", t("medium.share_lan"), MenuCmd::ShareLan));
        if s.medium.share.is_some() {
            items.push(entry(
                "stop-share",
                t("medium.share_stop"),
                MenuCmd::StopShare,
            ));
        }
        items.push(entry(
            "palette",
            t("medium.palette"),
            MenuCmd::CommandPalette,
        ));
        return items;
    }
    let selected = s.selection_in_order();
    items.push(super::keys::menu_entry(
        "preview",
        t("medium.preview"),
        Some("Space"),
        true,
        false,
        false,
        MenuCmd::Preview,
    ));
    let all_archives = selected.iter().all(|p| medium::archive_format(p).is_some());
    if all_archives {
        items.push(entry(
            "extract-here",
            t("medium.extract_here"),
            MenuCmd::ExtractHere,
        ));
        items.push(entry(
            "extract-each",
            t("medium.extract_each"),
            MenuCmd::ExtractEach,
        ));
    }
    items.push(entry(
        "compress-zip",
        t("medium.compress_zip"),
        MenuCmd::CompressZip,
    ));
    items.push(entry(
        "compress-targz",
        t("medium.compress_targz"),
        MenuCmd::CompressTarGz,
    ));
    if selection >= 2 {
        items.push(entry(
            "bulk-rename",
            t("medium.bulk_rename"),
            MenuCmd::BulkRename,
        ));
    }
    // Convert To (single file) + PDF tools + compress media.
    if selection == 1
        && let Some(path) = selected.first()
    {
        let children: Vec<MenuItemView> = medium::convert_targets(path)
            .into_iter()
            .map(|target| {
                entry(
                    &format!("convert-{target}"),
                    format!(".{target}"),
                    MenuCmd::ConvertTo,
                )
                .arg(target.to_owned())
            })
            .collect();
        if !children.is_empty() {
            items.push(MenuItemView::new("convert-to", t("medium.convert_to")).submenu(children));
        }
        if matches!(
            medium::preview_kind(path),
            PreviewKind::Video | PreviewKind::Image
        ) {
            items.push(entry(
                "compress-media",
                t("medium.compress_media"),
                MenuCmd::CompressMedia,
            ));
        }
    }
    let pdf_count = selected
        .iter()
        .filter(|p| medium::extension_of(p) == "pdf")
        .count();
    if pdf_count >= 2 {
        items.push(entry("pdf-merge", t("medium.pdf_merge"), MenuCmd::PdfMerge));
    }
    if pdf_count >= 1 && pdf_count == selection {
        items.push(entry("pdf-split", t("medium.pdf_split"), MenuCmd::PdfSplit));
        items.push(entry(
            "pdf-compress",
            t("medium.pdf_compress"),
            MenuCmd::PdfCompress,
        ));
    }
    // Custom actions matching the selection + editor.
    if let Some(file) = s.config.as_ref() {
        let children: Vec<MenuItemView> = file
            .config()
            .custom_actions
            .actions
            .iter()
            .enumerate()
            .filter(|(_, action)| selected.iter().all(|p| action.matches(p)))
            .map(|(index, action)| {
                entry(
                    &format!("custom-action-{index}"),
                    action.name.clone(),
                    MenuCmd::CustomActionRun,
                )
                .arg(index.to_string())
            })
            .collect();
        if !children.is_empty() {
            items.push(
                MenuItemView::new("custom-actions-run", t("medium.custom_actions_menu"))
                    .submenu(children),
            );
        }
    }
    items.push(entry(
        "custom-actions",
        t("medium.custom_actions"),
        MenuCmd::CustomActions,
    ));
    // Send To.
    let children: Vec<MenuItemView> = medium::send_to_targets(&home(s))
        .into_iter()
        .enumerate()
        .map(|(index, (label, _))| {
            entry(&format!("send-to-{index}"), label, MenuCmd::SendTo).arg(index.to_string())
        })
        .collect();
    if !children.is_empty() {
        items.push(MenuItemView::new("send-to", t("medium.send_to")).submenu(children));
    }
    if cursor_dir {
        items.push(entry("share-lan", t("medium.share_lan"), MenuCmd::ShareLan));
        let bookmarked = super::keys::cursor_path(s).is_some_and(|path| {
            medium::read_gtk_bookmarks(&home(s))
                .iter()
                .any(|(p, _)| *p == path)
        });
        items.push(entry(
            "gtk-bookmark",
            t(if bookmarked {
                "medium.remove_gtk_bookmark"
            } else {
                "medium.add_gtk_bookmark"
            }),
            if bookmarked {
                MenuCmd::RemoveGtkBookmark
            } else {
                MenuCmd::AddGtkBookmark
            },
        ));
    }
    if s.medium.share.is_some() {
        items.push(entry(
            "stop-share",
            t("medium.share_stop"),
            MenuCmd::StopShare,
        ));
    }
    items.push(entry(
        "open-containing",
        t("medium.open_containing"),
        MenuCmd::OpenContaining,
    ));
    items.push(super::keys::menu_entry(
        "palette",
        t("medium.palette"),
        Some("Ctrl+Shift+P"),
        true,
        false,
        false,
        MenuCmd::CommandPalette,
    ));
    items
}

// ---------------------------------------------------------------------------
// Git refresh, Tracker merge, drawer persistence, job drain (poll)
// ---------------------------------------------------------------------------

pub fn git_badge(s: &AppState, path: &Path) -> Option<char> {
    s.medium.git.as_ref()?.badge_for(path)
}

pub fn git_branch(s: &AppState) -> Option<String> {
    s.medium.git.as_ref().map(|git| git.branch.clone())
}

/// Kick off a Tracker query alongside the built-in search; results merge in
/// `poll`. When Tracker is absent this is a no-op (name-search fallback).
pub fn start_tracker(
    s: &mut AppState,
    id: dalil_core::SearchId,
    generation: dalil_core::Generation,
    query: String,
    root: PathBuf,
) {
    if medium::tracker_cli().is_none() {
        s.set_status(t("medium.tracker_off"));
        return;
    }
    s.set_status(t("medium.tracker_on"));
    let (tx, rx) = channel();
    s.medium.tracker_rx = Some(rx);
    std::thread::spawn(move || {
        let paths = medium::tracker_search(&query, &root, 1000).unwrap_or_default();
        let _ = tx.send((id, generation, paths));
    });
}

fn drawer_entry(path: &Path) -> dalil_core::FileEntry {
    let meta = std::fs::metadata(path).ok();
    dalil_core::FileEntry {
        id: 0,
        path: path.to_path_buf(),
        name: path
            .file_name()
            .map(|n| n.to_os_string())
            .unwrap_or_default(),
        kind: if path.is_dir() {
            dalil_core::EntryKind::Dir
        } else {
            dalil_core::EntryKind::File
        },
        hidden: false,
        size: meta.as_ref().map(|m| m.len()),
        modified: meta.and_then(|m| m.modified().ok()),
        mime: None,
        icon: String::new(),
        meta: dalil_core::MetaState::Ready,
    }
}

pub fn poll(s: &mut AppState) -> bool {
    let mut changed = false;
    // Background Media/Recent scan results.
    if let Some(rx) = &s.medium.scan_rx
        && let Ok((generation, results)) = rx.try_recv()
    {
        if generation == s.medium.scan_generation {
            s.medium.results = results;
            s.medium.loading = false;
            s.medium.scan_rx = None;
            s.medium.scan_cancel = None;
            changed = true;
        }
    }
    // Job results.
    let mut results = Vec::new();
    if let Some(rx) = &s.medium.job_rx {
        while let Ok(result) = rx.try_recv() {
            results.push(result);
        }
    }
    for (label, result) in results {
        report(s, &label, result);
        changed = true;
    }
    // Tracker results merge into the running search (deduped).
    if let Some(rx) = &s.medium.tracker_rx
        && let Ok((id, generation, paths)) = rx.try_recv()
    {
        let existing: std::collections::HashSet<PathBuf> = s
            .search
            .as_ref()
            .map(|search| search.hits.iter().map(|h| h.path.clone()).collect())
            .unwrap_or_default();
        let hits: Vec<dalil_core::SearchHit> = paths
            .into_iter()
            .filter(|path| !existing.contains(path))
            .map(|path| dalil_core::SearchHit {
                name: path
                    .file_name()
                    .map(|n| n.to_os_string())
                    .unwrap_or_default(),
                kind: if path.is_dir() {
                    dalil_core::EntryKind::Dir
                } else {
                    dalil_core::EntryKind::File
                },
                score: 1,
                path,
            })
            .collect();
        if !hits.is_empty() {
            s.push_search_hits(id, generation, hits);
            changed = true;
        }
    }
    // Git status for the active folder (worker, cached, refreshed on move).
    let dir = current_dir(s);
    if let Some(rx) = &s.medium.git_rx
        && let Ok((for_dir, info)) = rx.try_recv()
    {
        if for_dir == dir && s.medium.git != info {
            s.medium.git = info;
            changed = true;
        }
        s.medium.git_rx = None;
    }
    let stale = s
        .medium
        .git_at
        .is_none_or(|at| at.elapsed() > Duration::from_secs(5));
    if s.medium.git_rx.is_none() && (s.medium.git_dir.as_ref() != Some(&dir) || stale) {
        s.medium.git_dir = Some(dir.clone());
        s.medium.git_at = Some(Instant::now());
        let (tx, rx) = channel();
        s.medium.git_rx = Some(rx);
        std::thread::spawn(move || {
            let info = medium::git_status(&dir);
            let _ = tx.send((dir, info));
        });
    }
    // Drawer persistence: load once from config, save on any change.
    if !s.medium.drawer_loaded {
        if let Some(file) = s.config.as_ref() {
            let paths = file.config().drawer.paths.clone();
            s.medium.drawer_loaded = true;
            s.medium.drawer_saved = paths.clone();
            if !paths.is_empty() && s.drawer.is_empty() {
                let entries: Vec<_> = paths
                    .iter()
                    .filter(|p| p.exists())
                    .map(|p| drawer_entry(p))
                    .collect();
                let count = entries.len();
                s.drawer.add(entries);
                if count > 0 {
                    s.push_toast(
                        ToastLevel::Success,
                        t_args("medium.drawer_restored", &[("count", count.to_string())]),
                    );
                }
                changed = true;
            }
        }
    } else {
        let paths = s.drawer.paths();
        if paths != s.medium.drawer_saved {
            s.medium.drawer_saved = paths.clone();
            if let Some(file) = s.config.as_mut() {
                file.config_mut().drawer.paths = paths;
            }
            save_config(s);
        }
    }
    changed
}

// ---------------------------------------------------------------------------
// Views: main-area Media/Recent + overlays
// ---------------------------------------------------------------------------

fn action_button(
    key: &str,
    label: String,
    p: &theme::Palette,
    primary: bool,
    action: fn(&mut AppState),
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
        .on_press(move |s: &mut AppState, _: &mut Tx| action(s))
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

fn path_row(s: &AppState, path: &Path, p: &theme::Palette) -> El {
    let is_dir = path.is_dir();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| path.display().to_string());
    let parent = path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let kind = medium::preview_kind(path);
    let icon = match kind {
        PreviewKind::Image => &icons::PHOTO,
        PreviewKind::Video => &icons::VIDEO,
        PreviewKind::Audio => &icons::MUSIC,
        PreviewKind::Folder => &icons::FOLDER,
        _ => &icons::DOCUMENT,
    };
    let target = path.to_path_buf();
    let badge = git_badge(s, path);
    row()
        .key(format!("medium/item/{}", path.display()))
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
        .label(name.clone())
        .help(path.display().to_string())
        .cursor(rune::Cursor::Pointer)
        .on_press(move |s: &mut AppState, _: &mut Tx| {
            if target.is_dir() {
                exit(s);
                s.navigate(target.display().to_string());
            } else {
                s.open_external(&target);
            }
        })
        .on_secondary_press({
            let target = path.to_path_buf();
            move |s: &mut AppState, press, tx: &mut Tx| {
                open_result_menu(
                    s,
                    target.clone(),
                    (press.x, press.y),
                    format!("medium/item/{}", target.display()),
                    tx,
                );
            }
        })
        .child(glyph(icon, 16.0, p.text_secondary.ink()))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(txt(name, TYPE_BODY_MEDIUM, p.text_primary.ink()).truncate())
                .child(txt(parent, TYPE_CAPTION, p.text_muted.ink()).truncate()),
        )
        .child(match badge {
            Some(letter) => txt(letter.to_string(), TYPE_MICRO, p.warning.ink()),
            None => txt(String::new(), TYPE_MICRO, p.text_muted.ink()),
        })
        .child(txt(
            if is_dir {
                String::new()
            } else {
                std::fs::metadata(path)
                    .map(|m| i18n::size(m.len()))
                    .unwrap_or_default()
            },
            TYPE_CAPTION,
            p.text_muted.ink(),
        ))
}

pub(super) fn view(s: &AppState, appearance: theme::Appearance) -> El {
    let p = appearance.palette();
    let Some(active) = s.medium.view else {
        return el().grow(1.0);
    };
    let title = match active {
        MediumView::RecentFiles => t("medium.recent_files"),
        MediumView::Media => t("medium.media"),
    };
    let mut header = row()
        .key("medium/header")
        .w_full()
        .px(20.0)
        .pt(18.0)
        .pb(12.0)
        .gap(10.0)
        .center_y()
        .child(
            row()
                .key("medium/back")
                .size(30.0, 30.0)
                .center()
                .radius(7.0)
                .fill(p.surface_overlay.ink())
                .border(1.0, p.border.ink())
                .focusable(true)
                .role("button")
                .label(t("tags.back_to_files"))
                .on_press(|s: &mut AppState, _: &mut Tx| exit(s))
                .child(glyph(&icons::ARROW_LEFT, 14.0, p.text_primary.ink())),
        )
        .child(txt(title, TYPE_BODY_MEDIUM, p.text_primary.ink()))
        .child(txt(
            t_args(
                "medium.items_count",
                &[("count", s.medium.results.len().to_string())],
            ),
            TYPE_MICRO,
            p.text_muted.ink(),
        ))
        .child(el().grow(1.0));
    if active == MediumView::RecentFiles {
        header = header.child(action_button(
            "medium/clear-recent",
            t("medium.clear_recent"),
            &p,
            false,
            clear_recent_folders,
        ));
    }
    if s.medium.loading {
        header = header
            .child(txt(t("medium.loading"), TYPE_MICRO, p.accent.ink()))
            .child(action_button(
                "medium/cancel-scan",
                t("medium.cancel"),
                &p,
                false,
                cancel_scan,
            ));
    }
    // Media category chips: each with its fixed luminous color.
    let chips: Option<El> = if active == MediumView::Media {
        let mut strip = row()
            .key("medium/categories")
            .w_full()
            .px(20.0)
            .pb(10.0)
            .gap(6.0)
            .center_y();
        for category in medium::MediaCategory::ALL {
            let selected = s.medium.category == category;
            let glyph_kind = match category {
                medium::MediaCategory::All => SidebarGlyph::Star,
                medium::MediaCategory::Images => SidebarGlyph::Images,
                medium::MediaCategory::Videos => SidebarGlyph::Videos,
                medium::MediaCategory::Audio => SidebarGlyph::Audio,
                medium::MediaCategory::Documents => SidebarGlyph::Documents,
                medium::MediaCategory::Archives => SidebarGlyph::Archives,
                medium::MediaCategory::Code => SidebarGlyph::Code,
            };
            let color = crate::views::sidebar::glyph_color(glyph_kind);
            strip = strip.child(
                row()
                    .key(format!("medium/cat/{}", category.name()))
                    .px(10.0)
                    .py(6.0)
                    .gap(6.0)
                    .center_y()
                    .radius(theme::RADIUS_MD)
                    .fill(if selected {
                        color.with_alpha(56).ink()
                    } else {
                        p.surface_overlay.ink()
                    })
                    .border(
                        1.0,
                        if selected {
                            color.ink()
                        } else {
                            p.border.ink()
                        },
                    )
                    .focusable(true)
                    .role("button")
                    .label(t(&format!("medium.cat.{}", category.name())))
                    .on_press(move |s: &mut AppState, _: &mut Tx| {
                        start_scan(s, MediumView::Media, category);
                    })
                    .child(glyph(glyph_kind.icon(), 14.0, color.ink()))
                    .child(txt(
                        t(&format!("medium.cat.{}", category.name())),
                        TYPE_SMALL,
                        p.text_primary.ink(),
                    )),
            );
        }
        Some(strip)
    } else {
        None
    };
    let body: El = if s.medium.loading && s.medium.results.is_empty() {
        col()
            .key("medium/loading")
            .w_full()
            .grow(1.0)
            .center()
            .gap(8.0)
            .child(glyph(&icons::SEARCH, 28.0, p.accent.ink()))
            .child(txt(
                t("medium.loading"),
                TYPE_BODY_MEDIUM,
                p.text_primary.ink(),
            ))
    } else if s.medium.results.is_empty() {
        col()
            .key("medium/empty")
            .w_full()
            .grow(1.0)
            .center()
            .gap(8.0)
            .px(32.0)
            .child(glyph(&icons::STAR, 28.0, p.text_muted.ink()))
            .child(txt(t("easy.empty"), TYPE_BODY_MEDIUM, p.text_primary.ink()))
    } else {
        let mut list = col().key("medium/list").w_full().px(20.0).pb(20.0).gap(4.0);
        for path in &s.medium.results {
            list = list.child(path_row(s, path, &p));
        }
        col()
            .grow(1.0)
            .w_full()
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(list)
            .scroll_bar_styled(p.scroll_bar_style())
    };
    col()
        .key("medium/view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(theme::window_fill(p.bg).ink())
        .child(header)
        .children(chips)
        .child(super::super::hairline(p.border_subtle.ink()))
        .child(body)
}

fn panel(p: &theme::Palette, width: f32, content: El) -> El {
    el().key("medium/overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .child(
            el().key("medium/scrim")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(p.scrim.ink())
                .on_press(|s: &mut AppState, _: &mut Tx| close_overlay(s)),
        )
        .child(
            col()
                .key("medium/panel")
                .w(width)
                .max_h(640.0)
                .radius(theme::RADIUS_LG)
                .fill(p.surface.ink())
                .border(1.0, p.border.ink())
                .child(content),
        )
}

fn overlay_header(title: String, p: &theme::Palette) -> El {
    row()
        .key("medium/overlay-header")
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
                .key("medium/close")
                .size(28.0, 28.0)
                .center()
                .radius(7.0)
                .fill(p.surface_overlay.ink())
                .border(1.0, p.border.ink())
                .focusable(true)
                .role("button")
                .label(t("common.close"))
                .on_press(|s: &mut AppState, _: &mut Tx| close_overlay(s))
                .child(glyph(&icons::CLOSE, 13.0, p.text_primary.ink())),
        )
}

fn text_field(
    key: &'static str,
    placeholder: String,
    p: &theme::Palette,
    edit: &rune::TextEdit,
    get: fn(&mut AppState) -> Option<&mut rune::TextEdit>,
) -> El {
    rune::text_input(edit, TYPE_BODY.rune())
        .key(key)
        .grow(1.0)
        .min_w(0.0)
        .h(32.0)
        .single_line()
        .placeholder(placeholder.clone(), p.text_muted.ink())
        .label(placeholder)
        .color(p.text_primary.ink())
        .on_edit_opt(move |s: &mut AppState| get(s))
}

fn toggle_chip(
    key: &str,
    label: String,
    on: bool,
    p: &theme::Palette,
    action: fn(&mut AppState),
) -> El {
    row()
        .key(key.to_owned())
        .px(10.0)
        .py(6.0)
        .center()
        .radius(theme::RADIUS_MD)
        .fill(if on {
            p.accent_muted.ink()
        } else {
            p.surface_overlay.ink()
        })
        .border(1.0, if on { p.accent.ink() } else { p.border.ink() })
        .focusable(true)
        .role("button")
        .label(label.clone())
        .on_press(move |s: &mut AppState, _: &mut Tx| action(s))
        .child(txt(
            format!("{} {label}", if on { "✓" } else { "○" }),
            TYPE_SMALL,
            p.text_primary.ink(),
        ))
}

pub(super) fn overlay_view(s: &AppState, appearance: theme::Appearance) -> Option<El> {
    let p = appearance.palette();
    let overlay = s.medium.overlay.as_ref()?;
    Some(match overlay {
        Overlay::Preview(state) => preview_overlay(s, state, &p),
        Overlay::Bulk(state) => bulk_overlay(state, &p),
        Overlay::Actions {
            name,
            command,
            extensions,
            folders,
            files,
        } => actions_overlay(s, name, command, extensions, *folders, *files, &p),
        Overlay::Palette { query } => palette_overlay(s, query, &p),
        Overlay::CompressMedia { paths, size } => {
            let content = col()
                .key("medium/compress")
                .w_full()
                .px(18.0)
                .pb(18.0)
                .gap(10.0)
                .child(overlay_header(t("medium.compress_media"), &p))
                .child(txt(
                    paths
                        .iter()
                        .filter_map(|path| {
                            path.file_name().map(|n| n.to_string_lossy().into_owned())
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                    TYPE_SMALL,
                    p.text_secondary.ink(),
                ))
                .child(text_field(
                    "medium/target-size",
                    t("medium.target_size"),
                    &p,
                    size,
                    |s| match &mut s.medium.overlay {
                        Some(Overlay::CompressMedia { size, .. }) => Some(size),
                        _ => None,
                    },
                ))
                .child(row().gap(8.0).justify_end().child(action_button(
                    "medium/compress-run",
                    t("medium.compress_media"),
                    &p,
                    true,
                    run_compress_media,
                )));
            panel(&p, 460.0, content)
        }
        Overlay::Share => share_overlay(s, &p),
    })
}

fn preview_overlay(s: &AppState, state: &PreviewState, p: &theme::Palette) -> El {
    let path = state.siblings.get(state.index).cloned().unwrap_or_default();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut body = col()
        .key("medium/preview-body")
        .w_full()
        .px(18.0)
        .pb(18.0)
        .gap(10.0)
        .child(overlay_header(name, p));
    if let Some(pixels) = &state.pixels {
        let (w, h) = state.pixel_size;
        let scale = (560.0 / w.max(1) as f32)
            .min(380.0 / h.max(1) as f32)
            .min(1.0);
        body = body.child(
            row().w_full().center().child(
                el().key("medium/preview-image")
                    .size((w as f32 * scale).max(1.0), (h as f32 * scale).max(1.0))
                    .radius(theme::RADIUS_MD)
                    .pixels_fit(pixels, rune::SurfaceFit::Fit),
            ),
        );
    }
    if !state.content.meta.is_empty() {
        body = body.child(txt(
            state.content.meta.join(" · "),
            TYPE_CAPTION,
            p.text_muted.ink(),
        ));
    }
    if let Some(notice) = &state.content.notice {
        let label = if notice == "binary" {
            t("medium.preview_binary")
        } else if let Some(tool) = notice.strip_prefix("tool-missing:") {
            t_args("medium.tool_missing", &[("tool", tool.to_owned())])
        } else {
            notice.clone()
        };
        body = body.child(txt(label, TYPE_SMALL, p.warning.ink()));
    }
    if !state.content.lines.is_empty() {
        let mut lines = col().key("medium/preview-lines").w_full().gap(2.0);
        for line in state.content.lines.iter().take(300) {
            lines = lines.child(
                txt(
                    if line.is_empty() {
                        " ".to_owned()
                    } else {
                        line.clone()
                    },
                    TYPE_MONO,
                    p.text_primary.ink(),
                )
                .truncate(),
            );
        }
        body = body.child(
            col()
                .w_full()
                .max_h(380.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(lines)
                .scroll_bar_styled(p.scroll_bar_style()),
        );
    }
    body = body.child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(action_button("medium/prev", "◀".into(), p, false, |s| {
                preview_step(s, -1)
            }))
            .child(txt(
                format!("{} / {}", state.index + 1, state.siblings.len()),
                TYPE_CAPTION,
                p.text_muted.ink(),
            ))
            .child(action_button("medium/next", "▶".into(), p, false, |s| {
                preview_step(s, 1)
            }))
            .child(el().grow(1.0))
            .child(txt(
                t("medium.preview_hint"),
                TYPE_MICRO,
                p.text_muted.ink(),
            )),
    );
    let _ = s;
    panel(p, 640.0, body)
}

fn bulk_overlay(state: &BulkState, p: &theme::Palette) -> El {
    let plan = medium::plan_bulk_rename(&state.paths, &bulk_spec(state));
    let changed = plan
        .iter()
        .filter(|i| i.changed && i.problem.is_none())
        .count();
    let problems = plan.iter().filter(|i| i.problem.is_some()).count();
    let mut preview = col().key("medium/bulk-preview").w_full().gap(2.0);
    for item in plan.iter().take(12) {
        let from = item
            .from
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let to = item
            .to
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let color = if item.problem.is_some() {
            p.danger.ink()
        } else {
            p.text_secondary.ink()
        };
        preview = preview.child(txt(format!("{from}  →  {to}"), TYPE_MONO, color).truncate());
    }
    let content = col()
        .key("medium/bulk")
        .w_full()
        .px(18.0)
        .pb(18.0)
        .gap(10.0)
        .child(overlay_header(t("medium.bulk_rename"), p))
        .child(
            row()
                .gap(8.0)
                .child(text_field(
                    "medium/bulk-find",
                    t("medium.bulk_find"),
                    p,
                    &state.find,
                    |s| match &mut s.medium.overlay {
                        Some(Overlay::Bulk(state)) => Some(&mut state.find),
                        _ => None,
                    },
                ))
                .child(text_field(
                    "medium/bulk-replace",
                    t("medium.bulk_replace"),
                    p,
                    &state.replace,
                    |s| match &mut s.medium.overlay {
                        Some(Overlay::Bulk(state)) => Some(&mut state.replace),
                        _ => None,
                    },
                )),
        )
        .child(
            row()
                .gap(8.0)
                .child(text_field(
                    "medium/bulk-prefix",
                    t("medium.bulk_prefix"),
                    p,
                    &state.prefix,
                    |s| match &mut s.medium.overlay {
                        Some(Overlay::Bulk(state)) => Some(&mut state.prefix),
                        _ => None,
                    },
                ))
                .child(text_field(
                    "medium/bulk-suffix",
                    t("medium.bulk_suffix"),
                    p,
                    &state.suffix,
                    |s| match &mut s.medium.overlay {
                        Some(Overlay::Bulk(state)) => Some(&mut state.suffix),
                        _ => None,
                    },
                )),
        )
        .child(
            row()
                .gap(8.0)
                .child(toggle_chip(
                    "medium/bulk-regex",
                    t("medium.bulk_regex"),
                    state.regex,
                    p,
                    |s| {
                        if let Some(Overlay::Bulk(state)) = &mut s.medium.overlay {
                            state.regex = !state.regex;
                        }
                    },
                ))
                .child(toggle_chip(
                    "medium/bulk-numbering",
                    t("medium.bulk_numbering"),
                    state.numbering,
                    p,
                    |s| {
                        if let Some(Overlay::Bulk(state)) = &mut s.medium.overlay {
                            state.numbering = !state.numbering;
                        }
                    },
                ))
                .child(toggle_chip(
                    "medium/bulk-case",
                    format!("{:?}", state.case),
                    state.case != RenameCase::Keep,
                    p,
                    |s| {
                        if let Some(Overlay::Bulk(state)) = &mut s.medium.overlay {
                            state.case = match state.case {
                                RenameCase::Keep => RenameCase::Lower,
                                RenameCase::Lower => RenameCase::Upper,
                                RenameCase::Upper => RenameCase::Title,
                                RenameCase::Title => RenameCase::Keep,
                            };
                        }
                    },
                )),
        )
        .child(preview)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(txt(
                    if problems > 0 {
                        format!("{problems} ⚠")
                    } else {
                        String::new()
                    },
                    TYPE_SMALL,
                    p.danger.ink(),
                ))
                .child(el().grow(1.0))
                .child(action_button(
                    "medium/bulk-apply",
                    t_args("medium.bulk_apply", &[("count", changed.to_string())]),
                    p,
                    true,
                    run_bulk_rename,
                )),
        );
    panel(p, 620.0, content)
}

fn actions_overlay(
    s: &AppState,
    name: &rune::TextEdit,
    command: &rune::TextEdit,
    extensions: &rune::TextEdit,
    folders: bool,
    files: bool,
    p: &theme::Palette,
) -> El {
    let mut list = col().key("medium/actions-list").w_full().gap(4.0);
    if let Some(file) = s.config.as_ref() {
        for action in &file.config().custom_actions.actions {
            let action_name = action.name.clone();
            let label = format!("{} — {}", action.name, action.command);
            list = list.child(
                row()
                    .key(format!("medium/action/{}", action.name))
                    .w_full()
                    .px(10.0)
                    .py(7.0)
                    .gap(8.0)
                    .center_y()
                    .radius(theme::RADIUS_MD)
                    .fill(p.surface_overlay.ink())
                    .border(1.0, p.border_subtle.ink())
                    .child(
                        txt(label, TYPE_SMALL, p.text_primary.ink())
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(
                        row()
                            .key(format!("medium/action-delete/{}", action.name))
                            .px(8.0)
                            .py(4.0)
                            .center()
                            .radius(theme::RADIUS_SM)
                            .focusable(true)
                            .role("button")
                            .label(t("medium.action_delete"))
                            .hover_fill(p.surface_hover.ink())
                            .on_press(move |s: &mut AppState, _: &mut Tx| {
                                delete_action(s, &action_name)
                            })
                            .child(txt(t("medium.action_delete"), TYPE_SMALL, p.danger.ink())),
                    ),
            );
        }
    }
    let content = col()
        .key("medium/actions")
        .w_full()
        .px(18.0)
        .pb(18.0)
        .gap(10.0)
        .child(overlay_header(t("medium.custom_actions"), p))
        .child(
            col()
                .w_full()
                .max_h(220.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list)
                .scroll_bar_styled(p.scroll_bar_style()),
        )
        .child(text_field(
            "medium/action-name",
            t("medium.action_name"),
            p,
            name,
            |s| match &mut s.medium.overlay {
                Some(Overlay::Actions { name, .. }) => Some(name),
                _ => None,
            },
        ))
        .child(text_field(
            "medium/action-command",
            t("medium.action_command"),
            p,
            command,
            |s| match &mut s.medium.overlay {
                Some(Overlay::Actions { command, .. }) => Some(command),
                _ => None,
            },
        ))
        .child(text_field(
            "medium/action-extensions",
            t("medium.action_extensions"),
            p,
            extensions,
            |s| match &mut s.medium.overlay {
                Some(Overlay::Actions { extensions, .. }) => Some(extensions),
                _ => None,
            },
        ))
        .child(
            row()
                .gap(8.0)
                .child(toggle_chip(
                    "medium/action-folders",
                    t("medium.action_folders"),
                    folders,
                    p,
                    |s| {
                        if let Some(Overlay::Actions { folders, .. }) = &mut s.medium.overlay {
                            *folders = !*folders;
                        }
                    },
                ))
                .child(toggle_chip(
                    "medium/action-files",
                    t("medium.action_files"),
                    files,
                    p,
                    |s| {
                        if let Some(Overlay::Actions { files, .. }) = &mut s.medium.overlay {
                            *files = !*files;
                        }
                    },
                ))
                .child(el().grow(1.0))
                .child(action_button(
                    "medium/action-import",
                    t("medium.action_import_legacy"),
                    p,
                    false,
                    import_legacy_actions,
                ))
                .child(action_button(
                    "medium/action-add",
                    t("medium.action_add"),
                    p,
                    true,
                    save_action,
                )),
        );
    panel(p, 640.0, content)
}

fn palette_overlay(s: &AppState, query: &rune::TextEdit, p: &theme::Palette) -> El {
    let commands = palette_commands(s);
    let labels: Vec<String> = commands.iter().map(|(_, label, _)| label.clone()).collect();
    let ranked = medium::palette_rank(&labels, &query.text);
    let mut list = col().key("medium/palette-list").w_full().gap(2.0);
    for index in ranked.iter().take(14) {
        let (id, label, shortcut) = &commands[*index];
        let id = id.clone();
        list = list.child(
            row()
                .key(format!("medium/palette/{id}"))
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(10.0)
                .center_y()
                .radius(theme::RADIUS_MD)
                .hover_fill(p.surface_hover.ink())
                .focusable(true)
                .role("button")
                .label(label.clone())
                .on_press(move |s: &mut AppState, tx: &mut Tx| run_palette_command(s, &id, tx))
                .child(
                    txt(label.clone(), TYPE_BODY, p.text_primary.ink())
                        .grow(1.0)
                        .truncate(),
                )
                .child(txt(
                    shortcut.unwrap_or_default().to_owned(),
                    TYPE_CAPTION,
                    p.text_muted.ink(),
                )),
        );
    }
    let content = col()
        .key("medium/palette")
        .w_full()
        .px(18.0)
        .pb(18.0)
        .gap(10.0)
        .child(overlay_header(t("medium.palette"), p))
        .child(
            rune::text_input(query, TYPE_BODY.rune())
                .key("medium/palette-query")
                .w_full()
                .h(34.0)
                .single_line()
                .placeholder(t("medium.palette_hint"), p.text_muted.ink())
                .label(t("medium.palette"))
                .color(p.text_primary.ink())
                .autofocus()
                .on_edit_opt(|s: &mut AppState| match &mut s.medium.overlay {
                    Some(Overlay::Palette { query }) => Some(query),
                    _ => None,
                })
                .on_submit(|s: &mut AppState, tx: &mut Tx| {
                    let query_text = match &s.medium.overlay {
                        Some(Overlay::Palette { query }) => query.text.clone(),
                        _ => String::new(),
                    };
                    let commands = palette_commands(s);
                    let labels: Vec<String> =
                        commands.iter().map(|(_, label, _)| label.clone()).collect();
                    if let Some(first) = medium::palette_rank(&labels, &query_text).first() {
                        let id = commands[*first].0.clone();
                        run_palette_command(s, &id, tx);
                    }
                }),
        )
        .child(list);
    panel(p, 560.0, content)
}

fn share_overlay(s: &AppState, p: &theme::Palette) -> El {
    let (url, root) = s
        .medium
        .share
        .as_ref()
        .map(|server| (server.url.clone(), server.root.display().to_string()))
        .unwrap_or_default();
    let url_copy = url.clone();
    let content = col()
        .key("medium/share")
        .w_full()
        .px(18.0)
        .pb(18.0)
        .gap(10.0)
        .child(overlay_header(t("medium.share_lan"), p))
        .child(txt(
            t_args("medium.share_running", &[("path", root)]),
            TYPE_SMALL,
            p.text_secondary.ink(),
        ))
        .child(
            row()
                .w_full()
                .px(12.0)
                .py(10.0)
                .radius(theme::RADIUS_MD)
                .fill(p.surface_overlay.ink())
                .border(1.0, p.border.ink())
                .child(txt(url, TYPE_MONO, p.accent.ink()).truncate()),
        )
        .child(
            txt(t("medium.share_warning"), TYPE_SMALL, p.warning.ink())
                .w_full()
                .wrap(),
        )
        .child(
            row()
                .gap(8.0)
                .justify_end()
                .child(
                    row()
                        .key("medium/share-copy")
                        .px(12.0)
                        .py(7.0)
                        .center()
                        .radius(theme::RADIUS_MD)
                        .fill(p.surface_overlay.ink())
                        .border(1.0, p.border.ink())
                        .focusable(true)
                        .role("button")
                        .label(t("medium.copy_link"))
                        .on_press(move |_: &mut AppState, tx: &mut Tx| tx.copy(url_copy.clone()))
                        .child(txt(t("medium.copy_link"), TYPE_SMALL, p.text_primary.ink())),
                )
                .child(action_button(
                    "medium/share-stop",
                    t("medium.share_stop"),
                    p,
                    true,
                    stop_share,
                )),
        );
    panel(p, 520.0, content)
}

/// Scene helpers for headless snapshots (`--snap --scene medium-*`).
pub(crate) fn scene_preview(s: &mut AppState, path: &Path, siblings: Vec<PathBuf>) {
    let index = siblings.iter().position(|p| p == path).unwrap_or(0);
    let (content, pixels, pixel_size) = load_preview(path);
    s.medium.overlay = Some(Overlay::Preview(PreviewState {
        siblings,
        index,
        content,
        pixels,
        pixel_size,
    }));
}

pub(crate) fn scene_palette(s: &mut AppState) {
    s.medium.overlay = Some(Overlay::Palette {
        query: rune::TextEdit::default(),
    });
}

pub(crate) fn scene_bulk(s: &mut AppState, paths: Vec<PathBuf>) {
    s.medium.overlay = Some(Overlay::Bulk(Box::new(BulkState {
        paths,
        find: rune::TextEdit::new("IMG".to_owned()),
        replace: rune::TextEdit::new("photo".to_owned()),
        numbering: true,
        ..BulkState::default()
    })));
}

pub(crate) fn scene_share(s: &mut AppState, root: &Path) {
    if let Ok(server) = ShareServer::start(root) {
        s.medium.share = Some(server);
    }
    s.medium.overlay = Some(Overlay::Share);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_section_builds_with_rows_and_badges() {
        let home = std::env::temp_dir().join(format!("dalil-places-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for name in [
            "Desktop",
            "Documents",
            "Downloads",
            "Music",
            "Pictures",
            "Videos",
        ] {
            std::fs::create_dir_all(home.join(name)).unwrap();
        }
        std::fs::write(home.join("Downloads/fresh.txt"), "x").unwrap();
        let mut state = AppState::default();
        state.home = Some(home.clone());
        state.shell.sidebar.sections.push(SidebarSectionView {
            id: "custom:favorites".into(),
            title: "Favorites".into(),
            ..SidebarSectionView::default()
        });
        rebuild_places(&mut state);
        let places = state
            .shell
            .sidebar
            .sections
            .iter()
            .find(|sec| sec.id == PLACES_SECTION_ID)
            .expect("places section");
        // Places holds real folders only; Recent/Media live in Library,
        // bookmarks in their own section, and no category rows crowd it.
        assert!(!places.rows.iter().any(|r| r.id == ROW_RECENT_FILES));
        assert!(!places.rows.iter().any(|r| r.id == ROW_MEDIA));
        let library = state
            .shell
            .sidebar
            .sections
            .iter()
            .find(|sec| sec.id == LIBRARY_SECTION_ID)
            .expect("library section");
        assert_eq!(library.rows.len(), 2);
        assert!(library.rows.iter().any(|r| r.id == ROW_RECENT_FILES));
        assert!(library.rows.iter().any(|r| r.id == ROW_MEDIA));
        let downloads = places
            .rows
            .iter()
            .find(|r| r.id.ends_with("Downloads"))
            .expect("downloads row");
        assert_eq!(downloads.detail.as_deref(), Some("1"));
        // No duplicates: Documents/Videos/Music/Pictures appear once, as
        // the real folders carrying the distinctive category icons, and
        // no Media search-category rows repeat them.
        for (folder, glyph) in [
            ("Documents", SidebarGlyph::Documents),
            ("Videos", SidebarGlyph::Videos),
            ("Music", SidebarGlyph::Audio),
            ("Pictures", SidebarGlyph::Images),
        ] {
            let matches: Vec<_> = places
                .rows
                .iter()
                .filter(|r| r.label.trim() == folder)
                .collect();
            assert_eq!(matches.len(), 1, "{folder} listed once");
            assert_eq!(matches[0].glyph, glyph, "{folder} icon");
            assert_eq!(
                matches[0].id,
                home.join(folder).display().to_string(),
                "{folder} opens the real folder"
            );
        }
        assert!(
            !state
                .shell
                .sidebar
                .sections
                .iter()
                .flat_map(|sec| &sec.rows)
                .any(|r| r.id.starts_with("medium:media:")),
            "Media categories live inside the Media view, not the sidebar"
        );
        // bring_to_front keeps places right after favorites in top_order too.
        state.shell.sidebar.top_order = vec![
            "custom:favorites".into(),
            "bookmarks".into(),
            "devices".into(),
        ];
        super::super::dalil_easy::bring_to_front(&mut state);
        assert_eq!(state.shell.sidebar.top_order[1], PLACES_SECTION_ID);
    }

    #[test]
    fn palette_commands_cover_medium_group() {
        let state = AppState::default();
        let commands = palette_commands(&state);
        for id in [
            "preview",
            "bulk-rename",
            "share-lan",
            "media",
            "recent-files",
        ] {
            assert!(commands.iter().any(|(c, _, _)| c == id), "{id}");
        }
    }
}
