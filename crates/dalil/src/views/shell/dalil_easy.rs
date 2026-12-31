//! Phase B1 easy-group UI: Starred, free-text tags, Smart Folders,
//! Saved/Advanced Search and the Disk Analyzer. Logic + persistence are in
//! `dalil_core::easy` and `config.toml`; this module is the shell surface.

use std::path::{Path, PathBuf};

use dalil_core::ToastLevel;
use dalil_core::easy::{
    DiskReport, SmartFolder, SmartQuery, analyze_disk, run_smart_query_cancellable,
};
use rune::{El, ScrollSpec, Tx, col, el, row};
use rune_kit::ScrollBar as _;

use crate::i18n::{self, t, t_args};
use crate::state::AppState;
use crate::theme::{self, TYPE_BODY, TYPE_BODY_MEDIUM, TYPE_CAPTION, TYPE_MICRO, TYPE_SMALL};
use crate::views::sidebar::{SidebarGlyph, SidebarRowView, SidebarSectionView};
use crate::views::{Ink, glyph, icons, txt};

pub const STARRED_SECTION_ID: &str = "easy-starred";
pub const SMART_SECTION_ID: &str = "easy-smart";
pub const SAVED_SECTION_ID: &str = "easy-saved";
pub const TEXT_TAGS_SECTION_ID: &str = "easy-text-tags";
pub const ROW_STARRED: &str = "easy:starred";
pub const ROW_ADVANCED: &str = "easy:advanced";
pub const ROW_DISK: &str = "easy:disk";
pub const ROW_SMART_PREFIX: &str = "easy:smart:";
pub const ROW_SAVED_PREFIX: &str = "easy:saved:";
pub const ROW_TEXT_TAG_PREFIX: &str = "easy:text-tag:";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EasyView {
    Starred,
    Advanced,
    Disk,
    Smart(usize),
    Saved(usize),
    TextTag(String),
}

enum EasyJob {
    Results(Vec<PathBuf>),
    Disk(Box<DiskReport>),
}

#[derive(Default)]
pub struct EasyUi {
    pub active: Option<EasyView>,
    pub results: Vec<PathBuf>,
    pub disk: Option<DiskReport>,
    pub query: rune::TextEdit,
    pub name: rune::TextEdit,
    /// A background smart-folder/disk scan is running.
    pub loading: bool,
    scan_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    scan_rx: Option<std::sync::mpsc::Receiver<(u64, EasyJob)>>,
    scan_generation: u64,
}

