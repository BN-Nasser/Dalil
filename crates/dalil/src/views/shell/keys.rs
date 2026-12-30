//! Keys and commands: window shortcuts, field keys and menu dispatch.

use super::*;
use rune::PointerButton;

/// Root focus key of the active file view, so closing a transient hands focus back
/// to the listing instead of nowhere.
pub(super) fn file_view_key(s: &AppState) -> String {
    let key = match s.files_pane().map(|files| files.mode()) {
        // The current column is the List view.
        Some(dalil_core::ViewMode::List | dalil_core::ViewMode::Columns) => "files/list",
        Some(dalil_core::ViewMode::Grid) => "files/grid",
        // Every visible pane mounts this view, so its key names the pane.
        Some(dalil_core::ViewMode::Photos) => {
            return files::photos::root_key(files::FilesHost::pane_id(s));
        }
        _ => "files/details",
    };
    key.to_owned()
}

pub(crate) fn focus_file_view(s: &AppState, tx: &mut Tx) {
    tx.focus(file_view_key(s), true);
}

/// Path under the selection cursor, if any.
pub(super) fn cursor_path(s: &AppState) -> Option<PathBuf> {
    s.files_pane()
        .and_then(|files| files.files().selection.cursor().map(Path::to_path_buf))
}

/// Whether a file-operation chord may act now: no text entry owns the keyboard and
/// no dialog is open. (Modals already stop key layers; this also covers the search
/// field and the path field, which are plain rows with on_key handlers.)
pub(super) fn ops_allowed(s: &AppState, tx: &Tx) -> bool {
    if s.shell.overlays.name_dialog.is_some()
        || s.shell.overlays.confirm.is_some()
        || s.shell.overlays.sidebar_properties.is_some()
    {
        return false;
    }
    if tx.focus_within("toolbar/search") || tx.focus_within("path-field") {
        return false;
    }
    match s.shell.active_toolbar() {
        Some(toolbar) => toolbar.path.editing.is_none(),
        None => true,
    }
}

/// Open a command-bar dropdown menu anchored at `point`, returning focus to `trigger`.
pub(super) fn open_command_menu(
    s: &mut AppState,
    menu: MenuView,
    point: Option<(f32, f32)>,
    trigger: String,
    tx: &mut Tx,
) {
    s.throw.source = None;
    if let Some(first) = menu.items.iter().find(|item| item.enabled) {
        tx.focus_when_shown(format!("menu/{}", first.key), true);
    }
    s.shell.overlays.open_menu(menu, point, Some(trigger));
}

/// Open the context menu at a window point (None anchors it top right).
pub(crate) fn open_context_menu(s: &mut AppState, point: Option<(f32, f32)>, tx: &mut Tx) {
    s.throw.source = None;
    let menu = context_menu_model(s);
    if let Some(first) = menu.items.iter().find(|item| item.enabled) {
        tx.focus_when_shown(format!("menu/{}", first.key), true);
    }
    let trigger = file_view_key(s);
    s.shell.overlays.open_menu(menu, point, Some(trigger));
}

fn find_duplicates_entry() -> MenuItemView {
    MenuItemView::new("find-duplicates", t("ops.find_duplicates")).action(MenuCmd::FindDuplicates)
}

fn properties_entry() -> MenuItemView {
    menu_entry(
        "properties",
        t("ops.properties"),
        Some("Alt+Enter"),
        true,
        false,
        false,
        MenuCmd::Properties,
    )
}

/// "Open in Terminal" with a flyout listing every installed terminal
/// (GNOME Terminal, WezTerm, …) so the user picks, Nautilus-style.
fn terminal_menu_item() -> MenuItemView {
    let path_env = std::env::var("PATH").unwrap_or_default();
    let installed = dalil_core::terminal::installed(&path_env);
    if installed.is_empty() {
        return menu_entry(
            "terminal",
            t("ops.open_terminal"),
            Some("F4"),
            true,
            false,
            false,
            MenuCmd::OpenTerminal,
        );
    }
    let children: Vec<MenuItemView> = installed
        .into_iter()
        .map(|(program, label)| {
            menu_entry(
                &format!("terminal-{program}"),
                label.to_owned(),
                None,
                true,
                false,
                false,
                MenuCmd::OpenTerminal,
            )
            .arg(program.to_owned())
        })
        .collect();
    MenuItemView::new("terminal", t("ops.open_terminal")).submenu(children)
}

/// One menu entry with every field spelled out.
pub(super) fn menu_entry(
    key: &str,
    label: String,
    shortcut: Option<&str>,
    enabled: bool,
    checked: bool,
    danger: bool,
    action: MenuCmd,
) -> MenuItemView {
    MenuItemView {
        shortcut: shortcut.map(str::to_owned),
        danger,
        enabled,
        checked,
        ..MenuItemView::new(key, label).action(action)
    }
}

/// Fold a flat context-menu list into a short top level: only the basics
/// stay visible (open, cut/copy/paste, rename, trash, preview, new,
/// properties); everything secondary moves into named submenus so the menu
/// is never a full-height wall of commands. Unknown keys land in Tools, so
/// a future entry cannot silently bloat the top level again.
fn compact_context_items(items: Vec<MenuItemView>) -> Vec<MenuItemView> {
    const KEEP: &[&str] = &[
        "open",
        "open-tab",
        "new-folder",
        "copy",
        "cut",
        "paste",
        "rename",
        "trash",
        "preview",
        "terminal",
    ];
    const ORGANIZE: &[&str] = &[
        "open-new-tabs",
        "new-file",
        "toggle-star",
        "add-text-tags",
        "tags",
        "sidebar-sections",
        "folder-color",
        "folder-icon",
        "change-icon",
        "reset-icon",
        "drawer-add",
        "duplicate",
        "create-symlink",
        "copy-path",
        "copy-other-pane",
        "move-other-pane",
        "gtk-bookmark",
    ];
    const VIEW: &[&str] = &[
        "select-all",
        "deselect-all",
        "hidden",
        "refresh",
        "clear-clipboard",
    ];
    const MORE_DELETE: &[&str] = &["throw-trash", "delete"];
    let mut top: Vec<MenuItemView> = Vec::new();
    let mut organize: Vec<MenuItemView> = Vec::new();
    let mut tools: Vec<MenuItemView> = Vec::new();
    let mut view: Vec<MenuItemView> = Vec::new();
    let mut more_delete: Vec<MenuItemView> = Vec::new();
    let mut properties: Option<MenuItemView> = None;
    for item in items {
        if item.separator {
            continue;
        }
        match item.key.as_str() {
            "properties" => properties = Some(item),
            key if KEEP.contains(&key) => top.push(item),
            key if ORGANIZE.contains(&key) => organize.push(item),
            key if VIEW.contains(&key) => view.push(item),
            key if MORE_DELETE.contains(&key) => more_delete.push(item),
            _ => tools.push(item),
        }
    }
    let mut out: Vec<MenuItemView> = Vec::new();
    // Basics, grouped: open/new first, then edit, then trash/preview.
    let group = |out: &mut Vec<MenuItemView>, keys: &[&str], top: &mut Vec<MenuItemView>| {
        let mut added = false;
        for key in keys {
            if let Some(at) = top.iter().position(|item| item.key == *key) {
                if !added && !out.is_empty() {
                    out.push(MenuItemView::separator());
                }
                out.push(top.remove(at));
                added = true;
            }
        }
    };
    group(&mut out, &["open", "open-tab", "new-folder"], &mut top);
    group(&mut out, &["cut", "copy", "paste", "rename"], &mut top);
    group(&mut out, &["trash", "preview"], &mut top);
    out.extend(top);
    let submenu =
        |out: &mut Vec<MenuItemView>, key: &str, label: String, children: Vec<MenuItemView>| {
            if !children.is_empty() {
                out.push(MenuItemView::new(key, label).submenu(children));
            }
        };
    if !(organize.is_empty() && tools.is_empty() && view.is_empty() && more_delete.is_empty()) {
        if !out.is_empty() {
            out.push(MenuItemView::separator());
        }
        submenu(&mut out, "menu-organize", t("menu.organize"), organize);
        submenu(&mut out, "menu-tools", t("menu.tools"), tools);
        submenu(&mut out, "menu-view", t("menu.view_selection"), view);
        submenu(&mut out, "menu-delete", t("menu.more_delete"), more_delete);
    }
    if let Some(properties) = properties {
        if !out.is_empty() {
            out.push(MenuItemView::separator());
        }
        out.push(properties);
    }
    out
}

