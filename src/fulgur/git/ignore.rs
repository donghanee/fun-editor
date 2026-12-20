//! Add an exact, anchored rule to the closest applicable .gitignore.
use super::{GitChange, GitKind, transport::Runner};
use crate::fulgur::{
    i18n::tr,
    sync::ssh::sftp::{content_version, replace_remote_file},
};
use anyhow::{Context, Result, bail, ensure};
use ssh2::{ErrorCode, OpenFlags, OpenType, RenameFlags};
use std::{
    ffi::OsStr,
    fs,
    io::{self, Read, Write},
    path::{Component, Path},
};
use tempfile::Builder;

const NAME: &str = ".gitignore";
const MAX_BYTES: u64 = 100 * 1024 * 1024;

impl GitChange {
    pub(crate) fn can_ignore(&self) -> bool {
        let bytes = self.path.as_os_str().as_encoded_bytes();
        self.present
            && !matches!(self.kind, GitKind::Conflict | GitKind::Deleted)
            && !bytes.ends_with(b"/")
            && !bytes.iter().any(|b| matches!(b, b'\n' | b'\r' | 0))
            && self.path.file_name().is_some()
            && self
                .path
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
    }
}

fn pattern(path: &Path) -> Vec<u8> {
    let mut rule = Vec::new();
    for part in path.components() {
        rule.push(b'/');
        for &byte in part.as_os_str().as_encoded_bytes() {
            if matches!(byte, b'\\' | b'*' | b'?' | b'[' | b']' | b' ') {
                rule.push(b'\\');
            }
            rule.push(byte);
        }
    }
    rule
}

fn append_rule(contents: &[u8], rule: &[u8]) -> Vec<u8> {
    let newline: &[u8] = if contents.windows(2).any(|w| w == b"\r\n") {
        b"\r\n"
    } else {
        b"\n"
    };
    let mut updated = contents.to_vec();
    if !updated.is_empty() && !updated.ends_with(b"\n") {
        updated.extend_from_slice(newline);
    }
    updated.extend_from_slice(rule);
    updated.extend_from_slice(newline);
    updated
}

/// Git treats a symbolic link named .gitignore as ineligible. Never follow it
/// when writing rules. Paths below a symlinked directory are rejected as well.
fn read_rules(runner: &Runner<'_>, path: &Path) -> Result<Option<Vec<u8>>> {
    let invalid = tr(
        "Expected a regular .gitignore inside this repository",
        "저장소 안의 일반 .gitignore 파일이 필요합니다",
    );
    let dir = path.parent().context("Missing .gitignore directory")?;
    let mut input: Box<dyn Read> = match runner {
        Runner::Local => {
            ensure!(dir.canonicalize()? == dir, "{invalid}");
            match fs::symlink_metadata(path) {
                Ok(stat) => ensure!(stat.is_file(), "{invalid}"),
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(e.into()),
            }
            Box::new(fs::File::open(path)?)
        }
        Runner::Ssh(server, _) => {
            ensure!(server.sftp.realpath(dir)? == dir, "{invalid}");
            match server.sftp.lstat(path) {
                Ok(stat) => ensure!(stat.is_file(), "{invalid}"),
                Err(e) if e.code() == ErrorCode::SFTP(2) => return Ok(None),
                Err(e) => return Err(e.into()),
            }
            Box::new(server.sftp.open(path)?)
        }
    };
    // Git itself ignores exclude files larger than 100 MiB.
    let mut data = Vec::new();
    input.by_ref().take(MAX_BYTES + 1).read_to_end(&mut data)?;
    ensure!(
        (data.len() as u64) <= MAX_BYTES,
        "{}",
        tr(
            ".gitignore exceeds Git's size limit",
            ".gitignore가 Git의 크기 제한을 초과합니다"
        )
    );
    Ok(Some(data))
}