pub fn cancel_scan(s: &mut AppState) {
    if let Some(cancel) = s.easy.scan_cancel.take() {
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    s.easy.scan_rx = None;
    s.easy.loading = false;
}

fn start_job(
    s: &mut AppState,
    job: impl FnOnce(&std::sync::atomic::AtomicBool) -> EasyJob + Send + 'static,
) {
    cancel_scan(s);
    s.easy.loading = true;
    s.easy.scan_generation += 1;
    let generation = s.easy.scan_generation;
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    s.easy.scan_cancel = Some(cancel.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    s.easy.scan_rx = Some(rx);
    let wake = s.wake.clone();
    std::thread::spawn(move || {
        let result = job(&cancel);
        let _ = tx.send((generation, result));
        if let Some(waker) = &wake {
            waker();
        }
    });
}

pub fn poll(s: &mut AppState) -> bool {
    if let Some(rx) = &s.easy.scan_rx
        && let Ok((generation, job)) = rx.try_recv()
    {
        if generation == s.easy.scan_generation {
            match job {
                EasyJob::Results(results) => s.easy.results = results,
                EasyJob::Disk(report) => s.easy.disk = Some(*report),
            }
            s.easy.loading = false;
            s.easy.scan_rx = None;
            s.easy.scan_cancel = None;
            return true;
        }
    }
    false
}

impl EasyUi {
    pub fn active_sidebar_row_id(&self) -> Option<String> {
        match &self.active {
            Some(EasyView::Starred) => Some(ROW_STARRED.into()),
            Some(EasyView::Advanced) => Some(ROW_ADVANCED.into()),
            Some(EasyView::Disk) => Some(ROW_DISK.into()),
            Some(EasyView::Smart(i)) => Some(format!("{ROW_SMART_PREFIX}{i}")),
            Some(EasyView::Saved(i)) => Some(format!("{ROW_SAVED_PREFIX}{i}")),
            Some(EasyView::TextTag(tag)) => Some(format!("{ROW_TEXT_TAG_PREFIX}{tag}")),
            None => None,
        }
    }
}

fn save_config(s: &mut AppState) {
    if let Some(file) = s.config.as_mut()
        && let Err(error) = file.save()
    {
        s.push_toast(ToastLevel::Error, error.to_string());
    }
}

/// Rebuild the four easy-group sidebar sections from config.
pub fn rebuild_sections(s: &mut AppState) {
    let (starred_count, smart, saved, text_tags) = match s.config.as_ref() {
        Some(file) => {
            let c = file.config();
            (
                c.starred.paths.len(),
                c.smart_folders.folders.clone(),
                c.saved_searches.searches.clone(),
                c.text_tags.all_tags(),
            )
        }
        None => (0, Vec::new(), Vec::new(), Vec::new()),
    };
    let row = |id: String, label: String, glyph: SidebarGlyph| SidebarRowView {
        id,
        label,
        glyph,
        ..SidebarRowView::default()
    };
    let sections: Vec<(String, String, Vec<SidebarRowView>)> = vec![
        (
            STARRED_SECTION_ID.into(),
            t("easy.starred"),
            vec![
                row(
                    ROW_STARRED.into(),
                    format!("{} ({starred_count})", t("easy.starred")),
                    SidebarGlyph::Star,
                ),
                row(
                    ROW_ADVANCED.into(),
                    t("easy.advanced_search"),
                    SidebarGlyph::Search,
                ),
                row(
                    ROW_DISK.into(),
                    t("easy.disk_analyzer"),
                    SidebarGlyph::Clean,
                ),
            ],
        ),
        (
            SMART_SECTION_ID.into(),
            t("easy.smart_folders"),
            smart
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    row(
                        format!("{ROW_SMART_PREFIX}{i}"),
                        f.name.clone(),
                        SidebarGlyph::Folder,
                    )
                })
                .collect(),
        ),
        (
            SAVED_SECTION_ID.into(),
            t("easy.saved_searches"),
            saved
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    row(
                        format!("{ROW_SAVED_PREFIX}{i}"),
                        f.name.clone(),
                        SidebarGlyph::Search,
                    )
                })
                .collect(),
        ),
        (
            TEXT_TAGS_SECTION_ID.into(),
            t("easy.text_tags"),
            text_tags
                .iter()
                .map(|tag| {
                    row(
                        format!("{ROW_TEXT_TAG_PREFIX}{tag}"),
                        format!("#{tag}"),
                        SidebarGlyph::Tag,
                    )
                })
                .collect(),
        ),
    ];
    for (id, title, rows) in sections {
        if let Some(section) = s.shell.sidebar.sections.iter_mut().find(|sec| sec.id == id) {
            section.title = title;
            section.rows = rows;
            section.hidden = false;
        } else {
            s.shell.sidebar.sections.push(SidebarSectionView {
                id,
                title,
                icon: None,
                color: None,
                hidden: false,
                collapsed: false,
                rows,
            });
        }
    }
}

pub fn is_easy_row(row_id: &str) -> bool {
    row_id.starts_with("easy:")
}

fn current_dir(s: &AppState) -> PathBuf {
    s.workspace
        .active_pane()
        .map(|pane| pane.nav.current.clone())
        .or_else(|| s.home.clone())
        .unwrap_or_default()
}

