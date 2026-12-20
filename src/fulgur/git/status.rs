use super::{GitChange, GitKind, GitSnapshot, transport::path_bytes};
use anyhow::{Context, Result, ensure};
use std::path::{Component, PathBuf};

fn file_path(bytes: &[u8]) -> Result<PathBuf> {
    let path = PathBuf::from(path_bytes(bytes)?);
    ensure!(
        !path.as_os_str().is_empty()
            && path.components().all(|c| matches!(c, Component::Normal(_))),
        "Invalid path in git status"
    );
    Ok(path)
}

/// Porcelain v2 separates records and rename source paths with NUL. Split only
/// the fixed fields on spaces: a filename may contain tabs, newlines, or spaces.
pub(super) fn parse(root: PathBuf, output: &[u8]) -> Result<GitSnapshot> {
    let mut records = output.split(|b| *b == 0).filter(|r| !r.is_empty());
    let mut result = GitSnapshot {
        root,
        ..Default::default()
    };
    let mut changes = Vec::new();
    while let Some(line) = records.next() {
        if let Some(header) = line.strip_prefix(b"# ") {
            let header = String::from_utf8_lossy(header);
            if let Some(value) = header.strip_prefix("branch.head ") {
                if value != "(detached)" {
                    result.branch = value.into();
                }
            } else if let Some(value) = header.strip_prefix("branch.upstream ") {
                result.upstream = Some(value.into());
            } else if let Some(value) = header.strip_prefix("branch.ab ") {
                let (ahead, behind) = value.split_once(' ').context("Invalid branch counts")?;
                result.ahead = ahead.trim_start_matches('+').parse()?;
                result.behind = behind.trim_start_matches('-').parse()?;
            } else if header == "branch.oid (initial)" {
                result.unborn = true;
            }
            continue;
        }
        let (fields, kind) = match line.first() {
            Some(b'1') => (9, None),
            Some(b'2') => (10, None),
            Some(b'u') => (11, Some(GitKind::Conflict)),
            Some(b'?') => (2, Some(GitKind::Untracked)),
            _ => continue,
        };
        let parts = line.splitn(fields, |b| *b == b' ').collect::<Vec<_>>();
        ensure!(parts.len() == fields, "Incomplete Git status");
        let path = file_path(parts[fields - 1])?;
        let (kind, present) = if kind == Some(GitKind::Untracked) {
            (GitKind::Untracked, true)
        } else {
            let xy = parts[1];
            ensure!(xy.len() == 2, "Invalid Git status code");
            let kind = kind.unwrap_or_else(|| {
                if xy.contains(&b'R') {
                    GitKind::Renamed
                } else if xy.contains(&b'C') {
                    GitKind::Copied
                } else if xy.contains(&b'D') {
                    GitKind::Deleted
                } else if xy.contains(&b'A') {
                    GitKind::Added
                } else if xy.contains(&b'T') {
                    GitKind::TypeChanged
                } else {
                    GitKind::Modified
                }
            });
            let mode = if kind == GitKind::Conflict {
                parts[6]
            } else {
                parts[5]
            };
            (kind, mode != b"000000" && mode != b"160000")
        };
        let original = if line[0] == b'2' {
            Some(file_path(records.next().context("Missing rename source")?)?)
        } else {
            None
        };
        changes.push(GitChange {
            path,
            original,
            kind,
            present,
        });
    }
    result.changes = changes.into();
    Ok(result)
}
