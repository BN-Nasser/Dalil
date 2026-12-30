//! Phase B1 "easy group" logic ported from Lunar/Dalil onto the Cajonera base:
//! starred items, free-text tags, smart-folder queries, saved/advanced search
//! matching, disk-usage analysis, folder-color presets and automatic view
//! choice. UI-free and fully unit-tested; persistence lives in `config.toml`
//! (see `config::schema`) so everything survives a restart / power-off.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::config::DefaultView;

// ---------------------------------------------------------------------------
// Starred
// ---------------------------------------------------------------------------

/// Starred files *and* folders (Lunar/Nautilus semantics). Unlike sidebar
/// Favorites (folders only), a star may point at any path.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Starred {
    pub paths: Vec<PathBuf>,
}

impl Starred {
    pub fn is_starred(&self, path: &Path) -> bool {
        self.paths.iter().any(|p| p == path)
    }
    /// Toggle; returns the new starred state.
    pub fn toggle(&mut self, path: &Path) -> bool {
        if let Some(i) = self.paths.iter().position(|p| p == path) {
            self.paths.remove(i);
            false
        } else {
            self.paths.push(path.to_path_buf());
            true
        }
    }
    pub fn remove_missing(&mut self) {
        self.paths.retain(|p| p.exists());
    }
}

// ---------------------------------------------------------------------------
// Free-text tags + smart folders + saved searches
// ---------------------------------------------------------------------------

/// Free-text tags: normalized path string -> tag names (case-insensitive,
/// trimmed, de-duplicated, sorted).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, transparent)]
pub struct TextTags {
    pub by_path: BTreeMap<String, Vec<String>>,
}

pub fn normalize_tag(raw: &str) -> Option<String> {
    let tag = raw.trim().trim_start_matches('#').trim().to_lowercase();
    (!tag.is_empty() && tag.len() <= 64 && !tag.chars().any(char::is_whitespace)).then_some(tag)
}

impl TextTags {
    pub fn tags_for(&self, path: &Path) -> &[String] {
        self.by_path
            .get(&path.to_string_lossy().into_owned())
            .map_or(&[], Vec::as_slice)
    }
    pub fn has(&self, path: &Path, tag: &str) -> bool {
        normalize_tag(tag).is_some_and(|t| self.tags_for(path).contains(&t))
    }
    /// Add tags parsed from a comma/space separated string; returns count added.
    pub fn add(&mut self, path: &Path, raw: &str) -> usize {
        let mut added = 0;
        let entry = self
            .by_path
            .entry(path.to_string_lossy().into_owned())
            .or_default();
        for part in raw.split([',', ' ', ';']) {
            if let Some(tag) = normalize_tag(part)
                && !entry.contains(&tag)
            {
                entry.push(tag);
                added += 1;
            }
        }
        entry.sort();
        added
    }
    pub fn remove(&mut self, path: &Path, tag: &str) -> bool {
        let Some(tag) = normalize_tag(tag) else {
            return false;
        };
        let key = path.to_string_lossy().into_owned();
        let Some(entry) = self.by_path.get_mut(&key) else {
            return false;
        };
        let before = entry.len();
        entry.retain(|t| t != &tag);
        let removed = entry.len() != before;
        if entry.is_empty() {
            self.by_path.remove(&key);
        }
        removed
    }
    pub fn all_tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = self.by_path.values().flatten().cloned().collect();
        tags.sort();
        tags.dedup();
        tags
    }
    pub fn paths_with(&self, tag: &str) -> Vec<PathBuf> {
        let Some(tag) = normalize_tag(tag) else {
            return Vec::new();
        };
        self.by_path
            .iter()
            .filter(|(_, tags)| tags.contains(&tag))
            .map(|(p, _)| PathBuf::from(p))
            .collect()
    }
}

/// A named smart folder: a saved query evaluated live against a root.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SmartFolder {
    pub name: String,
    pub query: String,
    /// Root the query runs under; empty = home (resolved by the shell).
    #[serde(default)]
    pub root: String,
}

/// A named saved (advanced) search; same query language as smart folders.
pub type SavedSearch = SmartFolder;