/// The entries for the active pane's current selection and clipboard.
/// With no selection this is the background menu (pane actions only);
/// with a selection it is the element menu (selection actions first).
pub(crate) fn context_menu_model(s: &AppState) -> MenuView {
    let selection = s
        .files_pane()
        .map(|files| files.summary().count)
        .unwrap_or(0);
    let entries = s
        .files_pane()
        .map(|files| files.entries().len())
        .unwrap_or(0);
    let clipboard = s.clipboard.len();
    if selection == 0 {
        return MenuView {
            title: None,
            open_submenu: None,
            items: compact_context_items(
                vec![
                    menu_entry(
                        "paste",
                        t("ops.paste"),
                        Some("Ctrl+V"),
                        true,
                        false,
                        false,
                        MenuCmd::Paste,
                    ),
                    MenuItemView::separator(),
                    menu_entry(
                        "new-folder",
                        t("ops.new_folder"),
                        Some("Ctrl+Shift+N"),
                        true,
                        false,
                        false,
                        MenuCmd::NewFolder,
                    ),
                    menu_entry(
                        "new-file",
                        t("ops.new_file"),
                        Some("Ctrl+Alt+N"),
                        true,
                        false,
                        false,
                        MenuCmd::NewFile,
                    ),
                    MenuItemView::separator(),
                    terminal_menu_item(),
                    find_duplicates_entry(),
                    menu_entry(
                        "disk-analyzer",
                        t("easy.disk_analyzer"),
                        None,
                        true,
                        false,
                        false,
                        MenuCmd::DiskAnalyzer,
                    ),
                    menu_entry(
                        "refresh",
                        t("nav.reload"),
                        Some("F5"),
                        true,
                        false,
                        false,
                        MenuCmd::Refresh,
                    ),
                    menu_entry(
                        "hidden",
                        if s.show_hidden {
                            t("view.hide_hidden")
                        } else {
                            t("view.show_hidden")
                        },
                        Some("Ctrl+H"),
                        true,
                        s.show_hidden,
                        false,
                        MenuCmd::ToggleHidden,
                    ),
                    menu_entry(
                        "select-all",
                        t("ops.select_all"),
                        Some("Ctrl+A"),
                        entries > 0,
                        false,
                        false,
                        MenuCmd::SelectAll,
                    ),
                    MenuItemView::separator(),
                    properties_entry(),
                ]
                .into_iter()
                .chain(
                    std::iter::once(MenuItemView::separator())
                        .chain(super::dalil_medium::context_entries(s, 0, false))
                        .chain(super::dalil_hard::context_entries(s, 0)),
                )
                .collect(),
            ),
        };
    }
    let single = selection == 1;
    let cursor = cursor_path(s);
    let cursor_kind = cursor.as_ref().and_then(|path| s.entry_kind(path));
    let cursor_dir = cursor_kind.is_some_and(dalil_core::EntryKind::is_dir);
    let cursor_file = matches!(cursor_kind, Some(dalil_core::EntryKind::File));
    let cursor_icon_key = cursor
        .as_ref()
        .and_then(|path| super::icon_overrides::favorite_icon_key(path));
    let cursor_has_icon = cursor_icon_key
        .as_ref()
        .is_some_and(|key| super::icon_overrides::has_override(s, key));

    let mut items = vec![
        menu_entry(
            "open",
            t("ops.open"),
            Some("Enter"),
            selection > 0,
            false,
            false,
            MenuCmd::Open,
        ),
        menu_entry(
            "open-tab",
            t("ops.open_new_tab"),
            None,
            cursor_dir,
            false,
            false,
            MenuCmd::OpenTab,
        ),
        MenuItemView::separator(),
        menu_entry(
            "open-with",
            t("ops.open_with"),
            None,
            single && cursor_file,
            false,
            false,
            MenuCmd::OpenWith,
        ),
        MenuItemView::separator(),
        menu_entry(
            "copy",
            t("ops.copy"),
            Some("Ctrl+C"),
            selection > 0,
            false,
            false,
            MenuCmd::Copy,
        ),
        menu_entry(
            "cut",
            t("ops.cut"),
            Some("Ctrl+X"),
            selection > 0,
            false,
            false,
            MenuCmd::Cut,
        ),
        menu_entry(
            "paste",
            t("ops.paste"),
            Some("Ctrl+V"),
            true,
            false,
            false,
            MenuCmd::Paste,
        ),
        menu_entry(
            "copy-path",
            t("ops.copy_path"),
            Some("Ctrl+Shift+C"),
            selection > 0,
            false,
            false,
            MenuCmd::CopyPath,
        ),
        menu_entry(
            "drawer-add",
            t("drawer.add"),
            Some("Ctrl+Alt+B"),
            selection > 0,
            false,
            false,
            MenuCmd::AddToDrawer,
        ),
        menu_entry(
            "duplicate",
            t("ops.duplicate"),
            Some("Ctrl+D"),
            selection > 0,
            false,
            false,
            MenuCmd::Duplicate,
        ),
        menu_entry(
            "create-symlink",
            t("ops.create_symlink"),
            None,
            selection > 0,
            false,
            false,
            MenuCmd::CreateSymlink,
        ),
        MenuItemView::separator(),
        menu_entry(
            "rename",
            t("ops.rename"),
            Some("F2"),
            single,
            false,
            false,
            MenuCmd::Rename,
        ),
        menu_entry(
            "share",
            t("ops.share"),
            None,
            cfg!(windows) && selection > 0,
            false,
            false,
            MenuCmd::Share,
        ),
    ];
    // Conditional entries keep the menu short: open-in-new-tabs only
    // makes sense for several folders, and copy/move to the other pane
    // only when a second pane is showing (the shortcuts explain, and
    // the command bar shows them disabled, when there is none).
    let selected_dirs = s
        .selection_in_order()
        .iter()
        .filter(|path| s.entry_kind(path).is_some_and(|kind| kind.is_dir()))
        .take(2)
        .count();
    if selected_dirs >= 2 {
        items.insert(
            2,
            menu_entry(
                "open-new-tabs",
                t("ops.open_new_tabs"),
                None,
                true,
                false,
                false,
                MenuCmd::OpenNewTabs,
            ),
        );
    }
    if s.other_pane_id().is_some() {
        let at = items
            .iter()
            .position(|item| item.key == "create-symlink")
            .map_or(items.len(), |index| index + 1);
        items.splice(
            at..at,
            [
                menu_entry(
                    "copy-other-pane",
                    t("ops.copy_to_other_pane"),
                    Some("Shift+F5"),
                    selection > 0,
                    false,
                    false,
                    MenuCmd::CopyToOtherPane,
                ),
                menu_entry(
                    "move-other-pane",
                    t("ops.move_to_other_pane"),
                    Some("Shift+F6"),
                    selection > 0,
                    false,
                    false,
                    MenuCmd::MoveToOtherPane,
                ),
            ],
        );
    }
    if s.kdeconnect_available {
        let has_sendable_file = !super::kdeconnect::sendable_paths(s, None).is_empty();
        items.push(menu_entry(
            "kde-connect",
            t("ops.send_kde_connect"),
            None,
            selection > 0 && has_sendable_file,
            false,
            false,
            MenuCmd::SendViaKdeConnect,
        ));
    }
    items.extend([
        menu_entry(
            "trash",
            t("ops.trash"),
            Some("Del"),
            selection > 0,
            false,
            false,
            MenuCmd::Trash,
        ),
        menu_entry(
            "throw-trash",
            t("ops.throw_to_trash"),
            None,
            selection > 0,
            false,
            false,
            MenuCmd::ThrowToTrash,
        ),
        menu_entry(
            "delete",
            t("ops.delete"),
            Some("Shift+Del"),
            selection > 0,
            false,
            true,
            MenuCmd::Delete,
        ),
        MenuItemView::separator(),
    ]);
    if single && cursor_dir {
        items.push(find_duplicates_entry());
    }
    if cursor_dir {
        if let Some(cursor_path) = cursor.as_deref() {
            let children: Vec<MenuItemView> = super::sidebar_sections::sections_of(s)
                .into_iter()
                .map(|section| {
                    let pinned =
                        super::sidebar_sections::contains_path(s, &section.id, cursor_path);
                    menu_entry(
                        &format!("section-toggle-{}", section.id),
                        section.name.clone(),
                        None,
                        true,
                        pinned,
                        false,
                        MenuCmd::ToggleSectionFolder,
                    )
                    .arg(section.id)
                })
                .collect();
            if !children.is_empty() {
                items.push(
                    MenuItemView::new("sidebar-sections", t("sidebar.sections_menu"))
                        .submenu(children),
                );
            }
        }
        items.push(menu_entry(
            "change-icon",
            t("ops.change_icon"),
            None,
            true,
            false,
            false,
            MenuCmd::ChangeIcon,
        ));
        if cursor_has_icon {
            items.push(menu_entry(
                "reset-icon",
                t("ops.reset_icon"),
                None,
                true,
                false,
                false,
                MenuCmd::ResetIcon,
            ));
        }
    }
    let tags_enabled = !s.config.as_ref().is_some_and(|c| {
        c.config()
            .sidebar
            .is_hidden(dalil_core::config::sidebar::TAGS_SECTION_ID)
    });
    if tags_enabled && !s.tags.library.tags().is_empty() {
        let selected_paths = s.selection_in_order();
        items.push(MenuItemView::separator());
        let children: Vec<MenuItemView> = s
            .tags
            .library
            .tags()
            .iter()
            .map(|tag| {
                let all_selected_have_tag = !selected_paths.is_empty()
                    && selected_paths
                        .iter()
                        .all(|path| s.tags.library.has_tag(path, &tag.id));
                menu_entry(
                    &format!("tag-toggle-{}", tag.id),
                    tag.name.clone(),
                    None,
                    true,
                    all_selected_have_tag,
                    false,
                    MenuCmd::ToggleTag,
                )
                .arg(tag.id.clone())
            })
            .collect();
        items.push(MenuItemView::new("tags", t("tags.menu")).submenu(children));
    }
    items.extend([
        MenuItemView::separator(),
        terminal_menu_item(),
        properties_entry(),
        MenuItemView::separator(),
        menu_entry(
            "select-all",
            t("ops.select_all"),
            Some("Ctrl+A"),
            entries > 0,
            false,
            false,
            MenuCmd::SelectAll,
        ),
        menu_entry(
            "deselect-all",
            t("ops.deselect_all"),
            Some("Ctrl+Shift+A"),
            selection > 0,
            false,
            false,
            MenuCmd::DeselectAll,
        ),
        menu_entry(
            "hidden",
            if s.show_hidden {
                t("view.hide_hidden")
            } else {
                t("view.show_hidden")
            },
            Some("Ctrl+H"),
            true,
            s.show_hidden,
            false,
            MenuCmd::ToggleHidden,
        ),
        menu_entry(
            "refresh",
            t("nav.reload"),
            Some("F5"),
            true,
            false,
            false,
            MenuCmd::Refresh,
        ),
        menu_entry(
            "clear-clipboard",
            t("search.clear"),
            None,
            clipboard > 0,
            false,
            false,
            MenuCmd::ClearClipboard,
        ),
    ]);
    {
        let selected = s.selection_in_order();
        let all_starred = !selected.is_empty()
            && selected
                .iter()
                .all(|path| super::dalil_easy::is_starred(s, path));
        items.push(MenuItemView::separator());
        items.push(menu_entry(
            "toggle-star",
            t(if all_starred {
                "easy.unstar"
            } else {
                "easy.star"
            }),
            None,
            true,
            all_starred,
            false,
            MenuCmd::ToggleStar,
        ));
        items.push(menu_entry(
            "add-text-tags",
            t("easy.add_text_tags"),
            None,
            true,
            false,
            false,
            MenuCmd::AddTextTags,
        ));
        if single && cursor_dir {
            items.push(menu_entry(
                "disk-analyzer",
                t("easy.disk_analyzer"),
                None,
                true,
                false,
                false,
                MenuCmd::DiskAnalyzer,
            ));
            let mut color_children: Vec<MenuItemView> = dalil_core::easy::FOLDER_COLOR_PRESETS
                .iter()
                .map(|(name, hex)| {
                    menu_entry(
                        &format!("folder-color-{name}"),
                        name.replace('-', " "),
                        None,
                        true,
                        false,
                        false,
                        MenuCmd::FolderColor,
                    )
                    .arg((*hex).to_owned())
                })
                .collect();
            color_children.push(
                menu_entry(
                    "folder-color-clear",
                    t("easy.folder_color_clear"),
                    None,
                    true,
                    false,
                    false,
                    MenuCmd::FolderColor,
                )
                .arg(String::new()),
            );
            items.push(
                MenuItemView::new("folder-color", t("easy.folder_color")).submenu(color_children),
            );
            let mut icon_children: Vec<MenuItemView> = dalil_core::config::FolderIconStyle::ALL
                .iter()
                .map(|style| {
                    menu_entry(
                        &format!("folder-icon-{}", style.name()),
                        t(&format!("settings.folder_icon.{}", style.name())),
                        None,
                        true,
                        false,
                        false,
                        MenuCmd::FolderIconStyle,
                    )
                    .arg(style.name().to_owned())
                })
                .collect();
            icon_children.push(
                menu_entry(
                    "folder-icon-clear",
                    t("easy.folder_icon_clear"),
                    None,
                    true,
                    false,
                    false,
                    MenuCmd::FolderIconStyle,
                )
                .arg(String::new()),
            );
            items.push(
                MenuItemView::new("folder-icon", t("easy.folder_icon")).submenu(icon_children),
            );
        }
    }
    items.push(MenuItemView::separator());
    items.extend(super::dalil_medium::context_entries(
        s,
        selection as usize,
        cursor_dir,
    ));
    items.extend(super::dalil_hard::context_entries(s, selection as usize));
    MenuView {
        title: None,
        items: compact_context_items(items),
        open_submenu: None,
    }
}

