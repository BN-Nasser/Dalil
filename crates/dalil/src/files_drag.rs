//! In-app file drags and spring-loaded folder cascades.
//!
//! Dragging a file or folder row starts a Rune payload drag carrying a [`FileDrag`].
//! Hovering a folder row for [`SPRING_DELAY`] opens an anchored panel listing that
//! folder; hovering a subfolder inside a panel cascades another panel from that row.
//! Dropping on a folder row, on a cascade panel background, or on a sidebar favorite
//! runs the move/copy through the core worker (`AppState::run_op`).
//!
//! The UI thread never touches the filesystem here: cascade listings run on
//! `rune::task::spawn_reply` workers and their replies are drained from `poll`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dalil_core::ToastLevel;
use dalil_core::{Destination, EntryId, FileEntry, FsOpRequest, MetaState, OpKind};
use rune::Tx;

use crate::i18n::{self, t};
use crate::state::AppState;
use crate::views::files::FilesHost;

/// Time the pointer must stay on a folder row before its cascade panel opens.
pub const SPRING_DELAY: Duration = Duration::from_millis(450);

/// Maximum number of nested cascade panels.
pub const MAX_DEPTH: usize = 8;
/// Panel width in logical points.
pub const PANEL_WIDTH: f32 = 260.0;
/// Panel body maximum height in logical points.
pub const PANEL_HEIGHT: f32 = 360.0;
/// Entries read per cascade directory (the rest are ignored).
pub const LIST_LIMIT: usize = 400;

/// What a row drag carries: all moved/copied paths and the entry under the pointer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDrag {
    /// Paths being moved or copied, in listing order.
    pub sources: Vec<PathBuf>,
    /// The row the drag started from.
    pub lead: PathBuf,
    /// The sources come out of the drawer, from any number of folders.
    pub from_drawer: bool,
}

impl FileDrag {
    /// Text for the drag preview pill: the file name for one item, a count otherwise.
    pub fn label(&self) -> String {
        if self.sources.len() <= 1 {
            self.lead
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| self.lead.display().to_string())
        } else {
            i18n::plural("drag.items", self.sources.len() as u64)
        }
    }
}

/// Entries shown by one cascade panel.
#[derive(Debug)]
pub enum CascadeEntries {
    /// Listed off-thread still.
    Loading,
    /// Sorted, metadata-filled entries (folders first).
    Ready(Vec<FileEntry>),
    /// The directory could not be read.
    Error(String),
}

/// One open cascade panel.
pub struct CascadeLevel {
    /// Directory listed by the panel and used as its drop target.
    pub dir: PathBuf,
    /// Key of the row that opened this panel (used for anchoring).
    pub anchor: String,
    /// Stable key of the panel itself.
    pub key: String,
    /// Listed entries or state.
    pub entries: CascadeEntries,
    /// Worker reply while the directory is being listed.
    pub job: Option<rune::task::Reply<Result<Vec<FileEntry>, String>>>,
    /// Opens to the left of its anchor instead of the right. Decided by the
    /// first panel (screen fraction) and inherited by every nested panel.
    pub left: bool,
    /// Index of the parent-panel row this panel hangs from (drives its Y when
    /// the chain is placed absolutely); `None` for the first panel.
    pub anchor_index: Option<usize>,
}

/// A folder hover waiting for the spring deadline.
#[derive(Debug)]
pub struct PendingSpring {
    /// Folder that will open.
    pub dir: PathBuf,
    /// Row key the new panel anchors to.
    pub anchor: String,
    /// Cascade depth the new panel will occupy (0 = from the file view).
    pub level: usize,
    /// When the hover has lasted long enough.
    pub deadline: Instant,
}

/// Insertion preview inside a cascade panel's listing: the dragged items would
/// land at `index`, so that many rows sit above the gap and the rest below it.
/// The panel grows by one row and the entries under the gap shift down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertPreview {
    /// Cascade level whose listing shows the gap.
    pub level: usize,
    /// Entry index the gap sits before (`len` = after the last entry).
    pub index: usize,
    /// Dragged items label shown inside the gap.
    pub label: String,
}

/// Anchor-center fraction past which a cascade opens left instead of right.
pub const LEFT_FRACTION: f32 = 0.75;

/// Whether a cascade whose first anchor is centered at window-relative
/// `anchor_center` opens to the left: the first panel decides by screen
/// fraction (toward the inline end across the first three quarters of the
/// window, back toward the inline start only from the last quarter on);
/// nested panels keep that direction. In RTL the inline end is the left,
/// so the whole rule mirrors.
pub fn opens_left(anchor_center: f32, window_w: f32, rtl: bool) -> bool {
    if window_w <= 0.0 {
        return rtl;
    }
    if rtl {
        anchor_center >= (1.0 - LEFT_FRACTION) * window_w
    } else {
        anchor_center > LEFT_FRACTION * window_w
    }
}

/// What a registered drop rectangle does when a manual drag is released on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropAction {
    /// Move/copy into a folder. `spring` opens its cascade panel on hover.
    Folder {
        path: PathBuf,
        anchor: String,
        parent_level: Option<usize>,
        spring: bool,
    },
    /// Drop on a file: create a new folder beside it and move the dragged
    /// items and that file into it together.
    Group { path: PathBuf, anchor: String },
    /// Pin dragged folders into a sidebar section (raw section id).
    PinSection { raw: String, section_id: String },
    /// Add dragged folders to the BOOKMARKS section (GTK bookmarks file,
    /// shared with Nautilus) — not Favorites.
    BookmarkSection { section_id: String },
    /// Put dragged items into the drawer.
    Drawer,
}

