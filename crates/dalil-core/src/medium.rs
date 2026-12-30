//! Phase B2 "medium group" logic ported from Lunar/Dalil onto the Cajonera
//! base: Space quick preview, archive extract/compress, bulk rename, custom
//! actions (+ Send To + Templates), Git badges, Convert/PDF/media tools,
//! LAN HTTP folder sharing, Tracker indexed search with fallback, and the
//! Lunar extras (command palette ranking, GTK bookmarks, XDG places with
//! counts, type-ahead helpers, Media view scan, persisted drawer paths,
//! Recent Files + Folders).
//!
//! UI-free and unit-tested. Heavy work is delegated to system tools that are
//! already installed (ffmpeg, ImageMagick, Ghostscript, LibreOffice, pandoc,
//! tar/zip); nothing heavy is bundled, and a missing tool is reported by
//! name so the UI can notify the user instead of failing silently.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Small shared helpers
// ---------------------------------------------------------------------------

/// Lower-cased extension without the dot ("" when none). Compound archive
/// extensions keep only the last part; use [`archive_format`] for those.
pub fn extension_of(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// File stem + extension split that treats `.tar.gz` style names as one
/// extension for archive purposes but a plain dotfile as a stem.
pub fn stem_and_ext(name: &str) -> (String, String) {
    if let Some(stripped) = name.strip_prefix('.')
        && !stripped.contains('.')
    {
        return (name.to_owned(), String::new());
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => {
            (stem.to_owned(), ext.to_owned())
        }
        _ => (name.to_owned(), String::new()),
    }
}

/// First non-existing sibling: `name.ext`, `name (2).ext`, `name (3).ext`…
pub fn unique_sibling(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (stem, ext) = stem_and_ext(&name);
    for i in 2..10_000 {
        let candidate = if ext.is_empty() {
            parent.join(format!("{stem} ({i})"))
        } else {
            parent.join(format!("{stem} ({i}).{ext}"))
        };
        if !candidate.exists() {
            return candidate;
        }
    }
    path.to_path_buf()
}

/// Is `tool` runnable from PATH? (External-tool features gate on this and
/// name the missing tool in the UI notice.)
pub fn tool_available(tool: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| {
        let candidate = dir.join(tool);
        candidate.is_file() && is_executable(&candidate)
    })
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("bat"))
}

/// Run a system tool, capturing output; error text names the tool.
pub fn run_tool(tool: &str, args: &[String], cwd: Option<&Path>) -> Result<String, String> {
    if !tool_available(tool) {
        return Err(format!("tool-missing:{tool}"));
    }
    let mut command = Command::new(tool);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    let output = command.output().map_err(|e| format!("{tool}: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: String = stderr
            .lines()
            .rev()
            .take(3)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" ");
        Err(format!("{tool} failed: {}", tail.trim()))
    }
}

/// POSIX shell single-quote escaping for custom-action expansion.
pub fn shell_escape(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

// ---------------------------------------------------------------------------
// 1) Space quick preview (classification + bounded content)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewKind {
    Image,
    Text,
    Markdown,
    Code,
    Pdf,
    Archive,
    Video,
    Audio,
    Folder,
    Other,
}

pub const IMAGE_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "ico", "tiff", "tif", "avif", "heic",
    "heif", "qoi",
];
pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "webm", "mov", "avi", "m4v", "ogv", "wmv", "flv",
];
pub const AUDIO_EXTS: &[&str] = &["mp3", "flac", "ogg", "opus", "wav", "m4a", "aac", "wma"];
pub const CODE_EXTS: &[&str] = &[
    "rs",
    "py",
    "js",
    "ts",
    "tsx",
    "jsx",
    "c",
    "h",
    "cpp",
    "hpp",
    "cc",
    "java",
    "kt",
    "go",
    "rb",
    "php",
    "sh",
    "bash",
    "fish",
    "zsh",
    "html",
    "css",
    "scss",
    "json",
    "toml",
    "yaml",
    "yml",
    "xml",
    "sql",
    "lua",
    "swift",
    "dart",
    "vue",
    "svelte",
    "ini",
    "cfg",
    "conf",
    "dockerfile",
];
pub const TEXT_EXTS: &[&str] = &[
    "txt",
    "log",
    "csv",
    "tsv",
    "rtf",
    "text",
    "nfo",
    "srt",
    "vtt",
    "license",
    "gitignore",
    "env",
];

pub fn preview_kind(path: &Path) -> PreviewKind {
    if path.is_dir() {
        return PreviewKind::Folder;
    }
    let ext = extension_of(path);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if archive_format(path).is_some() {
        return PreviewKind::Archive;
    }
    match ext.as_str() {
        "md" | "markdown" | "mdx" => PreviewKind::Markdown,
        "pdf" => PreviewKind::Pdf,
        _ if IMAGE_EXTS.contains(&ext.as_str()) => PreviewKind::Image,
        _ if VIDEO_EXTS.contains(&ext.as_str()) => PreviewKind::Video,
        _ if AUDIO_EXTS.contains(&ext.as_str()) => PreviewKind::Audio,
        _ if CODE_EXTS.contains(&ext.as_str())
            || matches!(
                name.as_str(),
                "dockerfile" | "makefile" | "cargo.toml" | "cmakelists.txt"
            ) =>
        {
            PreviewKind::Code
        }
        _ if TEXT_EXTS.contains(&ext.as_str()) => PreviewKind::Text,
        _ => PreviewKind::Other,
    }
}

/// Bounded text read for preview: at most `limit` bytes, lossy UTF-8, and
/// `None` when the head looks binary (NUL bytes).
pub fn read_preview_text(path: &Path, limit: usize) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    Read::by_ref(&mut file)
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.contains(&0) {
        return None;
    }
    let truncated = bytes.len() > limit;
    bytes.truncate(limit);
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if truncated {
        text.push_str("\n…");
    }
    Some(text)
}

/// Minimal Markdown → readable plain lines for the preview overlay:
/// headings keep a marker, emphasis/links/images are unwrapped, code fences
/// and list bullets are preserved. This is a preview, not a renderer.
pub fn markdown_to_lines(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_fence = false;
    for raw in source.lines() {
        let line = raw.trim_end();
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            out.push(format!("    {line}"));
            continue;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            out.push(String::new());
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('#') {
            let level = 1 + rest.chars().take_while(|c| *c == '#').count();
            let text = rest.trim_start_matches('#').trim();
            out.push(format!(
                "{} {}",
                "▸".repeat(level.min(3)),
                strip_md_inline(text)
            ));
            continue;
        }
        if trimmed.chars().all(|c| matches!(c, '-' | '*' | '_' | ' ')) && trimmed.len() >= 3 {
            out.push("─".repeat(24));
            continue;
        }
        let mut text = trimmed.to_owned();
        if let Some(rest) = text.strip_prefix("> ") {
            text = format!("│ {rest}");
        } else if let Some(rest) = text
            .strip_prefix("- ")
            .or_else(|| text.strip_prefix("* "))
            .or_else(|| text.strip_prefix("+ "))
        {
            text = format!("• {rest}");
        }
        out.push(strip_md_inline(&text));
    }
    out
}

