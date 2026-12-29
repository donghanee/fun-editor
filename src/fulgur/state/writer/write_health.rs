// Modified for Fun Editor. Original Fulgur license and notices apply.
use crate::fulgur::i18n::tr;
use crate::fulgur::shared_state::AppNotification;
use futures::channel::mpsc::UnboundedSender;
use gpui_kit::component::notification::NotificationType;
use parking_lot::Mutex;
use std::collections::BTreeMap;

/// The kind of data a background write persists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum WriteTarget {
    /// A snapshot of the windows, their tabs and unsaved buffers.
    Session,
    /// The Open Remote File URL history.
    RemoteHistory,
    /// The trusted public keys of share recipient devices.
    DeviceKeyPins,
}

impl WriteTarget {
    /// Describe to the user what a failed write of this target puts at risk.
    ///
    /// ### Returns
    /// - `&'static str`: The consequence of the failure, as a full sentence
    fn consequence(self) -> &'static str {
        match self {
            Self::Session => tr(
                "Session state could not be saved. If Fun Editor crashes, changes since the last successful save will be lost.",
                "세션을 저장하지 못했습니다. Fun Editor가 비정상 종료되면 마지막 저장 이후의 변경 내용이 사라집니다.",
            ),
            Self::RemoteHistory => tr(
                "The remote file history could not be saved.",
                "원격 파일 기록을 저장하지 못했습니다.",
            ),
            Self::DeviceKeyPins => tr(
                "Trusted share device keys could not be saved. After a restart, the first key seen for each device will be trusted again.",
                "신뢰한 공유 기기의 키를 저장하지 못했습니다. 다시 시작하면 각 기기에서 처음 받은 키를 다시 신뢰합니다.",
            ),
        }
    }
}

/// Whether a failed write is announced to the user by the writer itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Announcement {
    /// Nobody waits for the write, so the writer sends a notification.
    Notify,
    /// The caller waits for the result and reports the failure itself.
    CallerReports,
}

/// Runtime health of the writer's durable writes, shared between the writer
/// thread, which records each outcome, and the UI, which reads it at render.
pub(super) struct WriteHealth {
    failures: Mutex<BTreeMap<WriteTarget, String>>,
    notification_tx: UnboundedSender<AppNotification>,
}

impl WriteHealth {
    /// Create a health record with no failure.
    ///
    /// ### Arguments
    /// - `notification_tx`: The app-wide notification sender failures and
    ///   recoveries are announced through.
    ///
    /// ### Returns
    /// - `Self`: A health record reporting every target as healthy.
    pub(super) fn new(notification_tx: UnboundedSender<AppNotification>) -> Self {
        Self {
            failures: Mutex::new(BTreeMap::new()),
            notification_tx,
        }
    }

    /// Record a failed write, announcing it when it starts a failure streak.
    ///
    /// ### Arguments
    /// - `target`: What the write was persisting.
    /// - `error`: Why the write failed.
    /// - `announcement`: Whether the writer notifies the user of a new streak.
    pub(super) fn record_failure(
        &self,
        target: WriteTarget,
        error: &anyhow::Error,
        announcement: Announcement,
    ) {
        let starts_streak = self
            .failures
            .lock()
            .insert(target, error.to_string())
            .is_none();
        if starts_streak && announcement == Announcement::Notify {
            self.send(AppNotification::background(
                NotificationType::Error,
                format!("{} {error}", target.consequence()),
            ));
        }
    }

    /// Record a successful write, announcing the recovery once every target
    /// is healthy again.
    ///
    /// ### Arguments
    /// - `target`: What the write was persisting.
    pub(super) fn record_success(&self, target: WriteTarget) {
        let recovered = {
            let mut failures = self.failures.lock();
            failures.remove(&target).is_some() && failures.is_empty()
        };
        if recovered {
            self.send(AppNotification::foreground(
                NotificationType::Success,
                tr(
                    "Fun Editor can save its session state again.",
                    "Fun Editor가 다시 세션을 저장할 수 있습니다.",
                ),
            ));
        }
    }

    /// Describe the writes currently failing.
    ///
    /// ### Returns
    /// - `Some(String)`: The consequence and cause of each failing target
    /// - `None`: The latest write of every target succeeded
    pub(super) fn current_failure(&self) -> Option<String> {
        let failures = self.failures.lock();
        if failures.is_empty() {
            return None;
        }
        let descriptions: Vec<String> = failures
            .iter()
            .map(|(target, error)| format!("{} {error}", target.consequence()))
            .collect();
        Some(descriptions.join(" "))
    }

    /// Queue a notification for the focused window.
    ///
    /// ### Arguments
    /// - `notification`: The notification to deliver.
    fn send(&self, notification: AppNotification) {
        if self.notification_tx.unbounded_send(notification).is_err() {
            log::warn!("Notification channel closed, dropping state writer notification");
        }
    }
}
