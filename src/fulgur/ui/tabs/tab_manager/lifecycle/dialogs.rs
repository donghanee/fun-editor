// Modified for Fun Editor. Original Fulgur license and notices apply.
use crate::fulgur::Fulgur;
use gpui_kit::component::WindowExt;
use gpui_kit::{Context, ParentElement, Styled, Window, WindowId, div, px};

impl Fulgur {
    /// Show confirmation dialog for unsaved changes
    ///
    /// ### Arguments
    /// - `window`: The window context
    /// - `cx`: The application context
    /// - `on_confirm`: Callback executed when user confirms closing
    pub fn show_unsaved_changes_dialog<F>(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_confirm: F,
    ) where
        F: Fn(&mut Fulgur, &mut Window, &mut Context<Fulgur>) + 'static + Clone,
    {
        let entity = cx.entity().clone();
        window.open_alert_dialog(cx, move |modal, _, _| {
            let entity_ok = entity.clone();
            let on_confirm_clone = on_confirm.clone();
            modal
                .title(
                    div()
                        .text_size(px(16.))
                        .child(crate::fulgur::i18n::text("Unsaved changes")),
                )
                .keyboard(true)
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    let on_confirm_inner = on_confirm_clone.clone();
                    entity_ok.update(cx, |_this, cx| {
                        cx.defer_in(window, move |this, window, cx| {
                            on_confirm_inner(this, window, cx);
                            if !window.has_active_dialog(cx) {
                                this.focus_active_tab(window, cx);
                            }
                        });
                    });
                    true
                })
                .on_cancel(move |_, _window, _cx| true)
                .child(div().text_size(px(14.)).child(crate::fulgur::i18n::text(
                    "Are you sure you want to close this tab? Your changes will be lost.",
                )))
                .close_button(false)
        });
    }

    pub(crate) fn show_shell_close_dialog(
        &self,
        tab_id: crate::fulgur::tab::TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_confirm: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + Clone + 'static,
    ) {
        use crate::fulgur::i18n::tr;
        use crate::fulgur::{tab::Tab, ui::tabs::shell_tab::ShellState};
        use gpui_kit::component::dialog::DialogButtonProps;
        let Some(tab) = self.tab_entity_of(tab_id, cx) else {
            return;
        };
        let Tab::Shell(shell) = tab.read(cx) else {
            return;
        };
        let title = shell.title.clone();
        let view = shell.view.read(cx);
        let kind = view.kind();
        let message = match view.state() {
            ShellState::Running => kind.close_running_message(),
            ShellState::Exited | ShellState::Failed(_) => kind.close_ended_message(),
        };
        let owner = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let owner = owner.clone();
            let on_confirm = on_confirm.clone();
            dialog
                .title(kind.close_title())
                .child(title.clone())
                .child(message)
                .button_props(
                    DialogButtonProps::default()
                        .show_cancel(true)
                        .cancel_text(tr("Cancel", "취소"))
                        .ok_text(tr("Close shell", "셸 닫기")),
                )
                .on_ok(move |_, window, cx| {
                    let confirmed = on_confirm.clone();
                    let _ = owner.update(cx, |_, cx| cx.defer_in(window, confirmed));
                    true
                })
        });
    }

    /// Quit the application once every window's local saves, large-file
    /// warnings and the optional exit confirmation are resolved.
    ///
    /// ### Arguments
    /// - `window`: The window to quit the application in
    /// - `cx`: The application context
    pub fn quit(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.request_application_quit(self.window_id, cx);
    }

    /// Start the application close plan, or queue it until no window has a
    /// local save in flight.
    ///
    /// ### Arguments
    /// - `initiator`: Window whose quit request leads the close plan
    /// - `cx`: The application context
    pub(crate) fn request_application_quit(&mut self, initiator: WindowId, cx: &mut Context<Self>) {
        if self.defer_quit_for_pending_saves(initiator, cx) {
            return;
        }
        Self::start_application_close_plan(initiator, cx);
    }
}