fn run_query(s: &mut AppState, folder: &SmartFolder) {
    let root = if folder.root.trim().is_empty() {
        current_dir(s)
    } else {
        PathBuf::from(&folder.root)
    };
    let query = SmartQuery::parse(&folder.query);
    let (tags, starred) = s
        .config
        .as_ref()
        .map(|f| (f.config().text_tags.clone(), f.config().starred.clone()))
        .unwrap_or_default();
    s.easy.results.clear();
    start_job(s, move |cancel| {
        EasyJob::Results(run_smart_query_cancellable(
            &root, &query, &tags, &starred, 1000, cancel,
        ))
    });
}

pub fn activate_row(s: &mut AppState, row_id: &str) {
    super::bookmarks::exit(s);
    super::tags::exit(s);
    #[cfg(any(windows, target_os = "linux"))]
    super::trash::exit(s);
    s.easy.results.clear();
    if row_id == ROW_STARRED {
        s.easy.active = Some(EasyView::Starred);
        s.easy.results = s
            .config
            .as_ref()
            .map(|f| f.config().starred.paths.clone())
            .unwrap_or_default();
    } else if row_id == ROW_ADVANCED {
        s.easy.active = Some(EasyView::Advanced);
    } else if row_id == ROW_DISK {
        open_disk_analyzer(s, None);
    } else if let Some(index) = row_id
        .strip_prefix(ROW_SMART_PREFIX)
        .and_then(|v| v.parse::<usize>().ok())
    {
        let folder = s
            .config
            .as_ref()
            .and_then(|f| f.config().smart_folders.folders.get(index).cloned());
        s.easy.active = Some(EasyView::Smart(index));
        if let Some(folder) = folder {
            s.easy.query = rune::TextEdit::new(folder.query.clone());
            run_query(s, &folder);
        }
    } else if let Some(index) = row_id
        .strip_prefix(ROW_SAVED_PREFIX)
        .and_then(|v| v.parse::<usize>().ok())
    {
        let folder = s
            .config
            .as_ref()
            .and_then(|f| f.config().saved_searches.searches.get(index).cloned());
        s.easy.active = Some(EasyView::Saved(index));
        if let Some(folder) = folder {
            s.easy.query = rune::TextEdit::new(folder.query.clone());
            run_query(s, &folder);
        }
    } else if let Some(tag) = row_id.strip_prefix(ROW_TEXT_TAG_PREFIX) {
        s.easy.active = Some(EasyView::TextTag(tag.to_owned()));
        s.easy.results = s
            .config
            .as_ref()
            .map(|f| f.config().text_tags.paths_with(tag))
            .unwrap_or_default();
    }
    s.shell.sidebar.active = Some(row_id.to_owned());
    s.sync_shell();
}

pub fn exit(s: &mut AppState) {
    cancel_scan(s);
    if s.easy.active.take().is_some() {
        s.easy.results.clear();
        s.easy.disk = None;
    }
}

/// Toggle the star on every selected path (files and folders), persist.
pub fn toggle_star_selection(s: &mut AppState) {
    let paths = s.selection_in_order();
    if paths.is_empty() {
        return;
    }
    let Some(file) = s.config.as_mut() else {
        return;
    };
    let all_starred = paths.iter().all(|p| file.config().starred.is_starred(p));
    for path in &paths {
        if all_starred == file.config().starred.is_starred(path) {
            file.config_mut().starred.toggle(path);
        }
    }
    save_config(s);
    rebuild_sections(s);
    let label = if all_starred {
        t("easy.unstarred")
    } else {
        t("easy.starred_done")
    };
    s.push_toast(ToastLevel::Success, label);
}

pub fn is_starred(s: &AppState, path: &Path) -> bool {
    s.config
        .as_ref()
        .is_some_and(|f| f.config().starred.is_starred(path))
}

/// Add free-text tags (comma/space separated) to the selection, persist.
pub fn add_text_tags_selection(s: &mut AppState, raw: &str) {
    let paths = s.selection_in_order();
    if paths.is_empty() || raw.trim().is_empty() {
        return;
    }
    let Some(file) = s.config.as_mut() else {
        return;
    };
    let mut added = 0;
    for path in &paths {
        added += file.config_mut().text_tags.add(path, raw);
    }
    save_config(s);
    rebuild_sections(s);
    s.push_toast(
        ToastLevel::Success,
        t_args("easy.tags_added", &[("count", added.to_string())]),
    );
}

