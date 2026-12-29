//! Phase B3 hard/platform group, UI-free logic:
//!
//! * **Connect to Server** (SMB/SFTP/FTP/WebDAV) and **Google Drive** through
//!   GVfs: the remote is mounted with `gio mount` and then browsed as an
//!   ordinary local FUSE path (`$XDG_RUNTIME_DIR/gvfs/...`), so listing, ops,
//!   watch and thumbnails keep working on the existing local-path model.
//!   Google Drive uses each user's own GNOME Online Accounts sign-in
//!   (`google-drive://<account>/`): no hosted backend, no API keys, no shared
//!   account, no cost to the project owner.
//! * **Picker** modes/filters/choice logic and app routing (portal backend),
//!   the CLI surface (`--service`, `--settings`, `--pick-folder`,
//!   `--pick-start`, `--effective-view`), and default-file-manager state.
//! * **Hyprland cloud windows**: find a cloud app's window with `hyprctl`,
//!   move it to Dalil's workspace and focus it; quietly absent elsewhere.
//! * **Embedded console**: a pipe-backed shell session rendered inside the
//!   window. Rune has no terminal widget and no PTY crate is vendored, so
//!   this is a line-oriented console (no full-screen TUI programs); the
//!   external terminal (F4) remains the full terminal.
//!
//! The D-Bus services themselves (`org.freedesktop.FileManager1` and the
//! FileChooser portal backend) live in `hard_service` (Linux only).

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Remote addresses (Connect to Server / Google Drive)
// ---------------------------------------------------------------------------

/// Schemes Dalil can mount through GVfs.
pub const REMOTE_SCHEMES: &[&str] = &["smb", "sftp", "ftp", "ftps", "dav", "davs", "google-drive"];

/// A parsed, normalized remote address. Passwords are never kept: GVfs asks
/// for credentials itself (and GNOME Keyring remembers them), so a password
/// typed into the address is stripped and reported via `had_password`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteAddress {
    /// Normalized URI handed to `gio mount` (no password, explicit scheme).
    pub uri: String,
    pub scheme: String,
    /// Host (or the Google account for `google-drive`), lower-cased except
    /// for account names which keep their case.
    pub host: String,
    pub user: Option<String>,
    pub port: Option<u16>,
    pub path: String,
    pub had_password: bool,
}

impl RemoteAddress {
    /// Short human label, e.g. `smb://nas/media` or the Google account.
    pub fn label(&self) -> String {
        if self.scheme == "google-drive" {
            return self.host.clone();
        }
        let mut label = format!("{}://{}", self.scheme, self.host);
        if let Some(port) = self.port {
            label.push_str(&format!(":{port}"));
        }
        if self.path != "/" && !self.path.is_empty() {
            label.push_str(&self.path);
        }
        label
    }

    pub fn is_google_drive(&self) -> bool {
        self.scheme == "google-drive"
    }
}

/// Parse what the user typed in Connect to Server. Accepts the Nautilus
/// spellings (`smb://`, `sftp://`, `ssh://`, `ftp://`, `dav://`, `davs://`,
/// `google-drive://account/`) and bare `host/share` (assumed SMB, like
/// Nautilus). Returns a stable error code the UI translates:
/// `empty`, `scheme`, `host`, `port`.
pub fn parse_remote_address(input: &str) -> Result<RemoteAddress, &'static str> {
    let input = input.trim();
    if input.is_empty() {
        return Err("empty");
    }
    if input.chars().any(|c| c.is_control() || c == ' ') {
        return Err("host");
    }
    let (raw_scheme, rest) = match input.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest),
        None => ("smb".to_owned(), input.trim_start_matches('/')),
    };
    let scheme = match raw_scheme.as_str() {
        "ssh" => "sftp",
        "webdav" => "dav",
        "webdavs" => "davs",
        other if REMOTE_SCHEMES.contains(&other) => other,
        _ => return Err("scheme"),
    }
    .to_owned();

    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err("host");
    }
    // google-drive://account/ — the whole authority is the account name.
    if scheme == "google-drive" {
        let host = percent_decode(authority);
        let path = if path.is_empty() { "/" } else { path }.to_owned();
        return Ok(RemoteAddress {
            uri: format!("google-drive://{host}{path}"),
            scheme,
            host,
            user: None,
            port: None,
            path,
            had_password: false,
        });
    }
    // user[:password]@host[:port]
    let (user, had_password, host_port) = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) => {
            let (user, password) = match userinfo.split_once(':') {
                Some((user, password)) => (user, Some(password)),
                None => (userinfo, None),
            };
            (
                (!user.is_empty()).then(|| percent_decode(user)),
                password.is_some_and(|p| !p.is_empty()),
                host_port,
            )
        }
        None => (None, false, authority),
    };
    let (host, port) = parse_host_port(host_port)?;
    if host.is_empty() {
        return Err("host");
    }
    let host = if scheme == "google-drive" {
        percent_decode(&host)
    } else {
        host.to_ascii_lowercase()
    };
    let path = if path.is_empty() { "/" } else { path }.to_owned();

    let mut uri = format!("{scheme}://");
    if let Some(user) = &user {
        uri.push_str(&percent_encode_userinfo(user));
        uri.push('@');
    }
    uri.push_str(&host);
    if let Some(port) = port {
        uri.push_str(&format!(":{port}"));
    }
    uri.push_str(&path);
    Ok(RemoteAddress {
        uri,
        scheme,
        host,
        user,
        port,
        path,
        had_password,
    })
}

fn parse_host_port(authority: &str) -> Result<(String, Option<u16>), &'static str> {
    if let Some(rest) = authority.strip_prefix('[') {
        // [IPv6]:port
        let Some((host, tail)) = rest.split_once(']') else {
            return Err("host");
        };
        let port = match tail.strip_prefix(':') {
            Some(port) => Some(port.parse::<u16>().map_err(|_| "port")?),
            None if tail.is_empty() => None,
            None => return Err("host"),
        };
        return Ok((format!("[{host}]"), port));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            Ok((host.to_owned(), Some(port.parse().map_err(|_| "port")?)))
        }
        Some((_, port)) if !port.is_empty() && authority.matches(':').count() == 1 => Err("port"),
        _ => Ok((authority.to_owned(), None)),
    }
}

/// The GVfs URI for a GNOME Online Accounts Google account. The account is
/// the user's own; GVfs/GOA own the OAuth tokens, Dalil never sees them.
pub fn google_drive_uri(account: &str) -> String {
    format!("google-drive://{}/", account.trim())
}

/// Percent-decode a URI component (`%20`, UTF-8 aware, `+` stays literal).
pub fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(hi * 16 + lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_encode_userinfo(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// `file://` URI (as sent by FileManager1 / GTK bookmarks) to a local path.
pub fn file_uri_to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let path = if let Some(after_host) = rest.strip_prefix("localhost") {
        after_host
    } else if rest.starts_with('/') {
        rest
    } else {
        // file://host/path — only the local host is meaningful here.
        return None;
    };
    let path = path.split(['?', '#']).next().unwrap_or(path);
    Some(PathBuf::from(percent_decode(path)))
}

/// Local path to a `file://` URI (portal results, FileManager1 callers).
pub fn path_to_file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for byte in path.as_os_str().as_encoded_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                uri.push(*byte as char)
            }
            _ => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

// ---------------------------------------------------------------------------
// GVfs mounting (gio mount) and mounted-remote discovery
// ---------------------------------------------------------------------------

