// Modified for Fun Editor. Original Fulgur license and notices apply.
use super::{Fulgur, expected_digest};
use crate::fulgur::files::file_operations::DiskChangePolicy;
use crate::fulgur::sync::ssh::sftp::{RemoteBaseline, RemoteFileVersion};
use parking_lot::Mutex;
use std::sync::atomic::AtomicBool;

#[test]
fn test_publish_remote_save_outcome_ignores_timeout_after_success() {
    let save_finished = AtomicBool::new(false);
    let pending_save = Mutex::new(None);

    let published_success =
        Fulgur::publish_remote_save_outcome(&save_finished, &pending_save, Ok(()));
    let published_timeout = Fulgur::publish_remote_save_outcome(
        &save_finished,
        &pending_save,
        Err("SSH save timed out (60 s)".to_string()),
    );

    assert!(published_success, "first save outcome should win");
    assert!(!published_timeout, "timeout must be ignored after success");
    let result = pending_save.lock();
    assert!(result.is_some(), "one save outcome should be queued");
    assert!(result.as_ref().is_some_and(Result::is_ok));
}

#[test]
fn test_publish_remote_save_outcome_ignores_success_after_timeout() {
    let save_finished = AtomicBool::new(false);
    let pending_save = Mutex::new(None);

    let published_timeout = Fulgur::publish_remote_save_outcome(
        &save_finished,
        &pending_save,
        Err("SSH save timed out (60 s)".to_string()),
    );
    let published_success =
        Fulgur::publish_remote_save_outcome(&save_finished, &pending_save, Ok(()));

    assert!(published_timeout, "first save outcome should win");
    assert!(
        !published_success,
        "late success must be ignored after timeout"
    );
    let result = pending_save.lock();
    assert!(result.is_some(), "one save outcome should be queued");
    assert!(result.as_ref().is_some_and(Result::is_err));
}

#[test]
fn test_prompting_save_requires_the_version_current_at_write_time() {
    let baseline = RemoteBaseline::new(None);
    let worker_baseline = baseline.clone();
    assert_eq!(
        expected_digest(DiskChangePolicy::Prompt, &worker_baseline),
        None
    );
    let mut written = RemoteFileVersion::after_write(None, 4);
    written.digest = Some([1; 32]);
    baseline.set(Some(written));
    assert_eq!(
        expected_digest(DiskChangePolicy::Prompt, &worker_baseline),
        written.digest
    );
}

#[test]
fn overwrite_is_bound_to_the_conflict_and_never_blindly_retried() {
    let baseline = RemoteBaseline::default();
    let confirmed = DiskChangePolicy::ReplaceRemote([2; 32]);
    let mut written = RemoteFileVersion::after_write(None, 4);
    written.digest = Some([3; 32]);
    baseline.set(Some(written));
    assert_eq!(expected_digest(confirmed, &baseline), Some([2; 32]));
    assert_eq!(
        expected_digest(DiskChangePolicy::Overwrite, &baseline),
        None
    );
}