fn strip_md_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' | '_' | '`' => {}
            '!' if chars.peek() == Some(&'[') => {
                chars.next();
                // ![alt](src) -> [image: alt]
                let alt: String = chars.by_ref().take_while(|c| *c != ']').collect();
                if chars.peek() == Some(&'(') {
                    for c in chars.by_ref() {
                        if c == ')' {
                            break;
                        }
                    }
                }
                out.push_str(&format!("[image: {alt}]"));
            }
            '[' => {
                let label: String = chars.by_ref().take_while(|c| *c != ']').collect();
                if chars.peek() == Some(&'(') {
                    chars.next();
                    let url: String = chars.by_ref().take_while(|c| *c != ')').collect();
                    out.push_str(&label);
                    if !url.is_empty() && url != label {
                        out.push_str(&format!(" ({url})"));
                    }
                } else {
                    out.push('[');
                    out.push_str(&label);
                    out.push(']');
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// What the Space preview overlay shows for one path.
#[derive(Clone, Debug)]
pub struct PreviewContent {
    pub kind: PreviewKind,
    /// Text / markdown / code lines (bounded), or archive entry names.
    pub lines: Vec<String>,
    /// Human meta line pieces: size, entry count, dimensions…
    pub meta: Vec<String>,
    /// Set when content could not be read; names the reason/tool.
    pub notice: Option<String>,
}

impl Default for PreviewKind {
    fn default() -> Self {
        PreviewKind::Other
    }
}

pub const PREVIEW_TEXT_LIMIT: usize = 64 * 1024;
pub const PREVIEW_MAX_LINES: usize = 400;

pub fn preview_content(path: &Path) -> PreviewContent {
    let kind = preview_kind(path);
    let mut content = PreviewContent {
        kind,
        lines: Vec::new(),
        meta: Vec::new(),
        notice: None,
    };
    if let Ok(meta) = std::fs::metadata(path) {
        content.meta.push(format!("{} bytes", meta.len()));
    }
    match kind {
        PreviewKind::Text | PreviewKind::Code => {
            match read_preview_text(path, PREVIEW_TEXT_LIMIT) {
                Some(text) => {
                    content.lines = text
                        .lines()
                        .take(PREVIEW_MAX_LINES)
                        .map(str::to_owned)
                        .collect()
                }
                None => content.notice = Some("binary".into()),
            }
        }
        PreviewKind::Markdown => match read_preview_text(path, PREVIEW_TEXT_LIMIT) {
            Some(text) => {
                content.lines = markdown_to_lines(&text)
                    .into_iter()
                    .take(PREVIEW_MAX_LINES)
                    .collect()
            }
            None => content.notice = Some("binary".into()),
        },
        PreviewKind::Archive => match list_archive(path, 500) {
            Ok(entries) => {
                content.meta.push(format!("{} entries", entries.len()));
                content.lines = entries
                    .iter()
                    .map(|e| {
                        if e.is_dir {
                            format!("{}/", e.name.trim_end_matches('/'))
                        } else {
                            format!("{}  ({} bytes)", e.name, e.size)
                        }
                    })
                    .collect();
            }
            Err(error) => content.notice = Some(error),
        },
        PreviewKind::Folder => {
            if let Ok(read) = std::fs::read_dir(path) {
                let mut names: Vec<String> = read
                    .flatten()
                    .take(200)
                    .map(|e| {
                        let name = e.file_name().to_string_lossy().into_owned();
                        if e.path().is_dir() {
                            format!("{name}/")
                        } else {
                            name
                        }
                    })
                    .collect();
                names.sort();
                content.meta.push(format!("{} items", names.len()));
                content.lines = names;
            }
        }
        PreviewKind::Pdf => {
            content.meta.push(
                pdf_page_count(path)
                    .map_or_else(|| "PDF".to_owned(), |pages| format!("{pages} pages")),
            );
        }
        PreviewKind::Video | PreviewKind::Audio => {
            if let Some(info) = media_probe(path) {
                content.meta.extend(info);
            }
        }
        PreviewKind::Image | PreviewKind::Other => {
            if kind == PreviewKind::Other
                && let Some(text) = read_preview_text(path, 8192)
                && !text.trim().is_empty()
            {
                content.kind = PreviewKind::Text;
                content.lines = text.lines().take(100).map(str::to_owned).collect();
            }
        }
    }
    content
}

/// Page count via Ghostscript when present, else a `/Type /Page` scan.
pub fn pdf_page_count(path: &Path) -> Option<u32> {
    if tool_available("gs") {
        let args = vec![
            "-q".into(),
            "-dNODISPLAY".into(),
            "-c".into(),
            format!(
                "({}) (r) file runpdfbegin pdfpagecount = quit",
                path.display().to_string().replace(['(', ')'], "")
            ),
        ];
        if let Ok(out) = run_tool("gs", &args, None)
            && let Ok(pages) = out.trim().parse::<u32>()
        {
            return Some(pages);
        }
    }
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let count = text.matches("/Type /Page").count() + text.matches("/Type/Page").count();
    let pages = count.saturating_sub(text.matches("/Type /Pages").count());
    (pages > 0).then_some(pages as u32)
}

/// Duration/codec/resolution via ffprobe when present.
pub fn media_probe(path: &Path) -> Option<Vec<String>> {
    if !tool_available("ffprobe") {
        return None;
    }
    let args = vec![
        "-v".into(),
        "error".into(),
        "-show_entries".into(),
        "format=duration:stream=codec_name,width,height,r_frame_rate".into(),
        "-of".into(),
        "default=noprint_wrappers=1".into(),
        path.display().to_string(),
    ];
    let out = run_tool("ffprobe", &args, None).ok()?;
    let mut info = Vec::new();
    for line in out.lines() {
        if let Some((key, value)) = line.split_once('=') {
            match key {
                "duration" => {
                    if let Ok(secs) = value.parse::<f64>() {
                        info.push(format!("{:.0}s", secs));
                    }
                }
                "codec_name" => info.push(value.to_owned()),
                "width" => info.push(format!("{value}px wide")),
                "height" => info.push(format!("{value}px high")),
                _ => {}
            }
        }
    }
    (!info.is_empty()).then_some(info)
}

pub fn media_duration_secs(path: &Path) -> Option<f64> {
    if !tool_available("ffprobe") {
        return None;
    }
    let args = vec![
        "-v".into(),
        "error".into(),
        "-show_entries".into(),
        "format=duration".into(),
        "-of".into(),
        "csv=p=0".into(),
        path.display().to_string(),
    ];
    run_tool("ffprobe", &args, None).ok()?.trim().parse().ok()
}

// ---------------------------------------------------------------------------
// 2) Archives: list without extracting, extract, compress
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveFormat {
    Zip,
    Tar,
    TarGz,
    TarXz,
    TarBz2,
    TarZst,
    Gz,
    Xz,
    Bz2,
    SevenZip,
    Rar,
}

impl ArchiveFormat {
    pub fn suffix(self) -> &'static str {
        match self {
            ArchiveFormat::Zip => "zip",
            ArchiveFormat::Tar => "tar",
            ArchiveFormat::TarGz => "tar.gz",
            ArchiveFormat::TarXz => "tar.xz",
            ArchiveFormat::TarBz2 => "tar.bz2",
            ArchiveFormat::TarZst => "tar.zst",
            ArchiveFormat::Gz => "gz",
            ArchiveFormat::Xz => "xz",
            ArchiveFormat::Bz2 => "bz2",
            ArchiveFormat::SevenZip => "7z",
            ArchiveFormat::Rar => "rar",
        }
    }
}

pub fn archive_format(path: &Path) -> Option<ArchiveFormat> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase())?;
    Some(match name.as_str() {
        _ if name.ends_with(".tar.gz") || name.ends_with(".tgz") => ArchiveFormat::TarGz,
        _ if name.ends_with(".tar.xz") || name.ends_with(".txz") => ArchiveFormat::TarXz,
        _ if name.ends_with(".tar.bz2") || name.ends_with(".tbz2") => ArchiveFormat::TarBz2,
        _ if name.ends_with(".tar.zst") => ArchiveFormat::TarZst,
        _ if name.ends_with(".zip") || name.ends_with(".jar") || name.ends_with(".apk") => {
            ArchiveFormat::Zip
        }
        _ if name.ends_with(".tar") => ArchiveFormat::Tar,
        _ if name.ends_with(".gz") => ArchiveFormat::Gz,
        _ if name.ends_with(".xz") => ArchiveFormat::Xz,
        _ if name.ends_with(".bz2") => ArchiveFormat::Bz2,
        _ if name.ends_with(".7z") => ArchiveFormat::SevenZip,
        _ if name.ends_with(".rar") => ArchiveFormat::Rar,
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveEntry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}

/// List archive contents **without extracting**. Zip and tar/tar.gz are read
/// natively; the rest go through system `tar`/`7z`/`unrar` when present.
pub fn list_archive(path: &Path, limit: usize) -> Result<Vec<ArchiveEntry>, String> {
    let format = archive_format(path).ok_or_else(|| "not-an-archive".to_owned())?;
    match format {
        ArchiveFormat::Zip => list_zip(path, limit),
        ArchiveFormat::Tar => {
            let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
            list_tar(std::io::BufReader::new(file), limit)
        }
        ArchiveFormat::TarGz => {
            let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
            let decoder = flate2::read::GzDecoder::new(std::io::BufReader::new(file));
            list_tar(decoder, limit)
        }
        ArchiveFormat::SevenZip => list_with_tool("7z", &["l", "-slt"], path, limit),
        ArchiveFormat::Rar => list_with_tool("unrar", &["lb"], path, limit),
        _ => {
            // tar.xz / tar.bz2 / tar.zst / single-file gz/xz/bz2 via tar.
            if matches!(
                format,
                ArchiveFormat::Gz | ArchiveFormat::Xz | ArchiveFormat::Bz2
            ) {
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                return Ok(vec![ArchiveEntry {
                    name: stem,
                    size: 0,
                    is_dir: false,
                }]);
            }
            let out = run_tool("tar", &["-tf".into(), path.display().to_string()], None)?;
            Ok(out
                .lines()
                .take(limit)
                .map(|name| ArchiveEntry {
                    is_dir: name.ends_with('/'),
                    name: name.to_owned(),
                    size: 0,
                })
                .collect())
        }
    }
}

fn list_with_tool(
    tool: &str,
    flags: &[&str],
    path: &Path,
    limit: usize,
) -> Result<Vec<ArchiveEntry>, String> {
    let mut args: Vec<String> = flags.iter().map(|f| (*f).to_owned()).collect();
    args.push(path.display().to_string());
    let out = run_tool(tool, &args, None)?;
    let mut entries = Vec::new();
    if tool == "7z" {
        let mut current: Option<ArchiveEntry> = None;
        for line in out.lines() {
            if let Some(name) = line.strip_prefix("Path = ") {
                if let Some(entry) = current.take()
                    && entry.name != path.display().to_string()
                {
                    entries.push(entry);
                }
                current = Some(ArchiveEntry {
                    name: name.to_owned(),
                    size: 0,
                    is_dir: false,
                });
            } else if let Some(size) = line.strip_prefix("Size = ")
                && let Some(entry) = current.as_mut()
            {
                entry.size = size.trim().parse().unwrap_or(0);
            } else if line.starts_with("Folder = +")
                && let Some(entry) = current.as_mut()
            {
                entry.is_dir = true;
            }
            if entries.len() >= limit {
                break;
            }
        }
        if let Some(entry) = current
            && entries.len() < limit
        {
            entries.push(entry);
        }
    } else {
        entries = out
            .lines()
            .take(limit)
            .map(|name| ArchiveEntry {
                is_dir: name.ends_with('/'),
                name: name.to_owned(),
                size: 0,
            })
            .collect();
    }
    Ok(entries)
}

fn list_zip(path: &Path, limit: usize) -> Result<Vec<ArchiveEntry>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    for i in 0..archive.len().min(limit) {
        let entry = archive.by_index(i).map_err(|e| e.to_string())?;
        entries.push(ArchiveEntry {
            name: entry.name().map(|n| n.into_owned()).unwrap_or_default(),
            size: entry.size(),
            is_dir: entry.is_dir(),
        });
    }
    Ok(entries)
}

/// Minimal ustar reader: enough to list and extract regular files/dirs.
fn read_tar_headers<R: Read>(
    mut reader: R,
    limit: usize,
    mut on_file: impl FnMut(&str, u64, &mut dyn Read) -> Result<(), String>,
) -> Result<Vec<ArchiveEntry>, String> {
    let mut entries = Vec::new();
    let mut header = [0u8; 512];
    let mut long_name: Option<String> = None;
    loop {
        match reader.read_exact(&mut header) {
            Ok(()) => {}
            Err(_) => break,
        }
        if header.iter().all(|b| *b == 0) {
            break;
        }
        let text = |range: std::ops::Range<usize>| {
            String::from_utf8_lossy(&header[range])
                .trim_end_matches('\0')
                .trim()
                .to_owned()
        };
        let size = u64::from_str_radix(text(124..136).trim(), 8).unwrap_or(0);
        let typeflag = header[156] as char;
        let prefix = text(345..500);
        let mut name = text(0..100);
        if !prefix.is_empty() {
            name = format!("{prefix}/{name}");
        }
        if let Some(long) = long_name.take() {
            name = long;
        }
        let padded = size.div_ceil(512) * 512;
        match typeflag {
            'L' => {
                // GNU long name: payload is the next entry's name.
                let mut buf = vec![0u8; padded as usize];
                reader.read_exact(&mut buf).map_err(|e| e.to_string())?;
                buf.truncate(size as usize);
                long_name = Some(
                    String::from_utf8_lossy(&buf)
                        .trim_end_matches('\0')
                        .to_owned(),
                );
                continue;
            }
            'x' | 'g' => {
                // pax headers: skip payload (path override handled loosely).
                let mut buf = vec![0u8; padded as usize];
                reader.read_exact(&mut buf).map_err(|e| e.to_string())?;
                let body = String::from_utf8_lossy(&buf);
                for record in body.split('\n') {
                    if let Some((_, value)) = record.split_once(" path=") {
                        long_name = Some(value.trim().to_owned());
                    }
                }
                continue;
            }
            _ => {}
        }
        let is_dir = typeflag == '5' || name.ends_with('/');
        entries.push(ArchiveEntry {
            name: name.clone(),
            size,
            is_dir,
        });
        if typeflag == '0' || typeflag == '\0' {
            let mut limited = (&mut reader).take(size);
            on_file(&name, size, &mut limited)?;
            let rest = padded - size;
            if rest > 0 {
                let mut sink = vec![0u8; rest as usize];
                reader.read_exact(&mut sink).map_err(|e| e.to_string())?;
            }
        } else if padded > 0 {
            let mut sink = vec![0u8; padded as usize];
            reader.read_exact(&mut sink).map_err(|e| e.to_string())?;
        }
        if entries.len() >= limit {
            break;
        }
    }
    Ok(entries)
}

fn list_tar<R: Read>(reader: R, limit: usize) -> Result<Vec<ArchiveEntry>, String> {
    read_tar_headers(reader, limit, |_, _, data| {
        std::io::copy(data, &mut std::io::sink()).map_err(|e| e.to_string())?;
        Ok(())
    })
}

/// Guard: an archive entry must stay inside the destination folder.
pub fn safe_join(dest: &Path, entry_name: &str) -> Option<PathBuf> {
    let mut out = dest.to_path_buf();
    for part in entry_name.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return None,
            other => out.push(other),
        }
    }
    (out != dest).then_some(out)
}

/// Extract `archive` into `dest_dir` (created if needed). Returns the
/// number of files written. Zip/tar/tar.gz natively with traversal guard;
/// other formats via system tools.
pub fn extract_archive(archive: &Path, dest_dir: &Path) -> Result<usize, String> {
    let format = archive_format(archive).ok_or_else(|| "not-an-archive".to_owned())?;
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    match format {
        ArchiveFormat::Zip => extract_zip(archive, dest_dir),
        ArchiveFormat::Tar => {
            let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
            extract_tar(std::io::BufReader::new(file), dest_dir)
        }
        ArchiveFormat::TarGz => {
            let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
            let decoder = flate2::read::GzDecoder::new(std::io::BufReader::new(file));
            extract_tar(decoder, dest_dir)
        }
        ArchiveFormat::SevenZip => {
            run_tool(
                "7z",
                &[
                    "x".into(),
                    "-y".into(),
                    format!("-o{}", dest_dir.display()),
                    archive.display().to_string(),
                ],
                None,
            )?;
            Ok(count_files(dest_dir))
        }
        ArchiveFormat::Rar => {
            run_tool(
                "unrar",
                &[
                    "x".into(),
                    "-o+".into(),
                    archive.display().to_string(),
                    format!("{}/", dest_dir.display()),
                ],
                None,
            )?;
            Ok(count_files(dest_dir))
        }
        ArchiveFormat::Gz | ArchiveFormat::Xz | ArchiveFormat::Bz2 => {
            let tool = match format {
                ArchiveFormat::Gz => "gzip",
                ArchiveFormat::Xz => "xz",
                _ => "bzip2",
            };
            let stem = archive
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "extracted".into());
            let out_path = unique_sibling(&dest_dir.join(stem));
            let data = run_tool_bytes(tool, &["-dc", &archive.display().to_string()])?;
            std::fs::write(&out_path, data).map_err(|e| e.to_string())?;
            Ok(1)
        }
        _ => {
            run_tool(
                "tar",
                &[
                    "-xf".into(),
                    archive.display().to_string(),
                    "-C".into(),
                    dest_dir.display().to_string(),
                ],
                None,
            )?;
            Ok(count_files(dest_dir))
        }
    }
}

fn run_tool_bytes(tool: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    if !tool_available(tool) {
        return Err(format!("tool-missing:{tool}"));
    }
    let output = Command::new(tool)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{tool}: {e}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(format!("{tool} failed"))
    }
}

fn count_files(dir: &Path) -> usize {
    let mut count = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        if let Ok(read) = std::fs::read_dir(&current) {
            for entry in read.flatten() {
                if entry.path().is_dir() {
                    stack.push(entry.path());
                } else {
                    count += 1;
                }
            }
        }
    }
    count
}

fn extract_zip(archive: &Path, dest_dir: &Path) -> Result<usize, String> {
    let file = std::fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip_archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut written = 0;
    for i in 0..zip_archive.len() {
        let mut entry = zip_archive.by_index(i).map_err(|e| e.to_string())?;
        let entry_name = entry.name().map(|n| n.into_owned()).unwrap_or_default();
        let Some(target) = safe_join(dest_dir, &entry_name) else {
            continue; // traversal attempt: skip, never write outside
        };
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut out = std::fs::File::create(&target).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            written += 1;
        }
    }
    Ok(written)
}

fn extract_tar<R: Read>(reader: R, dest_dir: &Path) -> Result<usize, String> {
    let dest = dest_dir.to_path_buf();
    let mut written = 0usize;
    read_tar_headers(reader, usize::MAX, |name, _size, data| {
        let Some(target) = safe_join(&dest, name) else {
            std::io::copy(data, &mut std::io::sink()).map_err(|e| e.to_string())?;
            return Ok(());
        };
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(data, &mut out).map_err(|e| e.to_string())?;
        written += 1;
        Ok(())
    })?;
    Ok(written)
}

/// Extract each archive into its own folder beside it (named after the
/// archive stem). Returns (archive, files written) per archive.
pub fn extract_each_to_folder(archives: &[PathBuf]) -> Vec<(PathBuf, Result<usize, String>)> {
    archives
        .iter()
        .map(|archive| {
            let parent = archive.parent().map(Path::to_path_buf).unwrap_or_default();
            let name = archive
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let stem = name
                .strip_suffix(".tar.gz")
                .or_else(|| name.strip_suffix(".tar.xz"))
                .or_else(|| name.strip_suffix(".tar.bz2"))
                .or_else(|| name.strip_suffix(".tar.zst"))
                .map(str::to_owned)
                .unwrap_or_else(|| stem_and_ext(&name).0);
            let dest = unique_sibling(&parent.join(stem));
            let result = extract_archive(archive, &dest);
            (archive.clone(), result)
        })
        .collect()
}

/// Compress `paths` into `dest` (format from its suffix). Zip is written
/// natively; tar family via system `tar` when present, else native tar.gz.
pub fn compress_paths(paths: &[PathBuf], dest: &Path) -> Result<PathBuf, String> {
    if paths.is_empty() {
        return Err("nothing-selected".into());
    }
    let format = archive_format(dest).ok_or_else(|| "unknown-archive-format".to_owned())?;
    let dest = unique_sibling(dest);
    match format {
        ArchiveFormat::Zip => {
            write_zip(paths, &dest)?;
        }
        ArchiveFormat::TarGz if !tool_available("tar") => {
            write_tar_gz(paths, &dest)?;
        }
        ArchiveFormat::SevenZip => {
            let mut args = vec!["a".to_owned(), dest.display().to_string()];
            args.extend(paths.iter().map(|p| p.display().to_string()));
            run_tool("7z", &args, None)?;
        }
        ArchiveFormat::Rar => return Err("tool-missing:rar".into()),
        _ => {
            // tar family through system tar, paths relative to common parent.
            let parent = paths[0].parent().map(Path::to_path_buf).unwrap_or_default();
            let mut args = vec![
                "-caf".to_owned(),
                dest.display().to_string(),
                "-C".to_owned(),
                parent.display().to_string(),
            ];
            for path in paths {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                args.push(name);
            }
            run_tool("tar", &args, None)?;
        }
    }
    Ok(dest)
}

fn collect_files(paths: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    for path in paths {
        let base = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if path.is_dir() {
            let mut stack = vec![(path.clone(), base)];
            while let Some((dir, rel)) = stack.pop() {
                if let Ok(read) = std::fs::read_dir(&dir) {
                    for entry in read.flatten() {
                        let child_rel = format!("{rel}/{}", entry.file_name().to_string_lossy());
                        if entry.path().is_dir() {
                            stack.push((entry.path(), child_rel));
                        } else {
                            out.push((entry.path(), child_rel));
                        }
                    }
                }
            }
        } else if path.is_file() {
            out.push((path.clone(), base));
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

fn write_zip(paths: &[PathBuf], dest: &Path) -> Result<(), String> {
    let file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (path, name) in collect_files(paths) {
        writer
            .start_file(&name, options)
            .map_err(|e| e.to_string())?;
        let mut source = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        std::io::copy(&mut source, &mut writer).map_err(|e| e.to_string())?;
    }
    writer.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn write_tar_gz(paths: &[PathBuf], dest: &Path) -> Result<(), String> {
    let file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
    for (path, name) in collect_files(paths) {
        let data = std::fs::read(&path).map_err(|e| e.to_string())?;
        let mut header = [0u8; 512];
        let name_bytes = name.as_bytes();
        let take = name_bytes.len().min(100);
        header[..take].copy_from_slice(&name_bytes[..take]);
        let fields: [(usize, usize, String); 4] = [
            (100, 8, format!("{:07o}\0", 0o644)),
            (108, 8, format!("{:07o}\0", 0)),
            (116, 8, format!("{:07o}\0", 0)),
            (124, 12, format!("{:011o}\0", data.len())),
        ];
        for (offset, len, value) in fields {
            header[offset..offset + len.min(value.len())]
                .copy_from_slice(&value.as_bytes()[..len.min(value.len())]);
        }
        header[136..148].copy_from_slice(b"00000000000\0");
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        for byte in &mut header[148..156] {
            *byte = b' ';
        }
        let checksum: u32 = header.iter().map(|b| u32::from(*b)).sum();
        header[148..156].copy_from_slice(format!("{checksum:06o}\0 ").as_bytes());
        encoder.write_all(&header).map_err(|e| e.to_string())?;
        encoder.write_all(&data).map_err(|e| e.to_string())?;
        let pad = (512 - (data.len() % 512)) % 512;
        encoder
            .write_all(&vec![0u8; pad])
            .map_err(|e| e.to_string())?;
    }
    encoder.write_all(&[0u8; 1024]).map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// 3) Bulk rename
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RenameCase {
    #[default]
    Keep,
    Lower,
    Upper,
    Title,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NumberPosition {
    #[default]
    Suffix,
    Prefix,
    ReplaceName,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RenameScope {
    /// Only the stem (before the extension).
    #[default]
    Name,
    /// Stem + extension together.
    Whole,
    /// Only the extension.
    Extension,
}

#[derive(Clone, Debug, Default)]
pub struct BulkRenameSpec {
    pub find: String,
    pub replace: String,
    /// Treat `find` as a regular expression (`$1` groups in replace).
    pub regex: bool,
    pub prefix: String,
    pub suffix: String,
    pub case: RenameCase,
    pub scope: RenameScope,
    pub numbering: bool,
    pub number_start: u64,
    pub number_step: u64,
    pub number_pad: usize,
    pub number_position: NumberPosition,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenamePlanItem {
    pub from: PathBuf,
    pub to: PathBuf,
    pub changed: bool,
    /// Why this item cannot be renamed (collision, invalid name…).
    pub problem: Option<String>,
}

fn apply_case(text: &str, case: RenameCase) -> String {
    match case {
        RenameCase::Keep => text.to_owned(),
        RenameCase::Lower => text.to_lowercase(),
        RenameCase::Upper => text.to_uppercase(),
        RenameCase::Title => text
            .split_whitespace()
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    Some(first) => {
                        first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
                    }
                    None => String::new(),
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Plan a bulk rename. Pure: no filesystem writes. Collisions (with each
/// other or with untouched siblings) and invalid names are flagged per item.
pub fn plan_bulk_rename(paths: &[PathBuf], spec: &BulkRenameSpec) -> Vec<RenamePlanItem> {
    let regex = if spec.regex && !spec.find.is_empty() {
        regex::Regex::new(&spec.find).ok()
    } else {
        None
    };
    let regex_invalid = spec.regex && !spec.find.is_empty() && regex.is_none();
    let mut planned: Vec<RenamePlanItem> = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (stem, ext) = stem_and_ext(&name);
        let transform = |text: &str| -> String {
            let mut out = text.to_owned();
            if !spec.find.is_empty() {
                out = match &regex {
                    Some(re) => re.replace_all(&out, spec.replace.as_str()).into_owned(),
                    None if regex_invalid => out,
                    None => out.replace(&spec.find, &spec.replace),
                };
            }
            apply_case(&out, spec.case)
        };
        let number = if spec.numbering {
            let value = spec
                .number_start
                .saturating_add(spec.number_step.saturating_mul(index as u64));
            format!("{:0>width$}", value, width = spec.number_pad.max(1))
        } else {
            String::new()
        };
        let (new_stem, new_ext) = match spec.scope {
            RenameScope::Name => (transform(&stem), ext.clone()),
            RenameScope::Extension => (stem.clone(), transform(&ext)),
            RenameScope::Whole => {
                let whole = transform(&name);
                stem_and_ext(&whole)
            }
        };
        let mut final_stem = format!("{}{new_stem}{}", spec.prefix, spec.suffix);
        if spec.numbering {
            final_stem = match spec.number_position {
                NumberPosition::Suffix => format!("{final_stem}{number}"),
                NumberPosition::Prefix => format!("{number}{final_stem}"),
                NumberPosition::ReplaceName => number.clone(),
            };
        }
        let new_name = if new_ext.is_empty() {
            final_stem
        } else {
            format!("{final_stem}.{new_ext}")
        };
        let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let to = parent.join(&new_name);
        let problem = if regex_invalid {
            Some("invalid-regex".to_owned())
        } else if new_name.trim().is_empty()
            || new_name.contains(['/', '\\'])
            || new_name == "."
            || new_name == ".."
        {
            Some("invalid-name".to_owned())
        } else {
            None
        };
        planned.push(RenamePlanItem {
            changed: to != *path,
            from: path.clone(),
            to,
            problem,
        });
    }
    // Collision pass: two items targeting one name, or a target that exists
    // and is not itself being renamed away.
    let sources: std::collections::HashSet<PathBuf> =
        planned.iter().map(|item| item.from.clone()).collect();
    let mut seen: std::collections::HashMap<PathBuf, usize> = std::collections::HashMap::new();
    for item in &planned {
        *seen.entry(item.to.clone()).or_default() += 1;
    }
    for item in &mut planned {
        if item.problem.is_some() || !item.changed {
            continue;
        }
        if seen.get(&item.to).copied().unwrap_or(0) > 1 {
            item.problem = Some("duplicate-target".into());
        } else if item.to.exists() && !sources.contains(&item.to) {
            item.problem = Some("target-exists".into());
        }
    }
    planned
}

/// Apply a plan with rollback: everything first moves to a unique temporary
/// name, then to its final name; on any failure the completed steps are
/// reversed. Returns how many items were renamed.
pub fn apply_bulk_rename(plan: &[RenamePlanItem]) -> Result<usize, String> {
    let active: Vec<&RenamePlanItem> = plan
        .iter()
        .filter(|item| item.changed && item.problem.is_none())
        .collect();
    if plan
        .iter()
        .any(|item| item.problem.is_some() && item.changed)
    {
        return Err("plan-has-problems".into());
    }
    let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new(); // (temp, final)
    let rollback = |staged: &[(PathBuf, PathBuf)], done_final: usize| {
        for (temp, final_path) in staged.iter().take(done_final) {
            let _ = std::fs::rename(final_path, temp);
        }
        for (index, (temp, _)) in staged.iter().enumerate() {
            let _ = std::fs::rename(temp, &active[index].from);
        }
    };
    for (index, item) in active.iter().enumerate() {
        let parent = item
            .from
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let temp = parent.join(format!(".dalil-rename-{}-{index}", std::process::id()));
        if let Err(error) = std::fs::rename(&item.from, &temp) {
            rollback(&staged, 0);
            return Err(format!("{}: {error}", item.from.display()));
        }
        staged.push((temp, item.to.clone()));
    }
    for (index, (temp, final_path)) in staged.iter().enumerate() {
        if let Err(error) = std::fs::rename(temp, final_path) {
            rollback(&staged, index);
            return Err(format!("{}: {error}", final_path.display()));
        }
    }
    Ok(active.len())
}

// ---------------------------------------------------------------------------
// 4) Custom actions, Send To, Templates
// ---------------------------------------------------------------------------

/// One user-defined context-menu action (Thunar UCA compatible semantics).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomAction {
    pub name: String,
    /// Shell command with placeholders %f %F %d %n %N %%.
    pub command: String,
    /// Extensions it applies to (empty = all). No leading dot.
    pub extensions: Vec<String>,
    /// Apply to folders.
    pub folders: bool,
    /// Apply to files.
    pub files: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomActions {
    pub actions: Vec<CustomAction>,
}

impl CustomAction {
    pub fn matches(&self, path: &Path) -> bool {
        let is_dir = path.is_dir();
        if is_dir && !self.folders {
            return false;
        }
        if !is_dir && !self.files {
            return false;
        }
        if self.extensions.is_empty() {
            return true;
        }
        let ext = extension_of(path);
        self.extensions
            .iter()
            .any(|e| e.trim_start_matches('.').eq_ignore_ascii_case(&ext) || e == "*")
    }
}

impl CustomActions {
    pub fn matching(&self, paths: &[PathBuf]) -> Vec<&CustomAction> {
        self.actions
            .iter()
            .filter(|action| !paths.is_empty() && paths.iter().all(|p| action.matches(p)))
            .collect()
    }
    pub fn upsert(&mut self, action: CustomAction) {
        if let Some(existing) = self
            .actions
            .iter_mut()
            .find(|a| a.name.eq_ignore_ascii_case(&action.name))
        {
            *existing = action;
        } else {
            self.actions.push(action);
        }
    }
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.actions.len();
        self.actions.retain(|a| !a.name.eq_ignore_ascii_case(name));
        self.actions.len() != before
    }
}

/// Expand placeholders: %f first file, %F all files, %d first file's
/// folder, %n first file name, %N all names, %% a literal %. Every path is
/// shell-escaped; the command itself is the user's own.
pub fn expand_action_command(command: &str, paths: &[PathBuf]) -> String {
    let first = paths.first().cloned().unwrap_or_default();
    let folder = first.parent().map(Path::to_path_buf).unwrap_or_default();
    let name_of = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let mut out = String::with_capacity(command.len());
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('f') => out.push_str(&shell_escape(&first.display().to_string())),
            Some('F') => out.push_str(
                &paths
                    .iter()
                    .map(|p| shell_escape(&p.display().to_string()))
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            Some('d') => out.push_str(&shell_escape(&folder.display().to_string())),
            Some('n') => out.push_str(&shell_escape(&name_of(&first))),
            Some('N') => out.push_str(
                &paths
                    .iter()
                    .map(|p| shell_escape(&name_of(p)))
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            Some('%') => out.push('%'),
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }
    out
}

/// Run a custom action through the user's shell, detached.
pub fn run_custom_action(action: &CustomAction, paths: &[PathBuf]) -> Result<String, String> {
    let expanded = expand_action_command(&action.command, paths);
    let cwd = paths
        .first()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg(&expanded)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd {
        command.current_dir(dir);
    }
    let output = command.output().map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Import legacy Thunar UCA `actions.xml` (the subset Dalil/Lunar used).
pub fn import_legacy_actions(xml: &str) -> Vec<CustomAction> {
    let mut actions = Vec::new();
    for block in xml.split("<action>").skip(1) {
        let Some(block) = block.split("</action>").next() else {
            continue;
        };
        let tag = |name: &str| -> Option<String> {
            let open = format!("<{name}>");
            let close = format!("</{name}>");
            let start = block.find(&open)? + open.len();
            let end = block[start..].find(&close)? + start;
            Some(xml_unescape(block[start..end].trim()))
        };
        let Some(name) = tag("name") else { continue };
        let Some(command) = tag("command") else {
            continue;
        };
        let patterns = tag("patterns").unwrap_or_default();
        let extensions = patterns
            .split(';')
            .map(|p| p.trim().trim_start_matches("*.").trim_start_matches('.'))
            .filter(|p| !p.is_empty() && *p != "*")
            .map(str::to_owned)
            .collect();
        actions.push(CustomAction {
            name,
            command,
            extensions,
            folders: block.contains("<directories/>"),
            files: !block.contains("<directories/>")
                || block.contains("<other-files/>")
                || block.contains("<text-files/>")
                || block.contains("<image-files/>")
                || block.contains("<audio-files/>")
                || block.contains("<video-files/>"),
        });
    }
    actions
}

fn xml_unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

pub fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Where "Send To" can deliver the selection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendToTarget {
    /// Copy into a folder (Desktop, Downloads, Home, a drive…).
    CopyTo(PathBuf),
    /// Create symlinks on the Desktop.
    DesktopLink,
    /// Attach to a new mail (xdg-email) when available.
    Email,
    /// Bluetooth send (blueman-sendto) when available.
    Bluetooth,
}

pub fn send_to_targets(home: &Path) -> Vec<(String, SendToTarget)> {
    let places = xdg_places(home);
    let mut targets = Vec::new();
    for place in &places {
        if matches!(
            place.key.as_str(),
            "desktop" | "downloads" | "documents" | "home"
        ) && place.path.is_dir()
        {
            targets.push((
                place.label.clone(),
                SendToTarget::CopyTo(place.path.clone()),
            ));
        }
    }
    targets.push(("Desktop (link)".into(), SendToTarget::DesktopLink));
    if tool_available("xdg-email") {
        targets.push(("Email".into(), SendToTarget::Email));
    }
    if tool_available("blueman-sendto") {
        targets.push(("Bluetooth".into(), SendToTarget::Bluetooth));
    }
    targets
}

pub fn send_to(paths: &[PathBuf], target: &SendToTarget, home: &Path) -> Result<String, String> {
    match target {
        SendToTarget::CopyTo(dir) => {
            let mut copied = 0;
            for path in paths {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let dest = unique_sibling(&dir.join(name));
                copy_recursive(path, &dest)?;
                copied += 1;
            }
            Ok(format!("{copied}"))
        }
        SendToTarget::DesktopLink => {
            let desktop = xdg_places(home)
                .into_iter()
                .find(|p| p.key == "desktop")
                .map(|p| p.path)
                .unwrap_or_else(|| home.join("Desktop"));
            std::fs::create_dir_all(&desktop).map_err(|e| e.to_string())?;
            let mut made = 0;
            for path in paths {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let dest = unique_sibling(&desktop.join(name));
                #[cfg(unix)]
                std::os::unix::fs::symlink(path, &dest).map_err(|e| e.to_string())?;
                #[cfg(not(unix))]
                copy_recursive(path, &dest)?;
                made += 1;
            }
            Ok(format!("{made}"))
        }
        SendToTarget::Email => {
            let mut args = Vec::new();
            for path in paths {
                args.push("--attach".to_owned());
                args.push(path.display().to_string());
            }
            run_tool("xdg-email", &args, None)?;
            Ok("email".into())
        }
        SendToTarget::Bluetooth => {
            let args: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
            run_tool("blueman-sendto", &args, None)?;
            Ok("bluetooth".into())
        }
    }
}

pub fn copy_recursive(source: &Path, dest: &Path) -> Result<(), String> {
    if source.is_dir() {
        std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
        for entry in std::fs::read_dir(source)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            copy_recursive(&entry.path(), &dest.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(source, dest).map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Templates from `~/Templates` (XDG templates dir when configured).
pub fn list_templates(home: &Path) -> Vec<PathBuf> {
    let dir = xdg_places(home)
        .into_iter()
        .find(|p| p.key == "templates")
        .map(|p| p.path)
        .unwrap_or_else(|| home.join("Templates"));
    let mut templates: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|read| {
            read.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    !p.file_name()
                        .map(|n| n.to_string_lossy().starts_with('.'))
                        .unwrap_or(true)
                })
                .collect()
        })
        .unwrap_or_default();
    templates.sort();
    templates
}

/// Create a new file/folder in `dir` from a template (copy, uniquified).
pub fn create_from_template(template: &Path, dir: &Path) -> Result<PathBuf, String> {
    let name = template
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "New".into());
    let dest = unique_sibling(&dir.join(name));
    copy_recursive(template, &dest)?;
    Ok(dest)
}

// ---------------------------------------------------------------------------
// 5) Git badges + branch
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitInfo {
    pub root: PathBuf,
    pub branch: String,
    /// Absolute path -> badge letter (M modified, A added, D deleted,
    /// U untracked, R renamed). Parent folders of changed files are M.
    pub badges: BTreeMap<PathBuf, char>,
}

impl GitInfo {
    pub fn badge_for(&self, path: &Path) -> Option<char> {
        self.badges.get(path).copied()
    }
}

/// Branch name without spawning git: walk up to `.git` (dir or gitdir file).
pub fn git_branch_of(dir: &Path) -> Option<(PathBuf, String)> {
    let mut current = Some(dir);
    while let Some(candidate) = current {
        let dot_git = candidate.join(".git");
        let git_dir = if dot_git.is_dir() {
            Some(dot_git)
        } else if dot_git.is_file() {
            std::fs::read_to_string(&dot_git).ok().and_then(|text| {
                text.trim()
                    .strip_prefix("gitdir:")
                    .map(|rest| candidate.join(rest.trim()))
            })
        } else {
            None
        };
        if let Some(git_dir) = git_dir {
            let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
            let head = head.trim();
            let branch = head
                .strip_prefix("ref: refs/heads/")
                .map(str::to_owned)
                .unwrap_or_else(|| head.chars().take(8).collect());
            return Some((candidate.to_path_buf(), branch));
        }
        current = candidate.parent();
    }
    None
}

/// Full status for the folder being shown. One `git status` per folder
/// (never per file); branch falls back to reading HEAD when git is absent.
pub fn git_status(dir: &Path) -> Option<GitInfo> {
    let (root, branch) = git_branch_of(dir)?;
    let mut info = GitInfo {
        root: root.clone(),
        branch,
        badges: BTreeMap::new(),
    };
    if tool_available("git") {
        let args = vec![
            "-C".into(),
            root.display().to_string(),
            "status".into(),
            "--porcelain=v1".into(),
            "-b".into(),
            "--untracked-files=normal".into(),
        ];
        if let Ok(out) = run_tool("git", &args, None) {
            parse_git_porcelain(&out, &mut info);
        }
    }
    Some(info)
}

pub fn parse_git_porcelain(out: &str, info: &mut GitInfo) {
    for line in out.lines() {
        if let Some(header) = line.strip_prefix("## ") {
            let branch = header
                .split("...")
                .next()
                .unwrap_or(header)
                .split_whitespace()
                .next()
                .unwrap_or_default();
            if !branch.is_empty() && branch != "HEAD" {
                info.branch = branch.to_owned();
            }
            continue;
        }
        if line.len() < 4 {
            continue;
        }
        let (code, rest) = line.split_at(2);
        let rel = rest.trim_start();
        // Renames: "old -> new"; badge the new path.
        let rel = rel.rsplit(" -> ").next().unwrap_or(rel).trim_matches('"');
        let badge = if code == "??" {
            'U'
        } else if code.contains('D') {
            'D'
        } else if code.contains('R') {
            'R'
        } else if code.contains('A') {
            'A'
        } else {
            'M'
        };
        let absolute = info.root.join(rel);
        info.badges.insert(absolute.clone(), badge);
        // Parent folders up to (not including) the root show M.
        let mut parent = absolute.parent().map(Path::to_path_buf);
        while let Some(dir) = parent {
            if dir == info.root {
                break;
            }
            info.badges.entry(dir.clone()).or_insert('M');
            parent = dir.parent().map(Path::to_path_buf);
        }
    }
}

// ---------------------------------------------------------------------------
// 6) Convert To + PDF tools + compress media to a target size
// ---------------------------------------------------------------------------

/// Target extensions offered for a source file, grouped by kind.
pub fn convert_targets(path: &Path) -> Vec<&'static str> {
    let ext = extension_of(path);
    let kind = preview_kind(path);
    match kind {
        PreviewKind::Image => vec!["png", "jpg", "webp", "bmp", "tiff", "pdf"],
        PreviewKind::Video => vec!["mp4", "mkv", "webm", "mov", "mp3", "gif"],
        PreviewKind::Audio => vec!["mp3", "flac", "ogg", "opus", "wav", "m4a"],
        PreviewKind::Pdf => vec!["png", "jpg", "txt"],
        PreviewKind::Markdown => vec!["html", "pdf", "docx", "txt"],
        _ => match ext.as_str() {
            "docx" | "odt" | "rtf" | "doc" => vec!["pdf", "odt", "docx", "txt", "html"],
            "xlsx" | "ods" | "csv" => vec!["pdf", "xlsx", "ods", "csv"],
            "pptx" | "odp" => vec!["pdf", "pptx", "odp"],
            "epub" | "mobi" | "azw3" => vec!["epub", "mobi", "pdf", "txt"],
            "html" | "htm" => vec!["pdf", "md", "txt", "docx"],
            "txt" => vec!["pdf", "md", "html", "docx"],
            _ => vec![],
        },
    }
    .into_iter()
    .filter(|target| *target != ext)
    .collect()
}

/// Which system tool a conversion needs (named in the UI notice when absent).
pub fn convert_tool_for(path: &Path, target_ext: &str) -> &'static str {
    let ext = extension_of(path);
    let kind = preview_kind(path);
    match (kind, target_ext) {
        (PreviewKind::Video | PreviewKind::Audio, _) => "ffmpeg",
        (PreviewKind::Image, "pdf") => "convert",
        (PreviewKind::Image, _) => "convert",
        (PreviewKind::Pdf, "png" | "jpg") => "gs",
        (PreviewKind::Pdf, "txt") => "pdftotext",
        (PreviewKind::Markdown, _) => "pandoc",
        _ if matches!(
            ext.as_str(),
            "docx" | "odt" | "rtf" | "doc" | "xlsx" | "ods" | "pptx" | "odp" | "csv"
        ) =>
        {
            "libreoffice"
        }
        _ if matches!(ext.as_str(), "epub" | "mobi" | "azw3") => "ebook-convert",
        _ => "pandoc",
    }
}

/// Convert one file beside itself. Errors are `tool-missing:<name>` when the
/// needed system tool is not installed — nothing heavy is ever bundled.
pub fn convert_file(path: &Path, target_ext: &str) -> Result<PathBuf, String> {
    let tool = convert_tool_for(path, target_ext);
    if !tool_available(tool) && !(tool == "convert" && tool_available("magick")) {
        return Err(format!("tool-missing:{tool}"));
    }
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = stem_and_ext(
        &path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )
    .0;
    let dest = unique_sibling(&parent.join(format!("{stem}.{target_ext}")));
    let src = path.display().to_string();
    let dst = dest.display().to_string();
    match tool {
        "ffmpeg" => {
            run_tool(
                "ffmpeg",
                &["-y".into(), "-i".into(), src, dst.clone()],
                None,
            )?;
        }
        "convert" => {
            let binary = if tool_available("magick") {
                "magick"
            } else {
                "convert"
            };
            run_tool(binary, &[src, dst.clone()], None)?;
        }
        "gs" => {
            // PDF first pages to images: page pattern %d when many pages.
            let pattern = parent.join(format!("{stem}-%d.{target_ext}"));
            let device = if target_ext == "jpg" {
                "jpeg"
            } else {
                "png16m"
            };
            run_tool(
                "gs",
                &[
                    "-dBATCH".into(),
                    "-dNOPAUSE".into(),
                    format!("-sDEVICE={device}"),
                    "-r150".into(),
                    format!("-sOutputFile={}", pattern.display()),
                    src,
                ],
                None,
            )?;
            let first = parent.join(format!("{stem}-1.{target_ext}"));
            return Ok(if first.exists() { first } else { dest });
        }
        "pdftotext" => {
            run_tool("pdftotext", &[src, dst.clone()], None)?;
        }
        "libreoffice" => {
            run_tool(
                "libreoffice",
                &[
                    "--headless".into(),
                    "--convert-to".into(),
                    target_ext.to_owned(),
                    "--outdir".into(),
                    parent.display().to_string(),
                    src,
                ],
                None,
            )?;
            // LibreOffice names the output itself; find what it produced.
            let produced = parent.join(format!("{stem}.{target_ext}"));
            if produced.exists() {
                return Ok(produced);
            }
            return Err("libreoffice produced no output".into());
        }
        "ebook-convert" => {
            run_tool("ebook-convert", &[src, dst.clone()], None)?;
        }
        _ => {
            // pandoc (markdown / html / txt family)
            run_tool("pandoc", &[src, "-o".into(), dst.clone()], None)?;
        }
    }
    if dest.exists() {
        Ok(dest)
    } else {
        Err(format!("{tool} produced no output"))
    }
}

/// Merge PDFs into one (Ghostscript).
pub fn pdf_merge(pdfs: &[PathBuf], dest: &Path) -> Result<PathBuf, String> {
    if pdfs.len() < 2 {
        return Err("need-two-pdfs".into());
    }
    if !tool_available("gs") {
        return Err("tool-missing:gs".into());
    }
    let dest = unique_sibling(dest);
    let mut args = vec![
        "-dBATCH".to_owned(),
        "-dNOPAUSE".to_owned(),
        "-sDEVICE=pdfwrite".to_owned(),
        format!("-sOutputFile={}", dest.display()),
    ];
    args.extend(pdfs.iter().map(|p| p.display().to_string()));
    run_tool("gs", &args, None)?;
    Ok(dest)
}

/// Split a PDF into one PDF per page beside it. Returns page files.
pub fn pdf_split(pdf: &Path) -> Result<Vec<PathBuf>, String> {
    if !tool_available("gs") {
        return Err("tool-missing:gs".into());
    }
    let pages = pdf_page_count(pdf).unwrap_or(1);
    let parent = pdf.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = stem_and_ext(
        &pdf.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )
    .0;
    let mut out = Vec::new();
    for page in 1..=pages {
        let dest = unique_sibling(&parent.join(format!("{stem}-p{page}.pdf")));
        run_tool(
            "gs",
            &[
                "-dBATCH".into(),
                "-dNOPAUSE".into(),
                "-sDEVICE=pdfwrite".into(),
                format!("-dFirstPage={page}"),
                format!("-dLastPage={page}"),
                format!("-sOutputFile={}", dest.display()),
                pdf.display().to_string(),
            ],
            None,
        )?;
        out.push(dest);
    }
    Ok(out)
}

/// Compress a PDF with a Ghostscript preset (screen/ebook/printer/prepress).
pub fn pdf_compress(pdf: &Path, preset: &str) -> Result<PathBuf, String> {
    if !tool_available("gs") {
        return Err("tool-missing:gs".into());
    }
    let parent = pdf.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = stem_and_ext(
        &pdf.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )
    .0;
    let dest = unique_sibling(&parent.join(format!("{stem}-compressed.pdf")));
    run_tool(
        "gs",
        &[
            "-dBATCH".into(),
            "-dNOPAUSE".into(),
            "-sDEVICE=pdfwrite".into(),
            "-dCompatibilityLevel=1.6".into(),
            format!("-dPDFSETTINGS=/{preset}"),
            format!("-sOutputFile={}", dest.display()),
            pdf.display().to_string(),
        ],
        None,
    )?;
    Ok(dest)
}

/// Video bitrate (bits/s) that lands near `target_bytes` for `duration`.
pub fn video_bitrate_for_target(target_bytes: u64, duration_secs: f64) -> u64 {
    if duration_secs <= 0.0 {
        return 800_000;
    }
    // Reserve ~128 kb/s audio + 3% container overhead.
    let total_bps = (target_bytes as f64 * 8.0 / duration_secs) as u64;
    total_bps.saturating_sub(128_000).saturating_mul(97) / 100
}

/// Compress a video toward a target size with ffmpeg (two-pass when the
/// first pass overshoots by more than 15%).
pub fn compress_video_to_size(path: &Path, target_bytes: u64) -> Result<PathBuf, String> {
    if !tool_available("ffmpeg") {
        return Err("tool-missing:ffmpeg".into());
    }
    let duration = media_duration_secs(path).ok_or("unknown-duration")?;
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = stem_and_ext(
        &path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )
    .0;
    let dest = unique_sibling(&parent.join(format!("{stem}-small.mp4")));
    let mut bitrate = video_bitrate_for_target(target_bytes, duration).max(50_000);
    for _attempt in 0..2 {
        run_tool(
            "ffmpeg",
            &[
                "-y".into(),
                "-i".into(),
                path.display().to_string(),
                "-c:v".into(),
                "libx264".into(),
                "-b:v".into(),
                bitrate.to_string(),
                "-maxrate".into(),
                bitrate.to_string(),
                "-bufsize".into(),
                (bitrate * 2).to_string(),
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "128k".into(),
                dest.display().to_string(),
            ],
            None,
        )?;
        let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
        if size <= target_bytes.saturating_mul(115) / 100 || size == 0 {
            break;
        }
        bitrate = (bitrate as f64 * target_bytes as f64 / size as f64 * 0.95) as u64;
    }
    Ok(dest)
}

/// Compress an image toward a target size: JPEG quality binary search via
/// ImageMagick (or ffmpeg), downscaling when quality alone is not enough.
pub fn compress_image_to_size(path: &Path, target_bytes: u64) -> Result<PathBuf, String> {
    let binary = if tool_available("magick") {
        "magick"
    } else if tool_available("convert") {
        "convert"
    } else if tool_available("ffmpeg") {
        "ffmpeg"
    } else {
        return Err("tool-missing:convert".into());
    };
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = stem_and_ext(
        &path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )
    .0;
    let dest = unique_sibling(&parent.join(format!("{stem}-small.jpg")));
    let mut scale = 100u32;
    for _round in 0..4 {
        let (mut lo, mut hi) = (5u32, 95u32);
        let mut best: Option<u64> = None;
        for _ in 0..6 {
            let quality = (lo + hi) / 2;
            if binary == "ffmpeg" {
                run_tool(
                    "ffmpeg",
                    &[
                        "-y".into(),
                        "-i".into(),
                        path.display().to_string(),
                        "-vf".into(),
                        format!("scale=iw*{scale}/100:-2"),
                        "-q:v".into(),
                        ((100 - quality) / 3).max(2).to_string(),
                        dest.display().to_string(),
                    ],
                    None,
                )?;
            } else {
                run_tool(
                    binary,
                    &[
                        path.display().to_string(),
                        "-resize".into(),
                        format!("{scale}%"),
                        "-quality".into(),
                        quality.to_string(),
                        dest.display().to_string(),
                    ],
                    None,
                )?;
            }
            let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
            if size <= target_bytes {
                best = Some(size);
                lo = quality + 1;
            } else {
                hi = quality.saturating_sub(1);
            }
            if lo > hi {
                break;
            }
        }
        if best.is_some() {
            return Ok(dest);
        }
        scale = scale * 3 / 4;
        if scale < 10 {
            break;
        }
    }
    Ok(dest)
}

/// Parse a human size like `10mb`, `500kb`, `2gb`, `1048576`.
pub fn parse_target_size(text: &str) -> Option<u64> {
    let text = text.trim().to_ascii_lowercase().replace(' ', "");
    let (number, multiplier) = if let Some(n) = text.strip_suffix("gb") {
        (n, 1024u64 * 1024 * 1024)
    } else if let Some(n) = text.strip_suffix("mb") {
        (n, 1024 * 1024)
    } else if let Some(n) = text.strip_suffix("kb") {
        (n, 1024)
    } else if let Some(n) = text.strip_suffix('b') {
        (n, 1)
    } else {
        (text.as_str(), 1)
    };
    let value: f64 = number.parse().ok()?;
    (value > 0.0).then_some((value * multiplier as f64) as u64)
}

// ---------------------------------------------------------------------------
// 7) LAN HTTP folder sharing (read/download only)
// ---------------------------------------------------------------------------

/// A running share server. Dropping or `stop()` ends it.
pub struct ShareServer {
    pub root: PathBuf,
    pub port: u16,
    pub url: String,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl ShareServer {
    /// Start serving `root` read-only on the LAN. Tries ports 8765–8775,
    /// then an ephemeral port. GET only; POST is refused; paths cannot
    /// escape the shared root. No authentication — the UI warns clearly.
    pub fn start(root: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|e| format!("share root: {e}"))?;
        if !root.is_dir() {
            return Err("share root is not a folder".into());
        }
        let mut listener = None;
        for port in 8765..=8775u16 {
            if let Ok(bound) = std::net::TcpListener::bind(("0.0.0.0", port)) {
                listener = Some(bound);
                break;
            }
        }
        let listener = match listener {
            Some(bound) => bound,
            None => std::net::TcpListener::bind(("0.0.0.0", 0))
                .map_err(|e| format!("share bind: {e}"))?,
        };
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_thread = stop.clone();
        let root_thread = root.clone();
        let handle = std::thread::spawn(move || {
            while !stop_thread.load(std::sync::atomic::Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let root = root_thread.clone();
                        std::thread::spawn(move || handle_share_request(stream, &root));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(_) => break,
                }
            }
        });
        let host = lan_ip().unwrap_or_else(|| "127.0.0.1".into());
        Ok(Self {
            url: format!("http://{host}:{port}/"),
            root,
            port,
            stop,
            handle: Some(handle),
        })
    }

    pub fn stop(mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ShareServer {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Best-effort LAN address (UDP connect trick, no packet is sent).
pub fn lan_ip() -> Option<String> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(value) =
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
        {
            out.push(value);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn handle_share_request(mut stream: std::net::TcpStream, root: &Path) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buffer = [0u8; 8192];
    let read = stream.read(&mut buffer).unwrap_or(0);
    let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
    let mut parts = request.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let raw_path = parts.next().unwrap_or("/");
    let respond = |stream: &mut std::net::TcpStream,
                   status: &str,
                   content_type: &str,
                   body: &[u8]| {
        let header = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(header.as_bytes());
        let _ = stream.write_all(body);
    };
    if method != "GET" && method != "HEAD" {
        respond(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain",
            b"read-only share",
        );
        return;
    }
    let decoded = percent_decode(raw_path.split('?').next().unwrap_or("/"));
    let Some(target) = safe_join(root, decoded.trim_start_matches('/'))
        .or_else(|| (decoded == "/").then(|| root.to_path_buf()))
    else {
        respond(&mut stream, "403 Forbidden", "text/plain", b"forbidden");
        return;
    };
    // Canonical containment check (symlinks inside the share stay inside).
    let Ok(canonical) = target.canonicalize() else {
        respond(&mut stream, "404 Not Found", "text/plain", b"not found");
        return;
    };
    if !canonical.starts_with(root) {
        respond(&mut stream, "403 Forbidden", "text/plain", b"forbidden");
        return;
    }
    if canonical.is_dir() {
        let mut rows = String::new();
        if canonical != root {
            rows.push_str("<li><a href=\"../\">../</a></li>");
        }
        let mut entries: Vec<_> = std::fs::read_dir(&canonical)
            .map(|read| read.flatten().collect())
            .unwrap_or_default();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_dir = entry.path().is_dir();
            let href = percent_encode(&format!("{name}{}", if is_dir { "/" } else { "" }));
            let size = if is_dir {
                String::new()
            } else {
                entry
                    .metadata()
                    .map(|m| format!(" ({} bytes)", m.len()))
                    .unwrap_or_default()
            };
            rows.push_str(&format!(
                "<li><a href=\"{href}\">{}</a>{size}</li>",
                xml_escape(&name)
            ));
        }
        let title = xml_escape(
            &canonical
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "/".into()),
        );
        let body = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title}</title></head>\
             <body><h1>{title}</h1><ul>{rows}</ul><p>Shared by Dalil (read-only)</p></body></html>"
        );
        respond(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            body.as_bytes(),
        );
    } else {
        match std::fs::read(&canonical) {
            Ok(bytes) => {
                let content_type = match extension_of(&canonical).as_str() {
                    "html" => "text/html; charset=utf-8",
                    "txt" | "md" | "log" => "text/plain; charset=utf-8",
                    "png" => "image/png",
                    "jpg" | "jpeg" => "image/jpeg",
                    "gif" => "image/gif",
                    "webp" => "image/webp",
                    "svg" => "image/svg+xml",
                    "pdf" => "application/pdf",
                    "mp4" => "video/mp4",
                    "mp3" => "audio/mpeg",
                    "json" => "application/json",
                    _ => "application/octet-stream",
                };
                if method == "HEAD" {
                    respond(&mut stream, "200 OK", content_type, &[]);
                } else {
                    respond(&mut stream, "200 OK", content_type, &bytes);
                }
            }
            Err(_) => respond(&mut stream, "404 Not Found", "text/plain", b"not found"),
        }
    }
}

// ---------------------------------------------------------------------------
// 8) Tracker indexed search (optional backend, name-search fallback)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchBackend {
    Tracker,
    Fallback,
}

/// The Tracker CLI present on this machine, if any.
pub fn tracker_cli() -> Option<&'static str> {
    ["tracker3", "tracker", "localsearch"]
        .into_iter()
        .find(|tool| tool_available(tool))
}

pub fn search_backend() -> SearchBackend {
    if tracker_cli().is_some() {
        SearchBackend::Tracker
    } else {
        SearchBackend::Fallback
    }
}

/// SPARQL for filename + full-text matches under no root restriction;
/// callers filter to the search root. Query text is escaped.
pub fn tracker_sparql(query: &str, limit: usize) -> String {
    let escaped = query.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "SELECT ?url WHERE {{ ?f a nfo:FileDataObject ; nie:url ?url ; nfo:fileName ?name . \
         FILTER(CONTAINS(LCASE(?name), LCASE(\"{escaped}\"))) }} LIMIT {limit}"
    )
}

/// Parse `tracker3 sparql` output lines into local paths.
pub fn parse_tracker_output(out: &str) -> Vec<PathBuf> {
    out.lines()
        .filter_map(|line| {
            let line = line.trim().trim_matches('"').trim_matches('\'');
            let start = line.find("file://")?;
            let url = line[start..].split_whitespace().next()?;
            Some(PathBuf::from(percent_decode(
                url.trim_start_matches("file://"),
            )))
        })
        .collect()
}

/// Indexed search through Tracker when available. `Err("tool-missing:…")`
/// means: fall back to the built-in recursive name search.
pub fn tracker_search(query: &str, root: &Path, limit: usize) -> Result<Vec<PathBuf>, String> {
    let Some(cli) = tracker_cli() else {
        return Err("tool-missing:tracker3".into());
    };
    let sparql = tracker_sparql(query, limit.saturating_mul(4).max(limit));
    let out = run_tool(cli, &["sparql".into(), "-q".into(), sparql], None)?;
    Ok(parse_tracker_output(&out)
        .into_iter()
        .filter(|path| path.starts_with(root) && path.exists())
        .take(limit)
        .collect())
}

// ---------------------------------------------------------------------------
// 9) Lunar extras: places+badges, GTK bookmarks, recent, media, palette
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub key: String,
    pub label: String,
    pub path: PathBuf,
}

/// XDG user dirs (Home/Desktop/Documents/Downloads/Music/Pictures/Videos/
/// Templates) from `~/.config/user-dirs.dirs`, with English fallbacks.
pub fn xdg_places(home: &Path) -> Vec<Place> {
    let config = home.join(".config/user-dirs.dirs");
    let text = std::fs::read_to_string(&config).unwrap_or_default();
    let lookup = |var: &str, fallback: &str| -> PathBuf {
        for line in text.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix(var)
                && let Some(value) = rest.trim().strip_prefix('=')
            {
                let value = value.trim().trim_matches('"');
                let expanded = value
                    .replace("$HOME", &home.display().to_string())
                    .replace("${HOME}", &home.display().to_string());
                if !expanded.is_empty() && expanded != home.display().to_string() {
                    return PathBuf::from(expanded);
                }
            }
        }
        home.join(fallback)
    };
    vec![
        Place {
            key: "home".into(),
            label: "Home".into(),
            path: home.to_path_buf(),
        },
        Place {
            key: "desktop".into(),
            label: "Desktop".into(),
            path: lookup("XDG_DESKTOP_DIR", "Desktop"),
        },
        Place {
            key: "documents".into(),
            label: "Documents".into(),
            path: lookup("XDG_DOCUMENTS_DIR", "Documents"),
        },
        Place {
            key: "downloads".into(),
            label: "Downloads".into(),
            path: lookup("XDG_DOWNLOAD_DIR", "Downloads"),
        },
        Place {
            key: "music".into(),
            label: "Music".into(),
            path: lookup("XDG_MUSIC_DIR", "Music"),
        },
        Place {
            key: "pictures".into(),
            label: "Pictures".into(),
            path: lookup("XDG_PICTURES_DIR", "Pictures"),
        },
        Place {
            key: "videos".into(),
            label: "Videos".into(),
            path: lookup("XDG_VIDEOS_DIR", "Videos"),
        },
        Place {
            key: "templates".into(),
            label: "Templates".into(),
            path: lookup("XDG_TEMPLATES_DIR", "Templates"),
        },
    ]
}

/// Badge counts for the places sidebar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlaceBadges {
    /// Files in Downloads modified in the last 24 hours.
    pub downloads_recent: usize,
    /// Items in the trash.
    pub trash: usize,
    /// Recent files known to GTK (recently-used.xbel).
    pub recent: usize,
}

pub fn place_badges(home: &Path) -> PlaceBadges {
    let downloads = xdg_places(home)
        .into_iter()
        .find(|p| p.key == "downloads")
        .map(|p| p.path)
        .unwrap_or_else(|| home.join("Downloads"));
    let cutoff = SystemTime::now() - Duration::from_secs(24 * 3600);
    let downloads_recent = std::fs::read_dir(&downloads)
        .map(|read| {
            read.flatten()
                .filter(|entry| {
                    entry
                        .metadata()
                        .and_then(|m| m.modified())
                        .map(|modified| modified >= cutoff)
                        .unwrap_or(false)
                })
                .count()
        })
        .unwrap_or(0);
    let trash_dir = home.join(".local/share/Trash/files");
    let trash = std::fs::read_dir(&trash_dir)
        .map(|read| read.flatten().count())
        .unwrap_or(0);
    PlaceBadges {
        downloads_recent,
        trash,
        recent: recent_files(home, 200).len(),
    }
}

/// GTK bookmarks file shared with Nautilus and friends.
pub fn gtk_bookmarks_path(home: &Path) -> PathBuf {
    home.join(".config/gtk-3.0/bookmarks")
}

/// Read GTK bookmarks: `(path, label)` per line (`file:///path Label`).
pub fn read_gtk_bookmarks(home: &Path) -> Vec<(PathBuf, String)> {
    let text = std::fs::read_to_string(gtk_bookmarks_path(home)).unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            let (uri, label) = match line.split_once(' ') {
                Some((uri, label)) => (uri, label.trim().to_owned()),
                None => (line, String::new()),
            };
            let path = PathBuf::from(percent_decode(uri.trim_start_matches("file://")));
            let label = if label.is_empty() {
                path.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string())
            } else {
                label
            };
            Some((path, label))
        })
        .collect()
}