/// Is the `gio` tool present? Without GVfs there is nothing to mount with;
/// the UI says so instead of failing silently.
pub fn gio_available() -> bool {
    crate::medium::tool_available("gio")
}

/// GVfs backend names installed on this system (`/usr/share/gvfs/mounts`),
/// e.g. `smb`, `sftp`, `google`. Empty when GVfs is not installed.
pub fn gvfs_backends() -> Vec<String> {
    gvfs_backends_in(Path::new("/usr/share/gvfs/mounts"))
}

pub fn gvfs_backends_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    name.strip_suffix(".mount").map(str::to_owned)
                })
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// Whether the backend for a scheme is installed (when we can tell).
/// `google-drive` is served by the `google` backend; WebDAV by `dav`.
pub fn backend_for_scheme(scheme: &str) -> &'static str {
    match scheme {
        "google-drive" => "google",
        "davs" => "dav",
        "ftps" => "ftp",
        "smb" => "smb",
        "sftp" => "sftp",
        "ftp" => "ftp",
        "dav" => "dav",
        _ => "",
    }
}

pub fn gio_mount_argv(uri: &str) -> Vec<String> {
    vec!["gio".into(), "mount".into(), uri.into()]
}

pub fn gio_unmount_argv(path: &Path) -> Vec<String> {
    vec![
        "gio".into(),
        "mount".into(),
        "-u".into(),
        path.display().to_string(),
    ]
}

/// Run a command with a hard timeout, capturing combined output. `gio mount`
/// can wait on a network host for a long time; Dalil must not.
pub fn run_with_timeout(argv: &[String], timeout: Duration) -> Result<String, String> {
    let Some((program, args)) = argv.split_first() else {
        return Err("empty command".into());
    };
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("tool-missing:{program} ({error})"))?;
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("timeout".into());
            }
            Err(error) => return Err(error.to_string()),
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|error| error.to_string())?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    if output.status.success() {
        Ok(text.trim().to_owned())
    } else {
        Err(text.trim().to_owned())
    }
}

/// The GVfs FUSE root for this session (`$XDG_RUNTIME_DIR/gvfs`, falling
/// back to `~/.gvfs` on old setups). Mounted remotes appear as subfolders.
pub fn gvfs_root(runtime_dir: Option<&Path>, home: &Path) -> PathBuf {
    match runtime_dir {
        Some(dir) if !dir.as_os_str().is_empty() => dir.join("gvfs"),
        _ => home.join(".gvfs"),
    }
}

pub fn session_gvfs_root(home: &Path) -> PathBuf {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    gvfs_root(runtime.as_deref(), home)
}

/// One mounted remote, as a browsable local path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteMount {
    /// Local FUSE path Dalil navigates to.
    pub path: PathBuf,
    /// GVfs directory name, e.g. `smb-share:server=nas,share=media`.
    pub dir_name: String,
    pub scheme: String,
    /// Human label, e.g. `media on nas` or the Google account.
    pub label: String,
}

/// Decode a GVfs FUSE directory name into (scheme, label). GVfs encodes
/// mounts as `scheme:key=value,key=value` with percent-escaping.
pub fn describe_gvfs_dir(dir_name: &str) -> (String, String) {
    let Some((kind, rest)) = dir_name.split_once(':') else {
        return (String::new(), dir_name.to_owned());
    };
    let mut fields: BTreeMap<String, String> = BTreeMap::new();
    for pair in rest.split(',') {
        if let Some((key, value)) = pair.split_once('=') {
            fields.insert(key.to_owned(), percent_decode(value));
        }
    }
    let get = |key: &str| fields.get(key).cloned().unwrap_or_default();
    match kind {
        "smb-share" => {
            let (server, share) = (get("server"), get("share"));
            let label = if share.is_empty() {
                server.clone()
            } else {
                format!("{share} on {server}")
            };
            ("smb".into(), label)
        }
        "sftp" => ("sftp".into(), host_label(&get("host"), &get("user"))),
        "ftp" => ("ftp".into(), host_label(&get("host"), &get("user"))),
        "dav" => ("dav".into(), host_label(&get("host"), &get("user"))),
        "google-drive" => {
            let user = get("user");
            let host = get("host");
            let label = if user.is_empty() {
                host
            } else if host.is_empty() || user.contains('@') {
                user
            } else {
                format!("{user}@{host}")
            };
            ("google-drive".into(), label)
        }
        other => (other.to_owned(), dir_name.to_owned()),
    }
}

fn host_label(host: &str, user: &str) -> String {
    if user.is_empty() {
        host.to_owned()
    } else {
        format!("{user}@{host}")
    }
}

