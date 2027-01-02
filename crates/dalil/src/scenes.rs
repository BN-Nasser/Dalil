//! Deterministic headless scenes for `--list-scenes` / `--snap --scene <name>`.
//!
//! Every scene owns its shell, workspace and listing data and marks startup Ready.
//! `app::setup` therefore starts no core threads and `poll` runs no deferred startup:
//! a snapshot never reads the user's config, session or filesystem, and needs no
//! network. Fixtures live under the OS temp directory only.
//!
//! Scene names (also printed by `--list-scenes`):
//! - `empty`       one pane, empty folder;
//! - `files`       one pane with a generated temp fixture (files, a folder, a hidden file);
//! - `large`       10.000 synthetic entries (virtualized views);
//! - `error`       one pane whose listing failed;
//! - `files-light` the `files` scene in the light theme.
//! - `preferences-updates` the Updates section of a copy that does not update itself;
//! - `file-types`  every bundled file-type icon in Icons view (also `-light`);
//! - `columns` (and `-light`) the Columns view on a real temp tree with a text
//!   file selected; `columns-folder` with a folder selected;
//! - `drag-cascade` a real temp tree (`Clients/2025/Invoices` + a PDF at the
//!   root) with a live core, so a scripted headless drag can spring-load the
//!   cascade panels and drop the file three levels deep.
//! - `toasts` (and `-light`) a long warning, an error and a success with Undo;
//! - `drawer` (and `-light`) the `files` scene with seven items in the
//!   drawer, one of them missing, folded and unfolded.

use std::path::{Path, PathBuf};

use dalil_core::ToastLevel;
use dalil_core::session::Workspace;
use dalil_core::{EntryKind, FileEntry, FsError, ListingState, MetaState, ViewMode};

use crate::state::{AppState, Startup};
use crate::theme::{Appearance, ThemeMode};
use crate::views::files::{FilesHost, FilesPane};
use crate::views::shell::ShellView;

/// A named scene: the CLI name and the function that builds its state.
pub type Scene = (&'static str, fn(&mut AppState));

/// Every scene, in `--list-scenes` order.
pub const ALL: &[Scene] = &[
    ("empty", empty),
    ("files", files),
    ("large", large),
    ("error", error),
    ("files-light", files_light),
    ("search-categorized", search_categorized),
    ("search-categorized-light", search_categorized_light),
    ("preferences", preferences),
    ("preferences-updates", preferences_updates),
    ("drag-cascade", drag_cascade),
    ("drawer", drawer),
    ("drawer-light", drawer_light),
    ("multipane-quad", multipane_quad),
    ("multipane-popover", multipane_popover),
    ("multipane-light", multipane_light),
    ("kind-grouped", kind_grouped),
    ("kind-drill", kind_drill),
    ("kind-grouped-light", kind_grouped_light),
    ("clean", clean),
    ("clean-light", clean_light),
    ("clean-confirm", clean_confirm),
    ("clean-heavy", clean_heavy),
    ("clean-duplicates", clean_duplicates),
    ("clean-duplicates-light", clean_duplicates_light),
    ("clean-duplicates-start", clean_duplicates_start),
    ("toasts", toasts),
    ("toasts-light", toasts_light),
    ("undo-history", undo_history),
    ("undo-history-light", undo_history_light),
    ("bookmarks", bookmarks_dark),
    ("bookmarks-light", bookmarks_light),
    ("bookmarks-list", bookmarks_list),
    ("bookmarks-dialog", bookmarks_dialog),
    ("custom-sidebar", custom_sidebar),
    ("custom-sidebar-dialog", custom_sidebar_dialog),
    ("custom-sidebar-dialog-light", custom_sidebar_dialog_light),
    ("folder-highlights", folder_highlights),
    ("folder-highlights-light", folder_highlights_light),
    ("columns", columns_file),
    ("columns-folder", columns_folder),
    ("columns-light", columns_light),
    ("file-types", file_types),
    ("file-types-light", file_types_light),
    ("medium-preview", medium_preview),
    ("medium-palette", medium_palette),
    ("medium-bulk", medium_bulk),
    ("medium-share", medium_share),
    ("hard-connect", hard_connect),
    ("hard-console", hard_console),
    ("hard-picker", hard_picker),
    ("other-pane-menu", other_pane_menu),
    ("symlink-result", symlink_result),
    ("view-icons", view_icons),
    ("view-details", view_details),
    ("view-list", view_list),
    ("view-photos", view_photos),
    ("panes-1", panes_1),
    ("panes-2", panes_2),
    ("panes-3", panes_3),
    ("panes-4", panes_4),
    ("sidebar-normal", sidebar_normal),
    ("backdrop-ubuntu-black", backdrop_ubuntu_black),
    ("default-dark-a", default_dark_a),
    ("ubuntu-files-default", ubuntu_files_default),
    ("light-mode", light_mode),
    ("sidebar-navy", sidebar_navy),
    ("sidebar-light-in-dark", sidebar_light_in_dark),
    ("settings-appearance", settings_appearance),
    ("backdrop-deep-space", backdrop_deep_space),
    ("backdrop-galaxy-teal", backdrop_galaxy_teal),
    ("backdrop-midnight-navy", backdrop_midnight_navy),
    ("backdrop-emerald-night", backdrop_emerald_night),
    ("context-submenus", context_submenus),
    ("context-submenu-open", context_submenu_open),
    ("context-submenu-delete", context_submenu_delete),
    ("settings-colors-swatches", settings_colors_swatches),
    ("settings-icon-style", settings_icon_style),
    ("sidebar-icons-classic", sidebar_icons_classic),
    ("sidebar-icons-symbols", sidebar_icons_symbols),
    ("sidebar-icons-outline", sidebar_icons_outline),
    ("sidebar-icons-filled", sidebar_icons_filled),
    ("sidebar-icons-rounded", sidebar_icons_rounded),
    ("sidebar-icons-minimal", sidebar_icons_minimal),
    ("sidebar-icons-crescent", sidebar_icons_crescent),
    ("sidebar-icons-rainbow", sidebar_icons_rainbow),
    ("sidebar-icons-neon", sidebar_icons_neon),
    ("media-categories", media_categories),
    ("bookmark-menu", bookmark_menu),
    ("sidebar-rail", sidebar_rail),
    ("folder-icons-settings", folder_icons_settings),
    ("yaru-new-bookmark", yaru_new_bookmark),
    ("folder-crescent-on", folder_crescent_on),
    ("folder-crescent-off", folder_crescent_off),
    ("folder-styles", folder_styles),
    ("arabic-rtl", arabic_rtl),
    ("theme-system", theme_system),
    ("theme-mocha", theme_mocha),
    ("theme-dalil-gold", theme_dalil_gold),
    ("theme-latte", theme_latte),
    ("theme-dracula", theme_dracula),
    ("theme-nord", theme_nord),
    ("theme-tokyo-night", theme_tokyo_night),
    ("theme-rose-pine", theme_rose_pine),
    ("theme-gruvbox", theme_gruvbox),
    ("theme-dark", theme_dark),
    ("theme-dark-gray", theme_dark_gray),
    ("theme-light", theme_light),
    ("theme-yaru-dark", theme_yaru_dark),
    ("theme-yaru-light", theme_yaru_light),
    ("theme-frappe", theme_frappe),
    ("theme-macchiato", theme_macchiato),
    ("theme-rose-pine-moon", theme_rose_pine_moon),
    ("theme-rose-pine-dawn", theme_rose_pine_dawn),
    ("theme-solarized-dark", theme_solarized_dark),
    ("theme-solarized-light", theme_solarized_light),
    ("theme-one-dark", theme_one_dark),
    ("theme-ayu-mirage", theme_ayu_mirage),
    ("theme-ayu-light", theme_ayu_light),
    ("theme-material-ocean", theme_material_ocean),
    ("theme-everforest", theme_everforest),
    ("theme-kanagawa", theme_kanagawa),
    ("theme-nightfox", theme_nightfox),
    ("theme-monokai", theme_monokai),
    ("theme-night-owl", theme_night_owl),
    ("theme-github-dark", theme_github_dark),
    ("theme-github-light", theme_github_light),
    ("theme-synthwave", theme_synthwave),
    ("theme-cobalt", theme_cobalt),
];

/// A fresh, deterministic single-pane shell rooted at `root`.
fn reset(state: &mut AppState, root: &Path, appearance: Appearance) {
    // Scenes run before app::setup; pin English first so every label the scene
    // builds is deterministic regardless of the machine's locale.
    crate::i18n::set_language(crate::i18n::Locale::En);
    state.workspace = Workspace::new();
    state.workspace.open_tab(root, ViewMode::Details);
    state.home = Some(root.to_path_buf());
    state.shell = ShellView::launch_at(Some(root));
    state.theme_mode = match appearance {
        Appearance::Mocha => ThemeMode::Mocha,
        Appearance::DalilGold => ThemeMode::DalilGold,
        Appearance::Latte => ThemeMode::Latte,
        Appearance::Dracula => ThemeMode::Dracula,
        Appearance::Nord => ThemeMode::Nord,
        Appearance::TokyoNight => ThemeMode::TokyoNight,
        Appearance::RosePine => ThemeMode::RosePine,
        Appearance::Gruvbox => ThemeMode::Gruvbox,
        Appearance::Light => ThemeMode::Light,
        Appearance::DarkGray => ThemeMode::DarkGray,
        Appearance::Dark => ThemeMode::Dark,
        Appearance::YaruDark => ThemeMode::YaruDark,
        Appearance::YaruLight => ThemeMode::YaruLight,
        Appearance::Frappe => ThemeMode::Frappe,
        Appearance::Macchiato => ThemeMode::Macchiato,
        Appearance::RosePineMoon => ThemeMode::RosePineMoon,
        Appearance::RosePineDawn => ThemeMode::RosePineDawn,
        Appearance::SolarizedDark => ThemeMode::SolarizedDark,
        Appearance::SolarizedLight => ThemeMode::SolarizedLight,
        Appearance::OneDark => ThemeMode::OneDark,
        Appearance::AyuMirage => ThemeMode::AyuMirage,
        Appearance::AyuLight => ThemeMode::AyuLight,
        Appearance::MaterialOcean => ThemeMode::MaterialOcean,
        Appearance::Everforest => ThemeMode::Everforest,
        Appearance::Kanagawa => ThemeMode::Kanagawa,
        Appearance::Nightfox => ThemeMode::Nightfox,
        Appearance::Monokai => ThemeMode::Monokai,
        Appearance::NightOwl => ThemeMode::NightOwl,
        Appearance::GitHubDark => ThemeMode::GitHubDark,
        Appearance::GitHubLight => ThemeMode::GitHubLight,
        Appearance::Synthwave => ThemeMode::Synthwave,
        Appearance::Cobalt => ThemeMode::Cobalt,
    };
    state.startup = Startup::Ready;
    state.visible = Some(true);
}

/// Install `entries` as the active pane's listing and mount its file view.
fn mount(
    state: &mut AppState,
    entries: Vec<FileEntry>,
    listing: ListingState,
    error: Option<FsError>,
) {
    let Some(pane) = state.workspace.active_pane().map(|pane| pane.id) else {
        return;
    };
    let path = state
        .workspace
        .active_pane()
        .map(|pane| pane.nav.current.clone())
        .unwrap_or_default();
    if let Some(pane_state) = state.pane_mut(pane) {
        pane_state.dir.state = listing;
        pane_state.dir.error = error;
    }
    let appearance = state.appearance();
    let mut files = FilesPane::new(appearance);
    files.change_directory(path, entries);
    files.set_focused(true);
    state.files.insert(pane, files);
    state.refresh_pane_content(pane);
    state.sync_shell();
}

/// One synthetic entry; hidden is derived from the name.
fn entry(id: u32, path: PathBuf, kind: EntryKind, size: Option<u64>) -> FileEntry {
    let name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    let hidden = name.to_string_lossy().starts_with('.');
    let mime = mime_guess::from_path(&path)
        .first_raw()
        .map(|mime| dalil_core::MimeInfo {
            mime: mime.into(),
            source: dalil_core::MimeSource::Extension,
        });
    FileEntry {
        id,
        path,
        name,
        kind,
        hidden,
        size,
        modified: None,
        mime,
        icon: String::new(),
        meta: MetaState::Ready,
    }
}

/// Temp root used by scenes.
///
/// On Windows the user temp directory contains the account name, which must never
/// end up in a snapshot (paths are rendered in the breadcrumbs); the system temp
/// directory is neutral and equally disposable. Elsewhere `/tmp` is already neutral.
fn fixture_root() -> PathBuf {
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        let temp = PathBuf::from(root).join("Temp");
        if temp.is_dir() {
            return temp;
        }
    }
    std::env::temp_dir()
}

