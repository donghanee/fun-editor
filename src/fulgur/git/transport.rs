//! Execute the same Git arguments locally or in a channel on the authenticated SSH session.
use crate::fulgur::{i18n::tr, sync::ssh::session::SshSession};
use anyhow::{Context, Result, bail, ensure};
use std::{
    ffi::{OsStr, OsString},
    io::{self, Read},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

// A Git hook or tool that launched the editor may have exported another worktree's index.
const REPO_ENV: &[&str] = &[
    "GIT_DIR",
    "GIT_COMMON_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_NAMESPACE",
];
const ERROR_LIMIT: usize = 8192;
const ENV: &[(&str, &str)] = &[
    ("LC_ALL", "C"),
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_MERGE_AUTOEDIT", "no"),
    ("GIT_EDITOR", "false"),
];

pub(super) enum Runner<'a> {
    Local,
    Ssh(&'a SshSession, &'a AtomicBool),
}

pub(super) struct Output {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub truncated: bool,
    stderr: Vec<u8>,
}

impl Output {
    pub fn check(self) -> Result<Self> {
        if self.code != 0 {
            let detail = if self.stderr.is_empty() {
                &self.stdout
            } else {
                &self.stderr
            };
            let detail = String::from_utf8_lossy(detail);
            bail!("Git ({}): {}", self.code, detail.trim());
        }
        Ok(self)
    }
}

impl Runner<'_> {
    pub fn run(&self, dir: &Path, args: &[&OsStr], limit: usize) -> Result<Output> {
        let mut command = vec![OsStr::new("--no-pager"), OsStr::new("-C"), dir.as_os_str()];
        // check-ignore only accepts individual paths and rejects literal pathspec magic.
        if args.first() != Some(&OsStr::new("check-ignore")) {
            command.push(OsStr::new("--literal-pathspecs"));
        }
        // Status and diff remain offline even in a partial clone. A user-requested
        // pull or push can obtain missing objects through the promisor remote.
        let offline = !matches!(args.first().and_then(|s| s.to_str()), Some("pull" | "push"));
        command.extend_from_slice(args);
        match self {
            Self::Local => local(&command, limit, offline),
            Self::Ssh(session, cancelled) => remote(session, cancelled, &command, limit, offline),
        }
    }
}

fn read_limited(mut reader: impl Read, limit: usize) -> io::Result<(Vec<u8>, bool)> {
    let mut result = Vec::new();
    reader
        .by_ref()
        .take(limit as u64)
        .read_to_end(&mut result)?;
    let rest = io::copy(&mut reader, &mut io::sink())?;
    Ok((result, rest != 0))
}

fn local(args: &[&OsStr], limit: usize, offline: bool) -> Result<Output> {
    let mut git = Command::new("git");
    for key in REPO_ENV {
        git.env_remove(key);
    }
    if offline {
        git.env("GIT_NO_LAZY_FETCH", "1");
    }
    let mut child = git
        .args(args)
        .envs(ENV.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context(tr("Could not start Git", "Git을 실행할 수 없습니다"))?;
    let stderr = child.stderr.take().expect("piped stderr");
    let stdout = child.stdout.take().expect("piped stdout");
    let (result, errors) = std::thread::scope(|scope| {
        let errors = scope.spawn(|| read_limited(stderr, ERROR_LIMIT));
        (
            read_limited(stdout, limit),
            errors.join().expect("stderr reader panicked"),
        )
    });
    let status = child.wait()?;
    let (stdout, truncated) = result?;
    Ok(Output {
        code: status.code().unwrap_or(-1),
        stdout,
        truncated,
        stderr: errors?.0,
    })
}

fn shell_word(arg: &OsStr) -> Result<String> {
    let s = arg.to_str().context(tr(
        "This SSH path is not valid UTF-8",
        "SSH 경로가 올바른 UTF-8이 아닙니다",
    ))?;
    Ok(format!("'{}'", s.replace('\'', "'\\''")))
}

fn remote(
    session: &SshSession,
    cancelled: &AtomicBool,
    args: &[&OsStr],
    limit: usize,
    offline: bool,
) -> Result<Output> {
    let check = || -> Result<()> {
        ensure!(
            !cancelled.load(Ordering::Acquire),
            "{}",
            tr("Cancelled", "취소되었습니다")
        );
        Ok(())
    };
    // Git accepts arbitrary filenames and commit messages. Quote every argument separately
    // because SSH exec passes a single string to the account's login shell.
    check()?;
    let mut words = vec!["env".to_owned()];
    for key in REPO_ENV {
        words.extend(["-u".to_owned(), (*key).to_owned()]);
    }
    words.extend(ENV.iter().map(|(k, v)| format!("{k}={v}")));
    if offline {
        words.push("GIT_NO_LAZY_FETCH=1".into());
    }
    words.push("git".into());
    for arg in args {
        words.push(shell_word(arg)?);
    }

    let mut channel = session.session.channel_session()?;
    channel.exec(&words.join(" ")).context(tr(
        "The SSH server could not execute Git",
        "SSH 서버에서 Git을 실행할 수 없습니다",
    ))?;
    channel.send_eof()?;
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let mut truncated = false;
    // Drain both streams so a full stderr window never stalls a large diff.
    // The pool grants this operation exclusive use of the underlying session.
    session.session.set_blocking(false);
    let drained = (|| -> Result<()> {
        let mut last_data = Instant::now();
        let mut buffer = [0u8; 16384];
        loop {
            check()?;
            let mut progress = false;
            for (mut stream, sink, cap, is_output) in [
                (channel.stream(0), &mut stdout, limit, true),
                (channel.stderr(), &mut stderr, ERROR_LIMIT, false),
            ] {
                match stream.read(&mut buffer) {
                    Ok(n) => {
                        let keep = n.min(cap.saturating_sub(sink.len()));
                        sink.extend_from_slice(&buffer[..keep]);
                        truncated |= is_output && keep < n;
                        progress |= n > 0;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(e) => return Err(e.into()),
                }
            }
            if progress {
                last_data = Instant::now();
            } else if channel.eof() {
                break;
            } else {
                ensure!(
                    last_data.elapsed() < Duration::from_secs(120),
                    "{}",
                    tr("Git timed out", "Git 응답 시간이 초과되었습니다")
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        Ok(())
    })();
    session.session.set_blocking(true);
    drained?;
    channel.wait_close()?;
    Ok(Output {
        code: channel.exit_status()?,
        stdout,
        stderr,
        truncated,
    })
}

#[cfg_attr(
    unix,
    expect(
        clippy::unnecessary_wraps,
        reason = "Git paths must be validated as UTF-8 on Windows"
    )
)]
pub(super) fn path_bytes(bytes: &[u8]) -> Result<OsString> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Ok(OsString::from_vec(bytes.to_vec()))
    }
    #[cfg(not(unix))]
    {
        Ok(std::str::from_utf8(bytes)?.into())
    }
}