/// Strip a Windows verbatim drive prefix (`\\?\C:\...` -> `C:\...`) so Rune's
/// `text/uri-list` encoder accepts the path instead of dropping it.
#[cfg(windows)]
pub(super) fn clipboard_uri_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if let Some(rest) = raw.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

#[cfg(not(windows))]
pub(super) fn clipboard_uri_path(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// The OS receives ordinary file URIs. Only the still-owned local cut may move files.
fn publish_files(s: &mut AppState, tx: &mut Tx, cut: bool) {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let count = if cut {
        s.cut_selection()
    } else {
        s.copy_selection()
    };
    if count == 0 {
        return;
    }
    let owned = Arc::new(AtomicBool::new(true));
    s.clipboard_owner = Some(owned.clone());
    let signal = owned.clone();
    let wake = s.wake.clone();
    let files: Vec<PathBuf> = s
        .clipboard
        .sources
        .iter()
        .map(|p| clipboard_uri_path(p))
        .collect();
    let offer = rune::ClipboardOffer::new().files(files).on_lost(move || {
        signal.store(false, Ordering::Release);
        if let Some(wake) = wake {
            wake();
        }
    });
    tx.copy_formats_then(offer, move |s: &mut AppState, result, _| {
        if let Err(error) = result
            && s.clipboard_owner
                .as_ref()
                .is_some_and(|o| Arc::ptr_eq(o, &owned))
        {
            s.clear_clipboard();
            s.set_status(error.to_string());
        }
    });
}

pub(crate) fn paste_files(s: &mut AppState, tx: &mut Tx) {
    let Some(id) = s.active_pane_id() else { return };
    let Some(dest) = s.pane(id).map(|p| p.nav.current.clone()) else {
        return;
    };
    let generation = s.clipboard_revision;
    tx.read_clipboard(move |s: &mut AppState, content, _| {
        if s.clipboard_revision != generation
            || s.active_pane_id() != Some(id)
            || s.pane(id).is_none_or(|p| p.nav.current != dest)
        {
            return;
        }
        let files = content.files();
        // A screenshot (or any copied image) pastes as a PNG file in the
        // current folder, like Windows Explorer / Nautilus.
        if files.is_empty()
            && let Some(image) = content.image()
        {
            match write_pasted_image(&dest, image.png()) {
                Ok(path) => {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    s.reload();
                    s.set_status(crate::i18n::t_args("ops.pasted_image", &[("name", name)]));
                }
                Err(error) => s.set_status(error.to_string()),
            }
            return;
        }
        if !(files.is_empty()
            && content.is_empty()
            && s.owns_clipboard()
            && !s.clipboard.is_empty())
        {
            s.accept_files(files);
        }
        s.paste();
    });
}

/// Save clipboard image bytes as `Screenshot YYYY-MM-DD HH-MM-SS.png` in
/// `dest` (numbered on collision), never overwriting an existing file.
pub(crate) fn write_pasted_image(dest: &Path, png: &[u8]) -> std::io::Result<PathBuf> {
    let now = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system());
    let stem = format!(
        "Screenshot {:04}-{:02}-{:02} {:02}-{:02}-{:02}",
        now.date().year(),
        now.date().month(),
        now.date().day(),
        now.time().hour(),
        now.time().minute(),
        now.time().second()
    );
    for n in 0..1000 {
        let name = if n == 0 {
            format!("{stem}.png")
        } else {
            format!("{stem} ({n}).png")
        };
        let path = dest.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                use std::io::Write;
                file.write_all(png)?;
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "too many screenshots with the same name",
    ))
}

/// Run one menu entry (and the matching keyboard shortcut).
pub(super) fn run_menu_cmd(s: &mut AppState, cmd: MenuCmd, tx: &mut Tx) {
    run_menu_cmd_on(s, cmd, None, None, tx);
}