/// Set (or clear, with `None`) one folder's color, persist.
pub fn set_folder_color(s: &mut AppState, path: &Path, color: Option<&str>) {
    let Some(file) = s.config.as_mut() else {
        return;
    };
    let key = path.to_string_lossy().into_owned();
    match color {
        Some(hex) => {
            file.config_mut()
                .appearance
                .folder_colors
                .insert(key, hex.to_owned());
        }
        None => {
            file.config_mut().appearance.folder_colors.remove(&key);
        }
    }
    save_config(s);
    s.sync_shell();
}

/// Effective folder icon style: per-folder override wins over the library choice.
pub fn folder_icon_style(s: &AppState, path: &Path) -> dalil_core::config::FolderIconStyle {
    let Some(file) = s.config.as_ref() else {
        return dalil_core::config::FolderIconStyle::Classic;
    };
    let appearance = &file.config().appearance;
    if let Some(style) = appearance
        .folder_icon_styles
        .get(&path.to_string_lossy().into_owned())
        .and_then(|name| dalil_core::config::FolderIconStyle::from_name(name))
    {
        return style;
    }
    // Live preview: while Settings is open, its draft choice applies at once.
    if let Some(super::preferences::Panel::Settings { config: draft, .. }) =
        &s.shell.overlays.preferences
    {
        return draft.appearance.folder_icon_style;
    }
    appearance.folder_icon_style
}

/// Whether folder icons carry the Dalil crescent badge.
pub fn folder_crescent(s: &AppState) -> bool {
    if let Some(super::preferences::Panel::Settings { config: draft, .. }) =
        &s.shell.overlays.preferences
    {
        return draft.appearance.folder_crescent;
    }
    s.config
        .as_ref()
        .map(|file| file.config().appearance.folder_crescent)
        .unwrap_or(true)
}

/// Set (or clear, with `None`) one folder's icon style, persist.
pub fn set_folder_icon_style(
    s: &mut AppState,
    path: &Path,
    style: Option<dalil_core::config::FolderIconStyle>,
) {
    let Some(file) = s.config.as_mut() else {
        return;
    };
    let key = path.to_string_lossy().into_owned();
    match style {
        Some(style) => {
            file.config_mut()
                .appearance
                .folder_icon_styles
                .insert(key, style.name().to_owned());
        }
        None => {
            file.config_mut().appearance.folder_icon_styles.remove(&key);
        }
    }
    save_config(s);
    s.sync_shell();
}

pub fn folder_color(s: &AppState, path: &Path) -> Option<theme::Color> {
    let file = s.config.as_ref()?;
    let appearance = &file.config().appearance;
    dalil_core::easy::folder_color_for(
        &appearance.folder_colors,
        appearance.folder_color.as_deref(),
        path,
    )
    .and_then(theme::Color::parse_hex)
}

pub fn open_disk_analyzer(s: &mut AppState, root: Option<PathBuf>) {
    let root = root.unwrap_or_else(|| current_dir(s));
    s.easy.disk = None;
    start_job(s, move |_cancel| {
        EasyJob::Disk(Box::new(analyze_disk(&root, 60)))
    });
    s.easy.active = Some(EasyView::Disk);
    s.shell.sidebar.active = Some(ROW_DISK.into());
    s.sync_shell();
}