/// Mounted remotes under a GVfs root (sorted by label).
pub fn list_remote_mounts(root: &Path) -> Vec<RemoteMount> {
    let mut mounts: Vec<RemoteMount> = std::fs::read_dir(root)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter(|entry| entry.path().is_dir())
                .map(|entry| {
                    let dir_name = entry.file_name().to_string_lossy().into_owned();
                    let (scheme, label) = describe_gvfs_dir(&dir_name);
                    RemoteMount {
                        path: entry.path(),
                        dir_name,
                        scheme,
                        label,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    mounts.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
    mounts
}

/// Find the local path a just-mounted address landed on. Matches on scheme
/// plus host/account appearing in the GVfs directory name.
pub fn find_mount_for(root: &Path, address: &RemoteAddress) -> Option<PathBuf> {
    let mounts = list_remote_mounts(root);
    let host = address.host.to_lowercase();
    let user = address.user.clone().unwrap_or_default().to_lowercase();
    mounts
        .iter()
        .find(|mount| {
            if mount.scheme != address.scheme {
                return false;
            }
            let dir = mount.dir_name.to_lowercase();
            let label = mount.label.to_lowercase();
            (dir.contains(&host) || label.contains(&host))
                && (user.is_empty() || dir.contains(&user) || label.contains(&user))
        })
        .map(|mount| mount.path.clone())
}

/// Mount `address` with `gio mount` and return its local path. When GVfs
/// needs a password it prompts on the terminal of the `gio` process; with
/// stdin closed that fails fast, and the caller falls back to running the
/// same command in a real terminal window so the user can type it (the
/// password goes to GVfs/Keyring, never to Dalil).
pub fn mount_remote(root: &Path, address: &RemoteAddress) -> Result<PathBuf, String> {
    if let Some(path) = find_mount_for(root, address) {
        return Ok(path);
    }
    match run_with_timeout(&gio_mount_argv(&address.uri), Duration::from_secs(45)) {
        Ok(_) => find_mount_for(root, address)
            .ok_or_else(|| "mounted but no local path appeared".to_owned()),
        Err(error) => {
            // "already mounted" races and slow FUSE registration both land here.
            if let Some(path) = find_mount_for(root, address) {
                return Ok(path);
            }
            Err(error)
        }
    }
}

pub fn unmount_remote(path: &Path) -> Result<(), String> {
    run_with_timeout(&gio_unmount_argv(path), Duration::from_secs(20)).map(|_| ())
}

/// Does this error look like GVfs wanted credentials we could not give it?
pub fn needs_credentials(error: &str) -> bool {
    let error = error.to_lowercase();
    [
        "password",
        "authentication",
        "permission denied",
        "login",
        "credentials",
        "no such user",
    ]
    .iter()
    .any(|needle| error.contains(needle))
}

// ---------------------------------------------------------------------------
// GNOME Online Accounts discovery (Google Drive, user's own account)
// ---------------------------------------------------------------------------

/// One GNOME Online Accounts account, from `~/.config/goa-1.0/accounts.conf`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoaAccount {
    pub id: String,
    pub provider: String,
    /// Account identity (the email for Google).
    pub identity: String,
    pub presentation: String,
    pub files_enabled: bool,
}

impl GoaAccount {
    pub fn is_google(&self) -> bool {
        self.provider.eq_ignore_ascii_case("google")
    }
    pub fn drive_uri(&self) -> String {
        google_drive_uri(&self.identity)
    }
    pub fn label(&self) -> String {
        if self.presentation.is_empty() {
            self.identity.clone()
        } else {
            self.presentation.clone()
        }
    }
}

pub fn goa_accounts_path(config_home: &Path) -> PathBuf {
    config_home.join("goa-1.0").join("accounts.conf")
}

/// Parse GOA's keyfile. Pure and testable without a real account: the live
/// verification (mounting Drive) needs the user's own signed-in account.
pub fn parse_goa_accounts(text: &str) -> Vec<GoaAccount> {
    let mut accounts = Vec::new();
    let mut current: Option<GoaAccount> = None;
    let mut flush = |current: &mut Option<GoaAccount>| {
        if let Some(account) = current.take()
            && !account.identity.is_empty()
        {
            accounts.push(account);
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            flush(&mut current);
            let id = line
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim()
                .strip_prefix("Account ")
                .unwrap_or("")
                .trim()
                .to_owned();
            current = Some(GoaAccount {
                id,
                provider: String::new(),
                identity: String::new(),
                presentation: String::new(),
                files_enabled: true,
            });
            continue;
        }
        let Some(account) = current.as_mut() else {
            continue;
        };
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().to_owned();
        match key.trim() {
            "Provider" => account.provider = value,
            "Identity" => account.identity = value,
            "PresentationIdentity" => account.presentation = value,
            "FilesEnabled" => account.files_enabled = value.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    flush(&mut current);
    accounts
}

pub fn discover_goa_accounts(config_home: &Path) -> Vec<GoaAccount> {
    std::fs::read_to_string(goa_accounts_path(config_home))
        .map(|text| parse_goa_accounts(&text))
        .unwrap_or_default()
}

/// Google accounts with Files enabled — the ones Drive can mount.
pub fn google_drive_accounts(config_home: &Path) -> Vec<GoaAccount> {
    discover_goa_accounts(config_home)
        .into_iter()
        .filter(|account| account.is_google() && account.files_enabled)
        .collect()
}

// ---------------------------------------------------------------------------
// Saved servers (config.toml [[servers.saved]]; never passwords)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedServer {
    pub name: String,
    pub uri: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedServers {
    pub saved: Vec<SavedServer>,
}

impl SavedServers {
    /// Add or replace by URI. The URI is normalized first, so a password in
    /// it is stripped before it can reach the config file.
    pub fn upsert(&mut self, name: &str, uri: &str) -> Result<(), &'static str> {
        let address = parse_remote_address(uri)?;
        let name = if name.trim().is_empty() {
            address.label()
        } else {
            name.trim().to_owned()
        };
        if let Some(existing) = self.saved.iter_mut().find(|s| s.uri == address.uri) {
            existing.name = name;
        } else {
            self.saved.push(SavedServer {
                name,
                uri: address.uri,
            });
        }
        Ok(())
    }

    pub fn remove(&mut self, uri: &str) {
        self.saved.retain(|server| server.uri != uri);
    }
}

// ---------------------------------------------------------------------------
// File picker (portal backend + --pick-folder): modes, filters, choice
// ---------------------------------------------------------------------------

/// What a picker window is asked for (also the `--pick-request` JSON).
/// Cross-platform: the picker CLI exists on Windows too, only the portal
/// backend that produces these requests is Linux-only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PickRequestData {
    pub mode: PickMode,
    pub title: String,
    pub accept: String,
    pub filters: Vec<PickFilter>,
    pub current_filter: usize,
    pub current_folder: Option<PathBuf>,
}

/// The picker's answer (also the `--pick-result` JSON).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PickedData {
    pub paths: Vec<PathBuf>,
    pub filter: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum PickMode {
    /// Choose one folder.
    Folder,
    /// Choose existing files.
    Open { multiple: bool },
    /// Name a new file (`name` is the suggestion).
    Save { name: String },
    /// Choose the folder several named files are saved into.
    SaveFiles { names: Vec<String> },
}

impl PickMode {
    pub fn default_accept(&self) -> &'static str {
        match self {
            PickMode::Folder => "Select",
            PickMode::Open { .. } => "Open",
            PickMode::Save { .. } => "Save",
            PickMode::SaveFiles { .. } => "Save Here",
        }
    }
    pub fn default_title(&self) -> &'static str {
        match self {
            PickMode::Folder => "Choose a folder",
            PickMode::Open { multiple: true } => "Open files",
            PickMode::Open { .. } => "Open a file",
            PickMode::Save { .. } => "Save as",
            PickMode::SaveFiles { .. } => "Choose where to save",
        }
    }
    /// Whether files are listed at all (folders always are, to navigate).
    pub fn shows_files(&self) -> bool {
        matches!(self, PickMode::Open { .. } | PickMode::Save { .. })
    }
}

/// One file-type filter ("Images", "All files"): globs and/or MIME types.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PickFilter {
    pub name: String,
    pub globs: Vec<String>,
    pub mimes: Vec<String>,
}

impl PickFilter {
    /// `mime` is only computed when a MIME pattern needs it.
    pub fn matches(&self, name: &str, mime: impl FnOnce() -> String) -> bool {
        if self.globs.is_empty() && self.mimes.is_empty() {
            return true;
        }
        if self.globs.iter().any(|glob| glob_match(glob, name)) {
            return true;
        }
        if self.mimes.is_empty() {
            return false;
        }
        let mime = mime();
        self.mimes.iter().any(|pattern| mime_match(pattern, &mime))
    }

    /// Whether a listing entry is shown under this filter in `mode`.
    pub fn shows(
        &self,
        mode: &PickMode,
        name: &str,
        is_dir: bool,
        mime: impl FnOnce() -> String,
    ) -> bool {
        is_dir || (mode.shows_files() && self.matches(name, mime))
    }
}

/// Case-insensitive shell glob: `*`, `?` and `[...]` classes (portal
/// filters use `*.[pP][nN][gG]` as well as `*.png`).
pub fn glob_match(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let name: Vec<char> = name.to_lowercase().chars().collect();
    glob_match_inner(&pattern, &name)
}

fn glob_match_inner(pattern: &[char], name: &[char]) -> bool {
    let (mut pi, mut ni) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while ni < name.len() {
        if pi < pattern.len() {
            match pattern[pi] {
                '*' => {
                    star = Some((pi, ni));
                    pi += 1;
                    continue;
                }
                '?' => {
                    pi += 1;
                    ni += 1;
                    continue;
                }
                '[' => {
                    if let Some((matched, next)) = glob_class(&pattern[pi..], name[ni]) {
                        if matched {
                            pi += next;
                            ni += 1;
                            continue;
                        }
                    } else if name[ni] == '[' {
                        pi += 1;
                        ni += 1;
                        continue;
                    }
                }
                c if c == name[ni] => {
                    pi += 1;
                    ni += 1;
                    continue;
                }
                _ => {}
            }
        }
        match star {
            Some((star_pi, star_ni)) if star_ni < name.len() => {
                pi = star_pi + 1;
                ni = star_ni + 1;
                star = Some((star_pi, star_ni + 1));
            }
            _ => return false,
        }
    }
    while pi < pattern.len() && pattern[pi] == '*' {
        pi += 1;
    }
    pi == pattern.len()
}