/// Run one menu entry bound to an explicit target path (a sidebar Favorites
/// row), or to the file view's cursor entry when the target is `None`.
pub(super) fn run_menu_cmd_on(
    s: &mut AppState,
    cmd: MenuCmd,
    target: Option<&Path>,
    arg: Option<&str>,
    tx: &mut Tx,
) {
    match cmd {
        MenuCmd::None => {}
        MenuCmd::Open => {
            // Every selected entry opens: the first folder navigates the
            // active pane, further folders get new tabs, files launch.
            let paths = match target {
                Some(path) => vec![path.to_path_buf()],
                None => {
                    let selected = s.selection_in_order();
                    if selected.is_empty() {
                        cursor_path(s).into_iter().collect()
                    } else {
                        selected
                    }
                }
            };
            let mut navigated = false;
            for path in paths {
                if s.entry_kind(&path) == Some(dalil_core::EntryKind::Dir) {
                    if !navigated {
                        if let Some(pane) = s.active_pane_id() {
                            s.open_path(pane, path, true);
                            navigated = true;
                        }
                    } else {
                        open_in_new_tab(s, path);
                    }
                } else {
                    s.open_external(&path);
                }
            }
        }
        MenuCmd::OpenTab => {
            if let Some(path) = cursor_path(s) {
                open_in_new_tab(s, path);
            }
        }
        MenuCmd::Copy => {
            publish_files(s, tx, false);
        }
        MenuCmd::Duplicate => {
            s.duplicate_selection();
        }
        MenuCmd::CreateSymlink => {
            s.create_symlinks_selection();
        }
        MenuCmd::CopyToOtherPane => {
            s.copy_to_other_pane();
        }
        MenuCmd::MoveToOtherPane => {
            s.move_to_other_pane();
        }
        MenuCmd::OpenNewTabs => {
            let folders: Vec<PathBuf> = s
                .selection_in_order()
                .into_iter()
                .filter(|path| s.entry_kind(path).is_some_and(|kind| kind.is_dir()))
                .collect();
            // Background tabs: the user stays where they were.
            let stay = s.workspace.active_index();
            for folder in folders {
                open_in_new_tab(s, folder);
            }
            if s.workspace.activate_tab(stay) {
                s.sync_shell();
                s.activate_visible_panes();
            }
        }
        MenuCmd::ReopenClosedTab => {
            s.reopen_closed_tab();
        }
        MenuCmd::CopyPath => {
            let paths = s.selection_in_order();
            if !paths.is_empty() {
                tx.copy(
                    paths
                        .iter()
                        .map(|p| p.to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
        }
        MenuCmd::AddToDrawer => crate::drawer::add_selection(s, tx),
        MenuCmd::Cut => {
            publish_files(s, tx, true);
        }
        MenuCmd::Paste => {
            paste_files(s, tx);
        }
        MenuCmd::Rename => open_rename_dialog(s, tx),
        MenuCmd::Share => {
            #[cfg(windows)]
            {
                let paths = match target {
                    Some(path) => vec![path.to_path_buf()],
                    None => s.selection_in_order(),
                };
                if !paths.is_empty()
                    && let Err(error) = dalil_winshare::share_paths(&paths)
                {
                    s.push_toast(
                        ToastLevel::Error,
                        t_args("ops.share_failed", &[("error", error.to_string())]),
                    );
                }
            }
            #[cfg(not(windows))]
            {
                s.push_toast(ToastLevel::Warning, t("ops.share_unavailable"));
            }
        }
        MenuCmd::SendViaKdeConnect => {
            let paths = super::kdeconnect::sendable_paths(s, target);
            super::kdeconnect::start_picker(s, paths);
        }
        MenuCmd::SendViaKdeConnectTo => {
            if let Some(device_id) = arg {
                super::kdeconnect::send_to(s, device_id);
            }
        }
        MenuCmd::KdeConnectOpenDevice => {
            if let Some(device_id) = arg {
                super::kdeconnect::activate_sidebar_row(s, device_id);
            }
        }
        MenuCmd::KdeConnectMountDevice => {
            if let Some(device_id) = arg {
                super::kdeconnect::mount_device(s, device_id, false);
            }
        }
        MenuCmd::KdeConnectUnmountDevice => {
            if let Some(device_id) = arg {
                super::kdeconnect::unmount_device(s, device_id);
            }
        }
        MenuCmd::Trash => {
            s.trash_selection();
        }
        MenuCmd::ThrowToTrash => {
            let press = tx.press_point().map(|p| [p.window_x, p.window_y]);
            let selection = s.selection_in_order();
            let source = s
                .throw
                .source
                .take()
                .filter(|p| selection.contains(p))
                .or_else(|| cursor_path(s).filter(|p| selection.contains(p)))
                .or_else(|| selection.first().cloned());
            if let Some(path) = source {
                let key = files::throw_icon_key(&path);
                s.throw.source = Some(path);
                tx.read_layout(key, move |s: &mut AppState, rect, _| {
                    s.begin_throw_to_trash(press, rect)
                });
            }
        }
        MenuCmd::Delete => request_delete(s),
        MenuCmd::NewFolder => open_name_dialog(s, NameKind::NewFolder, tx),
        MenuCmd::NewFile => open_name_dialog(s, NameKind::NewFile, tx),
        MenuCmd::SelectAll => {
            let (files, entries) = s.split_mut();
            files.selection.select_all(entries);
        }
        MenuCmd::DeselectAll => {
            s.files_pane_mut().files_mut().selection.deselect_all();
        }
        MenuCmd::ToggleHidden => s.toggle_show_hidden(),
        MenuCmd::OpenTerminal => {
            let dir = target.map(Path::to_path_buf).or_else(|| cursor_path(s));
            open_terminal_at_with(s, dir.as_deref(), arg);
        }
        MenuCmd::Refresh => s.reload(),
        MenuCmd::FindDuplicates => {
            let folder = match target {
                Some(path) => Some(path.to_path_buf()),
                None => s.selection_in_order().into_iter().next().or_else(|| {
                    let pane = s.workspace.active_pane()?;
                    Some(pane.nav.current.clone())
                }),
            };
            if let Some(folder) = folder {
                super::clean::duplicates::open_in(s, folder);
            }
        }
        MenuCmd::ClearClipboard => s.clear_clipboard(),
        MenuCmd::NewSidebarSection => {
            super::sidebar_sections::open_new_section_dialog(s, tx);
        }
        MenuCmd::RenameSidebarSection => {
            if let Some(raw) = arg {
                super::sidebar_sections::open_rename_section_dialog(s, raw.to_owned(), tx);
            }
        }
        MenuCmd::DeleteSidebarSection => {
            if let Some(raw) = arg {
                super::sidebar_sections::request_delete_section(s, raw);
            }
        }
        MenuCmd::MoveSidebarSectionUp => {
            if let Some(view_id) = arg {
                super::sidebar_sections::move_in_zone(s, view_id, -1);
            }
        }
        MenuCmd::MoveSidebarSectionDown => {
            if let Some(view_id) = arg {
                super::sidebar_sections::move_in_zone(s, view_id, 1);
            }
        }
        MenuCmd::MoveSectionToBottom => {
            if let Some(view_id) = arg {
                super::sidebar_sections::move_to_bottom(s, view_id);
            }
        }
        MenuCmd::MoveSectionToTop => {
            if let Some(view_id) = arg {
                super::sidebar_sections::move_to_top(s, view_id);
            }
        }
        MenuCmd::HideSidebarSection => {
            if let Some(view_id) = arg {
                super::sidebar_sections::set_view_hidden(s, view_id, true);
            }
        }
        MenuCmd::HideCapacityBar => {
            super::sidebar_sections::set_show_capacity(s, false);
        }
        MenuCmd::SidebarProperties => {
            super::sidebar_sections::open_sidebar_properties(s, arg.map(str::to_owned), tx);
        }
        MenuCmd::ToggleSectionFolder => {
            if let (Some(raw), Some(path)) = (
                arg,
                target.map(Path::to_path_buf).or_else(|| cursor_path(s)),
            ) {
                super::sidebar_sections::toggle_folder(s, raw, &path);
            }
        }
        MenuCmd::RemoveSectionFolder => {
            if let (Some(raw), Some(path)) = (arg, target) {
                super::sidebar_sections::remove_folder(s, raw, path);
            }
        }
        MenuCmd::RenameSidebarAlias => {
            if let Some(path) = target {
                super::sidebar_sections::open_rename_alias_dialog(s, path.to_path_buf(), tx);
            }
        }
        MenuCmd::HideDevice => {
            if let Some(key) = arg {
                super::sidebar_sections::hide_device(s, key);
            }
        }
        MenuCmd::UnhideDevice => {
            if let Some(key) = arg {
                super::sidebar_sections::unhide_device(s, key);
            }
        }
        MenuCmd::OpenTarget => {
            if let Some(path) = target {
                s.navigate(path.display().to_string());
            }
        }
        MenuCmd::OpenWith => {
            if let Some(path) = target.map(Path::to_path_buf).or_else(|| cursor_path(s)) {
                start_open_with(s, path, false);
            }
        }
        MenuCmd::SetDefaultApp => {
            if let Some(path) = target.map(Path::to_path_buf).or_else(|| cursor_path(s)) {
                start_open_with(s, path, true);
            }
        }
        MenuCmd::OpenWithApp | MenuCmd::SetDefaultAndOpen => {
            if let (Some(path), Some(desktop_id)) = (target, arg) {
                let set_default = cmd == MenuCmd::SetDefaultAndOpen;
                launch_with_app(s, path.to_path_buf(), desktop_id.to_owned(), set_default);
            }
        }
        MenuCmd::ChangeIcon => {
            let owned_path = target.map(Path::to_path_buf).or_else(|| cursor_path(s));
            let key = arg.map(str::to_owned).or_else(|| {
                owned_path
                    .as_deref()
                    .and_then(super::icon_overrides::favorite_icon_key)
            });
            match key {
                Some(key) => super::icon_overrides::open_change_icon(s, key, tx),
                None => s.set_status(t("ops.icon_invalid")),
            }
        }
        MenuCmd::ResetIcon => {
            let owned_path = target.map(Path::to_path_buf).or_else(|| cursor_path(s));
            let key = arg.map(str::to_owned).or_else(|| {
                owned_path
                    .as_deref()
                    .and_then(super::icon_overrides::favorite_icon_key)
            });
            if let Some(key) = key {
                super::icon_overrides::reset_icon(s, &key);
            }
        }
        MenuCmd::VolumeProperties => {
            if let Some(path) = target {
                super::properties::open_volume(s, path);
            }
        }
        MenuCmd::Properties => {
            let targets = match target {
                Some(path) => vec![path.to_path_buf()],
                None => {
                    let mut paths = s.selection_in_order();
                    if paths.is_empty()
                        && let Some(pane) = s.workspace.active_pane()
                    {
                        paths.push(pane.nav.current.clone());
                    }
                    paths
                }
            };
            super::properties::open_properties(s, targets);
            tx.request_poll();
        }
        MenuCmd::CopyTargetPath => {
            if let Some(path) = target {
                tx.copy(path.display().to_string());
            }
        }
        MenuCmd::OpenTargetInNewTab => {
            if let Some(path) = target {
                open_in_new_tab(s, path.to_path_buf());
            }
        }
        MenuCmd::CloseTab => {
            if let Some(id) = arg {
                s.close_tab(id.to_owned());
            }
        }
        MenuCmd::CloseOtherTabs => {
            if let Some(id) = arg {
                s.close_other_tabs(id);
            }
        }
        MenuCmd::CloseTabsRight => {
            if let Some(id) = arg {
                s.close_tabs_right(id);
            }
        }
        MenuCmd::DuplicateTab => {
            if let Some(id) = arg {
                s.duplicate_tab(id);
            }
        }
        MenuCmd::MountDevice => {
            let source = target.and_then(|mount| {
                s.volumes
                    .iter()
                    .find(|volume| volume.mount_point == mount)
                    .and_then(|volume| volume.source.clone())
            });
            match source {
                Some(source) => super::devices::start_blocking_job(
                    s,
                    super::BlockingKind::MountAction,
                    move || {
                        dalil_core::mounts::mount(&source.display().to_string())
                            .map_err(|error| error.to_string())
                    },
                ),
                None => s.set_status(t("ops.device_unavailable")),
            }
        }
        MenuCmd::UnmountDevice => {
            if let Some(mount) = target {
                super::devices::request_unmount(s, mount.to_path_buf());
            }
        }
        MenuCmd::EjectDevice => {
            if let (Some(mount), Some(source)) = (target, arg) {
                super::devices::request_eject(s, mount, PathBuf::from(source));
            }
        }
        MenuCmd::AddBookmark => {
            if let Some(col) = arg {
                s.bookmarks.selected_collection = Some(col.to_owned());
            }
            super::bookmarks::open_add_dialog(s);
        }
        MenuCmd::NewBookmarkCollection => {
            super::bookmarks::open_new_collection_dialog(s);
        }
        MenuCmd::RenameBookmarkCollection => {
            if let Some(name) = arg {
                super::bookmarks::open_rename_collection_dialog(s, name.to_owned());
            }
        }
        MenuCmd::DeleteBookmarkCollection => {
            if let Some(name) = arg {
                super::bookmarks::delete_collection(s, name);
            }
        }
        MenuCmd::TrashRestore =>
        {
            #[cfg(any(windows, target_os = "linux"))]
            if let Some(index) = arg.and_then(|v| v.parse::<usize>().ok()) {
                super::trash::restore(s, index);
            }
        }
        MenuCmd::TrashDelete =>
        {
            #[cfg(any(windows, target_os = "linux"))]
            if let Some(index) = arg.and_then(|v| v.parse::<usize>().ok()) {
                super::trash::request_delete(s, index);
            }
        }
        MenuCmd::TrashEmpty => {
            #[cfg(any(windows, target_os = "linux"))]
            super::trash::request_empty(s);
        }
        MenuCmd::TrashReload => {
            #[cfg(any(windows, target_os = "linux"))]
            super::trash::reload(s);
        }
        MenuCmd::Preview => super::dalil_medium::open_preview(s),
        MenuCmd::ExtractHere => super::dalil_medium::extract_here(s),
        MenuCmd::ExtractEach => super::dalil_medium::extract_each(s),
        MenuCmd::CompressZip => super::dalil_medium::compress_selection(s, "zip"),
        MenuCmd::CompressTarGz => super::dalil_medium::compress_selection(s, "tar.gz"),
        MenuCmd::BulkRename => super::dalil_medium::open_bulk_rename(s),
        MenuCmd::CustomActions => super::dalil_medium::open_actions_editor(s),
        MenuCmd::CustomActionRun => {
            if let Some(index) = arg.and_then(|v| v.parse::<usize>().ok()) {
                super::dalil_medium::run_custom_action_by_index(s, index);
            }
        }
        MenuCmd::SendTo => {
            if let Some(index) = arg.and_then(|v| v.parse::<usize>().ok()) {
                super::dalil_medium::send_to_by_index(s, index);
            }
        }
        MenuCmd::TemplateNew => {
            if let Some(template) = arg {
                super::dalil_medium::create_from_template(s, Path::new(template));
            }
        }
        MenuCmd::ConvertTo => {
            if let Some(target) = arg {
                super::dalil_medium::convert_selection(s, target);
            }
        }
        MenuCmd::PdfMerge => super::dalil_medium::pdf_merge_selection(s),
        MenuCmd::PdfSplit => super::dalil_medium::pdf_split_selection(s),
        MenuCmd::PdfCompress => super::dalil_medium::pdf_compress_selection(s),
        MenuCmd::CompressMedia => super::dalil_medium::open_compress_media(s),
        MenuCmd::ShareLan => super::dalil_medium::toggle_share(s),
        MenuCmd::StopShare => super::dalil_medium::stop_share(s),
        MenuCmd::CommandPalette => super::dalil_medium::open_palette(s),
        MenuCmd::AddGtkBookmark => super::dalil_medium::toggle_gtk_bookmark(s, true),
        MenuCmd::RemoveGtkBookmark => super::dalil_medium::toggle_gtk_bookmark(s, false),
        MenuCmd::OpenContaining => super::dalil_medium::open_containing_folder(s),
        MenuCmd::RemoveGtkBookmarkTarget => {
            if let Some(path) = target {
                super::dalil_medium::remove_gtk_bookmark_target(s, path);
            }
        }
        MenuCmd::RenameGtkBookmark => {
            if let Some(path) = target {
                super::dalil_medium::open_rename_gtk_bookmark_dialog(s, path.to_path_buf(), tx);
            }
        }
        MenuCmd::ResultOpen => {
            if let Some(path) = target {
                super::dalil_medium::open_result(s, path);
            }
        }
        MenuCmd::ResultOpenContaining => {
            if let Some(path) = target
                && let Some(parent) = path.parent()
            {
                super::dalil_medium::exit(s);
                s.navigate(parent.display().to_string());
            }
        }
        MenuCmd::ResultCopy => {
            if let Some(path) = target {
                s.copy_targets(vec![path.to_path_buf()], false);
            }
        }
        MenuCmd::ResultCut => {
            if let Some(path) = target {
                s.copy_targets(vec![path.to_path_buf()], true);
            }
        }
        MenuCmd::ResultTrash => {
            if let Some(path) = target {
                let path = path.to_path_buf();
                s.trash_targets(vec![path.clone()]);
                super::dalil_medium::forget_result(s, &path);
            }
        }
        MenuCmd::ResultDelete => {
            if let Some(path) = target {
                s.shell.overlays.confirm = Some(ConfirmDialog {
                    title: t("delete.title"),
                    message: i18n::plural("delete.message", 1),
                    confirm: t("delete.confirm"),
                    action: ConfirmCmd::DeleteSelection,
                    targets: vec![path.to_path_buf()],
                    arg: None,
                });
            }
        }
        MenuCmd::ConnectServer => super::dalil_hard::open_connect(s),
        MenuCmd::EmbeddedTerminal => super::dalil_hard::toggle_console(s),
        MenuCmd::ToggleStar => super::dalil_easy::toggle_star_selection(s),
        MenuCmd::AddTextTags => open_name_dialog(s, NameKind::AddTextTags, tx),
        MenuCmd::FolderColor => {
            if let Some(path) = target.map(Path::to_path_buf).or_else(|| cursor_path(s)) {
                let color = arg.filter(|value| !value.is_empty());
                super::dalil_easy::set_folder_color(s, &path, color);
            }
        }
        MenuCmd::FolderIconStyle => {
            if let Some(path) = target.map(Path::to_path_buf).or_else(|| cursor_path(s)) {
                let style = arg
                    .filter(|value| !value.is_empty())
                    .and_then(|name| dalil_core::config::FolderIconStyle::from_name(&name));
                super::dalil_easy::set_folder_icon_style(s, &path, style);
            }
        }
        MenuCmd::DiskAnalyzer => {
            let root = target
                .map(Path::to_path_buf)
                .or_else(|| cursor_path(s).filter(|path| path.is_dir()));
            super::dalil_easy::open_disk_analyzer(s, root);
        }
        MenuCmd::ToggleTag => {
            if let Some(tag_id) = arg {
                let paths = match target {
                    Some(path) => vec![path.to_path_buf()],
                    None => {
                        let selected = s.selection_in_order();
                        if selected.is_empty() {
                            cursor_path(s).into_iter().collect()
                        } else {
                            selected
                        }
                    }
                };
                super::tags::toggle_tag_on_paths(s, &paths, tag_id);
            }
        }
        MenuCmd::RemoveRecent => {
            if let Some(path) = target {
                super::tags::remove_recent(s, path);
            }
        }
        MenuCmd::ToggleCalculateFolderSizes => {
            if s.folder_sizes.calculating_all() {
                s.folder_sizes.cancel_all();
            } else if let Some(pane) = s.active_pane_id() {
                let paths: Vec<_> = s
                    .files
                    .get(&pane)
                    .into_iter()
                    .flat_map(|files| files.entries())
                    .filter(|entry| entry.kind.is_dir())
                    .map(|entry| entry.path.clone())
                    .collect();
                s.folder_sizes.request_all(paths);
            }
        }
        MenuCmd::SortBy(by) => {
            #[cfg(any(windows, target_os = "linux"))]
            if s.trash.open {
                super::trash::set_sort_by(s, by);
                return;
            }
            if let Some(pane) = s.active_pane_id() {
                let mut sort = s
                    .files
                    .get(&pane)
                    .map(|files| files.sort())
                    .unwrap_or_default();
                sort.by = by;
                s.request_sort(pane, sort);
            }
        }
        MenuCmd::SortReverse(reverse) => {
            #[cfg(any(windows, target_os = "linux"))]
            if s.trash.open {
                super::trash::set_sort_reverse(s, reverse);
                return;
            }
            if let Some(pane) = s.active_pane_id() {
                let mut sort = s
                    .files
                    .get(&pane)
                    .map(|files| files.sort())
                    .unwrap_or_default();
                sort.reverse = reverse;
                s.request_sort(pane, sort);
            }
        }
    }
}

/// Load "Open with" candidates on a worker; `set_default` selects the
/// variant whose choice also records the chosen app as the default.
#[cfg(windows)]
fn start_open_with(s: &mut AppState, path: PathBuf, set_default: bool) {
    super::devices::start_blocking_job(s, super::BlockingKind::OpenWith, move || {
        dalil_core::properties::windows_open_with(&path, set_default).map_err(|e| e.to_string())
    });
}

#[cfg(windows)]
fn launch_with_app(s: &mut AppState, path: PathBuf, _id: String, set_default: bool) {
    start_open_with(s, path, set_default);
}

#[cfg(unix)]
fn start_open_with(s: &mut AppState, path: PathBuf, set_default: bool) {
    let mime = mime_of(s, &path);
    s.open_with_set_default = set_default;
    s.open_with_anchor = Some((
        s.shell.overlays.menu_point,
        s.shell.overlays.menu_trigger.take(),
    ));
    let job_mime = mime.clone();
    match rune::task::spawn_reply("open-with-load", s.wake.clone(), move || {
        let apps = dalil_core::desktop::DesktopApps::load();
        apps.open_with_candidates(&job_mime)
            .iter()
            .map(|app| (app.id.clone(), app.name.clone()))
            .collect::<Vec<_>>()
    }) {
        Ok(task) => s.open_with_job = Some((path, mime, task)),
        Err(error) => {
            let message = error.to_string();
            s.push_toast(ToastLevel::Error, message);
        }
    }
}

/// MIME essence of `path` from the listing entry when known, else by extension.
#[cfg(unix)]
fn mime_of(s: &AppState, path: &Path) -> String {
    if let Some(files) = s.files_pane()
        && let Some(entry) = files.entries().iter().find(|entry| entry.path == path)
        && let Some(mime) = &entry.mime
    {
        return mime.mime.clone();
    }
    mime_guess::from_path(path)
        .first()
        .map(|mime| mime.essence_str().to_owned())
        .unwrap_or_else(|| "application/octet-stream".to_owned())
}

/// Open `path` with the application `desktop_id` on a worker, optionally
/// recording it as the default for its MIME type first (core `mimeapps`).
#[cfg(unix)]
fn launch_with_app(s: &mut AppState, path: PathBuf, desktop_id: String, set_default: bool) {
    let mime = mime_of(s, &path);
    let config_home = s
        .paths
        .as_ref()
        .and_then(|paths| paths.config_dir().parent().map(Path::to_path_buf));
    let kind = if set_default {
        super::BlockingKind::SetDefault
    } else {
        super::BlockingKind::OpenWith
    };
    super::devices::start_blocking_job(s, kind, move || {
        let apps = dalil_core::desktop::DesktopApps::load();
        let entry = apps
            .by_id(&desktop_id)
            .cloned()
            .ok_or_else(|| format!("{desktop_id}: not found"))?;
        if set_default && let Some(config_home) = &config_home {
            dalil_core::desktop::mimeapps::set_default_application(
                &mime,
                entry.desktop_id(),
                config_home,
            )
            .map_err(|error| error.to_string())?;
        }
        let uri = file_uri(&path);
        let argv = apps
            .entry_argv(&entry, &[&uri])
            .map_err(|error| error.to_string())?;
        dalil_core::desktop::launch_entry(&entry, &argv).map_err(|error| error.to_string())?;
        Ok(())
    });
}

/// Absolute `file://` URI with percent-encoding (same rule as core launch).
#[cfg(unix)]
fn file_uri(path: &Path) -> String {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let text = absolute.to_string_lossy();
    let mut uri = String::from("file://");
    for byte in text.bytes() {
        match byte {
            b'/' | b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                uri.push(byte as char)
            }
            other => uri.push_str(&format!("%{other:02X}")),
        }
    }
    uri
}
/// Open a folder in a background tab, mirroring AppState::new_tab for a given path.
pub(super) fn open_in_new_tab(s: &mut AppState, path: PathBuf) {
    let view = s
        .active_pane_id()
        .and_then(|pane| s.pane(pane))
        .map(|pane| pane.view)
        .unwrap_or_default();
    s.workspace.open_tab(&path, view);
    s.mark_session_dirty();
    s.sync_shell();
    s.activate_visible_panes();
}

pub(super) fn open_rename_dialog(s: &mut AppState, tx: &mut Tx) {
    let Some(entry) = s.selected_entry() else {
        s.set_status(t("ops.rename_multi"));
        return;
    };
    let path = entry.path.clone();
    let folder = entry.kind.is_dir();
    rename_path(s, path, folder, tx);
}
pub(super) fn rename_path(s: &mut AppState, path: PathBuf, folder: bool, tx: &mut Tx) {
    let text = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let end = if folder {
        text.len()
    } else {
        Path::new(&text)
            .file_stem()
            .map_or(text.len(), |stem| stem.len())
    };
    let mut edit = rune::TextEdit::new(text);
    edit.set_selection(0, end);
    s.shell.overlays.name_dialog = Some(NameDialog {
        kind: NameKind::Rename(path),
        text: edit,
        icon: None,
        color: None,
    });
    tx.focus_when_shown("name-dialog/field", true);
}

pub(super) fn open_name_dialog(s: &mut AppState, kind: NameKind, tx: &mut Tx) {
    s.shell.overlays.name_dialog = Some(NameDialog {
        kind,
        text: rune::TextEdit::default(),
        icon: None,
        color: None,
    });
    tx.focus_when_shown("name-dialog/field", true);
}

pub(super) fn commit_name_dialog(s: &mut AppState, tx: &mut Tx) {
    let Some(dialog) = s.shell.overlays.name_dialog.clone() else {
        return;
    };
    let name = dialog.text.text.trim().to_owned();
    if let NameKind::RenameGtkBookmark(path) = dialog.kind {
        super::dalil_medium::rename_gtk_bookmark_label(s, &path, &name);
        s.shell.overlays.name_dialog = None;
        focus_file_view(s, tx);
        return;
    }
    if let NameKind::RenameSidebarAlias(path) = dialog.kind {
        super::sidebar_sections::set_alias(s, &path, (!name.is_empty()).then_some(name.as_str()));
        s.shell.overlays.name_dialog = None;
        focus_file_view(s, tx);
        return;
    }
    if matches!(
        dialog.kind,
        NameKind::NewSidebarSection | NameKind::RenameSidebarSection(_)
    ) {
        if name.is_empty() || name.contains('\0') {
            s.set_status(t_args("ops.invalid_name", &[("name", name)]));
            return;
        }
        match dialog.kind {
            NameKind::NewSidebarSection => {
                super::sidebar_sections::create_section_with_style(
                    s,
                    &name,
                    dialog.icon.as_deref(),
                    dialog.color.as_deref(),
                );
            }
            NameKind::RenameSidebarSection(id) => {
                super::sidebar_sections::update_section_with_color(
                    s,
                    &id,
                    &name,
                    dialog.icon.as_deref(),
                    dialog.color.as_deref(),
                );
            }
            _ => unreachable!(),
        }
        s.shell.overlays.name_dialog = None;
        focus_file_view(s, tx);
        return;
    }
    if matches!(dialog.kind, NameKind::AddTextTags) {
        super::dalil_easy::add_text_tags_selection(s, &name);
        s.shell.overlays.name_dialog = None;
        focus_file_view(s, tx);
        return;
    }
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\', '\0']) {
        s.set_status(t_args("ops.invalid_name", &[("name", name)]));
        return;
    }
    match dialog.kind {
        NameKind::Rename(path) => {
            if s.rename_entry(&path, &name).is_none()
                && path
                    .file_name()
                    .is_some_and(|current| current == name.as_str())
            {
                // Unchanged name: nothing to do, close silently.
            }
        }
        NameKind::NewFolder => {
            s.create_folder(&name);
        }
        NameKind::NewFile => {
            s.create_file(&name);
        }
        NameKind::NewSidebarSection
        | NameKind::RenameSidebarSection(_)
        | NameKind::AddTextTags
        | NameKind::RenameSidebarAlias(_)
        | NameKind::RenameGtkBookmark(_) => unreachable!(),
    }
    s.shell.overlays.name_dialog = None;
    focus_file_view(s, tx);
}

/// Permanent delete always asks first; trash is the default Delete action.
pub(super) fn request_delete(s: &mut AppState) {
    let targets = s.selection_in_order();
    let count = targets.len();
    if count == 0 {
        return;
    }
    s.shell.overlays.confirm = Some(ConfirmDialog {
        title: t("delete.title"),
        message: i18n::plural("delete.message", count as u64),
        confirm: t("delete.confirm"),
        action: ConfirmCmd::DeleteSelection,
        targets,
        arg: None,
    });
}

/// Open a terminal in the active pane's directory through the core's real terminal
/// module (detect + spawn with the directory as cwd). No terminal is faked: when
/// none is installed the status line says so.
pub(super) fn open_terminal(s: &mut AppState) {
    open_terminal_at(s, None);
}

/// For the embedded console's "open terminal here" button (phase B3).
pub(super) fn open_terminal_public(s: &mut AppState) {
    open_terminal(s);
}

/// Open a terminal in `dir` (a folder itself, or a file's parent), falling
/// back to the active pane's directory when `target` is `None`.
///
/// Detection (scanning `PATH`), optional target stat, and process spawning run
/// off the UI thread so the Rune thread never blocks on filesystem I/O.
pub(super) fn open_terminal_at(s: &mut AppState, target: Option<&Path>) {
    open_terminal_at_with(s, target, None);
}

/// Like [`open_terminal_at`], with an explicit terminal program chosen
/// from the "Open in Terminal" submenu (None = detect the default).
pub(super) fn open_terminal_at_with(
    s: &mut AppState,
    target: Option<&Path>,
    program: Option<&str>,
) {
    let pane_dir = s
        .active_pane_id()
        .and_then(|pane| s.pane(pane))
        .map(|pane| pane.nav.current.clone());
    let resolved = match target {
        Some(path) => match s.entry_kind(path) {
            Some(kind) if kind.is_dir() => Some((path.to_path_buf(), false)),
            Some(_) => Some((
                path.parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| path.to_path_buf()),
                false,
            )),
            // Not in an in-memory listing (e.g. a sidebar entry): let the worker
            // check whether the target is a directory before spawning.
            None => Some((path.to_path_buf(), true)),
        },
        None => pane_dir.map(|dir| (dir, false)),
    };
    let Some((target_path, check_dir)) = resolved else {
        return;
    };
    let chosen_program = program.map(str::to_owned);
    let configured = s
        .config
        .as_ref()
        .and_then(|config| config.config().navigation.terminal_command())
        .map(str::to_owned);
    let terminal_env = std::env::var("TERMINAL").ok();
    let path_env = std::env::var("PATH").unwrap_or_default();
    match rune::task::spawn_reply("open-terminal", s.wake.clone(), move || {
        let dir = if check_dir && !target_path.is_dir() {
            target_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or(target_path)
        } else {
            target_path
        };
        let terminal = match chosen_program.as_deref() {
            Some(program) => dalil_core::terminal::by_program(program, &path_env),
            None => dalil_core::terminal::detect(
                configured.as_deref(),
                terminal_env.as_deref(),
                &path_env,
            ),
        };
        let Some(terminal) = terminal else {
            return crate::state::TerminalOutcome::Missing;
        };
        let argv = terminal.argv(&dir);
        match dalil_core::terminal::spawn(&argv, &dir) {
            Ok(_) => crate::state::TerminalOutcome::Launched,
            Err(error) => crate::state::TerminalOutcome::Failed(error.to_string()),
        }
    }) {
        Ok(task) => s.terminal_job = Some(task),
        Err(error) => s.push_toast(
            ToastLevel::Error,
            format!("{}: {error}", t("ops.open_terminal")),
        ),
    }
}