/// Recreate a named fixture directory under the neutral temp root.
fn fixture(tag: &str) -> PathBuf {
    let root = fixture_root().join(format!("dalil-scene-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::create_dir_all(&root);
    root
}

fn empty(state: &mut AppState) {
    let root = fixture("empty");
    reset(state, &root, Appearance::Dark);
    mount(state, Vec::new(), ListingState::Complete, None);
}

fn files(state: &mut AppState) {
    files_with(state, Appearance::Dark);
}

fn files_with(state: &mut AppState, appearance: Appearance) {
    let root = fixture("files");
    let mut entries = Vec::new();
    let mut id = 0u32;

    let projects = root.join("projects");
    let _ = std::fs::create_dir_all(&projects);
    let readme = projects.join("readme.md");
    let _ = std::fs::write(&readme, b"# projects\n");
    entries.push(entry(id, projects, EntryKind::Dir, None));
    id += 1;

    for (name, size) in [
        ("notes.txt", 128u64),
        ("photo.png", 2048),
        ("archive.zip", 4096),
        ("README.md", 512),
    ] {
        let path = root.join(name);
        let _ = std::fs::write(&path, vec![b'x'; size as usize]);
        entries.push(entry(id, path, EntryKind::File, Some(size)));
        id += 1;
    }

    let hidden = root.join(".env");
    let _ = std::fs::write(&hidden, b"DALIL=1\n");
    entries.push(entry(id, hidden, EntryKind::File, Some(11)));

    reset(state, &root, appearance);
    mount(state, entries, ListingState::Complete, None);
    crate::views::shell::bookmarks::install(
        state,
        dalil_core::bookmarks::BookmarkLibrary::starter(),
    );
}

fn large(state: &mut AppState) {
    let root = fixture("large");
    let entries: Vec<FileEntry> = (0..10_000u32)
        .map(|i| {
            let is_dir = i % 100 == 0;
            let name = if is_dir {
                format!("folder-{i:05}")
            } else {
                format!("file-{i:05}.dat")
            };
            entry(
                i,
                root.join(name),
                if is_dir {
                    EntryKind::Dir
                } else {
                    EntryKind::File
                },
                if is_dir {
                    None
                } else {
                    Some(u64::from(i % 4096) * 4)
                },
            )
        })
        .collect();
    reset(state, &root, Appearance::Dark);
    mount(state, entries, ListingState::Complete, None);
}

fn error(state: &mut AppState) {
    let root = fixture_root().join("dalil-scene-error").join("missing");
    reset(state, &root, Appearance::Dark);
    mount(
        state,
        Vec::new(),
        ListingState::Failed,
        Some(FsError::NotFound { path: root }),
    );
}

fn preferences(state: &mut AppState) {
    files(state);
    crate::views::shell::preferences::open(state, true);
}

fn preferences_updates(state: &mut AppState) {
    use crate::views::shell::preferences::{SettingsTab, switch_tab};
    preferences(state);
    switch_tab(state, SettingsTab::Updates);
}

fn files_light(state: &mut AppState) {
    files_with(state, Appearance::Light);
}

fn multipane_setup(
    state: &mut AppState,
    appearance: Appearance,
    preset: dalil_core::session::LayoutPreset,
    popover_open: bool,
) {
    use dalil_core::SplitAxis;
    use dalil_core::config::{ConfigFile, SavedLayout, SavedLayoutNode};

    let root = fixture("multipane");
    let folders = [
        (
            "src",
            &[("main.rs", 2400u64), ("app.rs", 4120), ("state.rs", 9800)][..],
        ),
        (
            "docs",
            &[
                ("architecture.md", 6200),
                ("design.md", 5400),
                ("shortcuts.md", 1900),
            ][..],
        ),
        ("assets", &[("icon.png", 18432), ("logo.svg", 3100)][..]),
        (
            "releases",
            &[("dalil-0.2.0.tar.gz", 8_420_000), ("SHA256SUMS", 256)][..],
        ),
    ];
    let mut dirs = Vec::new();
    for (name, items) in folders {
        let dir = root.join(name);
        let _ = std::fs::create_dir_all(&dir);
        let mut entries = Vec::new();
        for (i, (file, size)) in items.iter().enumerate() {
            let p = dir.join(file);
            let _ = std::fs::write(&p, b"sample");
            entries.push(entry(i as u32, p, EntryKind::File, Some(*size)));
        }
        dirs.push((dir, entries));
    }

    reset(state, &dirs[0].0, appearance);
    state.home = Some(root.clone());
    let mut cfg = ConfigFile::from_source(root.join("config.toml"), "");
    cfg.config_mut().general.language = dalil_core::config::Language::En;
    cfg.config_mut().layouts = vec![
        SavedLayout {
            name: "Dev Workspace".into(),
            root: SavedLayoutNode::Split {
                axis: SplitAxis::Horizontal,
                ratio: 0.5,
                first: Box::new(SavedLayoutNode::Leaf {
                    path: dirs[0].0.clone(),
                }),
                second: Box::new(SavedLayoutNode::Split {
                    axis: SplitAxis::Vertical,
                    ratio: 0.5,
                    first: Box::new(SavedLayoutNode::Leaf {
                        path: dirs[1].0.clone(),
                    }),
                    second: Box::new(SavedLayoutNode::Leaf {
                        path: dirs[2].0.clone(),
                    }),
                }),
            },
        },
        SavedLayout {
            name: "Release Grid".into(),
            root: SavedLayoutNode::Split {
                axis: SplitAxis::Vertical,
                ratio: 0.5,
                first: Box::new(SavedLayoutNode::Split {
                    axis: SplitAxis::Horizontal,
                    ratio: 0.5,
                    first: Box::new(SavedLayoutNode::Leaf {
                        path: dirs[0].0.clone(),
                    }),
                    second: Box::new(SavedLayoutNode::Leaf {
                        path: dirs[1].0.clone(),
                    }),
                }),
                second: Box::new(SavedLayoutNode::Split {
                    axis: SplitAxis::Horizontal,
                    ratio: 0.5,
                    first: Box::new(SavedLayoutNode::Leaf {
                        path: dirs[2].0.clone(),
                    }),
                    second: Box::new(SavedLayoutNode::Leaf {
                        path: dirs[3].0.clone(),
                    }),
                }),
            },
        },
    ];
    state.config = Some(cfg);
    state
        .workspace
        .apply_preset_active(preset, &root, ViewMode::Details);

    let leaves = state.visible_panes();
    for (idx, pane_id) in leaves.iter().enumerate() {
        let (ref dir, ref entries) = dirs[idx % dirs.len()];
        if let Some(pane) = state.pane_mut(*pane_id) {
            pane.nav.current = dir.clone();
            pane.dir.path = dir.clone();
            pane.dir.state = ListingState::Complete;
        }
        let mut files = FilesPane::new(appearance);
        files.change_directory(dir.clone(), entries.clone());
        files.set_focused(idx == 0);
        state.files.insert(*pane_id, files);
        state.refresh_pane_content(*pane_id);
    }
    state.workspace.focus_pane_index(0);
    state.shell.overlays.layouts_open = popover_open;
    state.sync_shell();
}

fn multipane_quad(state: &mut AppState) {
    multipane_setup(
        state,
        Appearance::Dark,
        dalil_core::session::LayoutPreset::QuadGrid,
        false,
    );
}

fn multipane_popover(state: &mut AppState) {
    multipane_setup(
        state,
        Appearance::Dark,
        dalil_core::session::LayoutPreset::ThreePanes,
        true,
    );
}

fn multipane_light(state: &mut AppState) {
    multipane_setup(
        state,
        Appearance::Light,
        dalil_core::session::LayoutPreset::ThreePanes,
        true,
    );
}

fn kind_grouped(state: &mut AppState) {
    kind_scene(state, Appearance::Dark, None);
}

fn kind_drill(state: &mut AppState) {
    kind_scene(
        state,
        Appearance::Dark,
        Some(crate::views::files::FileKind::Images),
    );
}

fn kind_grouped_light(state: &mut AppState) {
    kind_scene(state, Appearance::Light, None);
}

fn kind_scene(
    state: &mut AppState,
    appearance: Appearance,
    drill: Option<crate::views::files::FileKind>,
) {
    let root = fixture("kind-grouped");
    let mut entries = Vec::new();
    let mut id = 0u32;

    for folder in ["Projects", "Downloads", "Wallpapers"] {
        let p = root.join(folder);
        let _ = std::fs::create_dir_all(&p);
        entries.push(entry(id, p, EntryKind::Dir, None));
        id += 1;
    }

    for (name, size) in [
        ("sunset.png", 4200u64),
        ("portrait.jpg", 3100),
        ("diagram.svg", 1400),
        ("banner.webp", 2800),
        ("demo.mp4", 9800),
        ("clip.webm", 6400),
        ("track.flac", 5200),
        ("podcast.mp3", 4100),
        ("voice.opus", 1900),
        ("report.pdf", 3500),
        ("notes.md", 800),
        ("budget.xlsx", 2200),
        ("backup.tar.gz", 7600),
        ("release.zip", 5100),
        ("main.rs", 1600),
        ("app.tsx", 1200),
        ("Cargo.toml", 600),
        ("firmware.bin", 8192),
    ] {
        let p = root.join(name);
        let _ = std::fs::write(&p, b"fixture");
        entries.push(entry(id, p, EntryKind::File, Some(size)));
        id += 1;
    }

    reset(state, &root, appearance);
    mount(state, entries, ListingState::Complete, None);
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
    state.toggle_group_by_kind();
    if let Some(kind) = drill {
        state.enter_kind(kind);
    }
}

fn columns_file(state: &mut AppState) {
    columns_with(state, Appearance::Dark, "Proposal.md");
}

fn columns_folder(state: &mut AppState) {
    columns_with(state, Appearance::Dark, "Invoices");
}

fn columns_light(state: &mut AppState) {
    columns_with(state, Appearance::Light, "Proposal.md");
}

/// The Columns view three folders deep. The folders beside the current one are read from
/// disk by the view's own worker.
fn columns_with(state: &mut AppState, appearance: Appearance, selected: &str) {
    let root = fixture("columns");
    let year = root.join("Clients").join("2025");
    for dir in [
        root.join("Archive"),
        root.join("Pictures"),
        root.join("Clients").join("2024"),
        year.join("Contracts"),
        year.join("Invoices"),
    ] {
        let _ = std::fs::create_dir_all(dir);
    }
    for (path, text) in [
        (root.join("Read me.txt"), "Demo files"),
        (year.join("Invoices").join("January.pdf"), "demo"),
        (year.join("Invoices").join("February.pdf"), "demo"),
        (year.join("Budget.xlsx"), "demo"),
        (
            year.join("Proposal.md"),
            "# Proposal\n\nThree columns: where you come from,\nwhere you are and what you picked.\n",
        ),
    ] {
        let _ = std::fs::write(path, text);
    }
    reset(state, &year, appearance);
    state.home = Some(root);
    let entries = [
        ("Contracts", EntryKind::Dir, None),
        ("Invoices", EntryKind::Dir, None),
        ("Budget.xlsx", EntryKind::File, Some(18_432)),
        ("Proposal.md", EntryKind::File, Some(83)),
    ];
    let entries = (0u32..)
        .zip(entries)
        .map(|(id, (name, kind, size))| entry(id, year.join(name), kind, size))
        .collect();
    mount(state, entries, ListingState::Complete, None);
    state.set_view_mode(crate::views::toolbar::ViewMode::Columns);
    state
        .files_pane_mut()
        .files_mut()
        .selection
        .select_only(&year.join(selected));
}

fn file_types(state: &mut AppState) {
    file_types_with(state, Appearance::Dark);
}

fn file_types_light(state: &mut AppState) {
    file_types_with(state, Appearance::Light);
}

/// Every bundled file-type icon next to a folder, in Icons view.
fn file_types_with(state: &mut AppState, appearance: Appearance) {
    let root = fixture("file-types");
    let mut entries = vec![entry(0, root.join("Work"), EntryKind::Dir, None)];
    for (id, name) in (1u32..).zip([
        "Letter.docx",
        "Budget.xlsx",
        "Proposal.pptx",
        "Notes.txt",
        "main.rs",
        "Delivery.zip",
        "Reading.ttf",
        "Editor.exe",
        "Contract.pdf",
        "Tide.mp3",
        "Trip.mp4",
        "Lighthouse.epub",
        "Beach.heic",
        "Data.xyz",
        "LICENSE",
    ]) {
        entries.push(entry(id, root.join(name), EntryKind::File, Some(2048)));
    }
    reset(state, &root, appearance);
    mount(state, entries, ListingState::Complete, None);
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn search_categorized(state: &mut AppState) {
    search_categorized_with(state, Appearance::Dark);
}

fn search_categorized_light(state: &mut AppState) {
    search_categorized_with(state, Appearance::Light);
}

fn search_categorized_with(state: &mut AppState, appearance: Appearance) {
    use crate::state::SearchUi;
    use dalil_core::{Generation, SearchHit, SearchId, SearchOutcome};

    files_with(state, appearance);
    let root = state
        .workspace
        .active_pane()
        .map(|pane| pane.nav.current.clone())
        .unwrap_or_else(|| fixture("files"));
    state.recursive_search = true;
    if let Some(bar) = state.shell.active_toolbar_mut() {
        bar.search.query = rune::TextEdit::new("project".to_owned());
    }

    let make_hit = |rel: &str, kind: EntryKind, score: u32| {
        let path = root.join(rel);
        let name = path
            .file_name()
            .map(|n| n.to_os_string())
            .unwrap_or_default();
        SearchHit {
            path,
            name,
            kind,
            score,
        }
    };

    let hits = vec![
        make_hit("project-alpha", EntryKind::Dir, 95),
        make_hit("Clients/project-assets", EntryKind::Dir, 80),
        make_hit("Media/project-hero.png", EntryKind::File, 92),
        make_hit("Media/project-mockup.webp", EntryKind::File, 84),
        make_hit("Docs/project-plan.pdf", EntryKind::File, 90),
        make_hit("Docs/project-notes.md", EntryKind::File, 85),
        make_hit("project-spec.docx", EntryKind::File, 78),
        make_hit("Exports/project-demo.mp4", EntryKind::File, 88),
        make_hit("Audio/project-theme.flac", EntryKind::File, 76),
        make_hit("Backups/project-2026.tar.zst", EntryKind::File, 82),
        make_hit("Build/project.bin", EntryKind::File, 60),
    ];

    let mut search = SearchUi::new(SearchId(1), Generation(1), "project".into(), root.clone());
    search.has_nested_hits = true;
    search.hits = hits;
    search.rebuild_rows(|_| None);
    // Highlight the first Image hit so the keyboard cursor state is visible.
    let hero_path = root.join("Media/project-hero.png");
    let mockup_path = root.join("Media/project-mockup.webp");
    search.cursor_path = Some(hero_path.clone());
    search.done = true;
    search.outcome = Some(SearchOutcome::Completed {
        errors: 0,
        capped: false,
    });
    // Seed decoded thumbnails for the image hits so headless snapshots show real previews.
    if let Some(pane) = state.active_pane_id()
        && let Some(files) = state.files.get_mut(&pane)
    {
        let thumb_bytes = include_bytes!("../../../assets/icons/png/dalil-64.png");
        for (i, path) in [hero_path, mockup_path].into_iter().enumerate() {
            let generation = Generation(900 + i as u64);
            files
                .files_mut()
                .note_thumb_request(generation, path.clone());
            files.files_mut().accept_thumb_png(
                generation,
                &path,
                dalil_core::ThumbKey(900 + i as u64),
                thumb_bytes,
            );
        }
    }
    state.shell.status.search_results = Some(search.hits.len() as u64);
    state.search = Some(search);
}

fn undo_with(state: &mut AppState, appearance: Appearance) {
    use dalil_core::{OpId, OpKind, UndoHistory, UndoStepId, UndoStepView};

    files_with(state, appearance);
    let step = |id, kind, items, path: &str, target: Option<&str>, replaced| UndoStepView {
        id: UndoStepId(id),
        op: OpId(id),
        kind,
        items,
        path: PathBuf::from(path),
        target: target.map(PathBuf::from),
        replaced,
    };
    let demo = "/home/demo/Documents";
    let invoice = format!("{demo}/invoice.pdf");
    let filed = format!("{demo}/Clients/invoice.pdf");
    state.undo.history = UndoHistory {
        undo: vec![
            step(4, OpKind::Move, 1, &invoice, Some(&filed), 1),
            step(
                3,
                OpKind::Trash,
                12,
                "/home/demo/Downloads/setup.exe",
                None,
                0,
            ),
            step(2, OpKind::CreateDir, 1, &format!("{demo}/Clients"), None, 0),
            step(
                1,
                OpKind::Duplicate,
                1,
                &format!("{demo}/notes (copy).txt"),
                None,
                0,
            ),
        ],
        redo: vec![step(
            5,
            OpKind::Rename,
            1,
            &format!("{demo}/draft.txt"),
            Some(&format!("{demo}/final.txt")),
            0,
        )],
    };
    state.undo.open = true;
    state.push_toast(
        ToastLevel::Success,
        crate::i18n::t_args(
            "ops.progress.done",
            &[("completed", "1".into()), ("failed", "0".into())],
        ),
    );
    if let Some(toast) = state.shell.overlays.toasts.last_mut() {
        toast.offer_undo(UndoStepId(4));
    }
}

fn toasts_with(state: &mut AppState, appearance: Appearance) {
    use crate::i18n::{t, t_args};

    files_with(state, appearance);
    let path = [("path", "/home/demo/.local/state/dalil/journal".into())];
    state.push_toast(ToastLevel::Warning, t_args("session.interrupted", &path));
    state.push_toast(ToastLevel::Error, t("settings.unavailable"));
    state.push_toast(ToastLevel::Success, t("settings.saved"));
    if let Some(toast) = state.shell.overlays.toasts.last_mut() {
        toast.offer_undo(dalil_core::UndoStepId(4));
    }
}

fn toasts(state: &mut AppState) {
    toasts_with(state, Appearance::Dark);
}

fn toasts_light(state: &mut AppState) {
    toasts_with(state, Appearance::Light);
}

fn undo_history(state: &mut AppState) {
    undo_with(state, Appearance::Dark);
}

fn undo_history_light(state: &mut AppState) {
    undo_with(state, Appearance::Light);
}

fn clean_with(state: &mut AppState, appearance: Appearance, confirm: bool) {
    use dalil_core::clean::{CleanCategory, CleanItem, CleanPolicy, CleanTargetKind};

    files_with(state, appearance);
    state.clean.open = true;
    state.clean.scanning = false;
    state.clean.items = vec![
        CleanItem {
            id: "cargo-registry-cache".into(),
            category: CleanCategory::DeveloperCaches,
            kind: CleanTargetKind::CargoRegistryCache,
            path: PathBuf::from("/home/demo/.cargo/registry/cache"),
            bytes: 612 * 1024 * 1024,
            item_count: 1_284,
            policy: CleanPolicy::MoveToTrash,
            partial: false,
        },
        CleanItem {
            id: "firefox-cache".into(),
            category: CleanCategory::AppCaches,
            kind: CleanTargetKind::FirefoxCache,
            path: PathBuf::from("/home/demo/.cache/mozilla/firefox"),
            bytes: 284 * 1024 * 1024,
            item_count: 3_410,
            policy: CleanPolicy::MoveToTrash,
            partial: false,
        },
        CleanItem {
            id: "dalil-thumbnails".into(),
            category: CleanCategory::Thumbnails,
            kind: CleanTargetKind::DalilThumbnails,
            path: PathBuf::from("/home/demo/.cache/dalil/thumbnails"),
            bytes: 96 * 1024 * 1024,
            item_count: 642,
            policy: CleanPolicy::MoveToTrash,
            partial: false,
        },
        CleanItem {
            id: "trash".into(),
            category: CleanCategory::Trash,
            kind: CleanTargetKind::Trash,
            path: PathBuf::from("/home/demo/.local/share/Trash/files"),
            bytes: 418 * 1024 * 1024,
            item_count: 19,
            policy: CleanPolicy::EmptyTrash,
            partial: false,
        },
    ];
    state.clean.selected.clear();
    state.clean.selected.insert("cargo-registry-cache".into());
    state.clean.selected.insert("firefox-cache".into());
    state.clean.selected.insert("dalil-thumbnails".into());
    if confirm {
        state.clean.selected.insert("trash".into());
        state.clean.confirm_open = true;
    }
}

fn clean(state: &mut AppState) {
    clean_with(state, Appearance::Dark, false);
}

fn clean_light(state: &mut AppState) {
    clean_with(state, Appearance::Light, false);
}

fn clean_confirm(state: &mut AppState) {
    clean_with(state, Appearance::Dark, true);
}

fn clean_heavy(state: &mut AppState) {
    use crate::views::shell::clean::CleanTab;
    use dalil_core::clean::{HeavyItem, HeavyItemKind};

    files_with(state, Appearance::Dark);
    state.clean.open = true;
    state.clean.tab = CleanTab::Heavy;
    state.clean.heavy_scanned = true;
    state.clean.heavy_scanning = false;
    state.clean.heavy_items = vec![
        HeavyItem {
            id: "heavy:rust-target".into(),
            kind: HeavyItemKind::RustTarget,
            name: "old-engine/target".into(),
            path: PathBuf::from("/home/demo/Projects/old-engine/target"),
            bytes: 4_850_000_000,
            item_count: 6_412,
            age_days: 74,
        },
        HeavyItem {
            id: "heavy:iso".into(),
            kind: HeavyItemKind::LargeDownload,
            name: "archlinux-2026.10.01-x86_64.iso".into(),
            path: PathBuf::from("/home/demo/Downloads/archlinux-2026.10.01-x86_64.iso"),
            bytes: 1_240_000_000,
            item_count: 1,
            age_days: 52,
        },
        HeavyItem {
            id: "heavy:node-modules".into(),
            kind: HeavyItemKind::NodeModules,
            name: "landing-v1/node_modules".into(),
            path: PathBuf::from("/home/demo/Projects/landing-v1/node_modules"),
            bytes: 685_000_000,
            item_count: 18_920,
            age_days: 41,
        },
    ];
    state.clean.heavy_selected.clear();
}

fn clean_duplicates_with(state: &mut AppState, appearance: Appearance) {
    use dalil_core::clean::{DuplicateCopy, DuplicateSet, DuplicateSummary, KeepRule};
    use std::time::{Duration, SystemTime};

    files_with(state, appearance);
    state.clean.open = true;
    state.clean.tab = crate::views::shell::clean::CleanTab::Duplicates;
    let root = PathBuf::from("/home/demo/Pictures");
    let set = |seed: u8, size: u64, copies: &[(&str, u64, u64)]| {
        let copies = copies
            .iter()
            .map(|&(path, day, other_names)| DuplicateCopy {
                path: PathBuf::from(format!("/home/demo/Pictures/{path}")),
                modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(day * 86_400)),
                other_names,
            })
            .collect();
        DuplicateSet::new(size, [seed; 32], copies)
    };
    let photo = set(
        1,
        24_800_000,
        &[
            ("2026/Lisbon/DSC_0412.jpg", 20_580, 0),
            (
                "Backup of the old laptop/Desktop/To sort some day/Lisbon trip originals/DSC_0412.jpg",
                20_611,
                0,
            ),
            ("Shared/DSC_0412 (1).jpg", 20_640, 0),
        ],
    );
    let video = set(
        2,
        18_300_000,
        &[
            ("2026/Lisbon/tram.mp4", 20_581, 1),
            ("Shared/tram.mp4", 20_640, 0),
        ],
    );
    let invoice = set(
        3,
        412_000,
        &[
            ("Scans/invoice-2026-03.pdf", 20_530, 0),
            ("Shared/invoice.pdf", 20_641, 0),
        ],
    );
    let duplicates = &mut state.clean.duplicates;
    let thumb = photo.id.clone();
    let chosen = photo.choose(&KeepRule::Oldest);
    duplicates.install(
        root,
        vec![photo, video, invoice],
        DuplicateSummary {
            files: 4_218,
            cloud_only: 36,
            unreadable: 1,
            ..DuplicateSummary::default()
        },
    );
    duplicates.install_choice(chosen);
    let mut rgba = Vec::with_capacity(96 * 64 * 4);
    for y in 0..64u8 {
        for x in 0..96u8 {
            rgba.extend_from_slice(&if y > 38 {
                [40, 96 + x / 2, 150, 255]
            } else {
                [240 - y * 2, 170, 110 + x / 2, 255]
            });
        }
    }
    duplicates.install_thumb(&thumb, rune::Pixels::from_rgba(96, 64, rgba));
}

fn clean_duplicates(state: &mut AppState) {
    clean_duplicates_with(state, Appearance::Dark);
}

fn clean_duplicates_light(state: &mut AppState) {
    clean_duplicates_with(state, Appearance::Light);
}

/// The tab before any search: the folder is proposed and nothing has been read.
fn clean_duplicates_start(state: &mut AppState) {
    files_with(state, Appearance::Dark);
    state.clean.open = true;
    state.clean.tab = crate::views::shell::clean::CleanTab::Duplicates;
    state.clean.duplicates.root = Some(PathBuf::from("/home/demo/Downloads"));
}

fn custom_sidebar_with(state: &mut AppState, appearance: Appearance, open_dialog: bool) {
    use crate::views::shell::{NameDialog, NameKind};
    use crate::views::sidebar::{SidebarGlyph, SidebarRowView, SidebarSectionView};

    files_with(state, appearance);
    let root = state.home.clone().unwrap_or_default();
    let row = |name: &str| SidebarRowView {
        id: root.join(name).display().to_string(),
        label: name.to_owned(),
        glyph: SidebarGlyph::Folder,
        ..SidebarRowView::default()
    };
    let custom = vec![
        SidebarSectionView {
            id: "custom:favorites".into(),
            title: "Favorites".into(),
            icon: Some("star".into()),
            color: None,
            hidden: false,
            collapsed: false,
            rows: vec![],
        },
        SidebarSectionView {
            id: "custom:s1".into(),
            title: "Work".into(),
            icon: Some("briefcase".into()),
            color: None,
            hidden: false,
            collapsed: false,
            rows: vec![row("Clients"), row("Invoices")],
        },
        SidebarSectionView {
            id: "custom:s2".into(),
            title: "Code".into(),
            icon: Some("code".into()),
            color: None,
            hidden: false,
            collapsed: false,
            rows: vec![row("dalil"), row("rune")],
        },
        SidebarSectionView {
            id: "custom:s3".into(),
            title: "Media".into(),
            icon: Some("photo".into()),
            color: None,
            hidden: false,
            collapsed: true,
            rows: vec![row("Photos")],
        },
    ];
    let sections = &mut state.shell.sidebar.sections;
    sections.retain(|sec| !sec.id.starts_with("custom:") && sec.id != "favorites");
    let insert_at = sections
        .iter()
        .position(|sec| sec.id == "devices")
        .unwrap_or(sections.len());
    let tail = sections.split_off(insert_at);
    sections.extend(custom);
    sections.extend(tail);

    if open_dialog {
        state.shell.overlays.name_dialog = Some(NameDialog {
            kind: NameKind::NewSidebarSection,
            text: rune::TextEdit::new("Projects"),
            icon: Some("star".into()),
            color: None,
        });
    }
}

fn custom_sidebar(state: &mut AppState) {
    custom_sidebar_with(state, Appearance::Dark, false);
}

fn custom_sidebar_dialog(state: &mut AppState) {
    custom_sidebar_with(state, Appearance::Dark, true);
}

fn custom_sidebar_dialog_light(state: &mut AppState) {
    custom_sidebar_with(state, Appearance::Light, true);
}

fn folder_highlights(state: &mut AppState) {
    folder_highlights_with(state, Appearance::Dark);
}

fn folder_highlights_light(state: &mut AppState) {
    folder_highlights_with(state, Appearance::Light);
}

/// Deterministic Icons-view showcase of Folder Hover Highlights (Phase 1) and
/// the open-flap drop target (Phase 2) using procedural landscape thumbnails.
fn folder_highlights_with(state: &mut AppState, appearance: Appearance) {
    use crate::folder_highlights::{HighlightKey, HoverTarget};
    use crate::views::files::FilesHost;

    let root = fixture("folder-highlights");
    let photos = root.join("Photos");
    let design = root.join("Design");
    let archive = root.join("Archive");
    let notes_dir = root.join("Notes");
    let entries = vec![
        entry(0, photos.clone(), EntryKind::Dir, None),
        entry(1, design, EntryKind::Dir, None),
        entry(2, archive.clone(), EntryKind::Dir, None),
        entry(3, notes_dir, EntryKind::Dir, None),
        entry(4, root.join("sunset.png"), EntryKind::File, Some(204_800)),
        entry(5, root.join("sketch.webp"), EntryKind::File, Some(81_920)),
        entry(6, root.join("notes.txt"), EntryKind::File, Some(1_024)),
        entry(7, root.join("backup.zip"), EntryKind::File, Some(524_288)),
    ];

    reset(state, &root, appearance);
    if let Some(pane) = state.workspace.active_pane().map(|p| p.id)
        && let Some(pane_state) = state.pane_mut(pane)
    {
        pane_state.view = ViewMode::Grid;
    }
    mount(state, entries, ListingState::Complete, None);
    state.set_icon_size(96);

    if let Some(pane) = state.active_pane_id() {
        let key = HighlightKey {
            dir: photos.clone(),
            mtime: None,
            show_hidden: state.show_hidden,
        };
        state.folder_highlights.insert_scene_pixels(
            pane,
            key.clone(),
            vec![
                (photos.join("01-sunset.png"), scene_photo_pixels(0)),
                (photos.join("02-ocean.png"), scene_photo_pixels(1)),
                (photos.join("03-forest.png"), scene_photo_pixels(2)),
            ],
        );
        state
            .folder_highlights
            .open_for_scene(HoverTarget { pane, key });
        // Show Phase 2 open-flap drop target on `Archive` simultaneously.
        if let Some(files) = state.files.get_mut(&pane) {
            files.files_mut().drag.hovered = Some(archive);
        }
    }
}

/// Procedural 96x72 landscape thumbnails so scene snapshots never depend on external files.
fn scene_photo_pixels(variant: u8) -> rune::Pixels {
    let (w, h, rgba) = scene_photo_rgba(variant);
    rune::Pixels::from_rgba(w, h, rgba)
}

fn scene_photo_rgba(variant: u8) -> (u32, u32, Vec<u8>) {
    let (w, h) = (96u32, 72u32);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let fy = y as f32 / (h - 1) as f32;
        for x in 0..w {
            let fx = x as f32 / (w - 1) as f32;
            let (r, g, b) = match variant {
                // Warm sunset over purple mountains.
                0 => {
                    let ridge = 0.56 + 0.14 * (fx * 6.0).sin() + 0.06 * (fx * 13.0).cos();
                    let dx = fx - 0.68;
                    let dy = (fy - 0.34) * 0.75;
                    if fy > ridge {
                        (44.0 + 18.0 * fy, 28.0 + 16.0 * fy, 68.0 + 25.0 * fy)
                    } else if dx * dx + dy * dy < 0.018 {
                        (255.0, 232.0, 150.0)
                    } else {
                        (
                            245.0 - 55.0 * fy,
                            120.0 + 70.0 * (1.0 - fy),
                            110.0 + 80.0 * fy,
                        )
                    }
                }
                // Bright coastal ocean & sky.
                1 => {
                    let horizon = 0.52;
                    if fy < horizon {
                        (90.0 + 110.0 * fy, 175.0 + 55.0 * fy, 245.0)
                    } else {
                        let wave = ((fx * 18.0 + fy * 10.0).sin() * 0.5 + 0.5) * 24.0;
                        (
                            22.0 + wave,
                            115.0 + 55.0 * (1.0 - fy) + wave,
                            185.0 + 40.0 * (1.0 - fy),
                        )
                    }
                }
                // Emerald alpine hills & golden sky.
                _ => {
                    let hill = 0.48 + 0.12 * (fx * 5.0 + 1.2).cos();
                    if fy < hill {
                        (185.0 + 50.0 * fy, 220.0 + 20.0 * fy, 235.0 - 20.0 * fy)
                    } else {
                        (
                            38.0 + 35.0 * (1.0 - fx),
                            138.0 - 42.0 * (fy - hill),
                            96.0 - 20.0 * (fy - hill),
                        )
                    }
                }
            };
            rgba.extend_from_slice(&[
                r.clamp(0.0, 255.0) as u8,
                g.clamp(0.0, 255.0) as u8,
                b.clamp(0.0, 255.0) as u8,
                255,
            ]);
        }
    }
    (w, h, rgba)
}

/// The tree from the reference video: `Clients/2025/Invoices` on disk (so the
/// cascade panels list real folders) plus `Invoice December.pdf` at the root.
/// A live core runs the drop's move; unlike the other scenes this one touches
/// only its own temp fixture.
fn drag_cascade(state: &mut AppState) {
    struct NoopWake;
    impl dalil_core::Wake for NoopWake {
        fn wake(&self) {}
    }

    let root = fixture("drag-cascade");
    let invoices = root.join("Clients").join("2025").join("Invoices");
    let _ = std::fs::create_dir_all(&invoices);
    let _ = std::fs::write(invoices.join("Invoice November.pdf"), b"november");
    let _ = std::fs::write(invoices.join("Invoice October.pdf"), b"october");
    let source = root.join("Invoice December.pdf");
    let _ = std::fs::write(&source, b"december");

    reset(state, &root, Appearance::Dark);
    mount(
        state,
        vec![
            entry(0, root.join("Clients"), EntryKind::Dir, None),
            entry(1, source, EntryKind::File, Some(8)),
        ],
        ListingState::Complete,
        None,
    );
    state.core =
        dalil_core::CoreHandle::start(dalil_core::Config::default(), std::sync::Arc::new(NoopWake))
            .ok();
}

/// The file scene with items from other folders waiting in the drawer. One of them
/// no longer exists.
fn drawer_with(state: &mut AppState, appearance: Appearance) {
    files_with(state, appearance);
    let root = fixture("drawer");
    let items = [
        ("Clients", EntryKind::Dir),
        ("Invoice December.pdf", EntryKind::File),
        ("Old draft.docx", EntryKind::File),
        (
            "Beach at sunset, first day of the holidays.jpg",
            EntryKind::File,
        ),
        ("Budget.xlsx", EntryKind::File),
        ("Contract.pdf", EntryKind::File),
        ("Mountain hike.jpg", EntryKind::File),
    ];
    let mut entries = Vec::new();
    for (id, (name, kind)) in items.into_iter().enumerate() {
        let path = root.join(name);
        let _ = match kind {
            EntryKind::Dir => std::fs::create_dir_all(&path),
            _ => std::fs::write(&path, b"demo"),
        };
        entries.push(entry(id as u32, path, kind, Some(4)));
    }
    state.drawer.add(entries);
    state.drawer.items[2].missing = true;
    state.drawer.set_thumb(3, scene_photo_pixels(0));
    state.drawer.set_thumb(6, scene_photo_pixels(2));
}

fn drawer(state: &mut AppState) {
    drawer_with(state, Appearance::Dark);
}

fn drawer_light(state: &mut AppState) {
    drawer_with(state, Appearance::Light);
}

fn populate_bookmarks(state: &mut AppState, appearance: Appearance) {
    use dalil_core::bookmarks::{BookmarkDraft, BookmarkLibrary};

    files_with(state, appearance);
    let mut lib = BookmarkLibrary::default();
    let samples = [
        (
            "https://www.rust-lang.org",
            "Rust Programming Language",
            "Development",
            Some("Empowering everyone to build reliable and efficient software."),
            vec!["rust", "systems"],
        ),
        (
            "https://github.com/anomalyco/rune",
            "Rune UI Framework",
            "Development",
            Some("Native GPU-accelerated Rust UI framework."),
            vec!["ui", "gpu"],
        ),
        (
            "https://wiki.archlinux.org",
            "ArchWiki",
            "Linux",
            Some("Comprehensive Arch Linux documentation and guides."),
            vec!["arch", "docs"],
        ),
        (
            "https://kde.org/plasma-desktop/",
            "KDE Plasma Desktop",
            "Linux",
            Some("Simple by default, powerful when needed."),
            vec!["wayland", "kde"],
        ),
        (
            "https://docs.rs",
            "Docs.rs — Rust Crate Docs",
            "Development",
            Some("API documentation for every crate on crates.io."),
            vec!["crates", "reference"],
        ),
        (
            "https://fonts.google.com",
            "Google Fonts",
            "Design",
            Some("Open-source typography and icon families."),
            vec!["typography"],
        ),
    ];

    for (url, title, collection, note, tags) in samples {
        let _ = lib.add_bookmark(BookmarkDraft {
            url: url.into(),
            title: title.into(),
            collection: collection.into(),
            note: note.map(str::to_owned),
            tags: tags.into_iter().map(str::to_owned).collect(),
        });
    }

    // Attach a synthetic gradient preview image to the first bookmark so
    // screenshots show both cached preview images and offline fallback cards.
    if let Some(first) = lib.items.first().cloned() {
        let hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_owned();
        let (w, h) = (240u32, 120u32);
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let fx = x as f32 / w as f32;
                let fy = y as f32 / h as f32;
                let r = (36.0 + fx * 110.0) as u8;
                let g = (42.0 + fy * 70.0) as u8;
                let b = (118.0 + (1.0 - fx) * 115.0) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        state
            .bookmarks
            .previews
            .insert(hash.clone(), rune::Pixels::from_rgba(w, h, rgba));
        lib.set_preview_hash(&first.id, Some(hash));
    }

    crate::views::shell::bookmarks::install(state, lib);
    crate::views::shell::bookmarks::activate_sidebar_row(
        state,
        crate::views::shell::bookmarks::ROW_ALL,
    );
}

fn bookmarks_dark(state: &mut AppState) {
    populate_bookmarks(state, Appearance::Dark);
}

fn bookmarks_light(state: &mut AppState) {
    populate_bookmarks(state, Appearance::Light);
}

fn bookmarks_list(state: &mut AppState) {
    populate_bookmarks(state, Appearance::Dark);
    state.bookmarks.layout = crate::views::shell::bookmarks::BookmarkLayout::List;
}

fn bookmarks_dialog(state: &mut AppState) {
    populate_bookmarks(state, Appearance::Dark);
    crate::views::shell::bookmarks::open_add_dialog(state);
}

// ---- showcase scenes: views, themes, panes, sidebar, folder library ----

fn showcase(state: &mut AppState, appearance: Appearance) -> PathBuf {
    let root = fixture("showcase");
    let mut entries = Vec::new();
    let mut id = 0u32;
    for folder in [
        "Projects",
        "Documents",
        "Pictures",
        "Music",
        "Downloads",
        "Archive",
    ] {
        let path = root.join(folder);
        let _ = std::fs::create_dir_all(&path);
        entries.push(entry(id, path, EntryKind::Dir, None));
        id += 1;
    }
    let png = include_bytes!("../../../assets/icons/png/dalil-256.png");
    for (name, size) in [
        ("report.pdf", 248_000u64),
        ("notes.md", 4_200),
        ("budget.xlsx", 38_000),
        ("main.rs", 12_400),
        ("photo.png", 1_840_000),
        ("sunset.png", 2_410_000),
        ("track.mp3", 5_200_000),
        ("demo.mp4", 48_000_000),
        ("backup.zip", 9_600_000),
        ("slides.pptx", 3_300_000),
        ("contract.docx", 96_000),
        ("data.csv", 18_000),
    ] {
        let path = root.join(name);
        if name.ends_with(".png") {
            let _ = std::fs::write(&path, png);
        } else {
            let _ = std::fs::write(&path, b"dalil showcase fixture");
        }
        let mut e = entry(id, path, EntryKind::File, Some(size));
        e.modified = Some(
            std::time::SystemTime::UNIX_EPOCH
                + std::time::Duration::from_secs(1_735_689_600 + u64::from(id) * 2_592_000),
        );
        entries.push(e);
        id += 1;
    }
    for name in [
        "Desktop",
        "Documents",
        "Downloads",
        "Music",
        "Pictures",
        "Videos",
    ] {
        let _ = std::fs::create_dir_all(root.join(name));
    }
    reset(state, &root, appearance);
    mount(state, entries, ListingState::Complete, None);
    crate::views::shell::dalil_medium::rebuild_places(state);
    root
}

fn scene_config(
    state: &mut AppState,
    root: &Path,
    style: dalil_core::config::FolderIconStyle,
    crescent: bool,
) {
    let mut cfg = dalil_core::config::ConfigFile::from_source(root.join("config.toml"), "");
    cfg.config_mut().general.language = dalil_core::config::Language::En;
    cfg.config_mut().appearance.folder_icon_style = style;
    cfg.config_mut().appearance.folder_crescent = crescent;
    state.config = Some(cfg);
}

fn view_icons(state: &mut AppState) {
    let root = showcase(state, Appearance::DalilGold);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn view_details(state: &mut AppState) {
    let root = showcase(state, Appearance::DalilGold);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Details);
}

fn view_list(state: &mut AppState) {
    let root = showcase(state, Appearance::DalilGold);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::List);
}

