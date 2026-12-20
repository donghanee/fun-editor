mod ignore;

use super::*;
use std::{fs, io::Write, process::Command, sync::atomic::AtomicBool};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .trim_end()
        .to_string()
}

fn configure(dir: &Path) {
    for (k, v) in [
        ("user.name", "Fixture"),
        ("user.email", "test@example.invalid"),
        ("commit.gpgSign", "false"),
        ("core.hooksPath", "/dev/null"),
    ] {
        git(dir, &["config", k, v]);
    }
}

fn state(dir: &Path) -> GitSnapshot {
    let Response::Status(s) = Request::Status.local(dir).unwrap() else {
        panic!()
    };
    s
}

fn action(action: GitAction, message: &str) -> Request {
    Request::Action {
        action,
        message: message.into(),
        branch: "main".into(),
    }
}

fn commit_file(dir: &Path, path: &str, contents: &str) {
    fs::write(dir.join(path), contents).unwrap();
    action(GitAction::Commit, "fixture").local(dir).unwrap();
}

#[test]
fn local_status_and_diff_include_the_whole_worktree() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    git(&root, &["init", "-b", "main"]);
    configure(&root);
    fs::create_dir(root.join("nested")).unwrap();
    let name = "nested/a [1] ' 한글.txt";
    fs::write(root.join(name), "first\n").unwrap();
    fs::write(root.join(".gitignore"), "ignored\n").unwrap();
    fs::write(root.join("ignored"), "private").unwrap();
    let s = state(&root.join("nested"));
    assert_eq!(s.root, root);
    assert_eq!(s.changes.len(), 2);
    let show = |s: &GitSnapshot, path: &str| {
        let change = s
            .changes
            .iter()
            .find(|c| c.path == Path::new(path))
            .unwrap()
            .clone();
        let Response::Diff(diff) = Request::Diff(change).local(&root).unwrap() else {
            panic!()
        };
        diff
    };
    assert!(show(&s, name).contains("+first"));
    git(&root, &["add", "--", name]);
    assert!(show(&state(&root), name).contains("+first"));
    action(GitAction::Commit, "초기 파일").local(&root).unwrap();
    assert_eq!(state(&root).changes.len(), 0);
    let new_name = "새 이름.txt";
    git(&root, &["mv", name, new_name]);
    let s = state(&root);
    assert_eq!(s.changes[0].kind, GitKind::Renamed);
    assert_eq!(s.changes[0].original.as_deref(), Some(Path::new(name)));
    assert!(show(&s, new_name).contains("rename from"));
    fs::write(root.join(new_name), "second\n").unwrap();
    fs::remove_file(root.join(".gitignore")).unwrap();
    fs::remove_file(root.join("ignored")).unwrap();
    assert!(show(&state(&root), ".gitignore").contains("-ignored"));
    fs::write(root.join("another"), "new").unwrap();
    action(GitAction::Commit, "all\nfiles")
        .local(&root)
        .unwrap();
    assert_eq!(git(&root, &["show", "HEAD:새 이름.txt"]), "second");
    assert_eq!(state(&root).changes.len(), 0);
    assert!(
        Request::Status
            .local(temp.path().parent().unwrap())
            .is_err()
    );
}

#[test]
fn manual_actions_and_sync_follow_the_repository_pull_policy() {
    for rebase in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        git(&root, &["init", "--bare", "-b", "main", "origin.git"]);
        git(&root, &["clone", "origin.git", "first"]);
        let first = root.join("first");
        configure(&first);
        commit_file(&first, "file", "base\n");
        git(&first, &["push", "-u", "origin", "main"]);
        git(&root, &["clone", "origin.git", "peer"]);
        let peer = root.join("peer");
        configure(&peer);
        git(
            &first,
            &[
                "config",
                "pull.rebase",
                if rebase { "true" } else { "false" },
            ],
        );
        commit_file(&first, "local", "local");
        commit_file(&peer, "remote", "remote");
        action(GitAction::Push, "").local(&peer).unwrap();
        fs::write(first.join("pending"), "uncommitted").unwrap();
        action(GitAction::Sync, "").local(&first).unwrap();
        let status = state(&first);
        assert_eq!((status.ahead, status.behind), (0, 0));
        assert_eq!(status.changes.len(), 1);
        assert_eq!(status.changes[0].path, Path::new("pending"));
        let parents = git(&first, &["rev-list", "--parents", "-n", "1", "HEAD"]);
        assert_eq!(
            parents.split_whitespace().count(),
            if rebase { 2 } else { 3 }
        );
        action(GitAction::Pull, "").local(&peer).unwrap();
        assert_eq!(
            git(&peer, &["rev-parse", "HEAD"]),
            git(&first, &["rev-parse", "HEAD"])
        );
        fs::remove_file(first.join("pending")).unwrap();
        commit_file(&peer, "from-peer", "incoming");
        action(GitAction::Push, "").local(&peer).unwrap();
        commit_file(&first, "outgoing", "outgoing");
        git(
            &first,
            &[
                "config",
                "remote.origin.pushurl",
                "../missing-destination.git",
            ],
        );
        let err = action(GitAction::Sync, "").local(&first).err().unwrap();
        assert!(format!("{err:#}").contains(tr(
            "Pull completed, but push failed",
            "풀을 완료했지만 푸시에 실패했습니다"
        )));
        assert_eq!(
            fs::read_to_string(first.join("from-peer")).unwrap(),
            "incoming"
        );
        assert!(state(&first).ahead > 0);
        git(&first, &["config", "--unset", "remote.origin.pushurl"]);
        commit_file(&first, "file", "my line\n");
        commit_file(&peer, "file", "their line\n");
        action(GitAction::Push, "").local(&peer).unwrap();
        let before = git(&peer, &["rev-parse", "HEAD"]);
        let err = action(GitAction::Sync, "").local(&first).err().unwrap();
        assert!(format!("{err:#}").contains(tr("Pull failed", "풀 실패")));
        assert_eq!(
            git(&root.join("origin.git"), &["rev-parse", "main"]),
            before
        );
        assert!(
            state(&first)
                .changes
                .iter()
                .any(|c| c.kind == GitKind::Conflict)
        );
        assert!(
            action(GitAction::Commit, "conflicted")
                .local(&first)
                .is_err()
        );
    }
}

