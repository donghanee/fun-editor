use fulgur::fulgur::sync::ssh::{
    session::SshSession,
    sftp::{
        content_version, delete_remote_folder, list_remote_directory, read_remote_file,
        write_remote_file,
    },
    url::parse_remote_url,
};
use std::{path::Path, sync::atomic::AtomicBool};

#[path = "support/ssh_session.rs"]
mod fixture_session;

fn connect(root: &Path, host: usize, method: &str) -> SshSession {
    let session = fixture_session::connect(root, host, method);
    SshSession {
        sftp: session.sftp().unwrap(),
        session,
    }
}

#[test]
#[ignore = "run scripts/test-sftp.sh to start two disposable loopback OpenSSH servers"]
fn isolated_servers_preserve_files_on_failure() {
    let fixture = std::env::var_os("FUNIZ_SFTP_FIXTURE").expect("fixture directory");
    let root = Path::new(&fixture);
    let server = connect(root, 1, "key");
    let second = connect(root, 2, "password");
    assert!(connect(root, 1, "agent").is_authenticated());
    let old = content_version(b"original");
    let file = "/fixture/document.txt";
    let running = AtomicBool::new(false);
    write_remote_file(&server, file, b"new", &old, &running).unwrap();
    assert_eq!(read_remote_file(&server, file).unwrap(), b"new");
    assert_eq!(read_remote_file(&second, file).unwrap(), b"original");
    assert_eq!(
        server.sftp.stat(Path::new(file)).unwrap().perm.unwrap() & 0o777,
        0o640
    );
    let Err(fulgur::fulgur::sync::ssh::error::SshError::VersionConflict(actual)) =
        write_remote_file(&server, file, b"stale", &old, &running)
    else {
        panic!("expected version conflict")
    };
    assert_eq!(actual, content_version(b"new"));
    write_remote_file(&server, file, b"new", &actual, &running).unwrap();
    let lost = connect(root, 1, "key");
    lost.session
        .disconnect(None, "fixture disconnect", None)
        .unwrap();
    assert!(write_remote_file(&lost, file, b"interrupted", &actual, &running).is_err());
    assert!(
        write_remote_file(
            &server,
            file,
            b"cancel",
            &content_version(b"new"),
            &AtomicBool::new(true)
        )
        .is_err()
    );
    assert!(
        write_remote_file(
            &server,
            file,
            &vec![0; 4 * 1024 * 1024],
            &content_version(b"new"),
            &running
        )
        .is_err()
    );
    assert_eq!(read_remote_file(&server, file).unwrap(), b"new");
    assert!(
        write_remote_file(
            &server,
            "/fixture/locked/file",
            b"replace",
            &content_version(b"unchanged"),
            &running
        )
        .is_err()
    );
    assert_eq!(
        read_remote_file(&server, "/fixture/locked/file").unwrap(),
        b"unchanged"
    );
}

#[test]
#[ignore = "run scripts/test-sftp.sh for disposable loopback servers"]
fn deletes_only_the_confirmed_subtree_on_the_writable_server() {
    let fixture = std::env::var_os("FUNIZ_SFTP_FIXTURE").expect("fixture directory");
    let first = connect(Path::new(&fixture), 1, "key");
    let other = connect(Path::new(&fixture), 2, "key");
    let folder = Path::new("/home/tester/delete me");
    let nested = folder.join(".hidden ");
    for server in [&first, &other] {
        server.sftp.mkdir(folder, 0o700).unwrap();
        server.sftp.mkdir(&nested, 0o700).unwrap();
        server.sftp.create(&nested.join("한글")).unwrap();
    }
    let listed = list_remote_directory(&first, nested.to_str().unwrap()).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(Path::new(&listed[0].full_path), nested.join("한글"));
    first
        .sftp
        .symlink(Path::new("/fixture/locked"), &folder.join("link"))
        .unwrap();
    first
        .sftp
        .symlink(folder, Path::new("/home/tester/alias"))
        .unwrap();
    let ready = AtomicBool::new(false);
    let mut spec = parse_remote_url("ssh://tester@fixture/home/tester/delete me").unwrap();
    let delete = |path: &str| {
        let mut candidate = spec.clone();
        candidate.path = path.to_owned();
        delete_remote_folder(&first, "~/", &candidate, &ready)
    };
    for path in [
        "/home/tester",
        "/fixture/locked",
        "/home/tester/../tester",
        "/home/tester/alias",
        "/home/tester/alias/.hidden ",
    ] {
        assert!(delete(path).is_err(), "unexpected deletion of {path}");
    }
    assert!(
        delete_remote_folder(
            &first,
            "/fixture",
            &parse_remote_url("ssh://tester@fixture/fixture/locked").unwrap(),
            &ready
        )
        .is_err()
    );
    spec.profile_read_only = true;
    assert!(delete_remote_folder(&first, "~/", &spec, &ready).is_err());
    spec.profile_read_only = false;
    assert!(delete_remote_folder(&first, "~/", &spec, &AtomicBool::new(true)).is_err());
    assert!(first.sftp.stat(&nested.join("한글")).unwrap().is_file());
    delete_remote_folder(&first, "~/", &spec, &ready).unwrap();
    assert_eq!(
        first.sftp.lstat(folder).unwrap_err().code(),
        ssh2::ErrorCode::SFTP(2)
    );
    assert!(other.sftp.stat(&nested.join("한글")).unwrap().is_file());
    assert_eq!(
        read_remote_file(&first, "/fixture/locked/file").unwrap(),
        b"unchanged"
    );
}