fn store(runner: &Runner<'_>, path: &Path, prior: Option<&[u8]>, data: &[u8]) -> Result<()> {
    let parent = path.parent().context("Missing .gitignore directory")?;
    match runner {
        Runner::Local => {
            let mut temporary = Builder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                temporary.permissions(fs::Permissions::from_mode(0o666));
            }
            let mut file = temporary.tempfile_in(parent)?;
            if prior.is_some() {
                file.as_file()
                    .set_permissions(fs::symlink_metadata(path)?.permissions())?;
            }
            file.write_all(data)?;
            file.as_file().sync_all()?;
            if prior.is_some() {
                ensure!(
                    read_rules(runner, path)?.as_deref() == prior,
                    "{}",
                    tr(
                        ".gitignore changed. Refresh and try again.",
                        ".gitignore가 변경되었습니다. 새로 고침 후 다시 시도하세요."
                    )
                );
                file.persist(path)?;
            } else {
                file.persist_noclobber(path)?;
            }
        }
        Runner::Ssh(server, cancel) => {
            if let Some(previous) = prior {
                ensure!(
                    server.sftp.realpath(path)? == path,
                    "{}",
                    tr(".gitignore changed", ".gitignore가 변경되었습니다")
                );
                replace_remote_file(server, path, path, data, &content_version(previous), cancel)?;
            } else {
                let tmp = parent.join(format!(".funiz-{}.tmp", uuid::Uuid::new_v4()));
                let mut file = server.sftp.open_mode(
                    &tmp,
                    OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUSIVE,
                    0o644,
                    OpenType::File,
                )?;
                let publish = (|| -> Result<()> {
                    file.write_all(data)?;
                    file.close()?;
                    // SFTP v3 rename without OVERWRITE fails if another writer created the file.
                    server.sftp.rename(&tmp, path, Some(RenameFlags::empty()))?;
                    Ok(())
                })();
                if publish.is_err() {
                    let _ = server.sftp.unlink(&tmp);
                }
                publish?;
            }
        }
    }
    Ok(())
}

fn ignored(runner: &Runner<'_>, root: &Path, path: &Path) -> Result<bool> {
    // The ./ also makes leading ':' ordinary filename text for check-ignore.
    let mut relative = std::ffi::OsString::from("./");
    relative.push(path);
    let args = [
        OsStr::new("check-ignore"),
        OsStr::new("--no-index"),
        OsStr::new("--quiet"),
        OsStr::new("--"),
        relative.as_os_str(),
    ];
    let result = runner.run(root, &args, 8192)?;
    match result.code {
        0 => Ok(true),
        1 => Ok(false),
        _ => result.check().map(|_| true),
    }
}

pub(super) fn apply(runner: &Runner<'_>, root: &Path, change: &GitChange) -> Result<&'static str> {
    ensure!(
        change.can_ignore(),
        "{}",
        tr(
            "This file cannot be ignored",
            "이 파일은 무시할 수 없습니다"
        )
    );
    if matches!(runner, Runner::Ssh(..)) {
        ensure!(
            change.path.to_str().is_some(),
            "{}",
            tr(
                "This SSH path is not valid UTF-8",
                "SSH 경로가 올바른 UTF-8이 아닙니다"
            )
        );
    }
    let tracked = change.kind != GitKind::Untracked;
    let remove_from_index = |dry_run| -> Result<()> {
        let mut args: Vec<&OsStr> = ["rm", "--cached"].iter().map(OsStr::new).collect();
        if dry_run {
            args.push(OsStr::new("--dry-run"));
        }
        args.extend([OsStr::new("--"), change.path.as_os_str()]);
        runner.run(root, &args, 8192)?.check()?;
        Ok(())
    };
    if tracked {
        remove_from_index(true)?;
    }

    let rules_root = match runner {
        Runner::Local => root.canonicalize()?,
        Runner::Ssh(..) => root.to_owned(),
    };
    let mut dir = change.path.parent().context("Missing file directory")?;
    let (dest, prior) = loop {
        let dest = rules_root.join(dir).join(NAME);
        let existing = read_rules(runner, &dest)?;
        if existing.is_some() || dir.as_os_str().is_empty() {
            break (dest, existing);
        }
        dir = dir.parent().context("Invalid repository path")?;
    };
    let rule = pattern(change.path.strip_prefix(dir)?);
    let data = prior.as_deref().unwrap_or_default();
    let has_rule = data
        .split(|&b| b == b'\n')
        .any(|line| line.strip_suffix(b"\r").unwrap_or(line) == rule);
    if !has_rule || !ignored(runner, root, &change.path)? {
        let updated = append_rule(data, &rule);
        ensure!(
            updated.len() as u64 <= MAX_BYTES,
            "{}",
            tr(
                ".gitignore exceeds Git's size limit",
                ".gitignore가 Git의 크기 제한을 초과합니다"
            )
        );
        store(runner, &dest, prior.as_deref(), &updated)?;
    }
    if !ignored(runner, root, &change.path)? {
        bail!(
            "{}",
            tr(
                "Rule added, but Git is still including the file. Check the repository's ignore rules.",
                "규칙을 추가했지만 Git이 파일을 계속 포함합니다. 저장소의 무시 규칙을 확인하세요."
            )
        );
    }
    if tracked {
        remove_from_index(false).context(tr(
            "The ignore rule is in place, but the file could not be removed from the index",
            "무시 규칙은 적용됐지만 파일의 추적을 중단하지 못했습니다",
        ))?;
        Ok(tr(
            "Stopped tracking this file. The working copy stays on disk.",
            "파일 추적을 중단했습니다. 작업 파일은 디스크에 그대로 남아 있습니다.",
        ))
    } else {
        Ok(tr(
            "File added to .gitignore",
            ".gitignore에 파일을 추가했습니다",
        ))
    }
}