/// Match `[...]` at the start of `pattern` against `c`; returns whether it
/// matched and how many pattern chars the class consumed.
fn glob_class(pattern: &[char], c: char) -> Option<(bool, usize)> {
    let mut i = 1;
    let negate = matches!(pattern.get(i), Some('!') | Some('^'));
    if negate {
        i += 1;
    }
    let mut matched = false;
    let mut first = true;
    while i < pattern.len() && (pattern[i] != ']' || first) {
        first = false;
        if i + 2 < pattern.len() && pattern[i + 1] == '-' && pattern[i + 2] != ']' {
            if pattern[i] <= c && c <= pattern[i + 2] {
                matched = true;
            }
            i += 3;
        } else {
            if pattern[i] == c {
                matched = true;
            }
            i += 1;
        }
    }
    if i >= pattern.len() {
        return None; // unterminated class: '[' is literal
    }
    Some((matched != negate, i + 1))
}

pub fn mime_match(pattern: &str, mime: &str) -> bool {
    let pattern = pattern.trim().to_lowercase();
    let mime = mime.trim().to_lowercase();
    if pattern == "*/*" || pattern == "*" {
        return true;
    }
    match pattern.split_once('/') {
        Some((kind, "*")) => mime.split('/').next() == Some(kind),
        _ => pattern == mime,
    }
}

/// What pressing Accept does with the current picker state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickChoice {
    Done(Vec<PathBuf>),
    /// Go into this folder instead of answering.
    Enter(PathBuf),
    /// Answer with the first list once the user agrees to replace the second.
    Confirm(Vec<PathBuf>, Vec<PathBuf>),
    /// Stable problem code the UI translates.
    Problem(&'static str),
}

/// `cwd` is `None` in a view that is not a real folder. `selection` is
/// (path, is_dir); `typed` is the Save name field; `home` expands `~/`.
pub fn pick_choose(
    mode: &PickMode,
    cwd: Option<&Path>,
    selection: &[(PathBuf, bool)],
    typed: &str,
    home: &Path,
) -> PickChoice {
    let dirs: Vec<&PathBuf> = selection
        .iter()
        .filter(|(_, is_dir)| *is_dir)
        .map(|(path, _)| path)
        .collect();
    let files: Vec<PathBuf> = selection
        .iter()
        .filter(|(_, is_dir)| !*is_dir)
        .map(|(path, _)| path.clone())
        .collect();
    let folder = |dirs: &[&PathBuf], files: &[PathBuf]| -> Result<PathBuf, &'static str> {
        match (dirs, cwd) {
            ([dir], _) if files.is_empty() => Ok((*dir).clone()),
            ([], Some(cwd)) => Ok(cwd.to_path_buf()),
            ([], None) => Err("open-folder"),
            _ => Err("one-folder"),
        }
    };
    match mode {
        PickMode::Folder => {
            folder(&dirs, &files).map_or_else(PickChoice::Problem, |f| PickChoice::Done(vec![f]))
        }
        PickMode::Open { multiple } => {
            if files.is_empty() {
                return match dirs.as_slice() {
                    [dir] => PickChoice::Enter((*dir).clone()),
                    _ => PickChoice::Problem(if *multiple {
                        "select-files"
                    } else {
                        "select-file"
                    }),
                };
            }
            if !multiple && files.len() > 1 {
                return PickChoice::Problem("one-file");
            }
            PickChoice::Done(files)
        }
        PickMode::Save { .. } => {
            let typed = typed.trim();
            if typed.is_empty() {
                return PickChoice::Problem("type-name");
            }
            let target = if let Some(rest) = typed.strip_prefix("~/") {
                home.join(rest)
            } else if typed.starts_with('/') {
                PathBuf::from(typed)
            } else {
                match cwd {
                    Some(cwd) => cwd.join(typed),
                    None => return PickChoice::Problem("open-folder"),
                }
            };
            if target.is_dir() {
                return PickChoice::Enter(target);
            }
            if !target.parent().is_some_and(Path::is_dir) {
                return PickChoice::Problem("no-folder");
            }
            if target.symlink_metadata().is_ok() {
                return PickChoice::Confirm(vec![target.clone()], vec![target]);
            }
            PickChoice::Done(vec![target])
        }
        PickMode::SaveFiles { names } => match folder(&dirs, &files) {
            Err(problem) => PickChoice::Problem(problem),
            Ok(dir) => {
                let paths: Vec<PathBuf> = names
                    .iter()
                    .map(|name| {
                        dir.join(
                            Path::new(name)
                                .file_name()
                                .map(|n| n.to_os_string())
                                .unwrap_or_else(|| name.into()),
                        )
                    })
                    .collect();
                let taken: Vec<PathBuf> = paths
                    .iter()
                    .filter(|path| path.symlink_metadata().is_ok())
                    .cloned()
                    .collect();
                if taken.is_empty() {
                    PickChoice::Done(paths)
                } else {
                    PickChoice::Confirm(paths, taken)
                }
            }
        },
    }
}

/// Programs Dalil shows its own picker to by default (Lunar's list); every
/// other program's FileChooser request is forwarded to the GTK backend.
pub const DEFAULT_PICKER_APPS: &[&str] = &[
    "brave",
    "chrome",
    "chromium",
    "code",
    "antigravity",
    "antigravity-ide",
];

/// Whether a program (by executable path) gets the Dalil picker.
pub fn picker_listed(exe: &Path, apps: &[String]) -> bool {
    let name = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    // Electron/Chromium builds sometimes run as name-bin / name-stable.
    let base = name
        .trim_end_matches("-bin")
        .trim_end_matches("-stable")
        .to_owned();
    apps.iter().any(|app| {
        let app = app.trim().to_lowercase();
        !app.is_empty() && (app == name || app == base)
    })
}

/// The caller's unique bus name from a portal request handle
/// (`/org/freedesktop/portal/desktop/request/1_42/token` → `:1.42`).
pub fn portal_sender_of(handle: &str) -> Option<String> {
    let rest = handle.strip_prefix("/org/freedesktop/portal/desktop/request/")?;
    let sender = rest.split('/').next().filter(|s| !s.is_empty())?;
    Some(format!(":{}", sender.replace('_', ".")))
}

// ---------------------------------------------------------------------------
// CLI surface
// ---------------------------------------------------------------------------

/// Parsed Dalil command line. Unknown `--flags` are left alone (Rune owns
/// `--scene`/`--snap`/`--list-scenes`); the first positional argument is a
/// folder/file to open, as before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cli {
    pub service: bool,
    pub settings: bool,
    pub effective_view: bool,
    pub help: bool,
    pub version: bool,
    /// `--pick-folder FILE`: choose a folder, write its path to FILE
    /// (empty file when cancelled), then exit.
    pub pick_folder: Option<PathBuf>,
    /// `--pick-start DIR`: folder the picker starts in.
    pub pick_start: Option<PathBuf>,
    /// Internal portal IPC: request/result JSON files (see hard_service).
    pub pick_request: Option<PathBuf>,
    pub pick_result: Option<PathBuf>,
    /// `--properties PATH`: open the folder and show Properties for PATH
    /// (FileManager1 ShowItemProperties from the headless service).
    pub properties: Option<PathBuf>,
    pub positional: Option<PathBuf>,
}