/// Poll the off-thread terminal launch worker and surface missing/failed feedback.
pub(crate) fn poll_terminal_job(s: &mut AppState) -> bool {
    let Some(mut task) = s.terminal_job.take() else {
        return false;
    };
    let Some(result) = task.take() else {
        s.terminal_job = Some(task);
        return false;
    };
    match result {
        Ok(crate::state::TerminalOutcome::Launched) => {}
        Ok(crate::state::TerminalOutcome::Missing) => {
            s.set_status(t("integration.terminal_missing"));
        }
        Ok(crate::state::TerminalOutcome::Failed(error)) => {
            s.push_toast(
                ToastLevel::Error,
                format!("{}: {error}", t("ops.open_terminal")),
            );
        }
        Err(error) => {
            s.push_toast(
                ToastLevel::Error,
                format!("{}: {error}", t("ops.open_terminal")),
            );
        }
    }
    true
}

/// Whether a modal or transient owns input, so window-level navigation
/// (shortcuts and the extra mouse buttons) must stay out of the way.
fn shortcut_blocked(state: &AppState) -> bool {
    if state.medium.overlay_open() {
        return true;
    }
    let overlays = &state.shell.overlays;
    state.undo.open
        || overlays.name_dialog.is_some()
        || overlays.properties.is_some()
        || (overlays.preferences.is_some() && !overlays.window.visible)
        || overlays.confirm.is_some()
        || overlays.dialog.is_some()
        || overlays.menu.is_some()
        || overlays.layouts_open
        || state.conflict.is_some()
        || state.journal_cleanup_pending
}