/// Parsed smart/advanced query, e.g.
/// `report ext:pdf kind:document size:>10mb newer:7d older:30d tag:work starred:true`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SmartQuery {
    pub text: String,
    pub exts: Vec<String>,
    pub kind: Option<String>,
    pub min_size: Option<u64>,
    pub max_size: Option<u64>,
    pub newer_than: Option<Duration>,
    pub older_than: Option<Duration>,
    pub tags: Vec<String>,
    pub starred_only: bool,
}

fn parse_size(raw: &str) -> Option<u64> {
    let raw = raw.trim().to_lowercase();
    let (num, mult) = if let Some(n) = raw.strip_suffix("gb") {
        (n, 1u64 << 30)
    } else if let Some(n) = raw.strip_suffix("mb") {
        (n, 1u64 << 20)
    } else if let Some(n) = raw.strip_suffix("kb") {
        (n, 1u64 << 10)
    } else if let Some(n) = raw.strip_suffix('b') {
        (n, 1)
    } else {
        (raw.as_str(), 1)
    };
    num.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| *v >= 0.0)
        .map(|v| (v * mult as f64) as u64)
}

fn parse_days(raw: &str) -> Option<Duration> {
    let days: f64 = raw.trim().trim_end_matches('d').parse().ok()?;
    (days >= 0.0).then(|| Duration::from_secs_f64(days * 86_400.0))
}

impl SmartQuery {
    pub fn parse(query: &str) -> Self {
        let mut out = Self::default();
        let mut words = Vec::new();
        for token in query.split_whitespace() {
            let Some((key, value)) = token.split_once(':') else {
                words.push(token);
                continue;
            };
            match key.to_lowercase().as_str() {
                "ext" => out.exts.extend(
                    value
                        .split(',')
                        .map(|e| e.trim().trim_start_matches('.').to_lowercase())
                        .filter(|e| !e.is_empty()),
                ),
                "kind" | "type" => out.kind = Some(value.to_lowercase()),
                "size" => {
                    if let Some(v) = value.strip_prefix('>') {
                        out.min_size = parse_size(v);
                    } else if let Some(v) = value.strip_prefix('<') {
                        out.max_size = parse_size(v);
                    } else if let Some((a, b)) = value.split_once("..") {
                        out.min_size = parse_size(a);
                        out.max_size = parse_size(b);
                    } else {
                        out.min_size = parse_size(value);
                    }
                }
                "newer" | "within" => out.newer_than = parse_days(value),
                "older" => out.older_than = parse_days(value),
                "tag" => {
                    if let Some(tag) = normalize_tag(value) {
                        out.tags.push(tag);
                    }
                }
                "starred" | "star" => out.starred_only = value != "false" && value != "0",
                _ => words.push(token),
            }
        }
        out.text = words.join(" ").to_lowercase();
        out
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Match one candidate. `kind` is a coarse class name
    /// (image/video/audio/document/code/archive/folder/other).
    pub fn matches(
        &self,
        path: &Path,
        is_dir: bool,
        size: u64,
        modified: Option<SystemTime>,
        now: SystemTime,
        tags: &[String],
        starred: bool,
    ) -> bool {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !self.text.is_empty() && !name.contains(&self.text) {
            return false;
        }
        if !self.exts.is_empty() {
            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if !self.exts.contains(&ext) {
                return false;
            }
        }
        if let Some(kind) = &self.kind
            && kind_of(path, is_dir) != kind.as_str()
        {
            return false;
        }
        if self.min_size.is_some_and(|min| size < min) {
            return false;
        }
        if self.max_size.is_some_and(|max| size > max) {
            return false;
        }
        if let Some(age) = modified.and_then(|m| now.duration_since(m).ok()) {
            if self.newer_than.is_some_and(|limit| age > limit) {
                return false;
            }
            if self.older_than.is_some_and(|limit| age < limit) {
                return false;
            }
        } else if self.newer_than.is_some() || self.older_than.is_some() {
            return false;
        }
        if !self.tags.iter().all(|t| tags.contains(t)) {
            return false;
        }
        if self.starred_only && !starred {
            return false;
        }
        true
    }
}

/// Coarse file class used by `kind:` queries and automatic view choice.
pub fn kind_of(path: &Path, is_dir: bool) -> &'static str {
    if is_dir {
        return "folder";
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "avif" | "heic" | "tiff"
        | "tif" | "ico" => "image",
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "wmv" | "flv" => "video",
        "mp3" | "flac" | "ogg" | "wav" | "m4a" | "opus" | "aac" => "audio",
        "pdf" | "doc" | "docx" | "odt" | "txt" | "md" | "rtf" | "xls" | "xlsx" | "ods" | "ppt"
        | "pptx" | "odp" | "epub" => "document",
        "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "h" | "cpp" | "hpp" | "go" | "java"
        | "kt" | "swift" | "rb" | "php" | "sh" | "html" | "css" | "json" | "toml" | "yaml"
        | "yml" => "code",
        "zip" | "tar" | "gz" | "xz" | "bz2" | "7z" | "rar" | "zst" => "archive",
        _ => "other",
    }
}

