//! App Sandbox document access granted by the system file picker or Finder.

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::sync::LazyLock;

use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_foundation::{
    NSData, NSDataWritingOptions, NSHomeDirectory, NSURL, NSURLBookmarkCreationOptions,
    NSURLBookmarkResolutionOptions,
};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};

// The OS can keep this scope active only while the URL is retained. File tabs,
// the explorer, and background readers share the process-wide grant.
static ACTIVE: LazyLock<Mutex<HashMap<PathBuf, ScopedUrl>>> = LazyLock::new(Mutex::default);

struct ScopedUrl(Retained<NSURL>);

impl Drop for ScopedUrl {
    #[allow(
        unsafe_code,
        reason = "balances a successful startAccessingSecurityScopedResource"
    )]
    fn drop(&mut self) {
        unsafe { self.0.stopAccessingSecurityScopedResource() };
    }
}

#[must_use]
pub fn home() -> Option<PathBuf> {
    std::env::var_os("APP_SANDBOX_CONTAINER_ID")
        .map(|_| PathBuf::from(NSHomeDirectory().to_string()))
}

fn url(path: &Path) -> anyhow::Result<Retained<NSURL>> {
    let filesystem_path = CString::new(path.as_os_str().as_bytes())?;
    #[allow(
        unsafe_code,
        reason = "NSURL copies the valid NUL-terminated filesystem path"
    )]
    let url = unsafe {
        NSURL::fileURLWithFileSystemRepresentation_isDirectory_relativeToURL(
            NonNull::from(&filesystem_path.as_bytes_with_nul()[0]).cast(),
            path.is_dir(),
            None,
        )
    };
    Ok(url)
}

fn bookmark_path(path: &Path) -> anyhow::Result<PathBuf> {
    let hash = Sha256::digest(path.as_os_str().as_bytes());
    Ok(super::paths::config_subdir("document-access")?.join(hex::encode(hash)))
}

fn persist(path: &Path, url: &NSURL) -> anyhow::Result<()> {
    let data = url
        .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
            NSURLBookmarkCreationOptions::WithSecurityScope,
            None,
            None,
        )
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    super::atomic_write::atomic_write_file(&bookmark_path(path)?, &data.to_vec()).map(drop)
}

/// Save permission obtained by an explicit user selection. A failed bookmark
/// does not affect access already granted for this launch.
pub fn remember(path: &Path) {
    let Some(home) = home() else { return };
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if !path.is_absolute() || path.starts_with(home) {
        return;
    }
    if let Err(error) = url(&path).and_then(|url| persist(&path, &url)) {
        log::debug!("Could not persist selected document access: {error}");
    }
}

/// Restore an exact file grant or a grant for a previously selected directory.
/// A relocated bookmark is left inactive until the user opens its new path.
pub fn restore(path: &Path) {
    let Some(home) = home() else { return };
    if !path.is_absolute() || path.starts_with(home) {
        return;
    }
    let mut active = ACTIVE.lock();
    if path.ancestors().any(|parent| active.contains_key(parent)) {
        return;
    }
    for parent in path.ancestors() {
        let Ok(bookmark) = bookmark_path(parent).and_then(|file| Ok(fs::read(file)?)) else {
            continue;
        };
        if let Some((url, stale)) = activate(parent, &bookmark) {
            if stale && let Err(error) = persist(parent, &url.0) {
                log::debug!("Could not renew document access: {error}");
            }
            active.insert(parent.to_path_buf(), url);
            break;
        }
    }
}

#[allow(
    unsafe_code,
    reason = "Foundation requires an initialized out parameter and balanced scope access"
)]
fn activate(path: &Path, bookmark: &[u8]) -> Option<(ScopedUrl, bool)> {
    let data = NSData::with_bytes(bookmark);
    let mut stale = Bool::NO;
    let url = unsafe {
        NSURL::URLByResolvingBookmarkData_options_relativeToURL_bookmarkDataIsStale_error(
            &data,
            NSURLBookmarkResolutionOptions::WithSecurityScope
                | NSURLBookmarkResolutionOptions::WithoutUI,
            None,
            &raw mut stale,
        )
    }
    .ok()?;
    let resolved = unsafe { CStr::from_ptr(url.fileSystemRepresentation().as_ptr()) };
    if resolved.to_bytes() != path.as_os_str().as_bytes()
        || !unsafe { url.startAccessingSecurityScopedResource() }
    {
        return None;
    }
    Some((ScopedUrl(url), stale.as_bool()))
}

/// Release restored file permissions when the app shuts down.
pub fn release_all() {
    ACTIVE.lock().clear();
}

/// Write through Foundation when the user selected a file without granting
/// permission to create a sibling temporary file in its containing directory.
pub(super) fn write_selected_file(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let url = url(path)?;
    NSData::with_bytes(bytes)
        .writeToURL_options_error(&url, NSDataWritingOptions::Atomic)
        .map_err(|error| anyhow::anyhow!("{error}"))
}
