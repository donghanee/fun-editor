// Modified for Funiz Editor. Original Fulgur license and notices apply.
use super::paths::{normalize_remote_path, parent_remote_path, resolve_home_relative_path};
use crate::fulgur::sync::ssh::REMOTE_ROOT_PATH;
use crate::fulgur::sync::ssh::error::SshError;
use crate::fulgur::sync::ssh::session::SshSession;
use ssh2::ErrorCode;
use std::io::Read;
use std::path::Path;

const MAX_BYTES: u64 = 256 * 1024 * 1024;

/// Read a file from the remote host via SFTP.
///
/// ### Arguments
/// - `session`: Established SSH session with SFTP subsystem.
/// - `remote_path`: Absolute or home-relative (`~/...`) path on the remote host.
///
/// ### Errors
/// - Returns an `SshError::SftpError` when the remote home directory cannot be resolved,
///   when the remote file cannot be opened (missing, permission denied), or when an I/O
///   error occurs while reading.
///
/// ### Returns
/// - `Ok(Vec<u8>)`: Raw file contents.
/// - `Err(SshError::SftpError)`: File not found, permission denied, or I/O error.
pub fn read_remote_file(session: &SshSession, remote_path: &str) -> Result<Vec<u8>, SshError> {
    let remote_path = resolve_home_relative_path(session, remote_path)?;
    let mut file = session
        .sftp
        .open(Path::new(&remote_path))
        .map_err(|e| SshError::SftpError(format!("Cannot open {remote_path}: {e}")))?;

    if file
        .stat()
        .ok()
        .and_then(|stat| stat.size)
        .is_some_and(|size| size > MAX_BYTES)
    {
        return Err(SshError::SftpError(
            "Remote file exceeds the 256 MiB limit".into(),
        ));
    }
    let mut buf = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|e| SshError::SftpError(format!("Read error on {remote_path}: {e}")))?;

    if buf.len() as u64 > MAX_BYTES {
        return Err(SshError::SftpError(
            "Remote file exceeds the 256 MiB limit".into(),
        ));
    }
    Ok(buf)
}

/// Type classification for a remote SFTP path.
pub enum RemotePathKind {
    /// Path points to a regular file.
    File,
    /// Path points to a directory.
    Directory,
    /// Path does not exist on the remote host.
    Missing,
}

/// A single entry in a remote directory listing.
#[derive(Clone, Debug)]
pub struct RemoteDirectoryEntry {
    pub name: String,
    pub is_dir: bool,
    pub full_path: String,
}

/// Classify a remote path as file, directory, or missing.
///
/// ### Arguments
/// - `session`: Established SSH session with SFTP subsystem.
/// - `remote_path`: Path to classify on the remote host.
///
/// ### Errors
/// - Returns an `SshError::SftpError` if the remote home directory cannot be
///   resolved, or if the SFTP metadata lookup fails for a reason other than the
///   path being missing.
///
/// ### Returns
/// - `Ok(RemotePathKind::File)`: Path exists and is a file.
/// - `Ok(RemotePathKind::Directory)`: Path exists and is a directory.
/// - `Ok(RemotePathKind::Missing)`: Path does not exist.
/// - `Err(SshError::SftpError)`: Metadata lookup failed for another reason.
pub fn classify_remote_path(
    session: &SshSession,
    remote_path: &str,
) -> Result<RemotePathKind, SshError> {
    let normalized = resolve_home_relative_path(session, &normalize_remote_path(remote_path))?;
    let path = Path::new(&normalized);
    match session.sftp.stat(path) {
        Ok(stat) => {
            if let Some(perm) = stat.perm {
                // POSIX mode bits where 0o040000 indicates a directory.
                if perm & 0o170_000 == 0o040_000 {
                    return Ok(RemotePathKind::Directory);
                }
                return Ok(RemotePathKind::File);
            }

            // Fallback when the server omits mode bits.
            if session.sftp.opendir(path).is_ok() {
                Ok(RemotePathKind::Directory)
            } else {
                Ok(RemotePathKind::File)
            }
        }
        Err(err) => match err.code() {
            ErrorCode::SFTP(2) => Ok(RemotePathKind::Missing),
            _ => Err(SshError::SftpError(format!(
                "Cannot inspect {normalized}: {err}"
            ))),
        },
    }
}

