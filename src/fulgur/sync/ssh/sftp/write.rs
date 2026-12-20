// Modified for Funiz Editor. Original Fulgur license and notices apply.
//! Funiz modification: version-checked saves using exclusive staging and atomic replacement.
use super::paths::resolve_home_relative_path;
use crate::fulgur::sync::ssh::{error::SshError, session::SshSession};
use sha2::{Digest, Sha256};
use ssh2::{ErrorCode, FileStat, OpenFlags, OpenType};
use std::{
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use uuid::Uuid;

const EXTENSION: &[u8] = b"posix-rename@openssh.com";

type Result<T> = std::result::Result<T, SshError>;

fn error(e: impl std::fmt::Display) -> SshError {
    SshError::SftpError(e.to_string())
}

#[must_use]
pub fn content_version(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn verify_version(session: &SshSession, path: &Path, expected: &[u8; 32]) -> Result<()> {
    let mut file = session.sftp.open(path).map_err(error)?;
    let mut hash = Sha256::new();
    let mut block = vec![0; 32768];
    loop {
        let n = file.read(&mut block).map_err(error)?;
        if n == 0 {
            break;
        }
        hash.update(&block[..n]);
    }
    let actual: [u8; 32] = hash.finalize().into();
    if actual != *expected {
        return Err(SshError::VersionConflict(actual));
    }
    Ok(())
}

/// # Errors
/// Fails closed when the original version, metadata, or atomic rename cannot be verified.
pub fn write_remote_file(
    session: &SshSession,
    remote_path: &str,
    data: &[u8],
    expected: &[u8; 32],
    cancelled: &AtomicBool,
) -> Result<()> {
    let requested = resolve_home_relative_path(session, remote_path)?;
    let dest = session
        .sftp
        .realpath(Path::new(&requested))
        .map_err(error)?;
    replace_remote_file(
        session,
        Path::new(&requested),
        &dest,
        data,
        expected,
        cancelled,
    )
}

/// Replace the verified destination itself. Callers editing a repository control
/// file can supply the same path twice to reject redirection through a symlink.
pub(crate) fn replace_remote_file(
    session: &SshSession,
    requested: &Path,
    dest: &Path,
    data: &[u8],
    expected: &[u8; 32],
    cancelled: &AtomicBool,
) -> Result<()> {
    let stat = session.sftp.stat(dest).map_err(error)?;
    let mode = stat
        .perm
        .filter(|perm| perm & 0o170_000 == 0o100_000)
        .ok_or_else(|| error("Cannot verify regular file permissions. Use Save As."))?;
    let directory = dest
        .parent()
        .ok_or_else(|| error("Missing parent directory"))?;
    let tmp = directory.join(format!(".funiz-{}.tmp", Uuid::new_v4()));
    let mut file = session
        .sftp
        .open_mode(
            &tmp,
            OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUSIVE,
            0o600,
            OpenType::File,
        )
        .map_err(error)?;
    let replace = (|| {
        file.write_all(data).map_err(error)?;
        if let Err(e) = file.fsync()
            && e.code() != ErrorCode::SFTP(8)
        {
            return Err(error(e));
        }
        let staged = file.stat().map_err(error)?;
        if staged.uid != stat.uid || staged.gid != stat.gid {
            file.setstat(FileStat {
                uid: stat.uid,
                gid: stat.gid,
                perm: None,
                size: None,
                atime: None,
                mtime: None,
            })
            .map_err(error)?;
        }
        file.setstat(FileStat {
            perm: Some(mode & 0o7777),
            size: None,
            uid: None,
            gid: None,
            atime: None,
            mtime: None,
        })
        .map_err(error)?;
        file.close().map_err(error)?;
        let current = session.sftp.stat(dest).map_err(error)?;
        if session.sftp.realpath(requested).map_err(error)? != dest
            || (current.uid, current.gid, current.perm) != (stat.uid, stat.gid, stat.perm)
        {
            return Err(error(
                "The remote target or permissions changed. Reload or use Save As.",
            ));
        }
        verify_version(session, dest, expected)?;
        if cancelled.load(Ordering::Acquire) {
            return Err(SshError::Cancelled);
        }
        posix_rename(session, &tmp, dest)
    })();
    if replace.is_err() {
        let _ = session.sftp.unlink(&tmp);
    }
    replace
}

// ssh2 0.9 exposes the v3 rename operation, which cannot atomically replace
// an existing destination. Negotiate OpenSSH's extension on a new SFTP
// subsystem channel of the already authenticated session.
fn posix_rename(session: &SshSession, src: &Path, dst: &Path) -> Result<()> {
    let mut channel = session.session.channel_session().map_err(error)?;
    channel.subsystem("sftp").map_err(error)?;
    send_packet(&mut channel, &[1, 0, 0, 0, 3])?;
    let version = read_packet(&mut channel)?;
    let Some(mut fields) = version.strip_prefix(&[2, 0, 0, 0, 3]) else {
        return Err(error(
            "Server does not support SFTP v3 atomic replacement. Use Save As.",
        ));
    };
    let mut supported = false;
    while !fields.is_empty() {
        let name = take_field(&mut fields)?;
        let value = take_field(&mut fields)?;
        supported |= name == EXTENSION && value == b"1";
    }
    if !supported {
        return Err(error(
            "Server cannot replace this file atomically. Use Save As.",
        ));
    }
    let mut request = vec![200, 0, 0, 0, 1];
    for field in [
        EXTENSION,
        src.to_str()
            .ok_or_else(|| error("Invalid source path"))?
            .as_bytes(),
        dst.to_str()
            .ok_or_else(|| error("Invalid destination path"))?
            .as_bytes(),
    ] {
        request.extend_from_slice(&u32::try_from(field.len()).map_err(error)?.to_be_bytes());
        request.extend_from_slice(field);
    }
    send_packet(&mut channel, &request)?;
    let reply = read_packet(&mut channel)?;
    if !reply.starts_with(&[101, 0, 0, 0, 1, 0, 0, 0, 0]) {
        return Err(error(
            "Atomic replacement was not confirmed. Check the remote file before retrying.",
        ));
    }
    Ok(())
}

fn send_packet(writer: &mut impl Write, payload: &[u8]) -> Result<()> {
    writer
        .write_all(&u32::try_from(payload.len()).map_err(error)?.to_be_bytes())
        .map_err(error)?;
    writer.write_all(payload).map_err(error)?;
    writer.flush().map_err(error)
}

fn read_packet(reader: &mut impl Read) -> Result<Vec<u8>> {
    let mut len = [0; 4];
    reader.read_exact(&mut len).map_err(error)?;
    let len = u32::from_be_bytes(len) as usize;
    if len > 65536 {
        return Err(error("Oversized SFTP response"));
    }
    let mut bytes = vec![0; len];
    reader.read_exact(&mut bytes).map_err(error)?;
    Ok(bytes)
}

fn take_field<'a>(buf: &mut &'a [u8]) -> Result<&'a [u8]> {
    let (len, rest) = buf
        .split_first_chunk::<4>()
        .ok_or_else(|| error("Missing SFTP string length"))?;
    let (value, tail) = rest
        .split_at_checked(u32::from_be_bytes(*len) as usize)
        .ok_or_else(|| error("Invalid SFTP string"))?;
    *buf = tail;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protocol_rejects_invalid_frames() {
        assert!(read_packet(&mut [0, 1, 0, 1].as_slice()).is_err());
        assert!(take_field(&mut [0, 0, 0, 2, 1].as_slice()).is_err());
        assert_eq!(take_field(&mut [0, 0, 0, 1, 5].as_slice()).unwrap(), &[5]);
    }
}