/// Write the full GTK bookmarks list (atomic-ish: temp + rename).
pub fn write_gtk_bookmarks(home: &Path, bookmarks: &[(PathBuf, String)]) -> Result<(), String> {
    let path = gtk_bookmarks_path(home);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut text = String::new();
    for (target, label) in bookmarks {
        text.push_str(&format!(
            "file://{} {}\n",
            percent_encode(&target.display().to_string()),
            label
        ));
    }
    let temp = path.with_extension("bookmarks.tmp");
    std::fs::write(&temp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, &path).map_err(|e| e.to_string())
}

pub fn add_gtk_bookmark(home: &Path, target: &Path) -> Result<bool, String> {
    let mut bookmarks = read_gtk_bookmarks(home);
    if bookmarks.iter().any(|(p, _)| p == target) {
        return Ok(false);
    }
    let label = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| target.display().to_string());
    bookmarks.push((target.to_path_buf(), label));
    write_gtk_bookmarks(home, &bookmarks)?;
    Ok(true)
}

pub fn remove_gtk_bookmark(home: &Path, target: &Path) -> Result<bool, String> {
    let mut bookmarks = read_gtk_bookmarks(home);
    let before = bookmarks.len();
    bookmarks.retain(|(p, _)| p != target);
    if bookmarks.len() == before {
        return Ok(false);
    }
    write_gtk_bookmarks(home, &bookmarks)?;
    Ok(true)
}

