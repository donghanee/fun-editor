// Modified for Funiz Editor. Original Fulgur license and notices apply.
use crate::fulgur::{
    Fulgur,
    i18n::text,
    shared_state::{AppNotification, SharedAppState},
    utils::updater::{CheckTrigger, UpdateInfo, check_for_updates},
};
use gpui_kit::component::{WindowExt, notification::NotificationType};
use gpui_kit::{App, BorrowAppContext, Context, Window};
use std::time::Duration;

const STARTUP_DELAY: Duration = Duration::from_secs(5);
const CHECK_INTERVAL: Duration = Duration::from_hours(24);

impl Fulgur {
    /// Check on demand, including when scheduled checks are disabled.
    pub fn check_for_updates(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.push_notification((NotificationType::Info, text("Checking for updates…")), cx);
        request_check(CheckTrigger::Manual, cx);
    }

    /// Start once per process, after initial window restoration has had a head start.
    pub fn spawn_startup_update_check(cx: &mut App) {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(STARTUP_DELAY).await;
            loop {
                cx.update(|cx| request_check(CheckTrigger::Automatic, cx));
                cx.background_executor().timer(CHECK_INTERVAL).await;
            }
        })
        .detach();
    }
}

fn begin_check(shared: &mut SharedAppState, trigger: CheckTrigger) -> bool {
    if trigger == CheckTrigger::Automatic && !shared.settings.app_settings.automatic_update_checks {
        return false;
    }
    if let Some(active) = &mut shared.update_check {
        if trigger == CheckTrigger::Manual {
            *active = trigger;
        }
        return false;
    }
    shared.update_check = Some(trigger);
    true
}

fn request_check(trigger: CheckTrigger, cx: &mut App) {
    if !cx.update_global::<SharedAppState, _>(|shared, _| begin_check(shared, trigger)) {
        return;
    }
    cx.spawn(async move |cx| {
        let result = cx
            .background_executor()
            .spawn(async { check_for_updates(env!("CARGO_PKG_VERSION")) })
            .await;
        cx.update(|cx| finish_check(result, cx));
    })
    .detach();
}

fn finish_check(result: anyhow::Result<Option<UpdateInfo>>, cx: &mut App) {
    cx.update_global::<SharedAppState, _>(|shared, cx| {
        let manual = shared.update_check.take() == Some(CheckTrigger::Manual);
        let (kind, message) = match result {
            Ok(update) => {
                let newer = update.is_some();
                if shared.available_update != update {
                    shared.available_update = update;
                    cx.refresh_windows();
                }
                if newer {
                    // The persistent status button is the announcement in every window.
                    return;
                }
                (NotificationType::Info, text("Fun Editor is up to date."))
            }
            Err(error) => {
                // A transient outage must not discard a previously verified release.
                log::debug!("Update check failed: {error}");
                (
                    NotificationType::Error,
                    text("Could not check for updates. Try again later."),
                )
            }
        };
        if manual {
            shared.notify(AppNotification::foreground(kind, message));
        }
    });
}

