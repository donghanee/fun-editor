//! Delete a directory selected below a writable profile's root using SFTP.
use super::paths::resolve_home_relative_path;
use crate::fulgur::{
    i18n::tr,
    sync::ssh::{error::SshError, session::SshSession, url::RemoteSpec},
};
use std::{
    path::{Component, Path},
    sync::atomic::{AtomicBool, Ordering},
};

fn check_cancel(cancelled: &AtomicBool) -> Result<(), SshError> {
    if cancelled.load(Ordering::Acquire) {
        Err(SshError::Cancelled)
    } else {
        Ok(())
    }
}

fn changed_target() -> SshError {
    SshError::SftpError(tr("The folder is outside the selected workspace or its path changed. Refresh and try again.",
        "작업 폴더 밖의 경로이거나 폴더 경로가 변경되었습니다. 새로고침한 뒤 다시 시도하세요.").into())
}

fn at_path(path: &Path, err: &ssh2::Error) -> SshError {
    SshError::SftpError(format!("{}: {err}", path.display()))
}

/// Remove the confirmed folder and its contents. Unlink symbolic links as leaves.
///
/// # Errors
/// Rejects read-only profiles, the workspace root, paths through symlinks below the
/// root, cancellation and server errors. A failure after some removals is partial.
pub fn delete_remote_folder(
    session: &SshSession,
    root: &str,
    target: &RemoteSpec,
    cancelled: &AtomicBool,
) -> Result<(), SshError> {
    if target.profile_read_only {
        return Err(SshError::SftpError(
            tr(
                "This SSH connection is read-only.",
                "읽기 전용 SSH 연결입니다.",
            )
            .into(),
        ));
    }
    check_cancel(cancelled)?;
    let root = resolve_home_relative_path(session, root)?;
    let target_path = resolve_home_relative_path(session, &target.path)?;
    let root = Path::new(&root);
    let relative = Path::new(&target_path)
        .strip_prefix(root)
        .map_err(|_| changed_target())?;
    if !root.is_absolute()
        || relative.as_os_str().is_empty()
        || !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(changed_target());
    }
    let root = session
        .sftp
        .realpath(root)
        .map_err(|err| at_path(root, &err))?;
    let folder = root.join(relative);
    let sftp = &session.sftp;
    let mut pending = vec![(folder.clone(), false)];
    while let Some((path, children_visited)) = pending.pop() {
        check_cancel(cancelled)?;
        // SFTP v3 mutations take paths. Recheck the parent before each operation,
        // including unlink, to detect ancestors that now resolve elsewhere.
        let parent = path.parent().ok_or_else(changed_target)?;
        if sftp.realpath(parent).map_err(|err| at_path(parent, &err))? != parent {
            return Err(changed_target());
        }
        let stat = sftp.lstat(&path).map_err(|err| at_path(&path, &err))?;
        check_cancel(cancelled)?;
        if !stat.is_dir() {
            if children_visited || path == folder || stat.perm.is_none() {
                return Err(changed_target());
            }
            sftp.unlink(&path).map_err(|err| at_path(&path, &err))?;
        } else if children_visited {
            sftp.rmdir(&path).map_err(|err| at_path(&path, &err))?;
        } else {
            let entries = sftp.readdir(&path).map_err(|err| at_path(&path, &err))?;
            for (child, _) in &entries {
                if child.parent() != Some(&path) || child.file_name().is_none() {
                    return Err(changed_target());
                }
            }
            pending.push((path, true));
            pending.extend(entries.into_iter().map(|(child, _)| (child, false)));
        }
    }
    Ok(())
}