/// Find the closest existing remote directory for an input path.
///
/// ### Description
/// Walks upward through parent paths until it finds an existing directory,
/// falling back to `/` if needed.
///
/// ### Arguments
/// - `session`: Established SSH session with SFTP subsystem.
/// - `path`: Candidate path to resolve.
///
/// ### Errors
/// - Returns an `SshError::SftpError` if the remote home directory cannot be
///   resolved, or if a path classification check fails unexpectedly while walking
///   upward.
///
/// ### Returns
/// - `Ok(String)`: Closest existing directory path, always absolute.
/// - `Err(SshError::SftpError)`: Path checks failed unexpectedly.
pub fn closest_existing_remote_directory(
    session: &SshSession,
    path: &str,
) -> Result<String, SshError> {
    let mut candidate = resolve_home_relative_path(session, &normalize_remote_path(path))?;
    loop {
        match classify_remote_path(session, &candidate)? {
            RemotePathKind::Directory => return Ok(candidate),
            RemotePathKind::File | RemotePathKind::Missing => {
                if candidate == REMOTE_ROOT_PATH {
                    return Ok(REMOTE_ROOT_PATH.to_string());
                }
                candidate = parent_remote_path(&candidate);
            }
        }
    }
}

/// Read and sort a remote directory listing.
///
/// ### Arguments
/// - `session`: Established SSH session with SFTP subsystem.
/// - `directory`: Existing remote directory path.
///
/// ### Errors
/// - Returns an `SshError::SftpError` if the remote home directory cannot be
///   resolved, or if the remote directory cannot be read.
///
/// ### Returns
/// - `Ok(Vec<RemoteDirectoryEntry>)`: Directory entries sorted with directories first,
///   each with an absolute `full_path`.
/// - `Err(SshError::SftpError)`: Directory read failed.
pub fn list_remote_directory(
    session: &SshSession,
    directory: &str,
) -> Result<Vec<RemoteDirectoryEntry>, SshError> {
    // Preserve literal server-returned names, including trailing spaces and backslashes.
    let directory = if directory.starts_with('/') {
        directory.to_owned()
    } else {
        resolve_home_relative_path(session, &normalize_remote_path(directory))?
    };
    let path = Path::new(&directory);
    let mut entries = session
        .sftp
        .readdir(path)
        .map_err(|e| SshError::SftpError(format!("Cannot list directory {directory}: {e}")))?
        .into_iter()
        .filter_map(|(entry_path, stat)| {
            if entry_path.parent() != Some(path) {
                return None;
            }
            let name = entry_path.file_name()?.to_str()?.to_owned();
            let is_dir = stat.perm.is_some_and(|perm| perm & 0o170_000 == 0o040_000);
            let full_path = format!("{}/{}", directory.trim_end_matches('/'), name);
            Some(RemoteDirectoryEntry {
                name,
                is_dir,
                full_path,
            })
        })
        .collect::<Vec<_>>();

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    entries.truncate(500);
    Ok(entries)
}

pub(crate) fn list_remote_parent_directory(
    session: &SshSession,
    directory: &str,
) -> Result<(String, Vec<RemoteDirectoryEntry>), SshError> {
    let directory = resolve_home_relative_path(session, directory)?;
    let parent = format!("{}/..", directory.trim_end_matches('/'));
    let resolved = session
        .sftp
        .realpath(Path::new(&parent))
        .map_err(|err| SshError::SftpError(err.to_string()))?;
    let parent = resolved.to_str().ok_or_else(|| {
        SshError::SftpError("The remote parent directory path is not valid UTF-8".into())
    })?;
    let entries = list_remote_directory(session, parent)?;
    Ok((parent.to_owned(), entries))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "run scripts/test-sftp.sh for a disposable loopback server"]
    fn lists_parent_of_home_and_absolute_paths_over_disposable_ssh() {
        let fixture = std::env::var_os("FUNIZ_SFTP_FIXTURE").unwrap();
        let session = crate::test_support::ssh_session::connect(Path::new(&fixture), 1, "key");
        let session = SshSession {
            sftp: session.sftp().unwrap(),
            session,
        };

        for (path, expected, child) in [
            ("~/", "/home", "/home/tester"),
            ("~/.ssh/", "/home/tester", "/home/tester/.ssh"),
            ("/fixture/locked", "/fixture", "/fixture/locked"),
            ("/fixture/", "/", "/fixture"),
        ] {
            let (parent, entries) = list_remote_parent_directory(&session, path).unwrap();
            assert_eq!(parent, expected);
            assert!(
                entries
                    .iter()
                    .any(|entry| entry.is_dir && entry.full_path == child)
            );
        }
    }
}