fn save_query(s: &mut AppState, smart: bool) {
    let name = s.easy.name.text.trim().to_owned();
    let query = s.easy.query.text.trim().to_owned();
    if name.is_empty() || query.is_empty() {
        s.push_toast(ToastLevel::Warning, t("easy.name_query_required"));
        return;
    }
    let root = current_dir(s).display().to_string();
    let Some(file) = s.config.as_mut() else {
        return;
    };
    let list = if smart {
        &mut file.config_mut().smart_folders.folders
    } else {
        &mut file.config_mut().saved_searches.searches
    };
    if let Some(existing) = list.iter_mut().find(|f| f.name.eq_ignore_ascii_case(&name)) {
        existing.query = query;
        existing.root = root;
    } else {
        list.push(SmartFolder { name, query, root });
    }
    save_config(s);
    rebuild_sections(s);
    s.push_toast(ToastLevel::Success, t("easy.saved_done"));
}

fn run_advanced(s: &mut AppState) {
    let folder = SmartFolder {
        name: String::new(),
        query: s.easy.query.text.clone(),
        root: String::new(),
    };
    run_query(s, &folder);
}

fn button(key: &str, label: String, p: &theme::Palette, action: fn(&mut AppState)) -> El {
    row()
        .key(key.to_owned())
        .px(12.0)
        .py(7.0)
        .center()
        .radius(theme::RADIUS_MD)
        .fill(p.surface_overlay.ink())
        .border(1.0, p.border.ink())
        .hover_fill(p.surface_hover.ink())
        .focusable(true)
        .role("button")
        .label(label.clone())
        .on_press(move |s: &mut AppState, _: &mut Tx| action(s))
        .child(txt(label, TYPE_SMALL, p.text_primary.ink()))
}

fn path_row(s: &AppState, path: &Path, p: &theme::Palette, meta: Option<String>) -> El {
    let is_dir = path.is_dir();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| path.display().to_string());
    let parent = meta.unwrap_or_else(|| {
        path.parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    });
    let starred = is_starred(s, path);
    let tags = s
        .config
        .as_ref()
        .map(|f| f.config().text_tags.tags_for(path).join(" #"))
        .unwrap_or_default();
    let nav_target = if is_dir {
        path.to_path_buf()
    } else {
        path.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| path.to_path_buf())
    };
    let star_path = path.to_path_buf();
    let folder_tint = if is_dir {
        folder_color(s, path).unwrap_or(p.warning)
    } else {
        p.text_secondary
    };
    row()
        .key(format!("easy/item/{}", path.display()))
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
            exit(s);
            s.navigate(nav_target.display().to_string());
        })
        .on_secondary_press({
            let target = path.to_path_buf();
            move |s: &mut AppState, press, tx: &mut Tx| {
                super::dalil_medium::open_result_menu(
                    s,
                    target.clone(),
                    (press.x, press.y),
                    format!("easy/item/{}", target.display()),
                    tx,
                );
            }
        })
        .child(glyph(
            if is_dir {
                &icons::FOLDER
            } else {
                &icons::DOCUMENT
            },
            16.0,
            folder_tint.ink(),
        ))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(txt(name, TYPE_BODY_MEDIUM, p.text_primary.ink()).truncate())
                .child(
                    txt(
                        if tags.is_empty() {
                            parent
                        } else {
                            format!("{parent}  #{tags}")
                        },
                        TYPE_CAPTION,
                        p.text_muted.ink(),
                    )
                    .truncate(),
                ),
        )
        .child(
            row()
                .key(format!("easy/star/{}", path.display()))
                .size(26.0, 26.0)
                .center()
                .radius(theme::RADIUS_SM)
                .focusable(true)
                .role("button")
                .label(t(if starred { "easy.unstar" } else { "easy.star" }))
                .hover_fill(p.surface_active.ink())
                .on_press(move |s: &mut AppState, _: &mut Tx| {
                    if let Some(file) = s.config.as_mut() {
                        file.config_mut().starred.toggle(&star_path);
                    }
                    save_config(s);
                    rebuild_sections(s);
                    if matches!(s.easy.active, Some(EasyView::Starred)) {
                        s.easy.results = s
                            .config
                            .as_ref()
                            .map(|f| f.config().starred.paths.clone())
                            .unwrap_or_default();
                    }
                })
                .child(glyph(
                    &icons::STAR,
                    14.0,
                    if starred { p.warning } else { p.text_muted }.ink(),
                )),
        )
}