/// Evaluate a smart query by walking `root` (bounded, symlink-safe).
pub fn run_smart_query(
    root: &Path,
    query: &SmartQuery,
    text_tags: &TextTags,
    starred: &Starred,
    limit: usize,
) -> Vec<PathBuf> {
    run_smart_query_cancellable(
        root,
        query,
        text_tags,
        starred,
        limit,
        &std::sync::atomic::AtomicBool::new(false),
    )
}

/// Cancellable smart-folder walk for worker threads: checks `cancel` per
/// directory and never descends into build/cache trees.
pub fn run_smart_query_cancellable(
    root: &Path,
    query: &SmartQuery,
    text_tags: &TextTags,
    starred: &Starred,
    limit: usize,
    cancel: &std::sync::atomic::AtomicBool,
) -> Vec<PathBuf> {
    let now = SystemTime::now();
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Vec::new();
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            visited += 1;
            if visited > 200_000 || out.len() >= limit {
                out.sort();
                return out;
            }
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            let is_dir = meta.is_dir();
            if is_dir && !meta.file_type().is_symlink() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.starts_with('.')
                    && !matches!(
                        name.as_str(),
                        "node_modules" | "target" | "__pycache__" | "snap"
                    )
                {
                    stack.push(path.clone());
                }
            }
            if query.matches(
                &path,
                is_dir,
                meta.len(),
                meta.modified().ok(),
                now,
                text_tags.tags_for(&path),
                starred.is_starred(&path),
            ) {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

// ---------------------------------------------------------------------------
// Disk analyzer
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct DiskEntry {
    pub path: PathBuf,
    pub bytes: u64,
    pub is_dir: bool,
    /// Share of the analyzed total, 0.0..=1.0.
    pub share: f64,
    pub files: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiskReport {
    pub root: PathBuf,
    pub total_bytes: u64,
    pub total_files: u64,
    /// Direct children of `root`, largest first (recursive sizes for folders).
    pub children: Vec<DiskEntry>,
    /// Largest individual files anywhere under `root`, largest first.
    pub largest_files: Vec<DiskEntry>,
}

/// Full disk-usage analysis of `root`: recursive child sizes with shares and
/// the largest files. Bounded walk, never follows symlinks.
pub fn analyze_disk(root: &Path, top: usize) -> DiskReport {
    fn walk(dir: &Path, files: &mut Vec<(PathBuf, u64)>, budget: &mut usize) -> (u64, u64) {
        let (mut bytes, mut count) = (0u64, 0u64);
        let Ok(entries) = std::fs::read_dir(dir) else {
            return (0, 0);
        };
        for entry in entries.flatten() {
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() && !meta.file_type().is_symlink() {
                let (b, c) = walk(&entry.path(), files, budget);
                bytes += b;
                count += c;
            } else if meta.is_file() {
                bytes += meta.len();
                count += 1;
                files.push((entry.path(), meta.len()));
            }
        }
        (bytes, count)
    }

    let mut all_files = Vec::new();
    let mut children = Vec::new();
    let mut budget = 500_000usize;
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            let path = entry.path();
            if meta.is_dir() && !meta.file_type().is_symlink() {
                let (bytes, files) = walk(&path, &mut all_files, &mut budget);
                children.push(DiskEntry {
                    path,
                    bytes,
                    is_dir: true,
                    share: 0.0,
                    files,
                });
            } else if meta.is_file() {
                all_files.push((path.clone(), meta.len()));
                children.push(DiskEntry {
                    path,
                    bytes: meta.len(),
                    is_dir: false,
                    share: 0.0,
                    files: 1,
                });
            }
        }
    }
    let total_bytes: u64 = children.iter().map(|c| c.bytes).sum();
    let total_files: u64 = children.iter().map(|c| c.files).sum();
    for child in &mut children {
        child.share = if total_bytes > 0 {
            child.bytes as f64 / total_bytes as f64
        } else {
            0.0
        };
    }
    children.sort_by_key(|c| std::cmp::Reverse(c.bytes));
    children.truncate(top.max(1));
    all_files.sort_by_key(|(_, b)| std::cmp::Reverse(*b));
    let largest_files = all_files
        .into_iter()
        .take(top.max(1))
        .map(|(path, bytes)| DiskEntry {
            share: if total_bytes > 0 {
                bytes as f64 / total_bytes as f64
            } else {
                0.0
            },
            path,
            bytes,
            is_dir: false,
            files: 1,
        })
        .collect();
    DiskReport {
        root: root.to_path_buf(),
        total_bytes,
        total_files,
        children,
        largest_files,
    }
}