fn view_photos(state: &mut AppState) {
    let root = fixture("showcase-photos");
    let png = include_bytes!("../../../assets/icons/png/dalil-64.png");
    let mut entries = Vec::new();
    for (i, name) in [
        "lisbon.png",
        "ocean.png",
        "forest.png",
        "desert.png",
        "mountain.png",
        "city.png",
        "garden.png",
        "river.png",
        "snow.png",
        "beach.png",
        "night.png",
        "dawn.png",
    ]
    .into_iter()
    .enumerate()
    {
        let path = root.join(name);
        let _ = std::fs::write(&path, png);
        let mut e = entry(i as u32, path, EntryKind::File, Some(2_400_000));
        e.modified = Some(
            std::time::SystemTime::UNIX_EPOCH
                + std::time::Duration::from_secs(1_735_689_600 + i as u64 * 2_592_000),
        );
        entries.push(e);
    }
    reset(state, &root, Appearance::DalilGold);
    mount(state, entries.clone(), ListingState::Complete, None);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Photos);
    if let Some(pane) = state.active_pane_id()
        && let Some(files) = state.files.get_mut(&pane)
    {
        // Pin the thumbnail class first, or the first poll scan clears seeded keys.
        files.files_mut().thumb_scan_due_preserving(1.0, None);
        for (i, e) in entries.iter().enumerate() {
            let generation = dalil_core::Generation(700 + i as u64);
            files
                .files_mut()
                .note_thumb_request(generation, e.path.clone());
            let (w, h, rgba) = scene_photo_rgba((i % 3) as u8);
            assert!(files.files_mut().accept_thumb(
                generation,
                &e.path,
                dalil_core::ThumbKey(700 + i as u64),
                w,
                h,
                rgba,
            ));
        }
    }
}