pub(super) fn view(s: &AppState, appearance: theme::Appearance) -> El {
    let p = appearance.palette();
    let Some(active) = &s.easy.active else {
        return el().grow(1.0);
    };
    let title = match active {
        EasyView::Starred => t("easy.starred"),
        EasyView::Advanced => t("easy.advanced_search"),
        EasyView::Disk => t("easy.disk_analyzer"),
        EasyView::Smart(i) => s
            .config
            .as_ref()
            .and_then(|f| f.config().smart_folders.folders.get(*i))
            .map(|f| f.name.clone())
            .unwrap_or_else(|| t("easy.smart_folders")),
        EasyView::Saved(i) => s
            .config
            .as_ref()
            .and_then(|f| f.config().saved_searches.searches.get(*i))
            .map(|f| f.name.clone())
            .unwrap_or_else(|| t("easy.saved_searches")),
        EasyView::TextTag(tag) => format!("#{tag}"),
    };

    let header = row()
        .key("easy/header")
        .w_full()
        .px(20.0)
        .pt(18.0)
        .pb(12.0)
        .gap(10.0)
        .center_y()
        .child(
            row()
                .key("easy/back")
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
            i18n::plural("tags.count", s.easy.results.len() as u64),
            TYPE_MICRO,
            p.text_muted.ink(),
        ))
        .child(el().grow(1.0));

    // Advanced-search / smart-folder query bar.
    let query_bar = if matches!(
        active,
        EasyView::Advanced | EasyView::Smart(_) | EasyView::Saved(_)
    ) {
        col()
            .key("easy/query-bar")
            .w_full()
            .px(20.0)
            .pb(12.0)
            .gap(8.0)
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(
                        rune::text_input(&s.easy.query, TYPE_BODY.rune())
                            .key("easy/query")
                            .grow(1.0)
                            .min_w(0.0)
                            .h(30.0)
                            .single_line()
                            .placeholder(t("easy.query_hint"), p.text_muted.ink())
                            .label(t("easy.advanced_search"))
                            .color(p.text_primary.ink())
                            .on_edit(|s: &mut AppState| &mut s.easy.query)
                            .on_submit(|s: &mut AppState, _| run_advanced(s)),
                    )
                    .child(button("easy/run", t("search.open"), &p, run_advanced)),
            )
            .child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(
                        rune::text_input(&s.easy.name, TYPE_BODY.rune())
                            .key("easy/name")
                            .w(220.0)
                            .h(30.0)
                            .single_line()
                            .placeholder(t("easy.save_name_hint"), p.text_muted.ink())
                            .label(t("easy.save_name_hint"))
                            .color(p.text_primary.ink())
                            .on_edit(|s: &mut AppState| &mut s.easy.name),
                    )
                    .child(button("easy/save-smart", t("easy.save_smart"), &p, |s| {
                        save_query(s, true)
                    }))
                    .child(button("easy/save-search", t("easy.save_search"), &p, |s| {
                        save_query(s, false)
                    })),
            )
    } else {
        col()
    };

    let body: El = if s.easy.loading && s.easy.results.is_empty() && s.easy.disk.is_none() {
        col()
            .key("easy/loading")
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
            .child(button(
                "easy/cancel-scan",
                t("medium.cancel"),
                &p,
                cancel_scan,
            ))
    } else if let EasyView::Disk = active {
        disk_body(s, &p)
    } else if s.easy.results.is_empty() {
        col()
            .key("easy/empty")
            .w_full()
            .grow(1.0)
            .center()
            .gap(8.0)
            .px(32.0)
            .child(glyph(&icons::STAR, 28.0, p.text_muted.ink()))
            .child(txt(t("easy.empty"), TYPE_BODY_MEDIUM, p.text_primary.ink()))
            .child(txt(
                t("easy.empty_hint"),
                TYPE_SMALL,
                p.text_secondary.ink(),
            ))
    } else {
        let mut list = col().key("easy/list").w_full().px(20.0).pb(20.0).gap(4.0);
        for path in &s.easy.results {
            list = list.child(path_row(s, path, &p, None));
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
        .key("easy/view")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(theme::window_fill(p.bg).ink())
        .child(header)
        .child(query_bar)
        .child(super::super::hairline(p.border_subtle.ink()))
        .child(body)
}

fn disk_body(s: &AppState, p: &theme::Palette) -> El {
    let Some(report) = &s.easy.disk else {
        return col().grow(1.0).center().child(txt(
            t("easy.empty"),
            TYPE_BODY_MEDIUM,
            p.text_primary.ink(),
        ));
    };
    let mut list = col().key("easy/disk").w_full().px(20.0).pb(20.0).gap(4.0);
    list = list.child(txt(
        t_args(
            "easy.disk_total",
            &[
                ("size", i18n::size(report.total_bytes)),
                ("count", report.total_files.to_string()),
                ("path", report.root.display().to_string()),
            ],
        ),
        TYPE_SMALL,
        p.text_secondary.ink(),
    ));
    for entry in &report.children {
        let meta = format!(
            "{} · {:.1}% · {} {}",
            i18n::size(entry.bytes),
            entry.share * 100.0,
            entry.files,
            t("easy.files")
        );
        let bar_w = (entry.share as f32 * 100.0).clamp(0.0, 100.0);
        list = list.child(
            col()
                .gap(2.0)
                .child(path_row(s, &entry.path, p, Some(meta)))
                .child(
                    row()
                        .key(format!("easy/disk-bar/{}", entry.path.display()))
                        .h(4.0)
                        .w_full()
                        .radius(2.0)
                        .fill(p.surface_active.ink())
                        .child(el().h_full().grow(bar_w).radius(2.0).fill(p.accent.ink()))
                        .child(el().h_full().grow(100.0 - bar_w)),
                ),
        );
    }
    if !report.largest_files.is_empty() {
        list = list.child(txt(
            t("easy.largest_files"),
            TYPE_BODY_MEDIUM,
            p.text_primary.ink(),
        ));
        for entry in &report.largest_files {
            let meta = format!("{} · {:.1}%", i18n::size(entry.bytes), entry.share * 100.0);
            list = list.child(path_row(s, &entry.path, p, Some(meta)));
        }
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
}

/// Keep the easy-group sections near the top of the sidebar (after the
/// first pinned section), ahead of Bookmarks/Devices.
pub fn bring_to_front(s: &mut AppState) {
    let ids = [
        super::dalil_medium::PLACES_SECTION_ID,
        super::dalil_medium::BOOKMARKS_SECTION_ID,
        super::dalil_medium::LIBRARY_SECTION_ID,
        STARRED_SECTION_ID,
        SMART_SECTION_ID,
        SAVED_SECTION_ID,
        TEXT_TAGS_SECTION_ID,
    ];
    let mut easy = Vec::new();
    s.shell.sidebar.sections.retain(|sec| {
        if ids.contains(&sec.id.as_str()) {
            easy.push(sec.clone());
            false
        } else {
            true
        }
    });
    easy.sort_by_key(|sec| ids.iter().position(|id| *id == sec.id).unwrap_or(9));
    let insert_at = s.shell.sidebar.sections.len().min(1);
    for (offset, section) in easy.into_iter().enumerate() {
        s.shell.sidebar.sections.insert(insert_at + offset, section);
    }
    // The renderer follows `top_order` when populated; keep the same
    // placement there or these sections sink below Devices.
    if !s.shell.sidebar.top_order.is_empty() {
        s.shell
            .sidebar
            .top_order
            .retain(|id| !ids.contains(&id.as_str()));
        let at = s.shell.sidebar.top_order.len().min(1);
        for (offset, id) in ids.iter().enumerate() {
            s.shell
                .sidebar
                .top_order
                .insert(at + offset, (*id).to_owned());
        }
    }
}