/// A laid-out drop target rectangle in window points, registered by the
/// element that draws it. Rune's payload drag is cancelled a frame after it
/// starts on Wayland (verified with a minimal Rune app under Weston and by
/// Mohamed on GNOME), so Dalil runs file drags itself from `on_drag`
/// pointer events and hit-tests these rectangles instead.
#[derive(Clone, Debug)]
pub struct DropRect {
    pub key: String,
    pub rect: [f32; 4],
    pub action: DropAction,
    /// Higher wins when rectangles overlap (cascade panels above rows,
    /// folder rows above pane backgrounds).
    pub priority: i32,
    /// Registration order; the newest rectangle wins ties, so a row that
    /// shifted into a moved folder's old spot beats the stale rectangle.
    pub seq: u64,
}

/// A file drag run by Dalil itself from pointer events.
#[derive(Clone, Debug)]
pub struct ManualDrag {
    pub payload: FileDrag,
    pub start: (f32, f32),
    pub point: (f32, f32),
    /// Past the movement threshold: preview/highlight are live.
    pub active: bool,
    /// Key of the drop rectangle currently hovered, if any.
    pub hover_key: Option<String>,
}

/// Drag-and-drop UI state (active cascade, pending spring, hovered drop target).
#[derive(Default)]
pub struct DragCascade {
    /// The manual (pointer-event) drag in progress, if any.
    pub manual: Option<ManualDrag>,
    /// Laid-out drop target rectangles, by registration key. Kept across
    /// drags like `anchor_rects`; stale entries are overwritten on layout.
    pub drop_rects: std::collections::HashMap<String, DropRect>,
    pub drop_seq: u64,
    /// Folder hover waiting to open a panel.
    pub pending: Option<PendingSpring>,
    /// Open panels, outermost first.
    pub levels: Vec<CascadeLevel>,
    /// Current drop target (folder row, panel directory or sidebar favorite).
    pub target: Option<PathBuf>,
    /// Source paths currently being dragged (lifted out of their grid slots).
    pub dragging: std::collections::HashSet<PathBuf>,
    /// Insertion gap shown in a cascade listing while the drag hovers it.
    pub insert: Option<InsertPreview>,
    /// Latest window width in points (kept across drags).
    pub window_w: f32,
    /// Latest laid-out rects of folder anchor elements, by anchor key. Kept
    /// across drags: an element reports its rect only when it first lays out
    /// or moves, so a dropped entry would not come back.
    pub anchor_rects: std::collections::HashMap<String, [f32; 4]>,
}

impl DragCascade {
    /// Whether any drag UI state is live.
    pub fn is_active(&self) -> bool {
        self.pending.is_some()
            || !self.levels.is_empty()
            || self.target.is_some()
            || !self.dragging.is_empty()
            || self.insert.is_some()
    }

    /// Drops every panel, timer and hover highlight.
    pub fn clear(&mut self) {
        self.drop_rects
            .retain(|key, _| !key.starts_with("drop/cascade/"));
        self.manual = None;
        self.pending = None;
        self.levels.clear();
        self.target = None;
        self.dragging.clear();
        self.insert = None;
    }
}

/// Panel-local Y where the listing rows start (top padding; panels have no
/// header row, the listing is the whole panel).
pub const BODY_TOP: f32 = 4.0;
/// Cascade listing row height.
pub const ROW_H: f32 = 26.0;
/// Vertical gap between listing rows.
pub const ROW_GAP: f32 = 1.0;

/// Insertion index for a pointer at panel-local `y` over a listing of `len`
/// entries, given the currently shown gap `current` (its row occupies a slot,
/// shifting the entries below it down by one row) and a minimum index the
/// caller allows (the first file position, so folder rows never shift).
pub fn insert_index(y: f32, len: usize, current: Option<usize>, min_index: usize) -> usize {
    let slot = ROW_H + ROW_GAP;
    let display = current.map_or(len, |_| len + 1);
    let boundary = (((y - BODY_TOP) / slot).round() as i32).clamp(0, display as i32) as usize;
    let index = match current {
        Some(gap) if boundary > gap => boundary - 1,
        _ => boundary,
    }
    .min(len);
    index.max(min_index.min(len))
}

/// Whether dropping `sources` into `target` is meaningful.
///
/// Rejects empty payloads, a source dropped onto itself or into one of its own
/// descendants, and a source already directly inside `target`.
pub fn can_drop_into(target: &Path, sources: &[PathBuf]) -> bool {
    !sources.is_empty()
        && !sources.iter().any(|source| {
            source == target || target.starts_with(source) || source.parent() == Some(target)
        })
}

/// Whether an in-app payload can be dropped on a target directory.
pub fn accepts_payload(payload: &rune::DragPayload, target: &Path) -> bool {
    payload.downcast_ref::<FileDrag>().is_some_and(|drag| {
        if drag.from_drawer {
            crate::drawer::can_drop_into(target, &drag.sources)
        } else {
            can_drop_into(target, &drag.sources)
        }
    })
}

/// Mirrors the current drop target and dragged source paths into every mounted file view.
pub fn sync_hover(state: &mut AppState) {
    let target = state.drag.target.clone();
    let dragging = state.drag.dragging.clone();
    for files in state.files.values_mut() {
        let drag = &mut files.files_mut().drag;
        drag.hovered = target.clone();
        drag.dragging = dragging.clone();
    }
}

/// Records the dragged sources when an in-app drag begins.
///
/// The sources stay mounted in their listing (dimmed via `drag.dragging`):
/// omitting them unmounts the drag source element, and Rune then cancels
/// the drag session on the next frame — on Wayland that killed every file
/// drag before any drop target was hovered.
pub fn start_drag(state: &mut AppState, payload: &FileDrag, _tx: &mut Tx) {
    state.folder_highlights.clear_hover();
    state.drag.dragging = payload.sources.iter().cloned().collect();
    sync_hover(state);
}