// ---------------------------------------------------------------------------
// Folder colors + automatic view
// ---------------------------------------------------------------------------

/// Folder-color presets (name, hex). `None` in config = classic Dalil gold.
pub const FOLDER_COLOR_PRESETS: &[(&str, &str)] = &[
    ("gold", "#F3B953"),
    ("yaru-gray", "#969696"),
    ("yaru-orange", "#E95420"),
    ("ubuntu-purple", "#77216F"),
    ("aubergine", "#2C001E"),
    ("blue", "#89B4FA"),
    ("sky", "#74C7EC"),
    ("navy", "#1E66F5"),
    ("cyan", "#04A5E5"),
    ("teal", "#94E2D5"),
    ("mint", "#A6DA95"),
    ("green", "#A6E3A1"),
    ("forest", "#40A02B"),
    ("lime", "#B8E986"),
    ("olive", "#808000"),
    ("yellow", "#F9E2AF"),
    ("amber", "#FFB000"),
    ("orange", "#FAB387"),
    ("peach", "#FFCC99"),
    ("coral", "#FF7F50"),
    ("red", "#F38BA8"),
    ("crimson", "#DC143C"),
    ("rose", "#EBBCBA"),
    ("pink", "#F5C2E7"),
    ("magenta", "#D33682"),
    ("purple", "#CBA6F7"),
    ("violet", "#8839EF"),
    ("lavender", "#B4BEFE"),
    ("indigo", "#4B0082"),
    ("slate", "#6272A4"),
    ("gray", "#9399B2"),
    ("silver", "#C0C0C0"),
    ("charcoal", "#45475A"),
    ("brown", "#D6A46E"),
    ("coffee", "#6F4E37"),
    ("sand", "#E6C79C"),
];

/// Resolve the effective folder color: per-folder override wins over the
/// all-folders color; both are `#RRGGBB` strings validated by the caller.
pub fn folder_color_for<'a>(
    per_folder: &'a BTreeMap<String, String>,
    all_folders: Option<&'a str>,
    path: &Path,
) -> Option<&'a str> {
    per_folder
        .get(&path.to_string_lossy().into_owned())
        .map(String::as_str)
        .or(all_folders)
}

/// Automatic view by folder content (Lunar): mostly pictures -> Photos,
/// mostly videos -> Icons (thumbnails), otherwise Details.
pub fn automatic_view<'a>(names: impl IntoIterator<Item = &'a Path>) -> DefaultView {
    let (mut total, mut images, mut videos) = (0usize, 0usize, 0usize);
    for path in names {
        total += 1;
        match kind_of(path, false) {
            "image" => images += 1,
            "video" => videos += 1,
            _ => {}
        }
    }
    if total >= 4 && images * 2 >= total {
        DefaultView::Photos
    } else if total >= 4 && videos * 2 >= total {
        DefaultView::Icons
    } else {
        DefaultView::Details
    }
}

