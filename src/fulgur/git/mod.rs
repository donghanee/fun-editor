//! Git operates on the working tree that owns the active file, on the same host.
mod ignore;
mod status;
#[cfg(test)]
mod tests;
mod transport;

use crate::fulgur::{
    i18n::tr,
    sync::ssh::{session::SshSession, sftp::resolve_home_relative_path},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};
use transport::Runner;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GitKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    Untracked,
    Conflict,
    TypeChanged,
}

impl GitKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Added => tr("Added", "추가"),
            Self::Modified => tr("Modified", "수정"),
            Self::Deleted => tr("Deleted", "삭제"),
            Self::Renamed => tr("Renamed", "이름 변경"),
            Self::Copied => tr("Copied", "복사"),
            Self::Untracked => tr("Untracked", "미추적"),
            Self::Conflict => tr("Conflict", "충돌"),
            Self::TypeChanged => tr("Type changed", "유형 변경"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GitChange {
    pub path: PathBuf,
    pub original: Option<PathBuf>,
    pub kind: GitKind,
    pub present: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct GitSnapshot {
    pub root: PathBuf,
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub changes: std::sync::Arc<[GitChange]>,
    pub unborn: bool,
    pub remote_user: Option<String>,
    pub remote_home: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GitAction {
    Commit,
    Pull,
    Push,
    Sync,
}

#[derive(Clone)]
pub(crate) enum Request {
    Status,
    Diff(GitChange),
    Ignore {
        change: GitChange,
        branch: String,
    },
    Action {
        action: GitAction,
        branch: String,
        message: String,
    },
}

pub(crate) enum Response {
    Status(GitSnapshot),
    Diff(String),
    Done(&'static str),
}

impl Request {
    pub fn is_write(&self) -> bool {
        matches!(self, Self::Action { .. } | Self::Ignore { .. })
    }

    pub fn local(&self, dir: &Path) -> Result<Response> {
        self.execute(&Runner::Local, dir)
    }

    pub fn remote(
        &self,
        session: &SshSession,
        dir: &str,
        read_only: bool,
        cancel: &AtomicBool,
    ) -> Result<Response> {
        ensure!(
            !read_only || !self.is_write(),
            "{}",
            tr("This connection is read-only", "읽기 전용 연결입니다")
        );
        let dir = resolve_home_relative_path(session, dir)?;
        let mut response = self.execute(&Runner::Ssh(session, cancel), Path::new(&dir))?;
        if let Response::Status(s) = &mut response {
            s.remote_home = session.sftp.realpath(Path::new(".")).ok();
        }
        Ok(response)
    }

    fn execute(&self, runner: &Runner<'_>, dir: &Path) -> Result<Response> {
        // Keep add+commit and pull+push together across windows of this process.
        let _write = if self.is_write() {
            Some(WriteGuard::acquire(runner, dir)?)
        } else {
            None
        };
        let snapshot = snapshot(runner, dir)?;
        if matches!(self, Self::Status) {
            return Ok(Response::Status(snapshot));
        }
        ensure!(
            snapshot.root == dir,
            "{}",
            tr(
                "The repository changed. Refresh and try again.",
                "저장소가 바뀌었습니다. 새로고침 후 다시 시도하세요."
            )
        );
        match self {
            Self::Status => unreachable!(),
            Self::Diff(change) | Self::Ignore { change, .. } => {
                ensure!(
                    snapshot.changes.contains(change),
                    "{}",
                    tr(
                        "The file status changed. Refresh and try again.",
                        "파일 상태가 바뀌었습니다. 새로고침 후 다시 시도하세요."
                    )
                );
                if let Self::Ignore { branch, .. } = self {
                    ensure!(
                        branch == &snapshot.branch,
                        "{}",
                        tr(
                            "The branch changed. Refresh and try again.",
                            "브랜치가 바뀌었습니다. 새로고침 후 다시 시도하세요."
                        )
                    );
                    ignore::apply(runner, &snapshot.root, change).map(Response::Done)
                } else {
                    Ok(Response::Diff(diff(runner, &snapshot, change)?))
                }
            }
            Self::Action {
                action,
                branch,
                message,
            } => {
                ensure!(
                    &snapshot.branch == branch,
                    "{}",
                    tr(
                        "The branch changed. Refresh and try again.",
                        "브랜치가 바뀌었습니다. 새로고침 후 다시 시도하세요."
                    )
                );
                apply(runner, &snapshot, *action, message).map(Response::Done)
            }
        }
    }
}

type RepoKey = (Option<Vec<u8>>, PathBuf);
struct WriteGuard(RepoKey);

static WRITES: std::sync::LazyLock<parking_lot::Mutex<std::collections::HashSet<RepoKey>>> =
    std::sync::LazyLock::new(Default::default);

impl WriteGuard {
    fn acquire(runner: &Runner<'_>, root: &Path) -> Result<Self> {
        let host = match runner {
            Runner::Local => None,
            Runner::Ssh(s, _) => Some(
                s.session
                    .host_key_hash(ssh2::HashType::Sha256)
                    .unwrap_or_default()
                    .to_vec(),
            ),
        };
        let key = (host, root.to_owned());
        ensure!(
            WRITES.lock().insert(key.clone()),
            "{}",
            tr(
                "Another Git operation is running in this repository",
                "이 저장소에서 다른 Git 작업이 실행 중입니다"
            )
        );
        Ok(Self(key))
    }
}

impl Drop for WriteGuard {
    fn drop(&mut self) {
        WRITES.lock().remove(&self.0);
    }
}

fn checked(runner: &Runner<'_>, dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let args = args.iter().map(OsStr::new).collect::<Vec<_>>();
    let out = runner.run(dir, &args, 16 * 1024 * 1024)?.check()?;
    ensure!(
        !out.truncated,
        "{}",
        tr(
            "Git output exceeds the display limit",
            "Git 출력이 표시 한도를 초과했습니다"
        )
    );
    Ok(out.stdout)
}

fn snapshot(runner: &Runner<'_>, dir: &Path) -> Result<GitSnapshot> {
    let path = checked(runner, dir, &["rev-parse", "--show-toplevel"]).context(tr(
        "Cannot open a Git working tree here",
        "이 위치에서 Git 작업 트리를 열 수 없습니다",
    ))?;
    let root = PathBuf::from(transport::path_bytes(
        path.strip_suffix(b"\n").unwrap_or(&path),
    )?);
    ensure!(
        root.is_absolute() || matches!(runner, Runner::Ssh(..)) && root.starts_with("/"),
        "Invalid Git working tree"
    );
    let out = checked(
        runner,
        &root,
        &[
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--ahead-behind",
            "--untracked-files=all",
            "--renames",
        ],
    )?;
    status::parse(root, &out)
}

fn diff(runner: &Runner<'_>, snapshot: &GitSnapshot, change: &GitChange) -> Result<String> {
    let mut args: Vec<&OsStr> = ["diff", "--no-color", "--no-ext-diff", "--no-textconv"]
        .iter()
        .map(OsStr::new)
        .collect();
    let empty_tree;
    let new_file = change.kind == GitKind::Untracked;
    if new_file {
        args.extend(["--no-index", "--", "/dev/null"].iter().map(OsStr::new));
    } else {
        let base = if snapshot.unborn {
            empty_tree = checked(
                runner,
                &snapshot.root,
                &["hash-object", "-t", "tree", "--stdin"],
            )?;
            std::str::from_utf8(&empty_tree)?.trim_end()
        } else {
            "HEAD"
        };
        args.extend([OsStr::new(base), OsStr::new("--")]);
        if let Some(old) = &change.original {
            args.push(old.as_os_str());
        }
    }
    args.push(change.path.as_os_str());
    let out = runner.run(&snapshot.root, &args, 512 * 1024)?;
    let out = if new_file && out.code == 1 {
        out
    } else {
        out.check()?
    };
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    if out.truncated {
        text.push_str(tr("\n… Diff truncated …", "\n… 변경 내용 일부만 표시 …"));
    }
    if text.is_empty() {
        text.push_str(tr(
            "No line changes in the saved file.",
            "저장된 파일에 줄 단위 변경이 없습니다.",
        ));
    }
    Ok(text)
}

fn apply(
    runner: &Runner<'_>,
    s: &GitSnapshot,
    action: GitAction,
    message: &str,
) -> Result<&'static str> {
    let run = |args: &[&str]| checked(runner, &s.root, args);
    if action == GitAction::Commit {
        ensure!(
            !message.trim().is_empty() && !s.changes.is_empty(),
            "{}",
            tr(
                "Enter a message and make a change first",
                "변경 사항과 커밋 메시지가 필요합니다"
            )
        );
        ensure!(
            !s.changes.iter().any(|c| c.kind == GitKind::Conflict),
            "{}",
            tr(
                "Resolve conflicts before committing",
                "커밋하기 전에 충돌을 해결하세요"
            )
        );
        run(&["add", "--all", "--", "."])?;
        run(&["commit", "-m", message])?;
        return Ok(tr("Changes committed", "변경 사항을 커밋했습니다"));
    }
    ensure!(
        !s.branch.is_empty(),
        "{}",
        tr("Check out a branch first", "먼저 브랜치를 체크아웃하세요")
    );
    ensure!(
        s.upstream.is_some(),
        "{}",
        tr(
            "Set an upstream branch before pulling or pushing",
            "풀 또는 푸시하기 전에 추적할 원격 브랜치를 설정하세요"
        )
    );
    // Specify the single upstream ref explicitly. push.default or remote.push
    // can otherwise select multiple branches.
    let branch_ref = format!("refs/heads/{}", s.branch);
    let tracking = run(&[
        "for-each-ref",
        "--count=1",
        "--format=%(upstream:remotename)%00%(upstream:remoteref)",
        &branch_ref,
    ])?;
    let tracking = std::str::from_utf8(&tracking)?.trim_end();
    let (remote, dest) = tracking
        .split_once('\0')
        .context("Invalid upstream branch")?;
    ensure!(
        !remote.is_empty() && dest.starts_with("refs/heads/"),
        "Invalid upstream branch"
    );
    if matches!(action, GitAction::Pull | GitAction::Sync) {
        run(&["pull", "--", remote, dest]).context(tr("Pull failed", "풀 실패"))?;
        if action == GitAction::Pull {
            return Ok(tr("Pull completed", "풀을 완료했습니다"));
        }
    }
    let source = format!("{branch_ref}:{dest}");
    if let Err(err) = run(&["push", "--no-follow-tags", "--", remote, &source]) {
        if action == GitAction::Sync {
            bail!(
                "{}: {err:#}",
                tr(
                    "Pull completed, but push failed",
                    "풀을 완료했지만 푸시에 실패했습니다"
                )
            );
        }
        return Err(err.context(tr("Push failed", "푸시 실패")));
    }
    Ok(if action == GitAction::Sync {
        tr("Pull and push completed", "풀과 푸시를 완료했습니다")
    } else {
        tr("Push completed", "푸시를 완료했습니다")
    })
}
