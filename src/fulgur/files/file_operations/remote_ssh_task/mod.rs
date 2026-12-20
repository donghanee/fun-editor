// Modified for Funiz Editor. Original Fulgur license and notices apply.
mod monitor;
mod prompter;
mod resolve_user;

use super::remote_types::{
    SSH_USER_PROMPT_TIMEOUT_SECS, format_remote_endpoint_label, wait_for_host_key_decision,
};
use crate::fulgur::{
    Fulgur,
    sync::ssh::{
        self,
        auth::{CredentialRequest, SshAuth},
        credentials::SshCredKey,
        pool::{SessionAttempt, retry_once_on_reused_session},
        session::{HostKeyRequest, SshSession},
        url::RemoteSpec,
    },
    ui::notifications::progress::{CancelCallback, start_progress},
};
use monitor::{SshWorkerHandles, spawn_ssh_monitor};
use parking_lot::Mutex;
use prompter::ChannelPrompter;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Connection inputs and presentation labels shared by every remote SSH operation.
pub(super) struct SshTaskContext {
    /// Remote location; `user` must already be resolved.
    pub spec: RemoteSpec,
    /// Verb prefix of the progress label, ending with a space, e.g. `"Connecting to "`.
    pub progress_prefix: &'static str,
    /// Operation named in the logs, e.g. `"open"`.
    pub operation: &'static str,
    /// Label of the message shown when a prompt goes unanswered, e.g. `SSH_CONNECTION_TIMEOUT_LABEL`.
    pub timeout_label: &'static str,
    pub cancel_callback: Option<CancelCallback>,
}

type PooledWork<T> =
    dyn Fn(&SshSession, &RemoteSpec, &AtomicBool) -> Result<T, ssh::error::SshError> + Send + Sync;
type DedicatedWork<T> =
    dyn Fn(ssh::session::SshTransport, &str) -> Result<T, ssh::error::SshError> + Send + Sync;

pub(super) enum SshWork<T> {
    Pooled(Arc<PooledWork<T>>),
    Dedicated(Arc<DedicatedWork<T>>),
}

impl<T> Clone for SshWork<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Pooled(work) => Self::Pooled(Arc::clone(work)),
            Self::Dedicated(start) => Self::Dedicated(Arc::clone(start)),
        }
    }
}