#[test]
#[ignore = "run scripts/test-sftp.sh to start the disposable Git/SSH fixture"]
fn git_over_disposable_ssh() {
    let fixture = std::env::var_os("FUNIZ_SFTP_FIXTURE").unwrap();
    let ssh = crate::test_support::ssh_session::connect(Path::new(&fixture), 1, "key");
    let server = SshSession {
        sftp: ssh.sftp().unwrap(),
        session: ssh,
    };
    let cancel = AtomicBool::new(false);
    let runner = Runner::Ssh(&server, &cancel);
    let base = Path::new("/home/tester");
    let dir = base.join("git fixture's repo");
    let run = |at: &Path, args: &[&str]| checked(&runner, at, args).unwrap();
    run(base, &["init", "--bare", "-b", "main", "origin.git"]);
    run(base, &["clone", "origin.git", "git fixture's repo"]);
    run(&dir, &["config", "user.name", "Tester"]);
    run(&dir, &["config", "user.email", "tester@example.invalid"]);
    let path = dir.join("file ' [1].txt");
    server
        .sftp
        .create(&path)
        .unwrap()
        .write_all(b"remote file\n")
        .unwrap();
    let work = |req: Request, ro| req.remote(&server, dir.to_str().unwrap(), ro, &cancel);
    let Response::Status(s) = Request::Status
        .remote(&server, "~/git fixture's repo", true, &cancel)
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(s.root, dir);
    let Response::Diff(text) = work(Request::Diff(s.changes[0].clone()), true).unwrap() else {
        panic!()
    };
    assert!(text.contains("+remote file"));
    for op in [
        GitAction::Commit,
        GitAction::Pull,
        GitAction::Push,
        GitAction::Sync,
    ] {
        assert!(work(action(op, "read only"), true).is_err());
    }
    let msg = "한글 'quoted' $HOME\nbody";
    work(action(GitAction::Commit, msg), false).unwrap();
    assert_eq!(
        String::from_utf8(run(&dir, &["log", "-1", "--format=%B"]))
            .unwrap()
            .trim_end(),
        msg
    );
    work(action(GitAction::Push, ""), false).unwrap();
    work(action(GitAction::Pull, ""), false).unwrap();
    work(action(GitAction::Sync, ""), false).unwrap();
    let Response::Status(s) = work(Request::Status, true).unwrap() else {
        panic!()
    };
    assert_eq!(s.changes.len(), 0);
    assert_eq!((s.ahead, s.behind), (0, 0));
    let extra = dir.join("tmp [a].txt");
    server
        .sftp
        .create(&extra)
        .unwrap()
        .write_all(b"private")
        .unwrap();
    let ignore_path = |name: &Path| {
        let Response::Status(s) = work(Request::Status, true).unwrap() else {
            panic!()
        };
        Request::Ignore {
            change: s.changes.iter().find(|c| c.path == name).unwrap().clone(),
            branch: s.branch,
        }
    };
    let req = ignore_path(Path::new("tmp [a].txt"));
    assert!(work(req.clone(), true).is_err());
    assert!(server.sftp.lstat(&dir.join(".gitignore")).is_err());
    work(req, false).unwrap();
    server
        .sftp
        .create(&path)
        .unwrap()
        .write_all(b"edits kept")
        .unwrap();
    let tracked = ignore_path(Path::new("file ' [1].txt"));
    work(tracked, false).unwrap();
    assert_eq!(run(&dir, &["ls-files", "--", "file ' [1].txt"]).len(), 0);
    assert_eq!(
        crate::fulgur::sync::ssh::sftp::read_remote_file(&server, path.to_str().unwrap()).unwrap(),
        b"edits kept"
    );
    assert_eq!(
        crate::fulgur::sync::ssh::sftp::read_remote_file(
            &server,
            dir.join(".gitignore").to_str().unwrap()
        )
        .unwrap(),
        b"/tmp\\ \\[a\\].txt\n/file\\ '\\ \\[1\\].txt\n"
    );
}