pub fn parse_cli<I, S>(args: I) -> Cli
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut cli = Cli::default();
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| arg.as_ref().to_owned())
        .collect();
    let mut iter = args.into_iter().peekable();
    let _ = iter.next(); // program name
    while let Some(arg) = iter.next() {
        let arg = arg.as_str();
        let (flag, inline) = match arg.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_owned())),
            _ => (arg, None),
        };
        let value = |iter: &mut std::iter::Peekable<_>| -> Option<PathBuf> {
            inline
                .clone()
                .map(PathBuf::from)
                .or_else(|| iter.next().map(PathBuf::from))
        };
        match flag {
            "--service" => cli.service = true,
            "--settings" => cli.settings = true,
            "--effective-view" => cli.effective_view = true,
            "--help" | "-h" => cli.help = true,
            "--version" | "-V" => cli.version = true,
            "--pick-folder" => cli.pick_folder = value(&mut iter),
            "--pick-start" => cli.pick_start = value(&mut iter),
            "--pick-request" => cli.pick_request = value(&mut iter),
            "--pick-result" => cli.pick_result = value(&mut iter),
            "--properties" => cli.properties = value(&mut iter),
            _ if flag.starts_with('-') => {
                // Rune flags (--scene NAME, --snap, --out FILE...): skip the
                // flag and, for the known value-taking ones, its value.
                if matches!(flag, "--scene" | "--out" | "--scene-tree") && inline.is_none() {
                    let _ = iter.next();
                }
            }
            _ => {
                if cli.positional.is_none() {
                    cli.positional = Some(PathBuf::from(arg));
                }
            }
        }
    }
    cli
}

pub const CLI_HELP: &str = "\
Dalil — native file manager

Usage: dalil [FOLDER]
       dalil --settings
       dalil --service
       dalil --pick-folder FILE [--pick-start DIR]
       dalil --effective-view

  --settings        Open the Settings window
  --service         Run headless, answering org.freedesktop.FileManager1
                    and the FileChooser portal backend (picker apps only;
                    other apps are forwarded to the GTK dialog)
  --pick-folder     Choose a folder and write its path to FILE
                    (empty file when cancelled), then exit
  --pick-start      Folder the picker starts in (with --pick-folder)
  --effective-view  Print the pinned default view (or \"automatic\") and exit
  --help            This help
  --version         Print the version
";

/// The view a fresh start applies everywhere, from config.toml text:
/// the pinned «عرض افتراضي» when pinned, else `automatic`.
pub fn effective_view(config_toml: &str) -> String {
    let Ok(document) = config_toml.parse::<toml::Table>() else {
        return "automatic".into();
    };
    let Some(views) = document.get("views").and_then(toml::Value::as_table) else {
        return "automatic".into();
    };
    let pinned = views
        .get("pinned_default")
        .and_then(toml::Value::as_bool)
        .unwrap_or(false);
    if !pinned {
        return "automatic".into();
    }
    views
        .get("default_mode")
        .and_then(toml::Value::as_str)
        .filter(|mode| !mode.is_empty() && *mode != "automatic")
        .unwrap_or("automatic")
        .to_owned()
}

// ---------------------------------------------------------------------------
// Default file manager (xdg-mime) + previous-manager state
// ---------------------------------------------------------------------------

pub const DALIL_DESKTOP_ID: &str = "dalil.desktop";

/// Where the previous default file manager is remembered so uninstall /
/// restore can put it back (`$XDG_CONFIG_HOME/dalil/previous-file-manager`).
pub fn previous_manager_path(config_home: &Path) -> PathBuf {
    config_home.join("dalil").join("previous-file-manager")
}

pub fn read_previous_manager(config_home: &Path) -> Option<String> {
    let text = std::fs::read_to_string(previous_manager_path(config_home)).ok()?;
    let value = text.trim().to_owned();
    (!value.is_empty() && value != DALIL_DESKTOP_ID).then_some(value)
}

/// Remember `current` as the previous manager, unless it is Dalil itself or
/// one is already remembered (the first one wins, like Lunar's install.sh).
pub fn remember_previous_manager(config_home: &Path, current: &str) -> std::io::Result<()> {
    let current = current.trim();
    if current.is_empty() || current == DALIL_DESKTOP_ID {
        return Ok(());
    }
    let path = previous_manager_path(config_home);
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, format!("{current}\n"))
}

pub fn current_default_manager() -> Option<String> {
    run_with_timeout(
        &[
            "xdg-mime".into(),
            "query".into(),
            "default".into(),
            "inode/directory".into(),
        ],
        Duration::from_secs(5),
    )
    .ok()
    .map(|text| text.trim().to_owned())
    .filter(|text| !text.is_empty())
}

pub fn set_default_manager(desktop_id: &str) -> Result<(), String> {
    run_with_timeout(
        &[
            "xdg-mime".into(),
            "default".into(),
            desktop_id.into(),
            "inode/directory".into(),
        ],
        Duration::from_secs(10),
    )
    .map(|_| ())
}

/// Make Dalil the default, remembering whoever held the job before.
pub fn make_dalil_default(config_home: &Path) -> Result<String, String> {
    if let Some(current) = current_default_manager() {
        let _ = remember_previous_manager(config_home, &current);
    }
    set_default_manager(DALIL_DESKTOP_ID)?;
    match current_default_manager() {
        Some(current) if current == DALIL_DESKTOP_ID => Ok(current),
        Some(current) => Err(format!("default is still {current}")),
        None => Err("could not verify the folder association".into()),
    }
}

/// Put the remembered previous manager back. Returns who holds it now.
pub fn restore_previous_manager(config_home: &Path) -> Result<String, String> {
    let Some(previous) = read_previous_manager(config_home) else {
        return Err("no previous file manager remembered".into());
    };
    set_default_manager(&previous)?;
    Ok(previous)
}

// ---------------------------------------------------------------------------
// Hyprland cloud windows + cloud apps discovery
// ---------------------------------------------------------------------------

/// A window as `hyprctl clients -j` reports it (the fields Dalil needs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HyprWindow {
    pub address: String,
    pub class: String,
    pub initial_class: String,
    pub title: String,
    pub workspace_id: i64,
    pub focus_history_id: i64,
}

pub fn parse_hypr_clients(json: &str) -> Vec<HyprWindow> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let Some(clients) = value.as_array() else {
        return Vec::new();
    };
    clients
        .iter()
        .map(|client| HyprWindow {
            address: client["address"].as_str().unwrap_or_default().to_owned(),
            class: client["class"].as_str().unwrap_or_default().to_owned(),
            initial_class: client["initialClass"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            title: client["title"].as_str().unwrap_or_default().to_owned(),
            workspace_id: client["workspace"]["id"].as_i64().unwrap_or(0),
            focus_history_id: client["focusHistoryID"].as_i64().unwrap_or(99),
        })
        .collect()
}

pub fn hypr_available() -> bool {
    crate::medium::tool_available("hyprctl")
        && std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
}

pub fn hypr_clients() -> Vec<HyprWindow> {
    run_with_timeout(
        &["hyprctl".into(), "clients".into(), "-j".into()],
        Duration::from_secs(3),
    )
    .map(|json| parse_hypr_clients(&json))
    .unwrap_or_default()
}

/// Dalil's own workspace (the most recently focused Dalil window), so a
/// cloud window can be brought to where the user already is.
pub fn own_workspace(clients: &[HyprWindow]) -> Option<i64> {
    clients
        .iter()
        .filter(|window| window.class.eq_ignore_ascii_case("dalil"))
        .min_by_key(|window| window.focus_history_id)
        .map(|window| window.workspace_id)
}