/// Run a remote SSH operation on a worker thread with host-key and credential monitoring.
///
/// ### Arguments
/// - `window`: The window used to show progress and spawn the monitor task
/// - `cx`: The application context
/// - `context`: Connection inputs and labels for this operation
/// - `work`: Operation to run on the established session, given the session, the request
///   spec and the cancel flag, which it checks before changing anything on the remote host.
///   Reads can retry on a fresh connection after a pooled session fails. Mutations run once.
/// - `publish`: Records an outcome exactly once, guarded by the shared completion flag
/// - `poll_completion`: Returns the payload to deliver once the operation has completed
/// - `on_complete`: Applies the delivered payload on the UI thread
pub(super) fn spawn_ssh_task<Work, Payload>(
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::Context<Fulgur>,
    context: SshTaskContext,
    work: SshWork<Work>,
    publish: impl Fn(&AtomicBool, Result<Work, String>) -> bool + Send + Sync + 'static,
    poll_completion: impl Fn(&AtomicBool) -> Option<Payload> + 'static,
    on_complete: impl Fn(&mut Fulgur, Payload, &mut gpui_kit::Window, &mut gpui_kit::Context<Fulgur>)
    + 'static,
) where
    Work: Send + 'static,
    Payload: 'static,
{
    let SshTaskContext {
        spec,
        progress_prefix,
        operation,
        timeout_label,
        cancel_callback,
    } = context;
    let ssh_session_cache = Arc::clone(&Fulgur::shared_state(cx).ssh_session_cache);
    let ssh_session_pool = Arc::clone(&Fulgur::shared_state(cx).ssh_session_pool);

    let pending_host_key: Arc<Mutex<Option<HostKeyRequest>>> = Arc::new(Mutex::new(None));
    let pending_host_key_for_thread = Arc::clone(&pending_host_key);
    let pending_credential: Arc<Mutex<Option<CredentialRequest>>> = Arc::new(Mutex::new(None));
    let pending_credential_for_thread = Arc::clone(&pending_credential);
    let finished = Arc::new(AtomicBool::new(false));
    let finished_for_thread = Arc::clone(&finished);
    let prompt_timed_out_for_thread = Arc::new(AtomicBool::new(false));

    let timeout_message_for_thread = format!("{timeout_label} ({SSH_USER_PROMPT_TIMEOUT_SECS} s)");

    let user = spec.user.clone().unwrap_or_default();
    let credential_key = SshCredKey::new(spec.host.clone(), spec.port, user.clone())
        .for_profile(spec.profile_id.as_deref());
    let progress_label =
        format_remote_endpoint_label(progress_prefix, &spec.host, spec.port, &user);
    let log_label = format!(
        "Remote {operation} of {} on {}",
        spec.path,
        format_remote_endpoint_label("", &spec.host, spec.port, &user)
    );
    let log_label_for_thread = log_label.clone();
    let progress = start_progress(window, cx, progress_label.into(), cancel_callback);
    let cancel_flag = progress.cancel_flag();
    let cancel_flag_for_thread = Arc::clone(&cancel_flag);

    let publish = Arc::new(publish);
    let publish_for_thread = Arc::clone(&publish);
    let spec_for_thread = spec;
    let cache_for_thread = ssh_session_cache;
    let pool_for_thread = ssh_session_pool;

    let worker = std::thread::spawn(move || {
        let preferences = spec_for_thread
            .profile_id
            .as_deref()
            .and_then(crate::fulgur::explorer::authentication_preferences);
        let remember = spec_for_thread
            .profile_id
            .as_deref()
            .filter(|_| preferences.as_ref().is_some_and(|(remember, _)| *remember));
        let cached_auth = cache_for_thread
            .lock()
            .get(&credential_key)
            .cloned()
            .or_else(|| {
                remember.and_then(|id| {
                    crate::fulgur::utils::crypto_helper::ssh::load(id, &spec_for_thread)
                        .ok()
                        .flatten()
                })
            })
            .or_else(|| {
                preferences.and_then(|(_, identity)| identity).map(|path| {
                    ssh::auth::SshAuth::KeyFile {
                        path,
                        passphrase: None,
                    }
                })
            });
        let host_key_slot = pending_host_key_for_thread;
        let host_key_timed_out = Arc::clone(&prompt_timed_out_for_thread);
        let request_host_key_decision = move |fingerprint: &str, host: &str, port: u16| {
            let (tx, rx) = std::sync::mpsc::channel();
            *host_key_slot.lock() = Some(HostKeyRequest {
                fingerprint: fingerprint.to_string(),
                host: host.to_string(),
                port,
                decision_tx: tx,
            });
            wait_for_host_key_decision(&rx, &host_key_timed_out)
        };
        let mut prompter = ChannelPrompter {
            pending_request: pending_credential_for_thread,
            host: spec_for_thread.host.clone(),
            port: spec_for_thread.port,
            user: user.clone(),
            timed_out: Arc::clone(&prompt_timed_out_for_thread),
        };

        let record_auth = |auth: SshAuth| {
            if let Some(id) = remember
                && cached_auth
                    .as_ref()
                    .is_none_or(|old| old.digest() != auth.digest())
                && crate::fulgur::utils::crypto_helper::ssh::save(id, &spec_for_thread, &auth)
                    .is_err()
            {
                log::warn!("Could not save SSH credentials to Keychain");
            }
            cache_for_thread.lock().insert(credential_key.clone(), auth);
        };
        let outcome = match work {
            SshWork::Pooled(work) => retry_once_on_reused_session(
                || match pool_for_thread.checkout_or_connect(
                    &spec_for_thread,
                    &user,
                    cached_auth.as_ref(),
                    &request_host_key_decision,
                    &mut prompter,
                ) {
                    Ok((session, auth)) => {
                        record_auth(auth);
                        session
                            .run(|session| work(session, &spec_for_thread, &cancel_flag_for_thread))
                    }
                    Err(error) => SessionAttempt::checkout_failed(error),
                },
                || {
                    matches!(operation, "open" | "list")
                        && !cancel_flag_for_thread.load(Ordering::Acquire)
                        && !prompt_timed_out_for_thread.load(Ordering::Acquire)
                },
            ),
            SshWork::Dedicated(start) => ssh::session::connect_transport(
                &spec_for_thread,
                &user,
                cached_auth.as_ref(),
                request_host_key_decision,
                &mut prompter,
            )
            .and_then(|(transport, auth)| {
                record_auth(auth);
                if cancel_flag_for_thread.load(Ordering::Acquire) {
                    return Err(ssh::error::SshError::Cancelled);
                }
                start(transport, &user)
            }),
        };
        match &outcome {
            Ok(_) => log::info!("{log_label_for_thread} succeeded"),
            Err(ssh::error::SshError::Cancelled) => {}
            Err(error) => {
                if matches!(error, ssh::error::SshError::AuthFailed) {
                    cache_for_thread.lock().remove(&credential_key);
                }
                log::warn!("{log_label_for_thread} failed: {error}");
            }
        }
        let mut outcome = outcome.map_err(|e| e.user_message());
        if prompt_timed_out_for_thread.load(Ordering::Acquire) {
            log::warn!("{log_label_for_thread} failed: {timeout_message_for_thread}");
            outcome = Err(timeout_message_for_thread);
        }

        if cancel_flag_for_thread.load(Ordering::Acquire) {
            log::info!("{log_label_for_thread} cancelled");
            // User cancelled, discard the outcome and unblock the monitor task.
            finished_for_thread.store(true, Ordering::Release);
        } else {
            (*publish_for_thread)(&finished_for_thread, outcome);
        }
    });

    spawn_ssh_monitor(
        window,
        cx,
        progress,
        SshWorkerHandles {
            worker,
            pending_host_key,
            pending_credential,
            finished,
            cancel_flag,
            log_label,
        },
        publish,
        poll_completion,
        on_complete,
    );
}