/// Extra mouse buttons 8/9 (Back/Forward) pressed anywhere in the window:
/// Back goes back and Forward goes forward in the active pane, like
/// Alt+Left / Alt+Right. Returns true when the button was consumed.
pub(super) fn mouse_nav(state: &mut AppState, button: PointerButton) -> bool {
    let back = match button {
        PointerButton::Back => true,
        PointerButton::Forward => false,
        _ => return false,
    };
    if shortcut_blocked(state) {
        return false;
    }
    if back {
        state.back();
    } else {
        state.forward();
    }
    true
}

/// Mouse Back/Forward pressed inside one pane: the press activates that pane
/// first (like any other press there), then navigates its own history.
pub(super) fn mouse_nav_pane(state: &mut AppState, id: u32, button: PointerButton) -> bool {
    if !matches!(button, PointerButton::Back | PointerButton::Forward) {
        return false;
    }
    activate_pane(state, id);
    mouse_nav(state, button)
}

/// What the Layouts popover offers, each with its direct chord.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LayoutChord {
    SplitRight,
    SplitDown,
    ClosePane,
    Preset(dalil_core::session::LayoutPreset),
}

impl LayoutChord {
    /// The chord as the popover and the shortcut list spell it. Letters rather
    /// than digits: Alt+Shift+1 types a different symbol on each layout.
    pub(crate) fn hint(self) -> &'static str {
        use dalil_core::session::LayoutPreset;
        match self {
            Self::SplitRight => "Alt+Shift+→",
            Self::SplitDown => "Alt+Shift+↓",
            Self::ClosePane => "Alt+Shift+W",
            Self::Preset(LayoutPreset::Single) => "Alt+Shift+U",
            Self::Preset(LayoutPreset::DualVertical) => "Alt+Shift+V",
            Self::Preset(LayoutPreset::DualHorizontal) => "Alt+Shift+H",
            Self::Preset(LayoutPreset::ThreePanes) => "Alt+Shift+T",
            Self::Preset(LayoutPreset::QuadGrid) => "Alt+Shift+C",
        }
    }

    fn from_event(ev: &KeyEvent) -> Option<Self> {
        use dalil_core::session::LayoutPreset;
        let mods = ev.mods;
        if !mods.alt || !mods.shift || mods.ctrl || mods.cmd {
            return None;
        }
        Some(match &ev.key {
            Key::Right => Self::SplitRight,
            Key::Down => Self::SplitDown,
            Key::Text(text) => match text.to_ascii_lowercase().as_str() {
                "w" => Self::ClosePane,
                "u" => Self::Preset(LayoutPreset::Single),
                "v" => Self::Preset(LayoutPreset::DualVertical),
                "h" => Self::Preset(LayoutPreset::DualHorizontal),
                "t" => Self::Preset(LayoutPreset::ThreePanes),
                "c" => Self::Preset(LayoutPreset::QuadGrid),
                _ => return None,
            },
            _ => return None,
        })
    }
}