/// Find the window belonging to a cloud app: by StartupWMClass / class
/// first, then by title containing the app name (PWA windows often carry
/// the site name as title and a browser class).
pub fn find_cloud_window<'a>(
    clients: &'a [HyprWindow],
    app_name: &str,
    wm_class: Option<&str>,
) -> Option<&'a HyprWindow> {
    if let Some(wm_class) = wm_class.filter(|class| !class.is_empty())
        && let Some(window) = clients.iter().find(|window| {
            window.class.eq_ignore_ascii_case(wm_class)
                || window.initial_class.eq_ignore_ascii_case(wm_class)
        })
    {
        return Some(window);
    }
    let name = app_name.to_lowercase();
    clients
        .iter()
        .filter(|window| !window.class.eq_ignore_ascii_case("dalil"))
        .find(|window| window.title.to_lowercase().contains(&name))
}

/// `hyprctl dispatch` argv to move a window to a workspace (silently, so
/// focus does not jump away mid-move) and then focus it.
pub fn hypr_bring_argv(address: &str, workspace_id: i64) -> Vec<Vec<String>> {
    vec![
        vec![
            "hyprctl".into(),
            "dispatch".into(),
            "movetoworkspacesilent".into(),
            format!("{workspace_id},address:{address}"),
        ],
        vec![
            "hyprctl".into(),
            "dispatch".into(),
            "focuswindow".into(),
            format!("address:{address}"),
        ],
    ]
}

/// Bring a cloud app's window to Dalil's workspace and focus it.
/// `Ok(false)` means no such window exists (caller launches the app).
pub fn hypr_bring_cloud_window(app_name: &str, wm_class: Option<&str>) -> Result<bool, String> {
    if !hypr_available() {
        return Ok(false);
    }
    let clients = hypr_clients();
    let Some(window) = find_cloud_window(&clients, app_name, wm_class) else {
        return Ok(false);
    };
    let workspace = own_workspace(&clients).unwrap_or(window.workspace_id);
    for argv in hypr_bring_argv(&window.address, workspace) {
        run_with_timeout(&argv, Duration::from_secs(3))?;
    }
    Ok(true)
}

/// A cloud/web app found in the desktop entries (Google Drive, WhatsApp,
/// Nextcloud, Dropbox, OneDrive, MEGA, Proton Drive, iCloud — Lunar's set).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudApp {
    pub name: String,
    pub exec: Vec<String>,
    pub wm_class: Option<String>,
    pub desktop_id: String,
}

const CLOUD_NAME_HINTS: &[&str] = &[
    "google drive",
    "whatsapp",
    "nextcloud",
    "dropbox",
    "onedrive",
    "mega",
    "proton drive",
    "icloud",
];

pub fn is_cloud_app_name(name: &str) -> bool {
    let name = name.to_lowercase();
    CLOUD_NAME_HINTS.iter().any(|hint| {
        if *hint == "mega" {
            name.split(|c: char| !c.is_alphanumeric())
                .any(|word| word == "mega")
        } else {
            name.contains(hint)
        }
    })
}

/// Parse one `.desktop` file into a cloud app, when it is one.
pub fn parse_cloud_desktop(id: &str, text: &str) -> Option<CloudApp> {
    let mut name = String::new();
    let mut exec = String::new();
    let mut wm_class = None;
    let mut hidden = false;
    let mut in_entry = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                "Name" if name.is_empty() => name = value.trim().to_owned(),
                "Exec" => exec = value.trim().to_owned(),
                "StartupWMClass" => wm_class = Some(value.trim().to_owned()),
                "Hidden" | "NoDisplay" => hidden = value.trim().eq_ignore_ascii_case("true"),
                _ => {}
            }
        }
    }
    if hidden || name.is_empty() || exec.is_empty() || !is_cloud_app_name(&name) {
        return None;
    }
    let argv: Vec<String> = crate::terminal::split_command_line(&exec)
        .into_iter()
        .filter(|arg| {
            !(arg.len() == 2
                && arg.starts_with('%')
                && arg.chars().nth(1).is_some_and(|c| c.is_ascii_alphabetic()))
        })
        .collect();
    if argv.is_empty() {
        return None;
    }
    // Browsers opening a PWA need their own window, not a tab in the
    // window the user is reading (Lunar's cloud_command rule).
    let mut argv = argv;
    let exe = Path::new(&argv[0])
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    const BROWSERS: &[&str] = &[
        "opera-gx",
        "opera",
        "brave",
        "brave-browser",
        "google-chrome-stable",
        "google-chrome",
        "chromium",
        "microsoft-edge-stable",
        "vivaldi",
        "firefox",
        "zen",
        "zen-browser",
    ];
    if BROWSERS.contains(&exe.as_str())
        && !argv
            .iter()
            .any(|arg| arg.starts_with("--app") || arg.starts_with("--new-window"))
    {
        argv.insert(1, "--new-window".into());
    }
    Some(CloudApp {
        name,
        exec: argv,
        wm_class,
        desktop_id: id.to_owned(),
    })
}

/// Cloud apps from the XDG application directories, de-duplicated by name.
pub fn discover_cloud_apps(app_dirs: &[PathBuf]) -> Vec<CloudApp> {
    let mut seen = std::collections::HashSet::new();
    let mut apps = Vec::new();
    for dir in app_dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "desktop") {
                continue;
            }
            let id = entry.file_name().to_string_lossy().into_owned();
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(app) = parse_cloud_desktop(&id, &text)
                && seen.insert(app.name.to_lowercase())
            {
                apps.push(app);
            }
        }
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

pub fn xdg_app_dirs(home: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![home.join(".local/share/applications")];
    let data_dirs =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    for dir in data_dirs.split(':').filter(|dir| !dir.is_empty()) {
        dirs.push(Path::new(dir).join("applications"));
    }
    dirs
}

// ---------------------------------------------------------------------------
// Embedded console (pipe-backed shell; see module docs for the PTY limit)
// ---------------------------------------------------------------------------

/// A line-oriented shell session inside the window. Commands run in a real
/// `$SHELL` process whose stdin/stdout/stderr are pipes; `cd` persists
/// because it is the same shell. Output lines arrive on the receiver.
pub struct ConsoleSession {
    child: Child,
    stdin: ChildStdin,
    pub output: Receiver<String>,
    pub cwd: PathBuf,
}

impl ConsoleSession {
    pub fn start(cwd: &Path) -> Result<Self, String> {
        let shell = std::env::var("SHELL")
            .ok()
            .filter(|shell| !shell.trim().is_empty())
            .unwrap_or_else(|| "/bin/sh".into());
        Self::start_with(&shell, cwd)
    }

