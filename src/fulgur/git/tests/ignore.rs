use super::*;

fn request(root: &Path, path: &str) -> Request {
    let repo = state(root);
    let change = repo
        .changes
        .iter()
        .find(|c| c.path == Path::new(path))
        .unwrap()
        .clone();
    Request::Ignore {
        change,
        branch: repo.branch,
    }
}

fn fixture() -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    git(temp.path(), &["init", "-b", "main"]);
    configure(temp.path());
    temp
}

#[cfg(unix)]
#[test]
fn ignoring_one_untracked_file_only_matches_its_exact_path() {
    let temp = fixture();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir(root.join("docs")).unwrap();
    fs::create_dir(root.join("other")).unwrap();
    let file = "docs/#책 [1]*?.txt ";
    for name in [file, "docs/#책 1az.txt ", "other/#책 [1]*?.txt "] {
        fs::write(root.join(name), name).unwrap();
    }
    let req = request(&root, file);
    req.local(&root).unwrap();
    assert_eq!(
        fs::read_to_string(root.join(".gitignore")).unwrap(),
        "/docs/#책\\ \\[1\\]\\*\\?.txt\\ \n"
    );
    let s = state(&root);
    assert!(s.changes.iter().any(|c| c.path == Path::new(".gitignore")));
    assert!(s.changes.iter().all(|c| c.path != Path::new(file)));
    assert!(
        s.changes
            .iter()
            .any(|c| c.path == Path::new("other/#책 [1]*?.txt "))
    );
    assert!(
        s.changes
            .iter()
            .any(|c| c.path == Path::new("docs/#책 1az.txt "))
    );
    assert_eq!(fs::read_to_string(root.join(file)).unwrap(), file);
    assert!(req.local(&root).is_err());
}

#[test]
fn untracked_ignore_file_can_keep_its_own_rules_local() {
    let temp = fixture();
    let root = temp.path().canonicalize().unwrap();
    fs::write(root.join(".gitignore"), "# local rules\n").unwrap();
    request(&root, ".gitignore").local(&root).unwrap();
    assert_eq!(
        fs::read(root.join(".gitignore")).unwrap(),
        b"# local rules\n/.gitignore\n"
    );
    assert_eq!(state(&root).changes.len(), 0);
}

#[test]
fn tracked_ignore_preserves_working_bytes_and_records_only_index_removal() {
    let temp = fixture();
    let root = temp.path().canonicalize().unwrap();
    let file = "notes/private.txt";
    fs::create_dir(root.join("notes")).unwrap();
    fs::write(root.join(".gitignore"), "/notes/private.txt\n").unwrap();
    fs::write(root.join("notes/.gitignore"), b"# note\r\n!/private.txt").unwrap();
    commit_file(&root, file, "first");
    let head = git(&root, &["rev-parse", "HEAD"]);
    fs::write(root.join(file), "my edits").unwrap();
    request(&root, file).local(&root).unwrap();
    assert_eq!(
        fs::read(root.join("notes/.gitignore")).unwrap(),
        b"# note\r\n!/private.txt\r\n/private.txt\r\n"
    );
    assert_eq!(fs::read_to_string(root.join(file)).unwrap(), "my edits");
    assert_eq!(
        git(&root, &["diff", "--cached", "--name-status"]),
        "D\tnotes/private.txt"
    );
    assert_eq!(git(&root, &["rev-parse", "HEAD"]), head);
    assert!(
        state(&root)
            .changes
            .iter()
            .any(|c| c.path == Path::new(file) && c.kind == GitKind::Deleted)
    );
    action(GitAction::Commit, "ignore file")
        .local(&root)
        .unwrap();
    assert_eq!(state(&root).changes.len(), 0);
    assert_eq!(fs::read_to_string(root.join(file)).unwrap(), "my edits");
}

#[test]
fn staged_edits_are_protected_and_existing_effective_rules_are_reused() {
    let temp = fixture();
    let root = temp.path().canonicalize().unwrap();
    commit_file(&root, "x", "base");
    fs::write(root.join("x"), "index only").unwrap();
    git(&root, &["add", "--", "x"]);
    fs::write(root.join("x"), "working tree").unwrap();
    assert!(request(&root, "x").local(&root).is_err());
    assert_eq!(git(&root, &["show", ":x"]), "index only");
    assert!(!root.join(".gitignore").exists());
    git(&root, &["restore", "--staged", "--", "x"]);
    fs::write(root.join(".gitignore"), "/x\n# keep\n").unwrap();
    request(&root, "x").local(&root).unwrap();
    assert_eq!(fs::read(root.join(".gitignore")).unwrap(), b"/x\n# keep\n");
}

#[cfg(unix)]
#[test]
fn refusing_an_ignore_symlink_keeps_the_index_and_outside_file_intact() {
    let temp = fixture();
    let root = temp.path().canonicalize().unwrap();
    let outside = tempfile::NamedTempFile::new().unwrap();
    commit_file(&root, "x", "base");
    fs::write(root.join("x"), "edit").unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join(".gitignore")).unwrap();
    assert!(request(&root, "x").local(&root).is_err());
    assert_eq!(fs::read(outside.path()).unwrap().len(), 0);
    assert_eq!(git(&root, &["ls-files", "--", "x"]), "x");
}
