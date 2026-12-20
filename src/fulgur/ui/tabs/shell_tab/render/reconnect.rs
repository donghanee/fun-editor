//! Reconnect command of the shell grid's right-click menu.
use crate::fulgur::{
    Fulgur, i18n::tr, tab::Tab, ui::tabs::shell_tab::ShellView, ui::tabs::tab::TabId,
    window_manager::WindowManager,
};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{App, Context, WeakEntity, Window};

/// Find the window's editor and the tab that hosts a shell view.
///
/// ### Arguments
/// - `view`: The shell view whose menu is opening
/// - `window`: The window showing the shell
/// - `cx`: The application context
///
/// ### Returns
/// - `Some((WeakEntity<Fulgur>, TabId))`: The editor and the shell's tab
/// - `None`: The view is not hosted by a tab in this window
fn owning_tab(
    view: &WeakEntity<ShellView>,
    window: &Window,
    cx: &App,
) -> Option<(WeakEntity<Fulgur>, TabId)> {
    let view_id = view.entity_id();
    let fulgur = cx
        .try_global::<WindowManager>()?
        .get_window(window.window_handle().window_id())?;
    let tab_id = fulgur
        .upgrade()?
        .read(cx)
        .tabs
        .iter()
        .find_map(|tab| match tab.read(cx) {
            Tab::Shell(shell) if shell.view.entity_id() == view_id => Some(shell.id),
            _ => None,
        })?;
    Some((fulgur, tab_id))
}

/// Append Reconnect to the grid menu, disabled when the backend cannot reconnect.
///
/// ### Arguments
/// - `menu`: The menu built so far
/// - `view`: The shell the command acts on
/// - `window`: The window showing the shell
/// - `cx`: The menu context
///
/// ### Returns
/// - `PopupMenu`: The menu with the Reconnect item after a separator
pub(super) fn append_reconnect(
    menu: PopupMenu,
    view: &WeakEntity<ShellView>,
    window: &Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let target = owning_tab(view, window, cx);
    let enabled = target.as_ref().is_some_and(|(fulgur, tab_id)| {
        fulgur
            .upgrade()
            .is_some_and(|fulgur| fulgur.read(cx).can_reconnect_ssh_shell(*tab_id, cx))
    });
    menu.separator().item(
        PopupMenuItem::new(tr("Reconnect", "재연결"))
            .disabled(!enabled)
            .on_click(move |_, window, cx| {
                if let Some((fulgur, tab_id)) = &target {
                    let tab_id = *tab_id;
                    let _ = fulgur.update(cx, |fulgur, cx| {
                        fulgur.reconnect_ssh_shell(tab_id, window, cx);
                    });
                }
            }),
    )
}
