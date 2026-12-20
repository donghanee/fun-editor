use super::Profile;
use crate::fulgur::{
    Fulgur,
    i18n::tr,
    sync::ssh::shell::ShellConnection,
    tab::{Tab, TabId},
    ui::tabs::shell_tab::{ShellState, ShellTab, ShellTarget},
};
use gpui_kit::component::{WindowExt, dialog::DialogButtonProps};
use gpui_kit::{App, Context, ParentElement, SharedString, Window};

fn shell_title(alias: &str, id: TabId) -> SharedString {
    format!("{alias} · {} {id}", tr("Shell", "셸")).into()
}

impl Fulgur {
    fn writable_shell_profile(&self, profile_id: &str, cx: &App) -> Option<&Profile> {
        self.explorer
            .profiles
            .get(profile_id)
            .filter(|profile| !profile.read_only && !Self::shared_state(cx).read_only_session)
    }

    pub(in crate::fulgur) fn open_ssh_shell(
        &mut self,
        profile_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(profile) = self.writable_shell_profile(profile_id, cx) else {
            return;
        };
        let spec = match profile.spec(None) {
            Ok(spec) => spec,
            Err(error) => return Self::explorer_error(window, cx, error),
        };
        let profile_id = profile_id.to_owned();
        self.connect_shell(
            spec,
            move |this, result, window, cx| {
                let Some(profile) = this.writable_shell_profile(&profile_id, cx) else {
                    return;
                };
                match result {
                    Ok((connection, user)) => {
                        let alias = profile.alias.clone();
                        let target = ShellTarget {
                            profile_id: profile_id.clone(),
                            user,
                        };
                        this.place_shell_tab(&alias, target, connection, window, cx);
                    }
                    Err(error) => Self::explorer_error(window, cx, error),
                }
            },
            window,
            cx,
        );
    }

    pub(in crate::fulgur) fn place_shell_tab(
        &mut self,
        alias: &str,
        target: ShellTarget,
        connection: ShellConnection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = self.allocate_tab_id();
        let mut shell = ShellTab::new(
            id,
            shell_title(alias, id),
            connection,
            self.settings.shell_settings.scrollback_lines,
            cx,
        );
        shell.target = Some(target);
        self.place_editor_tab_reusing_scratch(Tab::Shell(shell), window, cx);
        self.save_state_async(cx, window);
    }

    pub(super) fn retitle_ssh_shells(&self, profile_id: &str, alias: &str, cx: &mut Context<Self>) {
        for tab in &self.tabs {
            if matches!(tab.read(cx), Tab::Shell(shell) if shell.target.as_ref().is_some_and(|target| target.profile_id == profile_id))
            {
                tab.update(cx, |tab, cx| {
                    if let Tab::Shell(shell) = tab {
                        shell.title = shell_title(alias, shell.id);
                        cx.notify();
                    }
                });
            }
        }
    }

    pub(in crate::fulgur) fn can_reconnect_ssh_shell(&self, tab_id: TabId, cx: &App) -> bool {
        self.tab_entity_of(tab_id, cx).is_some_and(|tab| {
            matches!(tab.read(cx), Tab::Shell(shell) if !shell.reconnecting && shell.target.as_ref()
                .is_some_and(|target| self.writable_shell_profile(&target.profile_id, cx).is_some()))
        })
    }