/// Rename a GTK bookmark's label in place (the shared Nautilus file, so
/// the new name sticks across restarts and other file managers).
pub fn rename_gtk_bookmark(home: &Path, target: &Path, label: &str) -> Result<bool, String> {
    let label = label.trim();
    if label.is_empty() {
        return Ok(false);
    }
    let mut bookmarks = read_gtk_bookmarks(home);
    let mut changed = false;
    for (path, name) in &mut bookmarks {
        if path == target && name != label {
            *name = label.to_owned();
            changed = true;
        }
    }
    if !changed {
        return Ok(false);
    }
    write_gtk_bookmarks(home, &bookmarks)?;
    Ok(true)
}

/// Recent files from GTK `recently-used.xbel` (newest first), existing only.
pub fn recent_files(home: &Path, limit: usize) -> Vec<PathBuf> {
    let xbel = home.join(".local/share/recently-used.xbel");
    let Ok(text) = std::fs::read_to_string(&xbel) else {
        return Vec::new();
    };
    let mut items: Vec<(String, PathBuf)> = Vec::new();
    for chunk in text.split("<bookmark ").skip(1) {
        let Some(href_start) = chunk.find("href=\"") else {
            continue;
        };
        let rest = &chunk[href_start + 6..];
        let Some(href_end) = rest.find('"') else {
            continue;
        };
        let href = &rest[..href_end];
        if !href.starts_with("file://") {
            continue;
        }
        let visited = chunk
            .find("visited=\"")
            .map(|i| {
                let rest = &chunk[i + 9..];
                rest[..rest.find('"').unwrap_or(rest.len())].to_owned()
            })
            .unwrap_or_default();
        let path = PathBuf::from(percent_decode(href.trim_start_matches("file://")));
        items.push((visited, path));
    }
    items.sort_by(|a, b| b.0.cmp(&a.0));
    let mut seen = std::collections::HashSet::new();
    items
        .into_iter()
        .map(|(_, path)| path)
        .filter(|path| path.is_file() && seen.insert(path.clone()))
        .take(limit)
        .collect()
}