/// Restores any dragged source paths that were temporarily omitted during a drag.
fn restore_dragged_paths(state: &mut AppState) {
    if state.drag.dragging.is_empty() {
        return;
    }
    let paths: Vec<PathBuf> = state.drag.dragging.iter().cloned().collect();
    for files in state.files.values_mut() {
        files.restore_paths(&paths);
    }
}

/// Updates the drag state from a payload hover event over a drop target.
///
/// `parent_level` is `None` for targets outside the cascade (a row of the file view
/// or a sidebar favorite) and `Some(level)` for rows/background of panel `level`.
/// `spring` is true for folder rows that open a child panel after the delay.
pub fn hover(
    state: &mut AppState,
    target: &Path,
    anchor: &str,
    parent_level: Option<usize>,
    spring: bool,
    over: bool,
    tx: &mut Tx,
) {
    if !over {
        if state
            .drag
            .pending
            .as_ref()
            .is_some_and(|pending| pending.anchor == anchor && pending.dir == target)
        {
            state.drag.pending = None;
        }
        if state.drag.target.as_deref() == Some(target) {
            state.drag.target = None;
            sync_hover(state);
        }
        // Leaving a panel (or a folder row inside it) hides its insertion gap.
        if parent_level.is_some_and(|level| {
            state
                .drag
                .insert
                .as_ref()
                .is_some_and(|insert| insert.level == level)
        }) {
            state.drag.insert = None;
        }
        return;
    }

    if spring {
        // Targeting a folder row replaces the parent listing's insertion gap:
        // the child panel that opens carries its own listing.
        if parent_level.is_some_and(|parent| {
            state
                .drag
                .insert
                .as_ref()
                .is_some_and(|insert| insert.level == parent)
        }) {
            state.drag.insert = None;
        }
        let level = parent_level.map_or(0, |parent| parent + 1);
        if level >= MAX_DEPTH {
            state.drag.pending = None;
            if state.drag.target.as_deref() != Some(target) {
                state.drag.target = Some(target.to_path_buf());
                sync_hover(state);
            }
            return;
        }
        if state.drag.target.as_deref() != Some(target) {
            state.drag.target = Some(target.to_path_buf());
            sync_hover(state);
        }
        let already_open = state
            .drag
            .levels
            .get(level)
            .is_some_and(|open| open.dir == target);
        if already_open {
            state.drag.pending = None;
            return;
        }
        let same_pending = state.drag.pending.as_ref().is_some_and(|pending| {
            pending.dir == target && pending.anchor == anchor && pending.level == level
        });
        if !same_pending {
            state.drag.pending = Some(PendingSpring {
                dir: target.to_path_buf(),
                anchor: anchor.to_owned(),
                level,
                deadline: Instant::now() + SPRING_DELAY,
            });
            tx.wake_after(SPRING_DELAY);
        }
        return;
    }

    // A panel background (or a sidebar favorite) accepts the drop. A cascade panel
    // keeps its open descendants: crossing the narrow gap between a row and its child
    // panel must not tear the child down. A target outside the cascade closes them all.
    if parent_level.is_none() && !state.drag.levels.is_empty() {
        state.drag.levels.clear();
    }
    state.drag.pending = None;
    if state.drag.target.as_deref() != Some(target) {
        state.drag.target = Some(target.to_path_buf());
        sync_hover(state);
    }
}

/// Updates the insertion gap of panel `level` from a panel-local pointer Y.
/// Only a ready listing shows a gap; anything else (loading, error, empty)
/// clears it. `label` is the dragged items' preview text.
pub fn hover_insert(state: &mut AppState, level: usize, y: f32, label: &str) {
    let (len, first_file) = match state.drag.levels.get(level).map(|c| &c.entries) {
        Some(CascadeEntries::Ready(entries)) if !entries.is_empty() => (
            entries.len(),
            entries.iter().filter(|entry| entry.kind.is_dir()).count(),
        ),
        _ => {
            if state
                .drag
                .insert
                .as_ref()
                .is_some_and(|insert| insert.level == level)
            {
                state.drag.insert = None;
            }
            return;
        }
    };
    let current = state
        .drag
        .insert
        .as_ref()
        .filter(|insert| insert.level == level)
        .map(|insert| insert.index);
    // Like the reference video: folders never move. The gap can only open
    // at or after the first file, so folder rows stay put and only files
    // below the gap shift down. A folders-only listing therefore only
    // ever offers the very bottom position.
    let index = insert_index(y, len, current, first_file);
    state.drag.insert = Some(InsertPreview {
        level,
        index,
        label: label.to_owned(),
    });
}

/// Applies a drop on `target`. Defaults to moving; Ctrl copies.
pub fn drop_on_target(state: &mut AppState, payload: &FileDrag, target: &Path, copy: bool) {
    if payload.from_drawer {
        state.drag.clear();
        sync_hover(state);
        let kind = if copy { OpKind::Copy } else { OpKind::Move };
        crate::drawer::transfer(state, target, kind);
        return;
    }
    let invalid = payload.sources.is_empty()
        || payload
            .sources
            .iter()
            .any(|source| source == target || target.starts_with(source))
        || payload
            .sources
            .iter()
            .any(|source| source.parent() == Some(target))
        || !can_drop_into(target, &payload.sources);
    if copy || invalid {
        restore_dragged_paths(state);
    }
    state.drag.clear();
    sync_hover(state);

    if payload.sources.is_empty() {
        return;
    }
    if payload
        .sources
        .iter()
        .any(|source| source == target || target.starts_with(source))
    {
        state.push_toast(ToastLevel::Warning, t("ops.error.inside_itself"));
        return;
    }
    if payload
        .sources
        .iter()
        .any(|source| source.parent() == Some(target))
    {
        state.push_toast(ToastLevel::Info, t("ops.already_here"));
        return;
    }
    if !can_drop_into(target, &payload.sources) {
        state.push_toast(ToastLevel::Warning, t("ops.error.inside_itself"));
        return;
    }
    let request = FsOpRequest {
        sources: payload.sources.clone(),
        destination: Destination::IntoDir(target.to_path_buf()),
        kind: if copy { OpKind::Copy } else { OpKind::Move },
        options: Default::default(),
    };
    let _ = state.run_op(request);
}