    pub(in crate::fulgur) fn reconnect_ssh_shell(
        &mut self,
        tab_id: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_reconnect_ssh_shell(tab_id, cx) {
            return;
        }
        let Some(tab) = self.tab_entity_of(tab_id, cx) else {
            return;
        };
        let Tab::Shell(shell) = tab.read(cx) else {
            return;
        };
        if *shell.view.read(cx).state() != ShellState::Running {
            self.start_shell_reconnect(tab_id, window, cx);
            return;
        }

        let owner = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let owner = owner.clone();
            dialog
                .title(tr("Reconnect SSH shell?", "SSH 셸에 다시 연결할까요?"))
                .child(tr(
                    "Reconnecting starts a new shell and clears the terminal. Running commands may stop.",
                    "재연결하면 새 셸이 시작되고 터미널 출력이 지워집니다. 실행 중인 명령이 중단될 수 있습니다.",
                ))
                .button_props(
                    DialogButtonProps::default()
                        .show_cancel(true)
                        .cancel_text(tr("Cancel", "취소"))
                        .ok_text(tr("Reconnect", "재연결")),
                )
                .on_ok(move |_, window, cx| {
                    let _ = owner.update(cx, |_, cx| {
                        cx.defer_in(window, move |this, window, cx| {
                            this.start_shell_reconnect(tab_id, window, cx);
                        });
                    });
                    true
                })
        });
    }

    fn start_shell_reconnect(
        &mut self,
        tab_id: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tab_entity_of(tab_id, cx) else {
            return;
        };
        let Tab::Shell(shell) = tab.read(cx) else {
            return;
        };
        let Some(target) = shell.target.as_ref().filter(|_| !shell.reconnecting) else {
            return;
        };
        let Some(profile) = self.writable_shell_profile(&target.profile_id, cx) else {
            return;
        };
        let mut spec = match profile.spec(None) {
            Ok(spec) => spec,
            Err(error) => return Self::explorer_error(window, cx, error),
        };
        spec.user.get_or_insert_with(|| target.user.clone());

        tab.update(cx, |tab, _| {
            if let Tab::Shell(shell) = tab {
                shell.reconnecting = true;
            }
        });
        self.connect_shell(
            spec,
            move |this, result, window, cx| {
                this.finish_shell_reconnect(tab_id, result, window, cx);
            },
            window,
            cx,
        );
    }

    fn finish_shell_reconnect(
        &mut self,
        tab_id: TabId,
        result: Result<(ShellConnection, String), String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.tab_entity_of(tab_id, cx) else {
            return;
        };
        let scrollback_lines = self.settings.shell_settings.scrollback_lines;
        tab.update(cx, |tab, cx| {
            let Tab::Shell(shell) = tab else {
                return;
            };
            shell.reconnecting = false;
            let Some(target) = shell.target.as_mut() else {
                return;
            };
            if self
                .writable_shell_profile(&target.profile_id, cx)
                .is_none()
            {
                return;
            }
            match result {
                Ok((connection, user)) => {
                    target.user = user;
                    shell.view.update(cx, |view, cx| {
                        view.replace_connection(connection, scrollback_lines, cx);
                    });
                }
                Err(error) if error == tr("Cancelled", "취소되었습니다") => {}
                Err(error) => Self::explorer_error(window, cx, error),
            }
        });
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::*;
    use crate::{
        fulgur::window_manager::WindowManager,
        test_support::{dispatch_dialog_action, has_active_dialog, open_fulgur_with_root},
    };
    use gpui_kit::{
        BorrowAppContext, Modifiers, MouseButton, TestAppContext,
        base::actions::Cancel,
        test::{TestQueryExt, TestWindowExt},
    };

    #[gpui_kit::test]
    fn renaming_a_connection_retitles_its_live_shell_without_reconnecting(cx: &mut TestAppContext) {
        let (fulgur, _, mut view) = open_fulgur_with_root(cx);
        let (connection, _events, commands) = ShellConnection::fixture();
        view.update(|window, cx| {
            fulgur.update(cx, |this, cx| {
                let profile =
                    Profile::new("dev".into(), "ssh://test@127.0.0.1:1/~/", false).unwrap();
                let id = profile.id.clone();
                let target = ShellTarget {
                    profile_id: id.clone(),
                    user: "test".into(),
                };
                let root = this.install_profile(profile).unwrap();
                this.place_shell_tab("dev", target, connection, window, cx);
                let Some(Tab::Shell(shell)) = this.active_tab(cx) else {
                    panic!("expected active shell")
                };
                let original_view = shell.view.clone();
                assert!(!this.rename_ssh_connection(&id, "   ", window, cx));
                assert!(this.rename_ssh_connection(&id, " 개발 서버 ", window, cx));
                assert_eq!(this.explorer.workspace_row(&root).entry.name, "개발 서버");
                let Some(Tab::Shell(shell)) = this.active_tab(cx) else {
                    panic!("expected active shell")
                };
                assert_eq!(shell.title, shell_title("개발 서버", shell.id));
                assert_eq!(shell.view, original_view);
                assert!(!commands.is_closed());
            });
        });
    }

    #[gpui_kit::test]
    fn shell_context_menus_confirm_before_replacing_a_live_connection(cx: &mut TestAppContext) {
        let (fulgur, handle, mut view) = open_fulgur_with_root(cx);
        cx.update(|cx| {
            cx.update_global::<WindowManager, _>(|manager, _| {
                manager.register(handle.window_id(), fulgur.downgrade());
            });
        });
        let (connection, _events, commands) = ShellConnection::fixture();
        let tab_id = view.update(|window, cx| {
            fulgur.update(cx, |this, cx| {
                let profile =
                    Profile::new("fixture".into(), "ssh://test@127.0.0.1:1/", false).unwrap();
                let target = ShellTarget {
                    profile_id: profile.id.clone(),
                    user: "test".into(),
                };
                this.install_profile(profile).unwrap();
                this.place_shell_tab("fixture", target, connection, window, cx);
                this.active_tab_id.unwrap()
            })
        });
        view.run_until_parked();

        for tab_header in [true, false] {
            view.update(TestWindowExt::render_frame);
            if tab_header {
                view.update(|window, cx| {
                    window.right_click(("tab", tab_id.0), cx);
                });
            } else {
                let position = view.debug_bounds("shell-grid").unwrap().center();
                view.simulate_mouse_down(position, MouseButton::Right, Modifiers::none());
                view.simulate_mouse_up(position, MouseButton::Right, Modifiers::none());
            }
            view.run_until_parked();
            let position = view.update(|window, cx| {
                window.render_frame(cx);
                window
                    .find_by_label(tr("Reconnect", "재연결"))
                    .bounds()
                    .center()
            });
            view.simulate_click(position, Modifiers::none());
            view.run_until_parked();
            assert!(has_active_dialog(&mut view));
            dispatch_dialog_action(&mut view, Cancel);
            assert!(!has_active_dialog(&mut view));
            assert!(!commands.is_closed());
        }
    }
}