/// A Media sub-category with its own fixed extension set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaCategory {
    #[default]
    All,
    Images,
    Videos,
    Audio,
    Documents,
    Archives,
    Code,
}

impl MediaCategory {
    pub const ALL: [Self; 7] = [
        Self::All,
        Self::Images,
        Self::Videos,
        Self::Audio,
        Self::Documents,
        Self::Archives,
        Self::Code,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Images => "images",
            Self::Videos => "videos",
            Self::Audio => "audio",
            Self::Documents => "documents",
            Self::Archives => "archives",
            Self::Code => "code",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }

    fn matches(self, ext: &str) -> bool {
        const DOCS: &[&str] = &[
            "pdf", "doc", "docx", "odt", "rtf", "txt", "md", "xls", "xlsx", "ods", "csv", "ppt",
            "pptx", "odp", "epub", "tex",
        ];
        const ARCHIVES: &[&str] = &[
            "zip", "tar", "gz", "bz2", "xz", "zst", "7z", "rar", "deb", "rpm", "iso", "appimage",
            "snap", "tgz",
        ];
        match self {
            Self::All => {
                IMAGE_EXTS.contains(&ext) || VIDEO_EXTS.contains(&ext) || AUDIO_EXTS.contains(&ext)
            }
            Self::Images => IMAGE_EXTS.contains(&ext),
            Self::Videos => VIDEO_EXTS.contains(&ext),
            Self::Audio => AUDIO_EXTS.contains(&ext),
            Self::Documents => DOCS.contains(&ext),
            Self::Archives => ARCHIVES.contains(&ext),
            Self::Code => CODE_EXTS.contains(&ext),
        }
    }
}