/// Runs a layout chord, from the window or from the open Layouts popover.
pub(crate) fn layout_chord(state: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    use dalil_core::SplitAxis;
    let Some(chord) = LayoutChord::from_event(ev) else {
        return false;
    };
    tx.animated();
    match chord {
        LayoutChord::SplitRight => {
            state.split_pane(SplitAxis::Horizontal);
        }
        LayoutChord::SplitDown => {
            state.split_pane(SplitAxis::Vertical);
        }
        LayoutChord::ClosePane => {
            state.close_active_pane();
        }
        LayoutChord::Preset(preset) => state.apply_layout_preset(preset),
    }
    state.shell.overlays.layouts_open = false;
    focus_file_view(state, tx);
    true
}

/// Window shortcuts handled by the shell key layer.
///
/// These are the bindings in docs/shortcuts.md that the chrome can serve today; the
/// state methods own the behaviour, this only maps keys to them.
pub(super) fn shortcut(state: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // Phase B2 overlay keys first (preview navigation, Esc closes).
    if state.medium.overlay_open() {
        let in_text_field = tx.focus_within("medium/palette-query")
            || tx.focus_within("medium/bulk-find")
            || tx.focus_within("medium/bulk-replace")
            || tx.focus_within("medium/bulk-prefix")
            || tx.focus_within("medium/bulk-suffix")
            || tx.focus_within("medium/action-name")
            || tx.focus_within("medium/action-command")
            || tx.focus_within("medium/action-extensions")
            || tx.focus_within("medium/target-size");
        match &ev.key {
            Key::Escape => {
                super::dalil_medium::close_overlay(state);
                focus_file_view(state, tx);
                return true;
            }
            Key::Left if !in_text_field => {
                super::dalil_medium::preview_step(state, -1);
                return true;
            }
            Key::Right if !in_text_field => {
                super::dalil_medium::preview_step(state, 1);
                return true;
            }
            Key::Text(text) if text == " " && !in_text_field => {
                super::dalil_medium::close_overlay(state);
                focus_file_view(state, tx);
                return true;
            }
            _ => return false,
        }
    }
    if shortcut_blocked(state) {
        return false;
    }
    // Phase B2: Ctrl+Shift+P command palette.
    if matches!(&ev.key, Key::Command('p')) && ev.mods.cmd && ev.mods.shift {
        super::dalil_medium::open_palette(state);
        tx.focus_when_shown("medium/palette-query", true);
        return true;
    }
    // Phase B2 decision: Space = quick preview (Lunar), Ctrl+Space =
    // toggle selection (handled in the selection model).
    if matches!(&ev.key, Key::Text(text) if text == " ")
        && !ev.mods.cmd
        && !ev.mods.ctrl
        && !ev.mods.alt
        && ops_allowed(state, tx)
        && !tx.focus_within("toolbar")
        && !tx.focus_within("tab-strip")
        && !tx.focus_within("sidebar")
        && !tx.focus_within("command-bar")
        && !tx.focus_within("status-bar")
        && cursor_path(state).is_some()
    {
        super::dalil_medium::open_preview(state);
        return true;
    }
    // Phase B2: type-ahead filter — typing in the file view filters the
    // listing (Backspace/Escape then work in the search field).
    if let Key::Text(text) = &ev.key
        && !ev.mods.cmd
        && !ev.mods.ctrl
        && !ev.mods.alt
        && dalil_core::medium::is_type_ahead_text(text)
        && ops_allowed(state, tx)
        && !tx.focus_within("toolbar")
        && !tx.focus_within("tab-strip")
        && !tx.focus_within("sidebar")
        && !tx.focus_within("command-bar")
        && !tx.focus_within("status-bar")
    {
        if let Some(bar) = state.shell.active_toolbar_mut() {
            bar.search.query.text.push_str(text);
        }
        state.query_changed();
        tx.focus("toolbar/search", true);
        return true;
    }
    // Before the Alt+arrow history bindings, which ignore Shift.
    if layout_chord(state, ev, tx) || undo::shortcut(state, ev, tx) {
        return true;
    }
    let mods = ev.mods;
    match &ev.key {
        Key::Enter
            if mods.alt && !mods.ctrl && !mods.cmd && !mods.shift && ops_allowed(state, tx) =>
        {
            run_menu_cmd(state, MenuCmd::Properties, tx);
            true
        }
        Key::Function(1) => {
            preferences::launch(state, tx, false);
            true
        }
        Key::Command(',') if mods.cmd => {
            preferences::launch(state, tx, true);
            true
        }
        Key::Function(3) => {
            tx.animated();
            if mods.shift {
                if state.workspace.toggle_orientation_active().is_some() {
                    state.mark_session_dirty();
                }
            } else {
                state.toggle_split();
            }
            focus_file_view(state, tx);
            true
        }
        Key::Function(11) => {
            state.shell.inspector_open = !state.shell.inspector_open;
            true
        }
        Key::Command('c') if mods.cmd && mods.shift && ops_allowed(state, tx) => {
            run_menu_cmd(state, MenuCmd::CopyPath, tx);
            true
        }
        Key::Command('d') if mods.cmd && !mods.shift && ops_allowed(state, tx) => {
            state.duplicate_selection();
            true
        }
        Key::Command('r') if mods.cmd => {
            state.reload();
            true
        }
        Key::Home if mods.alt => {
            if let (Some(pane), Some(home)) = (state.active_pane_id(), state.home.clone()) {
                state.open_path(pane, home, true);
            }
            true
        }
        Key::Command(c @ '1'..='5') if mods.cmd && mods.shift => {
            state.set_view_mode(toolbar::ViewMode::ALL[*c as usize - '1' as usize]);
            focus_file_view(state, tx);
            true
        }
        Key::Command(c @ ('+' | '=' | '-' | '0')) if mods.cmd && ops_allowed(state, tx) => {
            match c {
                '0' => state.set_icon_size(state.default_icon_size()),
                '-' => state.step_icon_size(-1),
                _ => state.step_icon_size(1),
            }
            true
        }
        Key::Command('b') if mods.cmd && !mods.shift && !mods.alt => {
            state.toggle_sidebar();
            true
        }
        Key::Command('b') if mods.cmd && mods.alt && !mods.shift && ops_allowed(state, tx) => {
            run_menu_cmd(state, MenuCmd::AddToDrawer, tx);
            true
        }
        Key::Command('t') if mods.cmd && mods.shift => {
            if state.reopen_closed_tab() {
                focus_active_tab(state, tx);
            }
            true
        }
        Key::Command('t') if mods.cmd && !mods.shift => {
            state.new_tab();
            focus_active_tab(state, tx);
            true
        }
        Key::Command('w') if mods.cmd && !mods.shift => {
            if let Some(id) = state.shell.active_tab().map(|tab| tab.id.clone()) {
                state.close_tab(id);
                focus_active_tab(state, tx);
            }
            true
        }
        Key::Command('l') if mods.cmd => {
            if state
                .shell
                .active_toolbar()
                .is_some_and(|b| b.path.editing.is_none())
            {
                state.toggle_path_edit();
            }
            tx.focus_when_shown("path-field", true);
            true
        }
        Key::Command('f') if mods.cmd && !mods.shift => {
            tx.focus("toolbar/search", true);
            true
        }
        Key::Tab if mods.cmd => {
            cycle_tab(state, !mods.shift);
            focus_active_tab(state, tx);
            true
        }
        Key::Command(c @ '1'..='4') if mods.alt && !mods.cmd && !mods.ctrl && !mods.shift => {
            if state.focus_pane_index(*c as usize - '1' as usize) {
                tx.animated();
                focus_file_view(state, tx);
            }
            true
        }
        Key::Text(text)
            if mods.alt
                && !mods.cmd
                && !mods.ctrl
                && !mods.shift
                && matches!(text.as_str(), "1" | "2" | "3" | "4") =>
        {
            let index = text.as_bytes()[0] as usize - b'1' as usize;
            if state.focus_pane_index(index) {
                tx.animated();
                focus_file_view(state, tx);
            }
            true
        }
        Key::Command(c @ '1'..='8') if mods.cmd => {
            activate_tab_index(state, *c as usize - '1' as usize, tx);
            true
        }
        Key::Command('9') if mods.cmd => {
            activate_tab_index(state, usize::MAX, tx);
            true
        }
        Key::Left if mods.alt => {
            state.back();
            true
        }
        Key::Right if mods.alt => {
            state.forward();
            true
        }
        // Some mice (and browser keys on keyboards) send Back/Forward as
        // keys instead of extra mouse buttons, notably under Windows.
        Key::BrowserBack => {
            state.back();
            true
        }
        Key::BrowserForward => {
            state.forward();
            true
        }
        Key::Up if mods.alt => {
            state.up();
            true
        }
        // Backspace goes to the parent folder, like Nautilus (Alt+Left is
        // history-back). ops_allowed keeps it out of the search/path fields,
        // rename and other name dialogs, so text editing keeps the key.
        Key::Backspace if !mods.alt && !mods.ctrl && !mods.cmd && ops_allowed(state, tx) => {
            state.up();
            true
        }
        // Shift+F5/Shift+F6: copy/move the selection to the other
        // pane's folder. Plain F5 stays Reload; plain F6 is unbound.
        Key::Function(5) if mods.shift && !mods.cmd && !mods.ctrl && !mods.alt => {
            if ops_allowed(state, tx) {
                state.copy_to_other_pane();
            }
            true
        }
        Key::Function(6) if mods.shift && !mods.cmd && !mods.ctrl && !mods.alt => {
            if ops_allowed(state, tx) {
                state.move_to_other_pane();
            }
            true
        }
        Key::Function(5) => {
            state.reload();
            true
        }
        Key::Command('c') if mods.cmd && !mods.shift && !mods.alt && ops_allowed(state, tx) => {
            publish_files(state, tx, false);
            true
        }
        Key::Command('x') if mods.cmd && !mods.shift && !mods.alt && ops_allowed(state, tx) => {
            publish_files(state, tx, true);
            true
        }
        Key::Command('v') if mods.cmd && !mods.shift && !mods.alt && ops_allowed(state, tx) => {
            paste_files(state, tx);
            true
        }
        Key::Command('h') if mods.cmd && !mods.shift && ops_allowed(state, tx) => {
            state.toggle_show_hidden();
            true
        }
        Key::Command('f') if mods.cmd && mods.shift => {
            // Same scope flag the toolbar chip shows; the core search always walks.
            // With a query already typed, search recursively at once (as the
            // chip does); otherwise the next Enter starts it.
            state.recursive_search = true;
            let query = state
                .shell
                .active_toolbar()
                .map(|bar| bar.search.query.text.clone())
                .unwrap_or_default();
            if query.trim().is_empty() {
                state.query_changed();
            } else {
                state.start_search(query);
            }
            tx.focus("toolbar/search", true);
            true
        }
        Key::Command('n') if mods.cmd && mods.shift => {
            open_name_dialog(state, NameKind::NewFolder, tx);
            true
        }
        Key::Command('n') if mods.cmd && mods.alt => {
            open_name_dialog(state, NameKind::NewFile, tx);
            true
        }
        Key::Function(2) if ops_allowed(state, tx) => {
            open_rename_dialog(state, tx);
            true
        }
        Key::Function(4) => {
            open_terminal(state);
            true
        }
        Key::Function(12) => {
            super::dalil_hard::toggle_console(state);
            true
        }
        Key::Up if state.hard.console_open() => {
            super::dalil_hard::console_history(state, -1);
            true
        }
        Key::Down if state.hard.console_open() => {
            super::dalil_hard::console_history(state, 1);
            true
        }
        #[cfg(any(windows, target_os = "linux"))]
        Key::Delete if mods.cmd && mods.shift && ops_allowed(state, tx) => {
            trash::open(state);
            true
        }
        Key::Delete if mods.shift && !mods.cmd && ops_allowed(state, tx) => {
            request_delete(state);
            true
        }
        Key::Delete if ops_allowed(state, tx) => {
            state.trash_selection();
            true
        }
        Key::ContextMenu => {
            open_context_menu(state, None, tx);
            true
        }
        Key::Function(10) if mods.shift => {
            open_context_menu(state, None, tx);
            true
        }
        _ => false,
    }
}