/// Whether dropping `sources` on the file `target` can group them: the
/// target is an existing file and no source is the target itself or an
/// ancestor of it.
pub fn can_group(target: &Path, sources: &[PathBuf]) -> bool {
    !sources.is_empty()
        && target.is_file()
        && !sources
            .iter()
            .any(|source| source == target || target.starts_with(source))
}

/// First free "New Folder" name inside `parent` (localized base name).
fn group_folder_path(parent: &Path) -> PathBuf {
    let base = t("ops.new_folder");
    let mut candidate = parent.join(&base);
    let mut n = 2;
    while candidate.exists() {
        candidate = parent.join(format!("{base} {n}"));
        n += 1;
    }
    candidate
}

/// Drop on a file: create a new folder beside it and move the dragged
/// items and that file into it together. The create runs quietly and the
/// move reports once, so no failure toast appears for a normal grouping.
pub fn group_on_file(state: &mut AppState, payload: &FileDrag, target: &Path) {
    state.drag.clear();
    sync_hover(state);
    if !can_group(target, &payload.sources) {
        restore_dragged_paths(state);
        return;
    }
    let Some(parent) = target.parent().map(Path::to_path_buf) else {
        restore_dragged_paths(state);
        return;
    };
    let folder = group_folder_path(&parent);
    let create = FsOpRequest {
        sources: vec![folder.clone()],
        destination: Destination::Replace(folder.clone()),
        kind: OpKind::CreateDir,
        options: Default::default(),
    };
    if state.run_quiet_op(create).is_none() {
        restore_dragged_paths(state);
        return;
    }
    // Operations run one at a time in order, so the folder exists before
    // the move plans its destination.
    let mut sources = payload.sources.clone();
    if !sources.iter().any(|source| source == target) {
        sources.push(target.to_path_buf());
    }
    let request = FsOpRequest {
        sources,
        destination: Destination::IntoDir(folder),
        kind: OpKind::Move,
        options: Default::default(),
    };
    let _ = state.run_op(request);
}

/// Ends a drag session, discarding any cascade panels and highlights.
pub fn end_drag(state: &mut AppState) {
    // Cascade panels close with the drag; their rectangles must not
    // shadow the next drag's targets.
    state
        .drag
        .drop_rects
        .retain(|key, _| !key.starts_with("drop/cascade/"));
    // A drag that only hovered a sidebar section (no cascade state) must
    // still drop its highlight when the session ends.
    state.shell.sidebar.drop_hover_section = None;
    state.shell.sidebar.pinned_drag_preview = None;
    state.shell.sidebar.section_order_preview = None;
    if state.drag.is_active() {
        restore_dragged_paths(state);
        state.drag.clear();
        sync_hover(state);
    }
}

/// Movement (points) before a press becomes a manual drag.
pub const MANUAL_THRESHOLD: f32 = 6.0;

/// Registers/updates a drop target rectangle from an element's layout.
pub fn note_drop_rect(
    state: &mut AppState,
    key: String,
    rect: [f32; 4],
    action: DropAction,
    priority: i32,
) {
    state.drag.drop_seq += 1;
    let seq = state.drag.drop_seq;
    state.drag.drop_rects.insert(
        key.clone(),
        DropRect {
            key,
            rect,
            action,
            priority,
            seq,
        },
    );
}

/// Drops folder drop rectangles from other views after a view switch:
/// the old rows/tiles are gone, and their stale rectangles would otherwise
/// shadow the new view's targets. Rectangles of the new view (and
/// sidebar/drawer ones, which do not re-layout) stay.
pub fn clear_folder_rects_except(state: &mut AppState, keep_anchor_prefix: &str) {
    state.drag.drop_rects.retain(|_, d| match &d.action {
        // Spring rows/tiles are view-specific; backgrounds persist.
        DropAction::Folder {
            anchor,
            spring: true,
            ..
        } => anchor.starts_with(keep_anchor_prefix),
        DropAction::Group { anchor, .. } => anchor.starts_with(keep_anchor_prefix),
        _ => true,
    });
}

/// Whether `payload` may be dropped through `action`.
fn action_accepts(state: &AppState, payload: &FileDrag, action: &DropAction) -> bool {
    match action {
        DropAction::Folder { path, .. } => {
            if payload.from_drawer {
                crate::drawer::can_drop_into(path, &payload.sources)
            } else {
                can_drop_into(path, &payload.sources)
            }
        }
        DropAction::Group { path, .. } => can_group(path, &payload.sources),
        DropAction::PinSection { .. } | DropAction::BookmarkSection { .. } => {
            payload.sources.iter().any(|p| {
                state
                    .entry_kind(p)
                    .map_or_else(|| p.is_dir(), |k| k.is_dir())
            })
        }
        DropAction::Drawer => {
            !payload.from_drawer && crate::drawer::accepts_sources(&payload.sources)
        }
    }
}