/// Directories a media scan never descends into: build output and caches
/// would otherwise make the scan crawl the whole disk.
const SCAN_SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    ".cache",
    ".git",
    ".mozilla",
    ".vscode",
    "snap",
    ".local",
    "__pycache__",
    ".cargo",
    ".rustup",
    "miniconda3",
    "anaconda3",
];

/// Category scan for the Media view, newest first, bounded, and
/// cancellable: `cancel` is checked per directory so leaving the view (or
/// picking another category) stops the walk immediately. Runs on a worker
/// thread; never call it on the UI thread over a big tree.
pub fn scan_media_category(
    root: &Path,
    category: MediaCategory,
    limit: usize,
    cancel: &std::sync::atomic::AtomicBool,
) -> Vec<PathBuf> {
    use std::sync::atomic::Ordering;
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut visited_dirs = 0usize;
    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Vec::new();
        }
        visited_dirs += 1;
        if visited_dirs > 4000 {
            break;
        }
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !name.starts_with('.') && !SCAN_SKIP_DIRS.contains(&name.as_str()) {
                    stack.push(path);
                }
            } else if category.matches(&extension_of(&path)) {
                let modified = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                found.push((modified, path));
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().take(limit).map(|(_, p)| p).collect()
}

/// Media view scan: images/videos/audio under `root`, newest first, bounded.
pub fn scan_media(root: &Path, limit: usize) -> Vec<PathBuf> {
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut visited_dirs = 0usize;
    while let Some(dir) = stack.pop() {
        visited_dirs += 1;
        if visited_dirs > 2000 {
            break;
        }
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !entry.file_name().to_string_lossy().starts_with('.') {
                    stack.push(path);
                }
            } else {
                let ext = extension_of(&path);
                if IMAGE_EXTS.contains(&ext.as_str())
                    || VIDEO_EXTS.contains(&ext.as_str())
                    || AUDIO_EXTS.contains(&ext.as_str())
                {
                    let modified = entry
                        .metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(SystemTime::UNIX_EPOCH);
                    found.push((modified, path));
                }
            }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().take(limit).map(|(_, p)| p).collect()
}