    pub fn start_with(shell: &str, cwd: &Path) -> Result<Self, String> {
        let mut child = Command::new(shell)
            .current_dir(cwd)
            .env("TERM", "dumb")
            .env("PS1", "")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("{shell}: {error}"))?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let (tx, output) = channel::<String>();
        for stream in [
            child
                .stdout
                .take()
                .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
            child
                .stderr
                .take()
                .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>),
        ]
        .into_iter()
        .flatten()
        {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(stream);
                for line in reader.lines() {
                    match line {
                        Ok(line) => {
                            if tx.send(strip_ansi(&line)).is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            });
        }
        Ok(Self {
            child,
            stdin,
            output,
            cwd: cwd.to_path_buf(),
        })
    }

    /// Send one command line. The shell echoes nothing (no PTY), so the UI
    /// prints the command itself, like a terminal would.
    pub fn run(&mut self, command: &str) -> Result<(), String> {
        writeln!(self.stdin, "{command}").map_err(|error| error.to_string())?;
        self.stdin.flush().map_err(|error| error.to_string())?;
        if let Some(dir) = command.trim().strip_prefix("cd ") {
            let dir = dir
                .trim()
                .split([' ', ';', '&', '|'])
                .next()
                .unwrap_or_default()
                .trim_matches(['"', '\'']);
            let next = if dir == "~" || dir.starts_with("~/") {
                std::env::var_os("HOME")
                    .map(|home| Path::new(&home).join(dir.trim_start_matches("~/")))
                    .unwrap_or_else(|| self.cwd.clone())
            } else if Path::new(dir).is_absolute() {
                PathBuf::from(dir)
            } else {
                self.cwd.join(dir)
            };
            if next.is_dir() {
                self.cwd = next;
            }
        }
        Ok(())
    }

    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for ConsoleSession {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Strip ANSI escape sequences (colors, cursor moves) from console output:
/// the embedded console renders plain text lines.
pub fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.next() {
                Some('[') => {
                    for c in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    for c in chars.by_ref() {
                        if c == '\u{7}' {
                            break;
                        }
                    }
                }
                _ => {}
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_addresses_normalize_and_strip_passwords() {
        let smb = parse_remote_address("smb://user:secret@NAS/Media").unwrap();
        assert_eq!(smb.uri, "smb://user@nas/Media");
        assert!(smb.had_password);
        assert_eq!(smb.label(), "smb://nas/Media");

        assert_eq!(
            parse_remote_address("ssh://mo@host:2222/home/mo")
                .unwrap()
                .uri,
            "sftp://mo@host:2222/home/mo"
        );
        assert_eq!(
            parse_remote_address("davs://cloud.example.com/remote.php/dav")
                .unwrap()
                .scheme,
            "davs"
        );
        assert_eq!(
            parse_remote_address("ftp://ftp.example.com/pub")
                .unwrap()
                .host,
            "ftp.example.com"
        );
        // Bare host/share is SMB, like Nautilus.
        assert_eq!(
            parse_remote_address("nas/media").unwrap().uri,
            "smb://nas/media"
        );
        let drive = parse_remote_address("google-drive://User@Gmail.com/").unwrap();
        assert!(drive.is_google_drive());
        assert_eq!(drive.host, "User@Gmail.com");
        assert_eq!(
            google_drive_uri("user@gmail.com"),
            "google-drive://user@gmail.com/"
        );

        assert_eq!(parse_remote_address("  "), Err("empty"));
        assert_eq!(parse_remote_address("gopher://host/"), Err("scheme"));
        assert_eq!(parse_remote_address("smb://"), Err("host"));
        assert_eq!(parse_remote_address("sftp://host:notaport/"), Err("port"));
    }

    #[test]
    fn gvfs_dir_names_describe_mounts() {
        assert_eq!(
            describe_gvfs_dir("smb-share:server=nas,share=media"),
            ("smb".into(), "media on nas".into())
        );
        assert_eq!(
            describe_gvfs_dir("sftp:host=example.com,user=mo"),
            ("sftp".into(), "mo@example.com".into())
        );
        assert_eq!(
            describe_gvfs_dir("google-drive:host=gmail.com,user=mo"),
            ("google-drive".into(), "mo@gmail.com".into())
        );
        assert_eq!(
            describe_gvfs_dir("dav:host=cloud.example.com,ssl=true"),
            ("dav".into(), "cloud.example.com".into())
        );
    }

    #[test]
    fn mount_discovery_finds_the_local_path() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("smb-share:server=nas,share=media")).unwrap();
        std::fs::create_dir(root.path().join("google-drive:host=gmail.com,user=mo")).unwrap();
        let mounts = list_remote_mounts(root.path());
        assert_eq!(mounts.len(), 2);
        let smb = parse_remote_address("smb://nas/media").unwrap();
        assert!(find_mount_for(root.path(), &smb).is_some());
        let drive = parse_remote_address("google-drive://mo@gmail.com/").unwrap();
        assert!(find_mount_for(root.path(), &drive).is_some());
        let other = parse_remote_address("smb://other/share").unwrap();
        assert!(find_mount_for(root.path(), &other).is_none());
        // Already mounted: mount_remote returns it without running gio.
        assert!(mount_remote(root.path(), &smb).is_ok());
    }

    #[test]
    fn goa_accounts_parse_without_a_real_account() {
        let text = "\
[Account account_123]
Provider=google
Identity=mo@gmail.com
PresentationIdentity=mo@gmail.com
FilesEnabled=true

[Account account_456]
Provider=google
Identity=work@example.com
FilesEnabled=false

[Account account_789]
Provider=nextcloud
Identity=mo@cloud.example.com
";
        let accounts = parse_goa_accounts(text);
        assert_eq!(accounts.len(), 3);
        assert_eq!(accounts[0].drive_uri(), "google-drive://mo@gmail.com/");
        let dir = tempfile::tempdir().unwrap();
        let goa = dir.path().join("goa-1.0");
        std::fs::create_dir_all(&goa).unwrap();
        std::fs::write(goa.join("accounts.conf"), text).unwrap();
        let drive = google_drive_accounts(dir.path());
        assert_eq!(drive.len(), 1, "only Google + FilesEnabled mounts Drive");
        assert_eq!(drive[0].identity, "mo@gmail.com");
        assert!(google_drive_accounts(Path::new("/nonexistent")).is_empty());
    }

    #[test]
    fn saved_servers_never_store_passwords() {
        let mut servers = SavedServers::default();
        servers.upsert("", "smb://user:secret@nas/media").unwrap();
        assert_eq!(servers.saved[0].uri, "smb://user@nas/media");
        assert!(!format!("{:?}", servers).contains("secret"));
        servers.upsert("NAS", "smb://user@nas/media").unwrap();
        assert_eq!(servers.saved.len(), 1, "upsert replaces by URI");
        assert_eq!(servers.saved[0].name, "NAS");
        servers.remove("smb://user@nas/media");
        assert!(servers.saved.is_empty());
    }

    #[test]
    fn picker_filters_glob_and_mime() {
        let images = PickFilter {
            name: "Images".into(),
            globs: vec!["*.[pP][nN][gG]".into(), "*.jpg".into()],
            mimes: vec!["image/*".into()],
        };
        assert!(images.matches("photo.PNG", || "image/png".into()));
        assert!(images.matches("photo.webp", || "image/webp".into()));
        assert!(!images.matches("notes.txt", || "text/plain".into()));
        assert!(glob_match("*.tar.gz", "a.TAR.GZ"));
        assert!(!glob_match("*.tar.gz", "a.gz"));
        assert!(mime_match("*/*", "anything/at-all"));
        let folder_mode = PickMode::Folder;
        assert!(images.shows(&folder_mode, "sub", true, String::new));
        assert!(!images.shows(&folder_mode, "photo.png", false, || "image/png".into()));
    }

    #[test]
    fn picker_choice_covers_every_mode() {
        let home = Path::new("/home/mo");
        let cwd = Path::new("/home/mo/docs");
        // Folder: selected dir, else cwd.
        assert_eq!(
            pick_choose(&PickMode::Folder, Some(cwd), &[], "", home),
            PickChoice::Done(vec![cwd.to_path_buf()])
        );
        // Open single: a selected folder means "go in", two files is a problem.
        assert_eq!(
            pick_choose(
                &PickMode::Open { multiple: false },
                Some(cwd),
                &[(cwd.join("sub"), true)],
                "",
                home
            ),
            PickChoice::Enter(cwd.join("sub"))
        );
        assert_eq!(
            pick_choose(
                &PickMode::Open { multiple: false },
                Some(cwd),
                &[(cwd.join("a.txt"), false), (cwd.join("b.txt"), false)],
                "",
                home
            ),
            PickChoice::Problem("one-file")
        );
        // Save: existing target asks to replace; ~/ expands.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("taken.txt"), b"x").unwrap();
        assert!(matches!(
            pick_choose(
                &PickMode::Save {
                    name: "taken.txt".into()
                },
                Some(dir.path()),
                &[],
                "taken.txt",
                home
            ),
            PickChoice::Confirm(_, _)
        ));
        assert_eq!(
            pick_choose(
                &PickMode::Save {
                    name: String::new()
                },
                Some(cwd),
                &[],
                "~/new.txt",
                dir.path()
            ),
            PickChoice::Done(vec![dir.path().join("new.txt")])
        );
        // SaveFiles: names land in the chosen folder, basenames only.
        assert_eq!(
            pick_choose(
                &PickMode::SaveFiles {
                    names: vec!["../a.txt".into(), "b.txt".into()]
                },
                Some(cwd),
                &[],
                "",
                home
            ),
            PickChoice::Done(vec![cwd.join("a.txt"), cwd.join("b.txt")])
        );
    }

    #[test]
    fn picker_routing_and_sender() {
        let apps: Vec<String> = DEFAULT_PICKER_APPS.iter().map(|s| s.to_string()).collect();
        assert!(picker_listed(Path::new("/usr/bin/brave"), &apps));
        assert!(picker_listed(Path::new("/opt/code/code-bin"), &apps));
        assert!(!picker_listed(Path::new("/usr/bin/firefox"), &apps));
        assert_eq!(
            portal_sender_of("/org/freedesktop/portal/desktop/request/1_42/tok"),
            Some(":1.42".into())
        );
        assert_eq!(portal_sender_of("/elsewhere"), None);
    }

    #[test]
    fn cli_parses_hard_flags_and_leaves_rune_flags_alone() {
        let cli = parse_cli(["dalil", "--service"]);
        assert!(cli.service);
        let cli = parse_cli([
            "dalil",
            "--pick-folder",
            "/tmp/out",
            "--pick-start",
            "/home/mo",
        ]);
        assert_eq!(cli.pick_folder, Some(PathBuf::from("/tmp/out")));
        assert_eq!(cli.pick_start, Some(PathBuf::from("/home/mo")));
        let cli = parse_cli(["dalil", "--scene", "files", "--snap", "/home/mo/docs"]);
        assert_eq!(cli.positional, Some(PathBuf::from("/home/mo/docs")));
        let cli = parse_cli(["dalil", "--settings", "--effective-view"]);
        assert!(cli.settings && cli.effective_view);
        assert_eq!(
            effective_view("[views]\ndefault_mode = \"icons\"\npinned_default = true\n"),
            "icons"
        );
        assert_eq!(
            effective_view("[views]\ndefault_mode = \"icons\"\n"),
            "automatic"
        );
        assert_eq!(effective_view("not toml ["), "automatic");
    }

    #[test]
    fn previous_manager_is_remembered_once() {
        let dir = tempfile::tempdir().unwrap();
        remember_previous_manager(dir.path(), "org.gnome.Nautilus.desktop").unwrap();
        remember_previous_manager(dir.path(), "dolphin.desktop").unwrap();
        assert_eq!(
            read_previous_manager(dir.path()).as_deref(),
            Some("org.gnome.Nautilus.desktop"),
            "the first previous manager wins"
        );
        let empty = tempfile::tempdir().unwrap();
        remember_previous_manager(empty.path(), DALIL_DESKTOP_ID).unwrap();
        assert_eq!(read_previous_manager(empty.path()), None);
    }

    #[test]
    fn hyprland_windows_and_cloud_lookup() {
        let json = r#"[
          {"address":"0x1","class":"dalil","initialClass":"dalil","title":"Dalil",
           "workspace":{"id":3},"focusHistoryID":0},
          {"address":"0x2","class":"chrome","initialClass":"chrome",
           "title":"WhatsApp Web","workspace":{"id":1},"focusHistoryID":2}
        ]"#;
        let clients = parse_hypr_clients(json);
        assert_eq!(clients.len(), 2);
        assert_eq!(own_workspace(&clients), Some(3));
        let window = find_cloud_window(&clients, "WhatsApp", None).unwrap();
        assert_eq!(window.address, "0x2");
        assert_eq!(
            hypr_bring_argv("0x2", 3)[0],
            vec![
                "hyprctl",
                "dispatch",
                "movetoworkspacesilent",
                "3,address:0x2"
            ]
        );
        assert!(parse_hypr_clients("nope").is_empty());
    }

    #[test]
    fn cloud_desktop_entries_parse() {
        let text = "\
[Desktop Entry]
Type=Application
Name=WhatsApp
Exec=brave --app=https://web.whatsapp.com %U
StartupWMClass=brave-web.whatsapp.com
";
        let app = parse_cloud_desktop("whatsapp.desktop", text).unwrap();
        assert_eq!(app.name, "WhatsApp");
        assert_eq!(app.wm_class.as_deref(), Some("brave-web.whatsapp.com"));
        assert!(!app.exec.iter().any(|arg| arg == "%U"));
        assert!(
            parse_cloud_desktop(
                "x.desktop",
                "[Desktop Entry]\nName=Text Editor\nExec=gedit\n"
            )
            .is_none()
        );
        assert!(is_cloud_app_name("MEGA Sync"));
        assert!(!is_cloud_app_name("Megaphone"));
    }

    #[test]
    fn file_uris_round_trip() {
        let path = Path::new("/home/mo/My Docs/ملف #1.txt");
        let uri = path_to_file_uri(path);
        assert_eq!(file_uri_to_path(&uri), Some(path.to_path_buf()));
        assert_eq!(
            file_uri_to_path("file:///home/mo/a%20b"),
            Some(PathBuf::from("/home/mo/a b"))
        );
        assert_eq!(file_uri_to_path("smb://nas/media"), None);
    }

    #[test]
    fn embedded_console_runs_commands_and_keeps_cd() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let mut console = ConsoleSession::start_with("/bin/sh", dir.path()).unwrap();
        console.run("echo hello-dalil").unwrap();
        console.run("cd sub && pwd").unwrap();
        let mut lines = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && !lines.iter().any(|line: &String| line.ends_with("/sub"))
        {
            if let Ok(line) = console.output.recv_timeout(Duration::from_millis(200)) {
                lines.push(line);
            }
        }
        assert!(lines.iter().any(|line| line == "hello-dalil"), "{lines:?}");
        assert!(lines.iter().any(|line| line.ends_with("/sub")), "{lines:?}");
        assert_eq!(console.cwd, sub);
        assert_eq!(strip_ansi("\u{1b}[31mred\u{1b}[0m"), "red");
    }
}

/// `[picker]` programs that get Dalil's own file picker (portal routing).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PickerApps {
    pub apps: Vec<String>,
}

impl Default for PickerApps {
    fn default() -> Self {
        Self {
            apps: DEFAULT_PICKER_APPS.iter().map(|s| s.to_string()).collect(),
        }
    }
}
