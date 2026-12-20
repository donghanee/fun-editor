//! Explorer-only removal of saved connections and confirmed SFTP directory deletion.
use super::{Entry, Explorer, Fulgur, Location, Profile, format_remote_url, tr};
use gpui_kit::component::{WindowExt, button::ButtonVariant, dialog::DialogButtonProps};
use gpui_kit::{Context, ParentElement, Window};
use std::path::Path;

impl Explorer {
    /// Only a child directory on a writable, still-registered connection can be deleted.
    pub(super) fn writable_folder_profile(&self, entry: &Entry) -> Option<&Profile> {
        let Location::Ssh { profile, .. } = &entry.location else {
            return None;
        };
        self.profiles
            .get(profile)
            .filter(|p| entry.directory && !p.read_only && !self.roots.contains(&entry.location))
    }
}

impl Fulgur {
    pub(super) fn confirm_remove_ssh_connection(
        &self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(profile) = self.explorer.profiles.get(id) else {
            return;
        };
        let name = profile.alias.clone();
        let id = profile.id.clone();
        let owner = cx.entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let owner = owner.clone();
            let id = id.clone();
            dialog
                .title(tr(
                    "Delete saved SSH connection?",
                    "저장된 SSH 연결을 삭제할까요?",
                ))
                .child(name.clone())
                .child(tr(
                    "Only this saved connection and its favorites will be removed from Explorer.",
                    "탐색기에서 이 연결과 해당 즐겨찾기만 삭제합니다. 서버 파일은 보존됩니다.",
                ))
                .button_props(
                    DialogButtonProps::default()
                        .show_cancel(true)
                        .cancel_text(tr("Cancel", "취소"))
                        .ok_text(tr("Delete connection", "연결 삭제"))
                        .ok_variant(ButtonVariant::Danger),
                )
                .on_ok(move |_, w, cx| {
                    owner.update(cx, |this, cx| this.remove_ssh_connection(&id, w, cx));
                    true
                })
        });
    }

    fn remove_ssh_connection(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = &self.explorer.store else {
            self.forget_ssh_connection(id, window, cx);
            return;
        };
        let id = id.to_owned();
        let result = store.remove_connection(id.clone());
        cx.spawn_in(window, async move |view, window| {
            let result = result.await?;
            view.update_in(window, |this, window, cx| match result {
                Ok(()) => this.forget_ssh_connection(&id, window, cx),
                Err(err) => Self::explorer_error(window, cx, err),
            })
        })
        .detach();
    }

    fn forget_ssh_connection(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(profile) = self.explorer.profiles.remove(id) else {
            return;
        };
        self.forget_remote_entries(id, None, window, cx);
        if profile.remember {
            cx.background_executor()
                .spawn(async move {
                    if crate::fulgur::utils::crypto_helper::ssh::forget(&profile.id).is_err() {
                        log::warn!("Could not remove SSH Keychain entry");
                    }
                })
                .detach();
        }
    }

    pub(super) fn confirm_remote_folder_deletion(
        &mut self,
        entry: Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(profile) = self.explorer.writable_folder_profile(&entry) else {
            return;
        };
        let Location::Ssh { path, .. } = &entry.location else {
            return;
        };
        let Ok(spec) = profile.spec(Some(path)) else {
            return;
        };
        let address = format_remote_url(&spec);
        let owner = cx.entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let entry = entry.clone();
            let owner = owner.clone();
            dialog
                .title(tr(
                    "Delete folder from server?",
                    "서버에서 폴더를 삭제할까요?",
                ))
                .child(address.clone())
                .child(tr(
                    "The folder and everything inside it will be permanently deleted.",
                    "이 폴더와 안에 있는 모든 항목이 영구 삭제됩니다.",
                ))
                .button_props(
                    DialogButtonProps::default()
                        .show_cancel(true)
                        .cancel_text(tr("Cancel", "취소"))
                        .ok_text(tr("Delete from server", "서버에서 삭제"))
                        .ok_variant(ButtonVariant::Danger),
                )
                .on_ok(move |_, window, cx| {
                    let entry = entry.clone();
                    owner.update(cx, |_, cx| {
                        cx.defer_in(window, move |this, window, cx| {
                            this.delete_confirmed_folder(&entry, window, cx);
                        });
                    });
                    true
                })
        });
    }

    fn delete_confirmed_folder(
        &mut self,
        entry: &Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(profile) = self.explorer.writable_folder_profile(entry) else {
            return;
        };
        let Location::Ssh { path, profile: id } = entry.location.clone() else {
            return;
        };
        let Ok(root) = profile.spec(None) else {
            return;
        };
        let Ok(target) = profile.spec(Some(&path)) else {
            return;
        };
        let key = entry.location.clone();
        self.delete_workspace_remote(
            target,
            root.path,
            move |this, result, window, cx| match result {
                Ok(()) => this.forget_remote_entries(&id, Some(&path), window, cx),
                Err(err) => {
                    this.forget_subtree(&key);
                    let message = tr(
                        "Folder deletion did not finish. Refresh to see the contents on the server.",
                        "폴더 삭제를 완료하지 못했습니다. 새로고침하여 서버에 남은 항목을 확인하세요.",
                    );
                    Self::explorer_error(window, cx, format!("{message} {err}"));
                    cx.notify();
                }
            },
            window,
            cx,
        );
    }

    /// Invalidate even late listings. Home-relative roots can have absolute cached descendants.
    fn forget_remote_entries(
        &mut self,
        id: &str,
        folder: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let matches = |key: &Location| {
            matches!(key, Location::Ssh { profile, path }
            if profile == id && folder.is_none_or(|dir| Path::new(path).starts_with(dir)))
        };
        // A listing started before deletion may still contain the deleted row.
        // Reissue pending parent reads, including the home-relative workspace root.
        let parent_path = folder.and_then(|dir| Path::new(dir).parent());
        let parents_to_refresh: Vec<_> = self
            .explorer
            .pending
            .keys()
            .filter(|key| {
                let Location::Ssh { profile, path } = key else {
                    return false;
                };
                let home_root = path.starts_with('~') && self.explorer.roots.contains(key);
                profile == id
                    && parent_path.is_some_and(|parent| parent == Path::new(path) || home_root)
            })
            .cloned()
            .collect();
        self.explorer.roots.retain(|key| !matches(key));
        self.explorer.expanded.retain(|key| !matches(key));
        self.explorer.pending.retain(|key, _| !matches(key));
        self.explorer
            .pending_favorite_renames
            .retain(|key, _| !matches(key));
        self.explorer.errors.retain(|key, _| !matches(key));
        self.explorer.cached.retain(|key, rows| {
            rows.retain(|row| !matches(&row.location));
            !matches(key)
        });
        if self
            .explorer
            .selected
            .as_ref()
            .is_some_and(|row| matches(&row.entry.location))
        {
            self.explorer.selected = None;
        }
        let mut removed = Vec::new();
        self.explorer.favorites.retain(|entry| {
            if matches(&entry.location) {
                if folder.is_some() {
                    removed.push(entry.location.clone());
                }
                false
            } else {
                true
            }
        });
        for location in removed {
            self.remove_workspace_favorite(&location, window, cx);
        }
        self.explorer.tree_rows = None;
        for parent in parents_to_refresh {
            self.expand_folder(parent, window, cx);
        }
        cx.notify();
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::*;
    use crate::{fulgur::explorer::dialogs::Action, test_support::setup_fulgur_with_root};
    use gpui_kit::{Modifiers, MouseButton, TestAppContext, VisualTestContext};

    fn draw(view: &mut VisualTestContext) {
        view.run_until_parked();
        view.update(|window, cx| window.draw(cx).clear(cx));
    }

    fn choose_last_context_action(view: &mut VisualTestContext, row: &'static str) {
        draw(view);
        let point = view.debug_bounds(row).expect("visible folder").center();
        view.simulate_mouse_down(point, MouseButton::Right, Modifiers::none());
        view.simulate_mouse_up(point, MouseButton::Right, Modifiers::none());
        draw(view);
        view.simulate_keystrokes("up enter");
        draw(view);
    }

    #[gpui_kit::test]
    fn adding_a_writable_connection_keeps_the_read_only_profile(cx: &mut TestAppContext) {
        let (app, mut view) = setup_fulgur_with_root(cx);
        let source = Profile::new("fixture".into(), "ssh://tester@fixture:2222/srv", true).unwrap();
        view.update(|w, cx| {
            app.update(cx, |this, cx| {
                this.install_profile(source.clone()).unwrap();
                let root = this.explorer.entries().remove(0).entry;
                this.entry_action(Action::AddWritableConnection, root, w, cx);
            });
        });
        draw(&mut view);
        view.simulate_keystrokes("enter");
        draw(&mut view);
        view.update(|w, cx| {
            assert!(!w.has_active_dialog(cx));
            let profiles = &app.read(cx).explorer.profiles;
            assert_eq!(profiles.len(), 2);
            assert!(profiles[&source.id].read_only);
            let writable = profiles.values().find(|p| !p.read_only).unwrap();
            assert_ne!(writable.id, source.id);
            assert_ne!(writable.alias, source.alias);
            assert_eq!(writable.url, source.url);
            assert!(!writable.remember);
        });
    }

    #[gpui_kit::test]
    fn right_click_distinguishes_remote_deletion_from_removing_the_connection(
        cx: &mut TestAppContext,
    ) {
        let (app, mut view) = setup_fulgur_with_root(cx);
        let child = view.update(|_, cx| {
            app.update(cx, |this, cx| {
                let profile =
                    Profile::new("fixture".into(), "ssh://tester@fixture/~/", false).unwrap();
                let child = Entry {
                    location: Location::Ssh {
                        profile: profile.id.clone(),
                        path: "/home/tester/docs".into(),
                    },
                    name: "docs".into(),
                    directory: true,
                };
                this.install_profile(profile).unwrap();
                let root = this.explorer.roots[0].clone();
                this.explorer.expanded.insert(root.clone());
                this.explorer.cached.insert(root, vec![child.clone()]);
                this.explorer.collapsed = false;
                cx.notify();
                child
            })
        });
        // SSH connections live in their own tree.
        draw(&mut view);
        assert!(view.debug_bounds("workspace-row-0").is_none());
        let ssh = view.debug_bounds("explorer-tab-ssh").expect("SSH tab");
        view.simulate_click(ssh.center(), Modifiers::none());
        draw(&mut view);
        assert!(view.debug_bounds("explorer-tab-ssh-selected").is_some());
        choose_last_context_action(&mut view, "workspace-row-1");
        view.update(|window, cx| {
            assert!(window.has_active_dialog(cx));
            assert_eq!(app.read(cx).explorer.entries().len(), 2);
        });
        view.simulate_keystrokes("escape");
        draw(&mut view);
        view.update(|window, cx| {
            app.update(cx, |this, cx| {
                assert!(!window.has_active_dialog(cx));
                let Location::Ssh { profile, .. } = &child.location else {
                    unreachable!()
                };
                this.explorer.profiles.get_mut(profile).unwrap().read_only = true;
                assert!(
                    this.explorer
                        .entry_actions(&child)
                        .iter()
                        .any(|(action, _)| *action == Action::DeleteRemoteFolder)
                );
                assert!(this.explorer.writable_folder_profile(&child).is_none());
                let mut rows = this.explorer.entries().into_iter();
                let root = rows.next().unwrap().entry;
                this.explorer.selected = rows.next();
                this.explorer.favorites.push(root.into());
                this.explorer.favorites.push(child.clone().into());
                this.explorer.pending.insert(child.location.clone(), 15);
                this.explorer.tree_rows = None;
                cx.notify();
            });
        });
        // Read-only children offer a separate writable profile. Cancelling keeps the original.
        choose_last_context_action(&mut view, "workspace-row-1");
        view.update(|window, cx| assert!(window.has_active_dialog(cx)));
        view.simulate_keystrokes("escape");
        draw(&mut view);
        // The expanded favorite and its child precede the second favorite and the connection.
        for selector in [
            "workspace-icon-0-icons/ssh-connection.svg",
            "workspace-icon-1-icons/folder.svg",
            "workspace-icon-2-icons/folder.svg",
            "workspace-icon-3-icons/ssh-connection.svg",
        ] {
            assert!(view.debug_bounds(selector).is_some(), "{selector}");
        }
        // Saved connections offer a Shell action instead of a Delete button.
        for selector in [
            "delete-ssh-connection-3",
            "open-ssh-shell-0",
            "open-ssh-shell-0-disabled",
            "open-ssh-shell-2-disabled",
            "open-ssh-shell-3",
        ] {
            assert!(view.debug_bounds(selector).is_none(), "{selector}");
        }
        assert!(view.debug_bounds("open-ssh-shell-3-disabled").is_some());
        // Removal stays in the context menu.
        choose_last_context_action(&mut view, "workspace-row-3");
        view.update(|window, cx| {
            assert!(window.has_active_dialog(cx));
            assert_eq!(app.read(cx).explorer.expanded.len(), 1);
        });
        view.simulate_keystrokes("enter");
        draw(&mut view);
        view.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            let explorer = &app.read(cx).explorer;
            assert_eq!(explorer.profiles.len(), 0);
            assert_eq!(explorer.entries().len(), 0);
            assert_eq!(explorer.favorites.len(), 0);
            assert_eq!(explorer.pending.len(), 0);
            assert!(explorer.selected.is_none());
        });
    }
}