/// The best drop rectangle under `point` for `payload`, if any.
fn hit_drop_rect(state: &AppState, payload: &FileDrag, point: (f32, f32)) -> Option<DropRect> {
    state
        .drag
        .drop_rects
        .values()
        .filter(|d| {
            point.0 >= d.rect[0]
                && point.0 <= d.rect[0] + d.rect[2]
                && point.1 >= d.rect[1]
                && point.1 <= d.rect[1] + d.rect[3]
                && action_accepts(state, payload, &d.action)
        })
        .max_by(|a, b| {
            // A dragged folder over the sidebar pins into the section
            // rather than moving into a pinned folder row inside it.
            let score = |d: &DropRect| {
                d.priority
                    + if matches!(
                        d.action,
                        DropAction::PinSection { .. } | DropAction::BookmarkSection { .. }
                    ) && payload.sources.iter().any(|p| {
                        state
                            .entry_kind(p)
                            .map_or_else(|| p.is_dir(), |k| k.is_dir())
                    }) {
                        100
                    } else {
                        0
                    }
            };
            score(a)
                .cmp(&score(b))
                .then_with(|| {
                    (b.rect[2] * b.rect[3])
                        .partial_cmp(&(a.rect[2] * a.rect[3]))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.seq.cmp(&b.seq))
        })
        .cloned()
}

/// Pointer pressed on a drag source: remember the payload; the drag itself
/// starts once the pointer moves past [`MANUAL_THRESHOLD`], so plain clicks
/// and double-clicks keep working.
/// `DALIL_DRAG_DEBUG=1`: one stderr line per manual-drag phase, for
/// diagnosing compositor-specific drag failures on a user's machine.
pub fn drag_debug() -> bool {
    std::env::var_os("DALIL_DRAG_DEBUG").is_some()
}

pub fn manual_down(state: &mut AppState, payload: Option<FileDrag>, point: (f32, f32)) {
    if drag_debug() {
        eprintln!(
            "dalil-drag down point={point:?} payload={:?}",
            payload.as_ref().map(|p| &p.sources)
        );
    }
    state.drag.manual = payload.map(|payload| ManualDrag {
        payload,
        start: point,
        point,
        active: false,
        hover_key: None,
    });
}

/// Pointer moved during a manual drag: activate past the threshold, move the
/// preview, and update the hovered drop target (folder highlight, spring
/// cascade, sidebar section highlight, drawer highlight).
pub fn manual_move(state: &mut AppState, point: (f32, f32), tx: &mut Tx) {
    let Some(manual) = &mut state.drag.manual else {
        return;
    };
    manual.point = point;
    if !manual.active {
        let dx = point.0 - manual.start.0;
        let dy = point.1 - manual.start.1;
        if dx * dx + dy * dy < MANUAL_THRESHOLD * MANUAL_THRESHOLD {
            return;
        }
        manual.active = true;
        if drag_debug() {
            eprintln!("dalil-drag active point={point:?}");
        }
        let payload = manual.payload.clone();
        start_drag(state, &payload, tx);
        // The drawer slides in and source tiles dim with transitions.
        tx.animated();
    }
    let payload = state.drag.manual.as_ref().expect("checked").payload.clone();
    let hit = hit_drop_rect(state, &payload, point);
    let hit_key = hit.as_ref().map(|d| d.key.clone());
    let prev_key = state
        .drag
        .manual
        .as_ref()
        .expect("checked")
        .hover_key
        .clone();
    if hit_key != prev_key {
        // Leaving the previous target.
        if let Some(prev) = prev_key
            .as_ref()
            .and_then(|k| state.drag.drop_rects.get(k).cloned())
        {
            match &prev.action {
                DropAction::Folder {
                    path,
                    anchor,
                    parent_level,
                    spring,
                } => {
                    hover(state, path, anchor, *parent_level, *spring, false, tx);
                }
                DropAction::Group { path, .. } => {
                    if state.drag.target.as_deref() == Some(path.as_path()) {
                        state.drag.target = None;
                        sync_hover(state);
                    }
                }
                DropAction::PinSection { .. } | DropAction::BookmarkSection { .. } => {
                    state.shell.sidebar.drop_hover_section = None;
                }
                DropAction::Drawer => {
                    crate::drawer::set_drop_hover(state, false);
                }
            }
        }
        if let Some(hit) = &hit {
            match &hit.action {
                DropAction::Folder {
                    path,
                    anchor,
                    parent_level,
                    spring,
                } => {
                    hover(state, path, anchor, *parent_level, *spring, true, tx);
                }
                DropAction::Group { path, .. } => {
                    state.drag.target = Some(path.clone());
                    sync_hover(state);
                }
                DropAction::PinSection { section_id, .. }
                | DropAction::BookmarkSection { section_id } => {
                    state.shell.sidebar.drop_hover_section = Some(section_id.clone());
                }
                DropAction::Drawer => {
                    crate::drawer::set_drop_hover(state, true);
                }
            }
        }
        if let Some(manual) = &mut state.drag.manual {
            manual.hover_key = hit_key;
        }
    }
    // Cascade insertion gap follows the pointer inside a panel.
    if let Some(hit) = &hit
        && let DropAction::Folder {
            parent_level: Some(level),
            spring: false,
            ..
        } = &hit.action
    {
        let label = payload.label();
        hover_insert(state, *level, point.1 - hit.rect[1], &label);
    }
}

/// Pointer released: drop on the hovered target, or cancel cleanly.
pub fn manual_up(
    state: &mut AppState,
    point: (f32, f32),
    copy: bool,
    cancelled: bool,
    tx: &mut Tx,
) {
    let Some(manual) = state.drag.manual.take() else {
        if drag_debug() {
            eprintln!("dalil-drag up point={point:?} cancelled={cancelled} no-manual");
        }
        return;
    };
    if drag_debug() {
        eprintln!(
            "dalil-drag up point={point:?} cancelled={cancelled} active={} hover={:?}",
            manual.active, manual.hover_key
        );
    }
    if !manual.active {
        return;
    }
    if cancelled {
        end_drag(state);
        return;
    }
    let hit = hit_drop_rect(state, &manual.payload, point);
    if drag_debug() {
        eprintln!(
            "dalil-drag hit={:?}",
            hit.as_ref().map(|d| (&d.key, d.rect))
        );
    }
    match hit.map(|d| d.action) {
        Some(DropAction::Folder { path, .. }) => {
            drop_on_target(state, &manual.payload, &path, copy);
        }
        Some(DropAction::Group { path, .. }) => {
            group_on_file(state, &manual.payload, &path);
        }
        Some(DropAction::PinSection { raw, .. }) => {
            let folders: Vec<PathBuf> = manual
                .payload
                .sources
                .iter()
                .filter(|p| {
                    state
                        .entry_kind(p)
                        .map_or_else(|| p.is_dir(), |k| k.is_dir())
                })
                .cloned()
                .collect();
            crate::views::shell::sidebar_sections::add_folders(state, &raw, &folders);
            end_drag(state);
        }
        Some(DropAction::BookmarkSection { .. }) => {
            let folders: Vec<PathBuf> = manual
                .payload
                .sources
                .iter()
                .filter(|p| {
                    state
                        .entry_kind(p)
                        .map_or_else(|| p.is_dir(), |k| k.is_dir())
                })
                .cloned()
                .collect();
            crate::views::shell::dalil_medium::add_gtk_bookmark_folders(state, &folders);
            end_drag(state);
        }
        Some(DropAction::Drawer) => {
            crate::drawer::drop_here(state, &manual.payload, tx);
        }
        None => {
            end_drag(state);
        }
    }
}

/// Attaches a manual drag source to an `AppState` element (drawer handle,
/// inactive-pane rows): press captures the payload, movement past the
/// threshold starts the drag, release drops on the hovered rectangle.
pub fn manual_source(
    el: rune::El,
    payload: impl Fn(&AppState) -> Option<FileDrag> + 'static,
) -> rune::El {
    el.on_drag(move |s: &mut AppState, d, tx| {
        let point = (d.window[0], d.window[1]);
        match d.phase {
            rune::Phase::Down => manual_down(s, payload(s), point),
            rune::Phase::Move => manual_move(s, point, tx),
            rune::Phase::Up => {
                let mods = tx.mods();
                manual_up(s, point, mods.ctrl || mods.cmd, d.cancelled(), tx);
            }
        }
    })
}

/// Registers a manual-drag drop rectangle on an `AppState` element.
pub fn manual_target(el: rune::El, key: String, action: DropAction, priority: i32) -> rune::El {
    el.on_layout(move |s: &mut AppState, rect: [f32; 4]| {
        if let DropAction::Folder {
            anchor,
            spring: true,
            ..
        } = &action
        {
            s.drag.anchor_rects.insert(anchor.clone(), rect);
        }
        note_drop_rect(s, key.clone(), rect, action.clone(), priority);
    })
}

/// Cancels a manual drag without dropping (Escape / capture loss).
pub fn manual_cancel(state: &mut AppState) {
    if state.drag.manual.take().is_some_and(|m| m.active) {
        end_drag(state);
    }
}

/// Advances spring timers and drains cascade listing replies. Called from `poll`.
///
/// Panels and listings are born in these poll commits, which no input caused:
/// Rune would mount them instantly despite their entrance transitions, so the
/// commits that open a panel or land a listing are marked animated — and only
/// those, since animated poll commits elsewhere disturb payload-drop delivery.
pub fn poll(state: &mut AppState, tx: &mut Tx) -> bool {
    let mut changed = false;
    let mut animated = false;

    // No orphan cleanup here: `tx.active_app_drag()` is pointer-scoped and
    // reads `None` from a poll transaction even mid-drag, so treating that
    // as "drag ended" cleared the session ~50 ms after every drag start and
    // cancelled the Rune payload drag before any target was hovered (the
    // Wayland failure Mohamed reported). The session ends through
    // `end_drag`/`drop_on_target` callbacks instead.

    if let Some(pending) = &state.drag.pending {
        let now = Instant::now();
        if now >= pending.deadline {
            let pending = state.drag.pending.take().expect("checked pending");
            animated |= open_level(state, pending, tx);
        } else {
            tx.wake_after(pending.deadline.saturating_duration_since(now));
        }
    }

    for index in 0..state.drag.levels.len() {
        let result = state.drag.levels[index]
            .job
            .as_mut()
            .and_then(rune::task::Reply::take);
        let Some(result) = result else {
            continue;
        };
        state.drag.levels[index].job = None;
        state.drag.levels[index].entries = match result {
            Ok(Ok(entries)) => CascadeEntries::Ready(entries),
            Ok(Err(error)) => CascadeEntries::Error(error),
            Err(error) => CascadeEntries::Error(error.to_string()),
        };
        changed = true;
        animated = true;
    }

    if animated {
        // No `tx.animated()` here: an animated poll commit mid-drag cancels
        // the Rune payload drag on Wayland (spring panel opening killed the
        // drag before the drop). Panels mount instantly instead.
        changed = true;
    }
    changed
}

/// Opens a cascade panel for `pending`, replacing anything at or below its level.
fn open_level(state: &mut AppState, pending: PendingSpring, tx: &mut Tx) -> bool {
    let _ = tx;
    // Direction: the first panel picks by where its anchor sits on screen;
    // nested panels inherit it, so a cascade never folds back on itself
    // unless `anchored_fit` finds no room on the chosen side at all.
    let inherited = if pending.level > 0 {
        state
            .drag
            .levels
            .get(pending.level - 1)
            .map(|parent| parent.left)
    } else {
        None
    };
    // Details/List first panels drop below the row; their nested panels
    // continue toward the inline end (right in LTR, left in RTL).
    let down_first = pending.level == 0
        && (pending.anchor.starts_with("details/anchor/")
            || pending.anchor.starts_with("list/anchor/"));
    let rtl = crate::i18n::current().is_rtl();
    let left = if down_first {
        rtl
    } else {
        inherited.unwrap_or_else(|| {
            let anchor_center = state
                .drag
                .anchor_rects
                .get(&pending.anchor)
                .map(|rect| rect[0] + rect[2] * 0.5)
                .unwrap_or(0.0);
            opens_left(anchor_center, state.drag.window_w, rtl)
        })
    };
    // Row index inside the parent panel (for absolute Y placement). The
    // anchor key is `cascade/{parent}/row/{path}` for nested rows.
    let anchor_index = if pending.level > 0 {
        let prefix = format!("cascade/{}/row/", pending.level - 1);
        let path = pending.anchor.strip_prefix(&prefix).map(Path::new);
        let parent = state.drag.levels.get(pending.level - 1);
        match (path, parent.map(|p| &p.entries)) {
            (Some(path), Some(CascadeEntries::Ready(entries))) => {
                entries.iter().position(|entry| entry.path == path)
            }
            _ => None,
        }
    } else {
        None
    };
    state.drag.levels.truncate(pending.level);
    let show_hidden = state.show_hidden;
    let dir = pending.dir.clone();
    let worker_dir = dir.clone();
    let job = rune::task::spawn_reply("drag-cascade", state.wake.clone(), move || {
        list_cascade(&worker_dir, show_hidden)
    });
    let (entries, job) = match job {
        Ok(reply) => (CascadeEntries::Loading, Some(reply)),
        Err(error) => (CascadeEntries::Error(error.to_string()), None),
    };
    let key = format!("cascade/{}/panel", pending.level);
    state.drag.levels.push(CascadeLevel {
        dir: dir.clone(),
        anchor: pending.anchor,
        key,
        entries,
        job,
        left,
        anchor_index,
    });
    state.drag.target = Some(dir);
    sync_hover(state);
    true
}

/// Lists one cascade directory off the UI thread: folders first, natural name order.
pub fn list_cascade(dir: &Path, show_hidden: bool) -> Result<Vec<FileEntry>, String> {
    let read_dir = std::fs::read_dir(dir).map_err(|error| error.to_string())?;
    let mut entries: Vec<FileEntry> = Vec::new();
    for item in read_dir {
        if entries.len() >= LIST_LIMIT {
            break;
        }
        let item = match item {
            Ok(item) => item,
            Err(_) => continue,
        };
        let path = item.path();
        let name = item.file_name();
        let hidden = dalil_core::fs::is_hidden_name(&name);
        if hidden && !show_hidden {
            continue;
        }
        let kind = match item.file_type() {
            Ok(file_type) => dalil_core::fs::kind_of(file_type),
            Err(_) => continue,
        };
        let mut entry = FileEntry {
            id: entries.len() as EntryId,
            path,
            name,
            kind,
            hidden,
            size: None,
            modified: None,
            mime: None,
            icon: String::new(),
            meta: MetaState::Pending,
        };
        let update = dalil_core::fs::fill_entry(&entry);
        entry.size = update.size;
        entry.modified = update.modified;
        entry.mime = update.mime;
        entry.icon = update.icon.unwrap_or_default();
        entry.meta = update.meta;
        entries.push(entry);
    }
    entries.sort_by(|a, b| {
        b.kind
            .is_dir()
            .cmp(&a.kind.is_dir())
            .then_with(|| {
                dalil_core::fs::natural_cmp_ci(a.name.as_encoded_bytes(), b.name.as_encoded_bytes())
            })
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_self_descendant_and_same_parent() {
        let target = Path::new("/tmp/work/target");
        assert!(can_drop_into(target, &[PathBuf::from("/tmp/other.txt")]));
        assert!(can_drop_into(
            target,
            &[PathBuf::from("/tmp/work/other.txt")]
        ));
        assert!(!can_drop_into(target, &[PathBuf::from("/tmp/work/target")]));
        assert!(!can_drop_into(target, &[PathBuf::from("/tmp/work")]));
        assert!(!can_drop_into(
            target,
            &[PathBuf::from("/tmp/work/target/a.txt")]
        ));
        assert!(!can_drop_into(target, &[]));
        assert!(!can_drop_into(
            Path::new("/tmp/other/folder"),
            &[
                PathBuf::from("/tmp/one.txt"),
                PathBuf::from("/tmp/other/folder/inside.txt")
            ]
        ));
    }

    #[test]
    fn manual_hit_test_prefers_priority_then_newest_rectangle() {
        let mut state = AppState::default();
        let payload = FileDrag {
            sources: vec![PathBuf::from("/tmp/work/notes.txt")],
            lead: PathBuf::from("/tmp/work/notes.txt"),
            from_drawer: false,
        };
        let folder = |name: &str| DropAction::Folder {
            path: PathBuf::from(format!("/tmp/work/{name}")),
            anchor: format!("grid/anchor//tmp/work/{name}"),
            parent_level: None,
            spring: true,
        };
        // Stale wide row rectangle, then the current tile over it, then a
        // cascade panel above both.
        note_drop_rect(
            &mut state,
            "drop/stale".into(),
            [0.0, 0.0, 800.0, 40.0],
            folder("Alpha"),
            10,
        );
        note_drop_rect(
            &mut state,
            "drop/tile".into(),
            [100.0, 0.0, 90.0, 90.0],
            folder("Gamma"),
            10,
        );
        let hit = hit_drop_rect(&state, &payload, (120.0, 20.0)).expect("hit");
        assert!(
            matches!(hit.action, DropAction::Folder { ref path, .. } if path.ends_with("Gamma"))
        );
        note_drop_rect(
            &mut state,
            "drop/cascade/0/panel".into(),
            [100.0, 0.0, 260.0, 90.0],
            folder("Alpha"),
            30,
        );
        let hit = hit_drop_rect(&state, &payload, (120.0, 20.0)).expect("hit");
        assert!(
            matches!(hit.action, DropAction::Folder { ref path, .. } if path.ends_with("Alpha"))
        );
        // Ending a drag clears cascade rectangles so they cannot shadow
        // the next drag.
        end_drag(&mut state);
        let hit = hit_drop_rect(&state, &payload, (120.0, 20.0)).expect("hit");
        assert!(
            matches!(hit.action, DropAction::Folder { ref path, .. } if path.ends_with("Gamma"))
        );
        // A source already inside the target is not a drop.
        let inside = FileDrag {
            sources: vec![PathBuf::from("/tmp/work/Gamma/notes.txt")],
            lead: PathBuf::from("/tmp/work/Gamma/notes.txt"),
            from_drawer: false,
        };
        assert!(hit_drop_rect(&state, &inside, (120.0, 20.0)).is_none_or(|hit| {
            !matches!(hit.action, DropAction::Folder { ref path, .. } if path.ends_with("Gamma"))
        }));
    }

    #[test]
    fn first_panel_opens_left_only_past_seventyfive_percent() {
        assert!(!opens_left(0.0, 1180.0, false));
        assert!(
            !opens_left(0.5 * 1180.0, 1180.0, false),
            "the middle opens right"
        );
        assert!(!opens_left(0.74 * 1180.0, 1180.0, false));
        assert!(opens_left(0.76 * 1180.0, 1180.0, false));
        assert!(opens_left(1179.0, 1180.0, false));
        assert!(
            !opens_left(500.0, 0.0, false),
            "unknown width keeps the default"
        );
        // RTL mirrors: left is the inline end, right only from the left quarter.
        assert!(opens_left(1179.0, 1180.0, true));
        assert!(
            opens_left(0.5 * 1180.0, 1180.0, true),
            "the middle opens left"
        );
        assert!(opens_left(0.26 * 1180.0, 1180.0, true));
        assert!(!opens_left(0.24 * 1180.0, 1180.0, true));
        assert!(!opens_left(0.0, 1180.0, true));
        assert!(
            opens_left(500.0, 0.0, true),
            "unknown width keeps the RTL default"
        );
    }

    #[test]
    fn insert_index_tracks_the_pointer_and_the_open_gap() {
        // Two rows, no gap yet: the nearest row boundary wins.
        assert_eq!(insert_index(BODY_TOP - 5.0, 2, None, 0), 0);
        assert_eq!(insert_index(BODY_TOP + 13.0, 2, None, 0), 0);
        assert_eq!(insert_index(BODY_TOP + 14.0, 2, None, 0), 1);
        assert_eq!(insert_index(BODY_TOP + 40.0, 2, None, 0), 1);
        assert_eq!(insert_index(BODY_TOP + 41.0, 2, None, 0), 2);
        assert_eq!(insert_index(10_000.0, 2, None, 0), 2);
        // Gap open at 1: the second entry sits one slot lower, and pointing
        // at its top still means "insert before it" instead of after it.
        let slot = ROW_H + ROW_GAP;
        assert_eq!(insert_index(BODY_TOP + slot, 2, Some(1), 0), 1);
        assert_eq!(insert_index(BODY_TOP + 2.0 * slot, 2, Some(1), 0), 1);
        assert_eq!(insert_index(BODY_TOP + 2.0 * slot + 14.0, 2, Some(1), 0), 2);
        assert_eq!(insert_index(BODY_TOP, 2, Some(1), 0), 0);
        // Empty listing: only the end position exists.
        assert_eq!(insert_index(BODY_TOP + 100.0, 0, None, 0), 0);
        // A minimum at the first file (folders first) never opens the gap
        // among the folders, however the pointer enters the listing.
        assert_eq!(insert_index(BODY_TOP - 5.0, 2, None, 1), 1);
        assert_eq!(insert_index(BODY_TOP, 2, Some(1), 1), 1);
        assert_eq!(insert_index(BODY_TOP + 100.0, 1, None, 1), 1);
        assert_eq!(insert_index(BODY_TOP - 5.0, 4, None, 2), 2);
        assert_eq!(insert_index(BODY_TOP + slot, 4, None, 2), 2);
        assert_eq!(insert_index(BODY_TOP + 2.0 * slot + 14.0, 4, None, 2), 3);
    }

    #[test]
    fn preview_label_names_one_file_and_counts_many() {
        let one = FileDrag {
            sources: vec![PathBuf::from("/tmp/Invoice.pdf")],
            lead: PathBuf::from("/tmp/Invoice.pdf"),
            from_drawer: false,
        };
        assert_eq!(one.label(), "Invoice.pdf");
        let many = FileDrag {
            sources: vec![PathBuf::from("/tmp/a"), PathBuf::from("/tmp/b")],
            lead: PathBuf::from("/tmp/a"),
            from_drawer: false,
        };
        assert_eq!(many.label(), "2 items");
    }

    #[test]
    fn cascade_listing_puts_folders_first_and_skips_hidden() {
        let root = std::env::temp_dir().join(format!("dalil-cascade-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Zeta")).unwrap();
        std::fs::create_dir_all(root.join("Alpha")).unwrap();
        std::fs::write(root.join("file10.txt"), b"x").unwrap();
        std::fs::write(root.join("file2.txt"), b"xx").unwrap();
        std::fs::write(root.join(".hidden"), b"x").unwrap();

        let entries = list_cascade(&root, false).unwrap();
        let names: Vec<String> = entries
            .iter()
            .map(|entry| entry.display_name().into_owned())
            .collect();
        assert_eq!(names, ["Alpha", "Zeta", "file2.txt", "file10.txt"]);
        assert!(entries[2].size == Some(2));
        assert!(entries[0].modified.is_some());

        let with_hidden = list_cascade(&root, true).unwrap();
        assert!(with_hidden.iter().any(|entry| entry.hidden));
        let _ = std::fs::remove_dir_all(&root);
    }
}