/// Resolve which view a folder opens in.
/// Priority: pinned default («عرض افتراضي») > per-folder choice >
/// automatic-by-content (when enabled) > configured default.
pub fn resolve_view(
    pinned: Option<DefaultView>,
    per_folder: &BTreeMap<String, DefaultView>,
    automatic: bool,
    configured_default: DefaultView,
    folder: &Path,
    content: &[PathBuf],
) -> DefaultView {
    if let Some(pinned) = pinned {
        return pinned;
    }
    if let Some(view) = per_folder.get(&folder.to_string_lossy().into_owned()) {
        return *view;
    }
    if automatic {
        return automatic_view(content.iter().map(PathBuf::as_path));
    }
    configured_default
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starred_toggles_files_and_folders() {
        let mut s = Starred::default();
        assert!(s.toggle(Path::new("/tmp/a.txt")));
        assert!(s.toggle(Path::new("/tmp/dir")));
        assert!(s.is_starred(Path::new("/tmp/a.txt")));
        assert!(!s.toggle(Path::new("/tmp/a.txt")));
        assert_eq!(s.paths.len(), 1);
    }

    #[test]
    fn text_tags_normalize_add_remove() {
        let mut tags = TextTags::default();
        let p = Path::new("/tmp/a.pdf");
        assert_eq!(tags.add(p, "Work, #Urgent work"), 2);
        assert!(tags.has(p, "WORK"));
        assert_eq!(tags.all_tags(), vec!["urgent", "work"]);
        assert_eq!(tags.paths_with("work"), vec![p.to_path_buf()]);
        assert!(tags.remove(p, "work"));
        assert!(!tags.has(p, "work"));
    }

    #[test]
    fn smart_query_parses_and_matches() {
        let q = SmartQuery::parse("report ext:pdf,docx kind:document size:>1mb newer:7d tag:work");
        assert_eq!(q.text, "report");
        assert_eq!(q.exts, vec!["pdf", "docx"]);
        assert_eq!(q.min_size, Some(1 << 20));
        let now = SystemTime::now();
        let recent = now - Duration::from_secs(3600);
        assert!(q.matches(
            Path::new("/x/Report.pdf"),
            false,
            2 << 20,
            Some(recent),
            now,
            &["work".into()],
            false
        ));
        assert!(!q.matches(
            Path::new("/x/Report.pdf"),
            false,
            10,
            Some(recent),
            now,
            &["work".into()],
            false
        ));
        assert!(!q.matches(
            Path::new("/x/Report.pdf"),
            false,
            2 << 20,
            Some(recent),
            now,
            &[],
            false
        ));
    }

    #[test]
    fn disk_analyzer_reports_children_shares_and_largest() {
        let dir = std::env::temp_dir().join(format!("dalil-easy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("big.bin"), vec![0u8; 3000]).unwrap();
        std::fs::write(dir.join("sub/small.bin"), vec![0u8; 1000]).unwrap();
        let report = analyze_disk(&dir, 10);
        assert_eq!(report.total_bytes, 4000);
        assert_eq!(report.total_files, 2);
        assert_eq!(report.children[0].bytes, 3000);
        assert!((report.children[0].share - 0.75).abs() < 1e-9);
        assert_eq!(report.largest_files[0].bytes, 3000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn view_resolution_priority() {
        let folder = Path::new("/home/u/Pictures");
        let content: Vec<PathBuf> = (0..6).map(|i| PathBuf::from(format!("p{i}.png"))).collect();
        let mut per_folder = BTreeMap::new();
        per_folder.insert("/home/u/Pictures".into(), DefaultView::List);
        // Pinned default beats everything.
        assert_eq!(
            resolve_view(
                Some(DefaultView::Icons),
                &per_folder,
                true,
                DefaultView::Details,
                folder,
                &content
            ),
            DefaultView::Icons
        );
        // Per-folder beats automatic.
        assert_eq!(
            resolve_view(
                None,
                &per_folder,
                true,
                DefaultView::Details,
                folder,
                &content
            ),
            DefaultView::List
        );
        // Automatic by content.
        assert_eq!(
            resolve_view(
                None,
                &BTreeMap::new(),
                true,
                DefaultView::Details,
                folder,
                &content
            ),
            DefaultView::Photos
        );
        // Configured default when automatic is off.
        assert_eq!(
            resolve_view(
                None,
                &BTreeMap::new(),
                false,
                DefaultView::Columns,
                folder,
                &content
            ),
            DefaultView::Columns
        );
    }

    #[test]
    fn folder_color_per_folder_wins() {
        let mut per = BTreeMap::new();
        per.insert("/a".into(), "#FF0000".into());
        assert_eq!(
            folder_color_for(&per, Some("#00FF00"), Path::new("/a")),
            Some("#FF0000")
        );
        assert_eq!(
            folder_color_for(&per, Some("#00FF00"), Path::new("/b")),
            Some("#00FF00")
        );
        assert_eq!(folder_color_for(&per, None, Path::new("/b")), None);
    }
}
