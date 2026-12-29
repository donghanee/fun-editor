// Modified for Funiz Editor. Original Fulgur license and notices apply.
mod browse;
mod delete;
mod paths;
mod version;
mod write;

pub(crate) use browse::list_remote_parent_directory;
pub use browse::{
    MAX_REMOTE_FILE_BYTES, RemoteDirectoryEntry, RemotePathKind, classify_remote_path,
    closest_existing_remote_directory, list_remote_directory, not_regular_file_error,
    read_remote_file, read_versioned_file,
};
pub use delete::delete_remote_folder;
pub use paths::{parent_remote_path, resolve_home_relative_path};
pub use version::{
    RemoteBaseline, RemoteConflict, RemoteFileVersion, RemoteWriteGuard, RemoteWriteOutcome,
};
pub(crate) use write::replace_remote_file;
pub use write::{content_version, write_remote_file};

pub(crate) fn document_path(
    session: &super::session::SshSession,
    root: &str,
    target: &str,
) -> Result<String, super::error::SshError> {
    let canonical = |value: &str| {
        let expanded = resolve_home_relative_path(session, value)?;
        session
            .sftp
            .realpath(std::path::Path::new(&expanded))
            .map_err(|err| super::error::SshError::SftpError(err.to_string()))
    };
    let root = canonical(root)?;
    let target = canonical(target)?;
    if !target.starts_with(root)
        || crate::fulgur::utils::http::check_resource_path(&target).is_err()
    {
        return Err(super::error::SshError::SftpError(
            "Document link outside the permitted workspace".into(),
        ));
    }
    target
        .into_os_string()
        .into_string()
        .map_err(|_| super::error::SshError::SftpError("Invalid remote path".into()))
}