/// Command-palette ranking: subsequence match with word-start bonuses.
/// Returns indices into `labels`, best first. Empty query keeps order.
pub fn palette_rank(labels: &[String], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return (0..labels.len()).collect();
    }
    let mut scored: Vec<(i64, usize)> = labels
        .iter()
        .enumerate()
        .filter_map(|(index, label)| {
            let label_lower = label.to_lowercase();
            let mut score = 0i64;
            let mut pos = 0usize;
            let bytes = label_lower.as_bytes();
            for wanted in query.bytes() {
                let mut found = None;
                while pos < bytes.len() {
                    if bytes[pos] == wanted {
                        found = Some(pos);
                        break;
                    }
                    pos += 1;
                }
                let at = found?;
                if at == 0 || bytes[at - 1] == b' ' {
                    score += 10;
                } else {
                    score += 2;
                }
                pos = at + 1;
            }
            if label_lower.starts_with(&query) {
                score += 50;
            }
            if label_lower.contains(&query) {
                score += 25;
            }
            Some((score, index))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, index)| index).collect()
}

/// Type-ahead: is this key text a filter character (printable, no control)?
pub fn is_type_ahead_text(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| !c.is_control() && c != ' ')
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dalil-medium-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn preview_classifies_and_reads() {
        let dir = temp_dir("preview");
        std::fs::write(
            dir.join("a.md"),
            "# Title\n\n- **bold** item\n[link](https://x.y)\n",
        )
        .unwrap();
        std::fs::write(dir.join("b.rs"), "fn main() {}\n").unwrap();
        std::fs::write(dir.join("c.png"), [0x89, b'P', b'N', b'G']).unwrap();
        assert_eq!(preview_kind(&dir.join("a.md")), PreviewKind::Markdown);
        assert_eq!(preview_kind(&dir.join("b.rs")), PreviewKind::Code);
        assert_eq!(preview_kind(&dir.join("c.png")), PreviewKind::Image);
        assert_eq!(preview_kind(&dir), PreviewKind::Folder);
        let content = preview_content(&dir.join("a.md"));
        assert!(content.lines.iter().any(|l| l.contains("Title")));
        assert!(content.lines.iter().any(|l| l.contains("bold item")));
        assert!(content.lines.iter().any(|l| l.contains("https://x.y")));
        let code = preview_content(&dir.join("b.rs"));
        assert_eq!(code.lines, vec!["fn main() {}".to_owned()]);
    }

    #[test]
    fn archive_zip_and_targz_roundtrip_without_extract_listing() {
        let dir = temp_dir("archive");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("one.txt"), "hello").unwrap();
        std::fs::write(dir.join("sub/two.txt"), "world!").unwrap();
        for suffix in ["zip", "tar.gz"] {
            let dest = dir.join(format!("bundle.{suffix}"));
            let made = compress_paths(&[dir.join("one.txt"), dir.join("sub")], &dest).unwrap();
            assert!(made.exists(), "{suffix}");
            let entries = list_archive(&made, 100).unwrap();
            let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
            assert!(
                names.iter().any(|n| n.ends_with("one.txt")),
                "{suffix}: {names:?}"
            );
            assert!(
                names.iter().any(|n| n.ends_with("two.txt")),
                "{suffix}: {names:?}"
            );
            // Preview lists contents without extracting.
            let preview = preview_content(&made);
            assert_eq!(preview.kind, PreviewKind::Archive);
            assert!(!preview.lines.is_empty());
            let out = dir.join(format!("out-{suffix}"));
            let written = extract_archive(&made, &out).unwrap();
            assert_eq!(written, 2, "{suffix}");
            assert_eq!(
                std::fs::read_to_string(out.join("one.txt")).unwrap(),
                "hello"
            );
            assert_eq!(
                std::fs::read_to_string(out.join("sub/two.txt")).unwrap(),
                "world!"
            );
        }
        // Extract-each-to-folder.
        let results = extract_each_to_folder(&[dir.join("bundle.zip")]);
        assert_eq!(results[0].1.as_ref().unwrap(), &2);
        // Traversal guard.
        assert!(safe_join(&dir, "../evil").is_none());
        assert!(safe_join(&dir, "a/../../evil").is_none());
        assert!(safe_join(&dir, "a/b.txt").is_some());
    }

    #[test]
    fn bulk_rename_plan_apply_and_rollback() {
        let dir = temp_dir("bulk");
        let mut paths = Vec::new();
        for name in ["IMG_001.jpg", "IMG_002.jpg", "IMG_003.jpg"] {
            std::fs::write(dir.join(name), "x").unwrap();
            paths.push(dir.join(name));
        }
        let spec = BulkRenameSpec {
            find: "IMG".into(),
            replace: "photo".into(),
            prefix: "2026-".into(),
            case: RenameCase::Lower,
            numbering: true,
            number_start: 1,
            number_step: 1,
            number_pad: 3,
            number_position: NumberPosition::Suffix,
            ..Default::default()
        };
        let plan = plan_bulk_rename(&paths, &spec);
        assert!(plan.iter().all(|i| i.problem.is_none()));
        assert_eq!(
            plan[0].to.file_name().unwrap().to_string_lossy(),
            "2026-photo_001001.jpg"
        );
        assert_eq!(apply_bulk_rename(&plan).unwrap(), 3);
        assert!(dir.join("2026-photo_001001.jpg").exists());

        // Regex + capture groups.
        let spec = BulkRenameSpec {
            find: r"photo_(\d+)".into(),
            replace: "pic-$1".into(),
            regex: true,
            ..Default::default()
        };
        let current: Vec<PathBuf> = plan.iter().map(|i| i.to.clone()).collect();
        let plan2 = plan_bulk_rename(&current, &spec);
        assert!(
            plan2[0]
                .to
                .file_name()
                .unwrap()
                .to_string_lossy()
                .contains("pic-001001")
        );

        // Collision is flagged, apply refuses.
        let spec = BulkRenameSpec {
            numbering: true,
            number_position: NumberPosition::ReplaceName,
            number_start: 7,
            number_step: 0,
            ..Default::default()
        };
        let plan3 = plan_bulk_rename(&current, &spec);
        assert!(plan3.iter().all(|i| i.problem.is_some()));
        assert!(apply_bulk_rename(&plan3).is_err());
    }

    #[test]
    fn custom_actions_expand_match_import_run() {
        let action = CustomAction {
            name: "Echo".into(),
            command: "echo %f %d %n %%".into(),
            extensions: vec!["txt".into()],
            folders: false,
            files: true,
        };
        assert!(action.matches(Path::new("/tmp/a.txt")));
        assert!(!action.matches(Path::new("/tmp/a.png")));
        let expanded = expand_action_command(&action.command, &[PathBuf::from("/tmp/a b.txt")]);
        assert_eq!(expanded, "echo '/tmp/a b.txt' '/tmp' 'a b.txt' %");
        let out = run_custom_action(
            &CustomAction {
                command: "printf %n".into(),
                ..action.clone()
            },
            &[PathBuf::from("/tmp/hello.txt")],
        )
        .unwrap();
        assert_eq!(out, "hello.txt");

        let xml = r#"<actions><action><name>Open in Code</name><command>code %F</command><patterns>*.rs;*.toml</patterns><text-files/></action>
        <action><name>Zip it</name><command>zip -r %n.zip %f</command><patterns>*</patterns><directories/></action></actions>"#;
        let imported = import_legacy_actions(xml);
        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].extensions, vec!["rs", "toml"]);
        assert!(imported[0].files && !imported[0].folders);
        assert!(imported[1].folders);
    }

    #[test]
    fn send_to_and_templates() {
        let home = temp_dir("home");
        for name in ["Desktop", "Downloads", "Documents", "Templates"] {
            std::fs::create_dir_all(home.join(name)).unwrap();
        }
        std::fs::write(home.join("Templates/letter.txt"), "dear").unwrap();
        let templates = list_templates(&home);
        assert_eq!(templates.len(), 1);
        let work = temp_dir("work");
        let made = create_from_template(&templates[0], &work).unwrap();
        assert_eq!(std::fs::read_to_string(&made).unwrap(), "dear");
        let again = create_from_template(&templates[0], &work).unwrap();
        assert_ne!(made, again);

        let targets = send_to_targets(&home);
        assert!(
            targets
                .iter()
                .any(|(_, t)| matches!(t, SendToTarget::DesktopLink))
        );
        send_to(&[made.clone()], &SendToTarget::DesktopLink, &home).unwrap();
        assert!(home.join("Desktop/letter.txt").exists());
        send_to(
            &[made],
            &SendToTarget::CopyTo(home.join("Downloads")),
            &home,
        )
        .unwrap();
        assert!(home.join("Downloads/letter.txt").exists());
    }

    #[test]
    fn git_branch_and_badges_from_real_repo() {
        if !tool_available("git") {
            return;
        }
        let dir = temp_dir("git");
        let run = |args: &[&str]| {
            run_tool(
                "git",
                &args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>(),
                Some(&dir),
            )
            .unwrap()
        };
        run(&["init", "-b", "main"]);
        run(&["config", "user.email", "t@t.t"]);
        run(&["config", "user.name", "T"]);
        std::fs::write(dir.join("tracked.txt"), "one").unwrap();
        run(&["add", "."]);
        run(&["commit", "-m", "init"]);
        std::fs::write(dir.join("tracked.txt"), "two").unwrap();
        std::fs::write(dir.join("new.txt"), "new").unwrap();
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub/deep.txt"), "deep").unwrap();
        let info = git_status(&dir).expect("git info");
        assert_eq!(info.branch, "main");
        assert_eq!(info.badge_for(&dir.join("tracked.txt")), Some('M'));
        assert_eq!(info.badge_for(&dir.join("new.txt")), Some('U'));
        assert_eq!(info.badge_for(&dir.join("sub")), Some('U').or(Some('M')));
        assert!(git_status(&temp_dir("nogit")).is_none());
    }

    #[test]
    fn convert_and_pdf_tools_with_system_tools() {
        let dir = temp_dir("convert");
        // Image convert via ImageMagick when present.
        if tool_available("convert") || tool_available("magick") {
            let png = dir.join("pic.png");
            let binary = if tool_available("magick") {
                "magick"
            } else {
                "convert"
            };
            run_tool(
                binary,
                &[
                    "-size".into(),
                    "64x64".into(),
                    "xc:red".into(),
                    png.display().to_string(),
                ],
                None,
            )
            .unwrap();
            let jpg = convert_file(&png, "jpg").unwrap();
            assert!(jpg.exists());
            // Compress image toward a small target.
            let small = compress_image_to_size(&png, 2_000).unwrap();
            assert!(small.exists());
        }
        // PDF merge/split/compress via Ghostscript when present.
        if tool_available("gs") {
            let make_pdf = |name: &str, text: &str| {
                let ps = dir.join(format!("{name}.ps"));
                std::fs::write(
                    &ps,
                    format!(
                        "%!PS\n/Helvetica findfont 24 scalefont setfont\n72 720 moveto\n({text}) show\nshowpage\n"
                    ),
                )
                .unwrap();
                let pdf = dir.join(format!("{name}.pdf"));
                run_tool(
                    "gs",
                    &[
                        "-dBATCH".into(),
                        "-dNOPAUSE".into(),
                        "-sDEVICE=pdfwrite".into(),
                        format!("-sOutputFile={}", pdf.display()),
                        ps.display().to_string(),
                    ],
                    None,
                )
                .unwrap();
                pdf
            };
            let a = make_pdf("a", "Alpha");
            let b = make_pdf("b", "Beta");
            assert_eq!(pdf_page_count(&a), Some(1));
            let merged = pdf_merge(&[a.clone(), b], &dir.join("merged.pdf")).unwrap();
            assert_eq!(pdf_page_count(&merged), Some(2));
            let pages = pdf_split(&merged).unwrap();
            assert_eq!(pages.len(), 2);
            let compressed = pdf_compress(&merged, "ebook").unwrap();
            assert!(compressed.exists());
            let images = convert_file(&a, "png").unwrap();
            assert!(images.exists());
        }
        // Missing-tool naming (pandoc is not bundled).
        let md = dir.join("doc.md");
        std::fs::write(&md, "# Hi\n").unwrap();
        if !tool_available("pandoc") {
            assert_eq!(
                convert_file(&md, "html").unwrap_err(),
                "tool-missing:pandoc"
            );
        }
        assert_eq!(parse_target_size("10mb"), Some(10 * 1024 * 1024));
        assert_eq!(parse_target_size("500kb"), Some(500 * 1024));
        assert!(video_bitrate_for_target(10 * 1024 * 1024, 60.0) > 1_000_000);
    }

    #[test]
    fn compress_video_to_target_size() {
        if !tool_available("ffmpeg") {
            return;
        }
        let dir = temp_dir("video");
        let src = dir.join("clip.mp4");
        run_tool(
            "ffmpeg",
            &[
                "-y".into(),
                "-f".into(),
                "lavfi".into(),
                "-i".into(),
                "testsrc=duration=3:size=320x240:rate=15".into(),
                "-f".into(),
                "lavfi".into(),
                "-i".into(),
                "sine=frequency=440:duration=3".into(),
                "-shortest".into(),
                src.display().to_string(),
            ],
            None,
        )
        .unwrap();
        let small = compress_video_to_size(&src, 300 * 1024).unwrap();
        let size = std::fs::metadata(&small).unwrap().len();
        assert!(size <= 300 * 1024 * 130 / 100, "size {size}");
    }

    #[test]
    fn lan_share_serves_downloads_and_refuses_escape() {
        use std::io::{Read as _, Write as _};
        let dir = temp_dir("share");
        std::fs::write(dir.join("hello.txt"), "shared-body").unwrap();
        std::fs::create_dir_all(dir.join("inner")).unwrap();
        std::fs::write(dir.join("inner/deep.txt"), "deep").unwrap();
        let server = ShareServer::start(&dir).unwrap();
        assert!(server.url.starts_with("http://"));
        let request = |path: &str, method: &str| -> String {
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", server.port)).unwrap();
            stream
                .write_all(format!("{method} {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes())
                .unwrap();
            let mut body = String::new();
            stream.read_to_string(&mut body).unwrap();
            body
        };
        let listing = request("/", "GET");
        assert!(listing.contains("200 OK"), "{listing}");
        assert!(listing.contains("hello.txt"));
        let file = request("/hello.txt", "GET");
        assert!(file.contains("shared-body"));
        let deep = request("/inner/deep.txt", "GET");
        assert!(deep.contains("deep"));
        let escape = request("/../hello.txt", "GET");
        assert!(escape.contains("403"), "{escape}");
        let post = request("/hello.txt", "POST");
        assert!(post.contains("405"), "{post}");
        server.stop();
    }

    #[test]
    fn tracker_parse_and_fallback() {
        let out =
            "Results:\n  file:///home/u/Docs/report%20final.pdf\n  \"file:///home/u/a.txt\"\n";
        let paths = parse_tracker_output(out);
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0], PathBuf::from("/home/u/Docs/report final.pdf"));
        assert!(tracker_sparql("a\"b", 5).contains("a\\\"b"));
        if tracker_cli().is_none() {
            assert_eq!(search_backend(), SearchBackend::Fallback);
            assert!(tracker_search("x", Path::new("/"), 5).is_err());
        }
    }

    #[test]
    fn places_gtk_bookmarks_recent_media_palette() {
        let home = temp_dir("places");
        for name in [
            "Desktop",
            "Downloads",
            "Documents",
            "Music",
            "Pictures",
            "Videos",
        ] {
            std::fs::create_dir_all(home.join(name)).unwrap();
        }
        std::fs::create_dir_all(home.join(".config")).unwrap();
        std::fs::write(
            home.join(".config/user-dirs.dirs"),
            "XDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\nXDG_PICTURES_DIR=\"$HOME/Pictures\"\n",
        )
        .unwrap();
        let places = xdg_places(&home);
        assert_eq!(places.len(), 8);
        assert_eq!(places[3].path, home.join("Downloads"));

        std::fs::write(home.join("Downloads/fresh.txt"), "x").unwrap();
        std::fs::create_dir_all(home.join(".local/share/Trash/files")).unwrap();
        std::fs::write(home.join(".local/share/Trash/files/junk"), "x").unwrap();
        let badges = place_badges(&home);
        assert_eq!(badges.downloads_recent, 1);
        assert_eq!(badges.trash, 1);

        // GTK bookmarks round-trip (shared with Nautilus).
        assert!(add_gtk_bookmark(&home, &home.join("Documents")).unwrap());
        assert!(!add_gtk_bookmark(&home, &home.join("Documents")).unwrap());
        let bookmarks = read_gtk_bookmarks(&home);
        assert_eq!(bookmarks.len(), 1);
        assert_eq!(bookmarks[0].1, "Documents");
        assert!(remove_gtk_bookmark(&home, &home.join("Documents")).unwrap());
        assert!(read_gtk_bookmarks(&home).is_empty());

        // Recent files from xbel.
        let recent_target = home.join("Documents/note.txt");
        std::fs::write(&recent_target, "n").unwrap();
        std::fs::create_dir_all(home.join(".local/share")).unwrap();
        std::fs::write(
            home.join(".local/share/recently-used.xbel"),
            format!(
                "<xbel><bookmark href=\"file://{}\" visited=\"2026-12-28T10:00:00Z\"/></xbel>",
                recent_target.display()
            ),
        )
        .unwrap();
        assert_eq!(recent_files(&home, 10), vec![recent_target]);

        // Media scan.
        std::fs::write(home.join("Pictures/a.jpg"), "x").unwrap();
        std::fs::write(home.join("Pictures/b.txt"), "x").unwrap();
        std::fs::write(home.join("Videos/c.mp4"), "x").unwrap();
        let media = scan_media(&home, 50);
        assert_eq!(media.len(), 2);

        // Renaming/removing a GTK bookmark persists in the shared file,
        // so it does not reappear after restart (Telegram case).
        assert!(add_gtk_bookmark(&home, &home.join("Downloads")).unwrap());
        assert!(rename_gtk_bookmark(&home, &home.join("Downloads"), "Telegram Downloads").unwrap());
        assert_eq!(read_gtk_bookmarks(&home)[0].1, "Telegram Downloads");
        assert!(remove_gtk_bookmark(&home, &home.join("Downloads")).unwrap());
        assert!(read_gtk_bookmarks(&home).is_empty());

        // Media categories filter by type and honor cancellation.
        std::fs::write(home.join("Documents/report.pdf"), "x").unwrap();
        std::fs::write(home.join("Music/song.mp3"), "x").unwrap();
        std::fs::create_dir_all(home.join("node_modules/pkg")).unwrap();
        std::fs::write(home.join("node_modules/pkg/hidden.png"), "x").unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let images = scan_media_category(&home, MediaCategory::Images, 50, &cancel);
        assert_eq!(images, vec![home.join("Pictures/a.jpg")]);
        let videos = scan_media_category(&home, MediaCategory::Videos, 50, &cancel);
        assert_eq!(videos, vec![home.join("Videos/c.mp4")]);
        let docs = scan_media_category(&home, MediaCategory::Documents, 50, &cancel);
        assert!(docs.contains(&home.join("Documents/report.pdf")));
        let audio = scan_media_category(&home, MediaCategory::Audio, 50, &cancel);
        assert_eq!(audio, vec![home.join("Music/song.mp3")]);
        let cancelled = std::sync::atomic::AtomicBool::new(true);
        assert!(scan_media_category(&home, MediaCategory::All, 50, &cancelled).is_empty());

        // Palette ranking + type-ahead.
        let labels = vec![
            "Open Terminal".to_owned(),
            "Bulk Rename".to_owned(),
            "Compress".to_owned(),
        ];
        assert_eq!(palette_rank(&labels, "bulk"), vec![1]);
        assert_eq!(palette_rank(&labels, "").len(), 3);
        assert!(is_type_ahead_text("a"));
        assert!(!is_type_ahead_text(" "));
    }
}