/// Open only the destination for this installation. No installer is executed.
pub(crate) fn open_available_update(window: &mut Window, cx: &mut App) {
    let Some(update) = cx.global::<SharedAppState>().available_update.as_ref() else {
        return;
    };
    let result = update.links().and_then(|(primary, fallback)| {
        open::that_detached(primary).or_else(|_| open::that_detached(fallback))?;
        Ok(())
    });
    if let Err(error) = result {
        log::warn!("Could not open update: {error}");
        window.push_notification(
            (
                NotificationType::Error,
                text("Could not open the update link."),
            ),
            cx,
        );
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use crate::fulgur::{
        Fulgur,
        shared_state::SharedAppState,
        ui::menus::CheckForUpdates,
        utils::updater::{CheckTrigger, UpdateChannel, UpdateInfo},
    };
    use crate::test_support::{setup_fulgur_with_root, temp_test_path};
    use gpui_kit::{App, OwnedMenuItem, TestAppContext};
    use std::path::Path;

    /// Build a newer release as the update check would report it.
    ///
    /// ### Returns
    /// - `UpdateInfo`: A release newer than the running version
    fn newer_release() -> UpdateInfo {
        UpdateInfo {
            latest_version: "99.0.0".to_string(),
            channel: UpdateChannel::GitHub,
        }
    }

    /// Check the Fun Editor menu by action so this assertion works in either language.
    fn assert_app_menu_has_update(cx: &App) {
        let menu = cx
            .get_menus()
            .expect("menus installed")
            .into_iter()
            .find(|menu| menu.name == "Fun Editor")
            .expect("Fun Editor menu present");
        assert!(menu.items.iter().any(|item| matches!(
            item, OwnedMenuItem::Action { action, .. } if action.partial_eq(&CheckForUpdates)
        )));
    }

    #[gpui_kit::test]
    fn test_available_update_survives_renders(cx: &mut TestAppContext) {
        let (_fulgur, mut visual_cx) = setup_fulgur_with_root(cx);
        visual_cx.update(|_, cx| {
            super::finish_check(Ok(Some(newer_release())), cx);
        });
        visual_cx.run_until_parked();
        visual_cx.update(|window, cx| window.draw(cx).clear(cx));
        visual_cx.update(|window, cx| window.draw(cx).clear(cx));
        let latest_version = visual_cx.update(|_, cx| {
            cx.global::<SharedAppState>()
                .available_update
                .as_ref()
                .map(|update| update.latest_version.clone())
        });
        assert_eq!(latest_version.as_deref(), Some("99.0.0"));
    }

    #[gpui_kit::test]
    fn automatic_checks_respect_settings_and_merge_with_manual_requests(cx: &mut TestAppContext) {
        use gpui_kit::BorrowAppContext;
        let (_fulgur, mut visual_cx) = setup_fulgur_with_root(cx);
        visual_cx.update(|_, cx| {
            cx.update_global::<SharedAppState, _>(|shared, _| {
                shared.settings.app_settings.automatic_update_checks = false;
                assert!(!super::begin_check(shared, CheckTrigger::Automatic));
                assert!(shared.update_check.is_none());
                shared.settings.app_settings.automatic_update_checks = true;
                assert!(super::begin_check(shared, CheckTrigger::Automatic));
                assert!(!super::begin_check(shared, CheckTrigger::Manual));
                assert_eq!(shared.update_check, Some(CheckTrigger::Manual));
                assert!(!super::begin_check(shared, CheckTrigger::Automatic));
                assert_eq!(shared.update_check, Some(CheckTrigger::Manual));
            });
            super::finish_check(Ok(Some(newer_release())), cx);
            super::finish_check(Err(anyhow::anyhow!("offline")), cx);
            assert!(cx.global::<SharedAppState>().available_update.is_some());
            super::finish_check(Ok(None), cx);
            let shared = cx.global::<SharedAppState>();
            assert!(shared.update_check.is_none());
            assert!(shared.available_update.is_none());
        });
    }

    /// Check whether the application menus list a file in the "Recent Files" submenu.
    ///
    /// ### Arguments
    /// - `cx`: The application context
    /// - `file`: The recent file to look for
    ///
    /// ### Returns
    /// - `bool`: `true` when the submenu has an entry labelled with the file path
    fn menus_list_recent_file(cx: &App, file: &Path) -> bool {
        let label = file.display().to_string();
        cx.get_menus().is_some_and(|menus| {
            menus
                .into_iter()
                .flat_map(|menu| menu.items)
                .filter_map(|item| match item {
                    OwnedMenuItem::Submenu(submenu) if submenu.name == "Recent Files" => {
                        Some(submenu.items)
                    }
                    _ => None,
                })
                .flatten()
                .any(|item| matches!(item, OwnedMenuItem::Action { name, .. } if name == label))
        })
    }

    #[gpui_kit::test]
    fn test_menu_rebuild_preserves_update_entry(cx: &mut TestAppContext) {
        let (fulgur, mut visual_cx) = setup_fulgur_with_root(cx);
        visual_cx.update(|_, cx| Fulgur::register_app_menus_observer(cx));
        let first_file = temp_test_path("update_menu_first.txt");
        visual_cx.update(|_, cx| {
            fulgur.update(cx, |this, cx| {
                this.record_recent_file(first_file.clone(), cx);
            });
        });
        visual_cx.run_until_parked();
        assert!(
            visual_cx.update(|_, cx| menus_list_recent_file(cx, &first_file)),
            "recording a recent file must rebuild the menus with it"
        );
        visual_cx.update(|_, cx| assert_app_menu_has_update(cx));
        visual_cx.update(|_, cx| {
            super::finish_check(Ok(Some(newer_release())), cx);
        });
        visual_cx.run_until_parked();
        visual_cx.update(|_, cx| assert_app_menu_has_update(cx));
        let second_file = temp_test_path("update_menu_second.txt");
        visual_cx.update(|_, cx| {
            fulgur.update(cx, |this, cx| {
                this.record_recent_file(second_file.clone(), cx);
            });
        });
        visual_cx.run_until_parked();
        visual_cx.update(|_, cx| assert_app_menu_has_update(cx));
        assert!(
            visual_cx.update(|_, cx| menus_list_recent_file(cx, &second_file)),
            "recording a recent file must rebuild the menus with it"
        );
    }
}