fn panes_1(state: &mut AppState) {
    multipane_setup(
        state,
        Appearance::DalilGold,
        dalil_core::session::LayoutPreset::Single,
        false,
    );
}

fn panes_2(state: &mut AppState) {
    multipane_setup(
        state,
        Appearance::DalilGold,
        dalil_core::session::LayoutPreset::DualVertical,
        false,
    );
}

fn panes_3(state: &mut AppState) {
    multipane_setup(
        state,
        Appearance::DalilGold,
        dalil_core::session::LayoutPreset::ThreePanes,
        false,
    );
}

fn panes_4(state: &mut AppState) {
    multipane_setup(
        state,
        Appearance::DalilGold,
        dalil_core::session::LayoutPreset::QuadGrid,
        false,
    );
}

fn sidebar_normal(state: &mut AppState) {
    let root = showcase(state, Appearance::DalilGold);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.shell.sidebar.density = dalil_core::config::sidebar::SidebarDensity::Normal;
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn backdrop_with(state: &mut AppState, id: &str) {
    files(state);
    state.backdrop_override = Some(id.to_owned());
    crate::theme::set_custom(state.active_theme_custom());
    state.sync_shell();
}
fn backdrop_ubuntu_black(state: &mut AppState) {
    backdrop_with(state, "ubuntu-black");
}
fn backdrop_deep_space(state: &mut AppState) {
    backdrop_with(state, "deep-space");
}
fn backdrop_galaxy_teal(state: &mut AppState) {
    backdrop_with(state, "galaxy-teal");
}
fn backdrop_midnight_navy(state: &mut AppState) {
    backdrop_with(state, "midnight-navy");
}
fn backdrop_emerald_night(state: &mut AppState) {
    backdrop_with(state, "emerald-night");
}

fn context_submenus_with(state: &mut AppState, open: Option<&str>) {
    files(state);
    let root = fixture("files");
    state
        .files_pane_mut()
        .files_mut()
        .selection
        .select_only(&root.join("projects"));
    state.sync_shell();
    let mut menu = crate::views::shell::keys::context_menu_model(state);
    menu.open_submenu = open.map(str::to_owned);
    state
        .shell
        .overlays
        .open_menu(menu, Some((520.0, 90.0)), Some("files/details".into()));
}

fn context_submenus(state: &mut AppState) {
    context_submenus_with(state, None);
}

fn context_submenu_open(state: &mut AppState) {
    context_submenus_with(state, Some("folder-color"));
}

fn context_submenu_delete(state: &mut AppState) {
    context_submenus_with(state, Some("menu-delete"));
}

fn settings_colors_swatches(state: &mut AppState) {
    use crate::views::shell::preferences::{SettingsTab, switch_tab};
    preferences(state);
    switch_tab(state, SettingsTab::Colors);
}

fn settings_icon_style(state: &mut AppState) {
    preferences(state);
}

fn sidebar_icons_with(state: &mut AppState, style: dalil_core::config::sidebar::SidebarIconStyle) {
    sidebar_normal(state);
    state.shell.sidebar.icon_style = style;
    for sec in &mut state.shell.sidebar.sections {
        sec.collapsed = false;
    }
    state.sync_shell();
    state.shell.sidebar.icon_style = style;
    for sec in &mut state.shell.sidebar.sections {
        sec.collapsed = false;
    }
}

fn sidebar_icons_classic(state: &mut AppState) {
    sidebar_icons_with(
        state,
        dalil_core::config::sidebar::SidebarIconStyle::Classic,
    );
}
fn sidebar_icons_symbols(state: &mut AppState) {
    sidebar_icons_with(
        state,
        dalil_core::config::sidebar::SidebarIconStyle::Symbols,
    );
}
fn sidebar_icons_outline(state: &mut AppState) {
    sidebar_icons_with(
        state,
        dalil_core::config::sidebar::SidebarIconStyle::Outline,
    );
}
fn sidebar_icons_filled(state: &mut AppState) {
    sidebar_icons_with(state, dalil_core::config::sidebar::SidebarIconStyle::Filled);
}
fn sidebar_icons_rounded(state: &mut AppState) {
    sidebar_icons_with(
        state,
        dalil_core::config::sidebar::SidebarIconStyle::Rounded,
    );
}
fn sidebar_icons_minimal(state: &mut AppState) {
    sidebar_icons_with(
        state,
        dalil_core::config::sidebar::SidebarIconStyle::Minimal,
    );
}
fn sidebar_icons_crescent(state: &mut AppState) {
    sidebar_icons_with(
        state,
        dalil_core::config::sidebar::SidebarIconStyle::Crescent,
    );
}

fn sidebar_icons_rainbow(state: &mut AppState) {
    sidebar_icons_with(
        state,
        dalil_core::config::sidebar::SidebarIconStyle::Rainbow,
    );
}
fn sidebar_icons_neon(state: &mut AppState) {
    sidebar_icons_with(state, dalil_core::config::sidebar::SidebarIconStyle::Neon);
}

fn media_categories(state: &mut AppState) {
    sidebar_icons_rainbow(state);
    let root = fixture("files");
    state.medium.view = Some(crate::views::shell::dalil_medium::MediumView::Media);
    state.medium.category = dalil_core::medium::MediaCategory::Images;
    state.medium.results = vec![
        root.join("photo.jpg"),
        root.join("wallpaper.png"),
        root.join("screenshot.webp"),
    ];
    state.shell.sidebar.active = Some("medium:media:images".into());
    for sec in &mut state.shell.sidebar.sections {
        sec.collapsed = false;
    }
}

fn bookmark_menu(state: &mut AppState) {
    sidebar_icons_rainbow(state);
    let root = fixture("files");
    let mut tx = rune::Tx::default();
    crate::views::shell::dalil_medium::open_place_bookmark_menu(
        state,
        root.join("Telegram"),
        (300.0, 220.0),
        "sidebar/place/telegram".into(),
        &mut tx,
    );
}

fn sidebar_rail(state: &mut AppState) {
    let root = showcase(state, Appearance::DalilGold);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.shell.sidebar.density = dalil_core::config::sidebar::SidebarDensity::IconsOnly;
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
    state.sync_shell();
}

fn folder_icons_settings(state: &mut AppState) {
    let root = showcase(state, Appearance::DalilGold);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Yaru,
        true,
    );
    if let Some(cfg) = state.config.as_mut() {
        cfg.config_mut().appearance.theme = dalil_core::config::Theme::DalilGold;
        cfg.config_mut().appearance.folder_color = None;
    }
    crate::views::shell::preferences::open(state, true);
    crate::views::shell::preferences::switch_tab(
        state,
        crate::views::shell::preferences::SettingsTab::Colors,
    );
    crate::views::shell::preferences::switch_appearance_tab(
        state,
        crate::views::shell::preferences::AppearanceTab::Folders,
    );
}

