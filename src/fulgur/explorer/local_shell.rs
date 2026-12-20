use crate::fulgur::{
    Fulgur,
    i18n::tr,
    sync::ssh::shell::ShellConnection,
    tab::Tab,
    ui::tabs::shell_tab::{DEFAULT_COLS, DEFAULT_ROWS, ShellTab},
};
use gpui_kit::{Context, Window};

impl Fulgur {
    pub(in crate::fulgur) fn open_local_shell(window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(all(target_os = "macos", feature = "mac-app-store"))]
        let home = crate::fulgur::utils::sandbox::home();
        #[cfg(not(all(target_os = "macos", feature = "mac-app-store")))]
        let home: Option<std::path::PathBuf> = None;
        let task = cx.background_executor().spawn(async move {
            ShellConnection::start_local(DEFAULT_ROWS, DEFAULT_COLS, home.as_deref())
        });
        cx.spawn_in(window, async move |view, window| {
            let result = task.await;
            window.update(|window, cx| {
                view.update(cx, |app, cx| match result {
                    Ok(connection) => {
                        let id = app.allocate_tab_id();
                        let title = format!("{} {id}", tr("Local Shell", "로컬 셸"));
                        let shell = ShellTab::new_local(
                            id,
                            title.into(),
                            connection,
                            app.settings.shell_settings.scrollback_lines,
                            cx,
                        );
                        app.tabs.push(Tab::Shell(shell).into_entity(cx));
                        app.activate_tab(id, window, cx);
                        app.save_state_async(cx, window);
                    }
                    Err(error) => Self::explorer_error(
                        window,
                        cx,
                        format!(
                            "{} {error}",
                            tr(
                                "Could not open the local shell.",
                                "로컬 셸을 열 수 없습니다."
                            )
                        ),
                    ),
                })
            })
        })
        .detach();
    }
}
