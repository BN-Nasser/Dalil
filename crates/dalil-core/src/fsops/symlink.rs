//! Create symbolic links beside their sources ("Create Symbolic Link").
//!
//! Each source gets a link in its own folder named `name (link).ext`,
//! numbered (`name (link 2).ext`…) when that name is taken. The link
//! points at the source's file name only (a relative target), so moving
//! or renaming the whole folder keeps the link working. Nothing is ever
//! overwritten: if the chosen name appears between the check and the
//! creation, the next numbered name is tried instead.
//!
//! Windows needs to know whether the target is a directory
//! (`symlink_dir` vs `symlink_file`) and creating links there requires
//! Developer Mode or the create-symlink privilege; when Windows refuses,
//! the per-item error says so through the usual aggregated error path.

use std::io;
use std::path::Path;

use crate::model::EntryKind;

use super::conflict::{NameStyle, unique_name};
use super::{FlowError, Job, PlanPair, kind_of_path, map_io};

/// Create one symbolic link at `link` pointing at `target` (stored as
/// given; callers pass a bare file name for a same-folder relative link).
/// `target_is_dir` only matters on Windows, which records the kind in
/// the link itself.
pub(crate) fn create_link(target: &Path, link: &Path, target_is_dir: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        let _ = target_is_dir;
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        if target_is_dir {
            std::os::windows::fs::symlink_dir(target, link)
        } else {
            std::os::windows::fs::symlink_file(target, link)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link, target_is_dir);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "symbolic links are not supported on this platform",
        ))
    }
}

impl Job<'_> {
    /// One link per pair, beside its source. Per-item failures (a source
    /// that vanished, a read-only folder, Windows without the symlink
    /// privilege) are recorded and the rest still run.
    pub(crate) fn symlink_pairs(&mut self, pairs: &[PlanPair]) {
        for pair in pairs {
            if let Err(flow) = self.check_cancel() {
                self.handle(flow);
                return;
            }
            self.set_current(&pair.source);
            match self.symlink_one(&pair.source) {
                Ok(link) => {
                    self.changes.created(&link);
                    self.progress.files_done += 1;
                    self.emit(true);
                }
                Err(flow) => {
                    if !self.handle(flow) {
                        return;
                    }
                }
            }
        }
    }

    fn symlink_one(&mut self, source: &Path) -> Result<std::path::PathBuf, FlowError> {
        let name = source.file_name().ok_or_else(|| {
            FlowError::Io(map_io(
                source,
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "a filesystem root cannot get a link beside it",
                ),
            ))
        })?;
        let parent = source
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        // The kind follows the source itself, not what it points at: a
        // link to a folder is still created as a file link on Windows,
        // matching what the shell does for link-to-link.
        let is_dir = kind_of_path(source) == EntryKind::Dir;
        // unique_name checks the disk; a name grabbed in the meantime
        // makes creation fail with AlreadyExists, so retry numbered.
        for _ in 0..100 {
            let link = unique_name(parent, name, NameStyle::Link, is_dir);
            match create_link(Path::new(name), &link, is_dir) {
                Ok(()) => return Ok(link),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(FlowError::Io(map_io(&link, error))),
            }
        }
        Err(FlowError::Io(map_io(
            source,
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                "no free link name beside this item",
            ),
        )))
    }
}