fn yaru_new_bookmark(state: &mut AppState) {
    let root = showcase(state, Appearance::YaruDark);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Yaru,
        false,
    );
    if let Some(cfg) = state.config.as_mut() {
        cfg.config_mut().appearance.folder_color = Some("#A6A6A6".into());
    }
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
    state.sync_shell();
    for sec in &mut state.shell.sidebar.sections {
        if sec.id == "bookmarks" || sec.id.contains("favorites") {
            sec.collapsed = false;
        }
    }
    state.shell.sidebar.drop_hover_section = Some("custom:favorites".into());
}

fn folder_crescent_on(state: &mut AppState) {
    let root = showcase(state, Appearance::DalilGold);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn folder_crescent_off(state: &mut AppState) {
    let root = showcase(state, Appearance::DalilGold);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        false,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn folder_styles(state: &mut AppState) {
    let root = fixture("folder-styles");
    let styles = dalil_core::config::FolderIconStyle::ALL;
    let mut entries = Vec::new();
    for (i, style) in styles.iter().enumerate() {
        let path = root.join(style.name());
        let _ = std::fs::create_dir_all(&path);
        entries.push(entry(i as u32, path, EntryKind::Dir, None));
    }
    reset(state, &root, Appearance::DalilGold);
    mount(state, entries, ListingState::Complete, None);
    let mut cfg = dalil_core::config::ConfigFile::from_source(root.join("config.toml"), "");
    cfg.config_mut().general.language = dalil_core::config::Language::En;
    cfg.config_mut().appearance.folder_crescent = false;
    for style in styles {
        cfg.config_mut().appearance.folder_icon_styles.insert(
            root.join(style.name()).to_string_lossy().into_owned(),
            style.name().to_owned(),
        );
    }
    state.config = Some(cfg);
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn arabic_rtl(state: &mut AppState) {
    let root = showcase(state, Appearance::DalilGold);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    if let Some(cfg) = state.config.as_mut() {
        cfg.config_mut().general.language = dalil_core::config::Language::Ar;
    }
    crate::i18n::set_language(crate::i18n::Locale::Ar);
    state.shell = ShellView::launch_at(Some(&root));
    crate::views::shell::dalil_medium::rebuild_places(state);
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
    state.shell.localize_sidebar();
    state.sync_shell();
}

fn theme_system(state: &mut AppState) {
    let root = showcase(state, Appearance::Mocha);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_mocha(state: &mut AppState) {
    let root = showcase(state, Appearance::Mocha);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_dalil_gold(state: &mut AppState) {
    let root = showcase(state, Appearance::DalilGold);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_latte(state: &mut AppState) {
    let root = showcase(state, Appearance::Latte);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_dracula(state: &mut AppState) {
    let root = showcase(state, Appearance::Dracula);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_nord(state: &mut AppState) {
    let root = showcase(state, Appearance::Nord);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_tokyo_night(state: &mut AppState) {
    let root = showcase(state, Appearance::TokyoNight);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_rose_pine(state: &mut AppState) {
    let root = showcase(state, Appearance::RosePine);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_gruvbox(state: &mut AppState) {
    let root = showcase(state, Appearance::Gruvbox);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_dark(state: &mut AppState) {
    let root = showcase(state, Appearance::Dark);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_dark_gray(state: &mut AppState) {
    let root = showcase(state, Appearance::DarkGray);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_light(state: &mut AppState) {
    let root = showcase(state, Appearance::Light);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_yaru_dark(state: &mut AppState) {
    let root = showcase(state, Appearance::YaruDark);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_yaru_light(state: &mut AppState) {
    let root = showcase(state, Appearance::YaruLight);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_frappe(state: &mut AppState) {
    let root = showcase(state, Appearance::Frappe);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_macchiato(state: &mut AppState) {
    let root = showcase(state, Appearance::Macchiato);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_rose_pine_moon(state: &mut AppState) {
    let root = showcase(state, Appearance::RosePineMoon);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_rose_pine_dawn(state: &mut AppState) {
    let root = showcase(state, Appearance::RosePineDawn);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_solarized_dark(state: &mut AppState) {
    let root = showcase(state, Appearance::SolarizedDark);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_solarized_light(state: &mut AppState) {
    let root = showcase(state, Appearance::SolarizedLight);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_one_dark(state: &mut AppState) {
    let root = showcase(state, Appearance::OneDark);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_ayu_mirage(state: &mut AppState) {
    let root = showcase(state, Appearance::AyuMirage);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_ayu_light(state: &mut AppState) {
    let root = showcase(state, Appearance::AyuLight);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_material_ocean(state: &mut AppState) {
    let root = showcase(state, Appearance::MaterialOcean);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_everforest(state: &mut AppState) {
    let root = showcase(state, Appearance::Everforest);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_kanagawa(state: &mut AppState) {
    let root = showcase(state, Appearance::Kanagawa);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_nightfox(state: &mut AppState) {
    let root = showcase(state, Appearance::Nightfox);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_monokai(state: &mut AppState) {
    let root = showcase(state, Appearance::Monokai);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_night_owl(state: &mut AppState) {
    let root = showcase(state, Appearance::NightOwl);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_github_dark(state: &mut AppState) {
    let root = showcase(state, Appearance::GitHubDark);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_github_light(state: &mut AppState) {
    let root = showcase(state, Appearance::GitHubLight);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_synthwave(state: &mut AppState) {
    let root = showcase(state, Appearance::Synthwave);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

fn theme_cobalt(state: &mut AppState) {
    let root = showcase(state, Appearance::Cobalt);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Classic,
        true,
    );
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `large` scene (10.000 entries) must stay virtualized and reach rest:
    /// one frame mounts a bounded window, `poll` has nothing to do, and Rune stops
    /// requesting frames within a few passes. This is the guard for `--snap --settle`
    /// on `large`: unbounded per-frame row building or a poll that always reports a
    /// change would show up here as a row-count explosion or a never-idle runtime.
    #[test]
    fn large_scene_is_virtualized_and_reaches_rest() {
        use crate::views::files::FilesHost;
        use rune::{Env, Runtime, Tx};

        fn app_view(state: &AppState, _cx: &mut rune::Cx<AppState>) -> rune::El {
            crate::views::shell::view(state, &state.shell)
        }

        fn on_big_stack(f: impl FnOnce() + Send + 'static) {
            // Windows debug builds overflow the 1 MiB main-thread stack during
            // headless layout (every scene, not just large).
            std::thread::Builder::new()
                .name("scene-large".into())
                .stack_size(16 * 1024 * 1024)
                .spawn(f)
                .expect("spawn scene thread")
                .join()
                .expect("scene thread panicked");
        }

        on_big_stack(|| {
            let mut state = AppState::default();
            large(&mut state);
            let mut rt = Runtime::new(state, app_view, (1180.0, 760.0), Env::new(true, 1.0));
            let mut tx = Tx::default();
            let mut frames = 0;
            for i in 0..30 {
                assert!(
                    !crate::poll::poll(&mut rt.state, i as f64 / 60.0, &mut tx),
                    "poll must have no work in a scene frame {i}"
                );
                let animating = rt.frame(0.0);
                let files = rt
                    .state
                    .files_pane()
                    .expect("the scene mounts its file view");
                assert!(
                    files.files().visible.end <= 100,
                    "only the visible window is mounted, got {:?}",
                    files.files().visible
                );
                let rows = rt.elements().iter().filter(|e| e.role == "row").count();
                assert!(
                    rows < 200,
                    "10.000 entries must not build every row ({rows} rows)"
                );
                frames += 1;
                if !animating {
                    break;
                }
            }
            assert!(
                frames < 30,
                "the scene still requests frames after {frames}"
            );
        });
    }

    #[test]
    fn scene_names_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for (name, _) in ALL {
            assert!(seen.insert(*name), "duplicate scene {name}");
        }
        assert_eq!(ALL.first().map(|(name, _)| *name), Some("empty"));
    }
}

/// Phase B2: Space preview of an archive (contents listed, not extracted),
/// with the Places sidebar rebuilt from the fixture home.
fn medium_fixture(state: &mut AppState) -> (PathBuf, Vec<PathBuf>) {
    let root = fixture("medium");
    for name in [
        "Desktop",
        "Documents",
        "Downloads",
        "Music",
        "Pictures",
        "Videos",
    ] {
        let _ = std::fs::create_dir_all(root.join(name));
    }
    let _ = std::fs::write(root.join("notes.txt"), b"hello dalil\n");
    let _ = std::fs::write(
        root.join("README.md"),
        b"# Dalil\n\n- **Space** preview\n- Bulk rename\n",
    );
    let bundle = root.join("bundle.zip");
    let _ = dalil_core::medium::compress_paths(
        &[root.join("notes.txt"), root.join("README.md")],
        &bundle,
    );
    let mut entries = Vec::new();
    let mut id = 0u32;
    for name in ["notes.txt", "README.md", "bundle.zip"] {
        entries.push(entry(id, root.join(name), EntryKind::File, Some(128)));
        id += 1;
    }
    reset(state, &root, Appearance::DalilGold);
    mount(state, entries, ListingState::Complete, None);
    crate::views::shell::dalil_medium::rebuild_places(state);
    let siblings = vec![
        root.join("notes.txt"),
        root.join("README.md"),
        root.join("bundle.zip"),
    ];
    (root, siblings)
}

fn medium_preview(state: &mut AppState) {
    let (root, siblings) = medium_fixture(state);
    crate::views::shell::dalil_medium::scene_preview(state, &root.join("bundle.zip"), siblings);
}

fn medium_palette(state: &mut AppState) {
    medium_fixture(state);
    crate::views::shell::dalil_medium::scene_palette(state);
}

fn medium_bulk(state: &mut AppState) {
    let (root, _) = medium_fixture(state);
    let mut paths = Vec::new();
    for name in ["IMG_001.jpg", "IMG_002.jpg", "IMG_003.jpg"] {
        let path = root.join(name);
        let _ = std::fs::write(&path, b"x");
        paths.push(path);
    }
    crate::views::shell::dalil_medium::scene_bulk(state, paths);
}

fn medium_share(state: &mut AppState) {
    let (root, _) = medium_fixture(state);
    crate::views::shell::dalil_medium::scene_share(state, &root);
}

/// Phase B3: Connect to Server + Google Drive (no real account needed:
/// the no-account state is exactly what a fresh user sees).
fn hard_connect(state: &mut AppState) {
    medium_fixture(state);
    crate::views::shell::dalil_hard::scene_connect(state);
}

/// Phase B3: embedded line console.
fn hard_console(state: &mut AppState) {
    medium_fixture(state);
    crate::views::shell::dalil_hard::scene_console(state);
}

/// Phase B3: file picker (portal OpenFile, multiple, with filters).
fn hard_picker(state: &mut AppState) {
    let (root, _) = medium_fixture(state);
    crate::views::shell::dalil_hard::scene_picker(state, root);
}

/// Two panes with the context menu open on a selected file: Create
/// Symbolic Link plus Copy/Move to Other Pane (Shift+F5/Shift+F6)
/// are enabled because a second pane is showing.
fn other_pane_menu(state: &mut AppState) {
    let root = fixture("other-pane");
    let left = root.join("documents");
    let right = root.join("downloads");
    let _ = std::fs::create_dir_all(&left);
    let _ = std::fs::create_dir_all(&right);
    for (dir, names) in [
        (&left, &["report.pdf", "budget.xlsx"][..]),
        (&right, &["notes.txt", "photo.png", "archive.zip"][..]),
    ] {
        for name in names {
            let _ = std::fs::write(dir.join(name), b"sample\n");
        }
    }
    reset(state, &left, Appearance::DalilGold);
    state.home = Some(root.clone());
    let left_pane = state.workspace.active_pane().map(|pane| pane.id);
    let right_pane = state
        .workspace
        .split_active(
            dalil_core::SplitAxis::Horizontal,
            0.5,
            &right,
            ViewMode::Details,
        )
        .ok();
    let entries_of = |dir: &Path, names: &[&str]| -> Vec<FileEntry> {
        names
            .iter()
            .enumerate()
            .map(|(i, name)| entry(i as u32, dir.join(name), EntryKind::File, Some(128)))
            .collect()
    };
    if let Some(pane) = left_pane {
        let mut files = FilesPane::new(state.appearance());
        files.change_directory(
            left.clone(),
            entries_of(&left, &["report.pdf", "budget.xlsx"]),
        );
        state.files.insert(pane, files);
        state.refresh_pane_content(pane);
    }
    if let Some(pane) = right_pane {
        let mut files = FilesPane::new(state.appearance());
        files.change_directory(
            right.clone(),
            entries_of(&right, &["notes.txt", "photo.png", "archive.zip"]),
        );
        files
            .files_mut()
            .selection
            .select_only(&right.join("notes.txt"));
        files.set_focused(true);
        state.files.insert(pane, files);
        state.refresh_pane_content(pane);
    }
    state.sync_shell();
    let menu = crate::views::shell::keys::context_menu_model(state);
    state
        .shell
        .overlays
        .open_menu(menu, Some((640.0, 180.0)), Some("files/details".into()));
}

/// The result of Create Symbolic Link: `notes (link).txt` is a real
/// symlink beside `notes.txt`, selected in the listing.
fn symlink_result(state: &mut AppState) {
    let root = fixture("symlink-result");
    let notes = root.join("notes.txt");
    let _ = std::fs::write(&notes, b"hello dalil\n");
    let link = root.join("notes (link).txt");
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink("notes.txt", &link);
    #[cfg(windows)]
    let _ = std::os::windows::fs::symlink_file("notes.txt", &link);
    let projects = root.join("projects");
    let _ = std::fs::create_dir_all(&projects);
    reset(state, &root, Appearance::DalilGold);
    mount(
        state,
        vec![
            entry(0, projects, EntryKind::Dir, None),
            entry(1, notes, EntryKind::File, Some(12)),
            entry(2, link.clone(), EntryKind::Symlink, Some(9)),
        ],
        ListingState::Complete,
        None,
    );
    state
        .files_pane_mut()
        .files_mut()
        .selection
        .select_only(&link);
    state.set_status("Create Symbolic Link: notes (link).txt");
}

fn appearance_scene(
    state: &mut AppState,
    appearance: Appearance,
    theme: dalil_core::config::Theme,
    sidebar_color: Option<&str>,
) {
    files_with(state, appearance);
    let root = fixture("files");
    let mut cfg = dalil_core::config::ConfigFile::from_source(root.join("config.toml"), "");
    cfg.config_mut().general.language = dalil_core::config::Language::En;
    cfg.config_mut().appearance.theme = theme;
    cfg.config_mut().appearance.backdrop = "ubuntu-black".to_owned();
    cfg.config_mut().appearance.sidebar_color = sidebar_color.map(str::to_owned);
    state.config = Some(cfg);
    state.backdrop_override = Some("ubuntu-black".to_owned());
    for sec in &mut state.shell.sidebar.sections {
        sec.collapsed = false;
    }
    crate::theme::set_custom(state.active_theme_custom());
    state.sync_shell();
    for sec in &mut state.shell.sidebar.sections {
        sec.collapsed = false;
    }
}

/// The 0.6.23 default look: Ubuntu Files (Yaru dark) — flat orange
/// folders, #1D1D20 file area, #393939 sidebar, Icons view.
fn ubuntu_files_default(state: &mut AppState) {
    let root = showcase(state, Appearance::YaruDark);
    scene_config(
        state,
        &root,
        dalil_core::config::FolderIconStyle::Yaru,
        false,
    );
    state.backdrop_override = Some("ubuntu-black".to_owned());
    crate::theme::set_custom(state.active_theme_custom());
    state.set_view_mode(crate::views::toolbar::ViewMode::Icons);
    state.sync_shell();
}

fn default_dark_a(state: &mut AppState) {
    appearance_scene(
        state,
        Appearance::YaruDark,
        dalil_core::config::Theme::YaruDark,
        None,
    );
}

fn light_mode(state: &mut AppState) {
    appearance_scene(
        state,
        Appearance::YaruLight,
        dalil_core::config::Theme::YaruLight,
        None,
    );
}

fn sidebar_navy(state: &mut AppState) {
    appearance_scene(
        state,
        Appearance::YaruDark,
        dalil_core::config::Theme::YaruDark,
        Some("#16233F"),
    );
}

fn sidebar_light_in_dark(state: &mut AppState) {
    appearance_scene(
        state,
        Appearance::YaruDark,
        dalil_core::config::Theme::YaruDark,
        Some("#DCEEFF"),
    );
}

fn settings_appearance(state: &mut AppState) {
    use crate::views::shell::preferences::{SettingsTab, switch_tab};
    light_mode(state);
    crate::views::shell::preferences::open(state, true);
    switch_tab(state, SettingsTab::Colors);
}