/// Move to the next or previous tab in the workspace.
pub(super) fn cycle_tab(state: &mut AppState, forward: bool) {
    let changed = if forward {
        state.workspace.next_tab().is_some()
    } else {
        state.workspace.prev_tab().is_some()
    };
    if changed {
        state.activate_visible_panes();
        state.sync_shell();
    }
}

/// Activate the tab at index (the last tab for usize::MAX) and focus it.
pub(super) fn activate_tab_index(state: &mut AppState, index: usize, tx: &mut Tx) {
    let count = state.workspace.tab_count();
    if count == 0 {
        return;
    }
    let index = index.min(count - 1);
    if state.workspace.activate_tab(index) {
        state.exit_virtual_views();
        state.activate_visible_panes();
        state.sync_shell();
        if let Some(id) = state.shell.tabs.tabs.get(index).map(|tab| tab.id.clone()) {
            tx.focus(format!("tab/{id}"), false);
        }
    }
}

/// Focus the tab that is active now.
pub(super) fn focus_active_tab(state: &AppState, tx: &mut Tx) {
    if let Some(id) = state.shell.active_tab().map(|tab| tab.id.clone()) {
        tx.focus(format!("tab/{id}"), false);
    }
}

/// Close the topmost transient chrome surface; returns whether something closed.
///
/// Focus is handed back explicitly for surfaces that are keyed by state rather than
/// by an element trigger (dialogs, the search panel), so Escape never drops it.
pub(super) fn dismiss_transients(state: &mut AppState, tx: &mut Tx) -> bool {
    if state.drag.manual.as_ref().is_some_and(|m| m.active) {
        crate::files_drag::manual_cancel(state);
        return true;
    }
    if state.bookmarks.dismiss_dialog() {
        return true;
    }
    #[cfg(any(windows, target_os = "linux"))]
    if trash::dismiss(state) {
        return true;
    }
    if !state.shell.overlays.window.visible && state.shell.overlays.preferences.take().is_some() {
        return true;
    }
    if state.conflict.is_some() {
        // Closing the conflict dialog means cancelling the blocked operation.
        state.cancel_conflict();
        return true;
    }
    if state.journal_cleanup_pending {
        state.cancel_journal_cleanup();
        tx.focus_when_shown("tasks/journal/clean", true);
        return true;
    }
    if state.shell.overlays.confirm.is_some() {
        state.shell.overlays.confirm = None;
        focus_file_view(state, tx);
        return true;
    }
    if state.shell.overlays.name_dialog.is_some() {
        state.shell.overlays.name_dialog = None;
        focus_file_view(state, tx);
        return true;
    }
    if state.shell.overlays.task_center {
        state.shell.overlays.task_center = false;
        tx.focus_when_shown("status/tasks", true);
        return true;
    }
    if state.shell.overlays.layouts_open {
        tx.animated();
        state.shell.overlays.layouts_open = false;
        tx.focus_when_shown("toolbar/layouts", true);
        return true;
    }
    if state.shell.overlays.menu.is_some() {
        state.shell.overlays.menu = None;
        return true;
    }
    if state.shell.overlays.dialog.is_some() {
        state.shell.overlays.dialog = None;
        return true;
    }
    let Some(toolbar) = state.shell.active_toolbar_mut() else {
        return false;
    };
    if toolbar.overflow_open {
        toolbar.overflow_open = false;
        return true;
    }
    if toolbar.path.overflow_open {
        toolbar.path.overflow_open = false;
        return true;
    }
    if toolbar.path.editing.is_some() {
        toolbar.path.editing = None;
        return true;
    }
    let search_open = state.search.is_some()
        || state
            .shell
            .active_toolbar()
            .is_some_and(|toolbar| !toolbar.search.query.text.is_empty());
    if search_open {
        state.clear_search();
        tx.focus("toolbar/search", true);
        return true;
    }
    if state.exit_kind() {
        focus_file_view(state, tx);
        return true;
    }
    false
}

/// Close the active pane's overflow menu.
pub fn close_overflow(state: &mut AppState) {
    if let Some(toolbar) = state.shell.active_toolbar_mut() {
        toolbar.overflow_open = false;
    }
}

/// Close the active pane's breadcrumb overflow menu.
pub fn close_breadcrumb_overflow(state: &mut AppState) {
    if let Some(toolbar) = state.shell.active_toolbar_mut() {
        toolbar.path.overflow_open = false;
    }
}

/// Make a pane the active one: the workspace's focus follows and the shell reprojects.
pub(crate) fn activate_pane(state: &mut AppState, id: u32) {
    let pane = dalil_core::PaneId(id);
    if state.active_pane_id() == Some(pane) {
        return;
    }
    {
        let Some(tab) = state.workspace.active_tab_mut() else {
            return;
        };
        tab.active_pane = pane;
    }
    state.cancel_results();
    for (id, files) in &mut state.files {
        files.set_focused(*id == pane);
    }
    state.mark_session_dirty();
    state.sync_shell();
}

#[cfg(test)]
mod compact_menu_tests {
    use super::*;

    fn item(key: &str) -> MenuItemView {
        MenuItemView::new(key, key.to_owned())
    }

    #[test]
    fn context_menu_top_level_stays_short() {
        let flat: Vec<MenuItemView> = [
            "open",
            "open-tab",
            "open-with",
            "copy",
            "cut",
            "paste",
            "copy-path",
            "drawer-add",
            "duplicate",
            "create-symlink",
            "rename",
            "share",
            "trash",
            "throw-trash",
            "delete",
            "find-duplicates",
            "sidebar-sections",
            "change-icon",
            "terminal",
            "properties",
            "select-all",
            "deselect-all",
            "hidden",
            "refresh",
            "clear-clipboard",
            "toggle-star",
            "add-text-tags",
            "disk-analyzer",
            "folder-color",
            "folder-icon",
            "preview",
            "compress-zip",
            "compress-targz",
            "palette",
        ]
        .iter()
        .map(|key| item(key))
        .collect();
        let compact = compact_context_items(flat);
        let visible: Vec<&str> = compact
            .iter()
            .filter(|item| !item.separator)
            .map(|item| item.key.as_str())
            .collect();
        assert!(
            visible.len() <= 16,
            "top level must stay short, got {visible:?}"
        );
        for basic in [
            "open",
            "cut",
            "copy",
            "paste",
            "rename",
            "trash",
            "properties",
        ] {
            assert!(visible.contains(&basic), "{basic} stays visible");
        }
        // Nothing is lost: every secondary command is one submenu away.
        let nested: Vec<&str> = compact
            .iter()
            .flat_map(|item| item.children.iter().map(|child| child.key.as_str()))
            .collect();
        for secondary in [
            "folder-color",
            "folder-icon",
            "compress-zip",
            "delete",
            "select-all",
            "disk-analyzer",
            "copy-path",
        ] {
            assert!(nested.contains(&secondary), "{secondary} in a submenu");
        }
    }

    #[test]
    fn nested_submenu_back_steps_one_level() {
        let menu = MenuView {
            title: None,
            open_submenu: Some("folder-color".into()),
            items: vec![MenuItemView::new("menu-organize", "Organize").submenu(vec![
                    MenuItemView::new("folder-color", "Folder color")
                        .submenu(vec![item("folder-color-yaru-gray")]),
                ])],
        };
        let shown = menu.displayed_items();
        assert_eq!(shown[0].key, "__submenu-back");
        assert_eq!(shown[0].arg.as_deref(), Some("menu-organize"));
        assert_eq!(shown[1].key, "folder-color-yaru-gray");
    }
}
